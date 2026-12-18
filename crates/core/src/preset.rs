//! Presets: what to back up, where, when, and how long to keep it.
//!
//! Each saved preset is one versioned TOML file in `presets/<id>.toml`. The
//! built-in presets live in the binary and are written only when the user saves
//! or duplicates one, so installing the application writes nothing in HOME.
//! A saved preset with a built-in's id replaces the built-in.
//!
//! A preset never holds the repository password: it lives in the Secret
//! Service (see [`crate::secret`]), and a file that carries a password-like key
//! is refused on import.
//!
//! ```toml
//! version = 1
//! id = "essentials"
//! name = "Essentials"
//! include = ["xdg:documents", "xdg:pictures", "~/Projects", "dotfiles"]
//! exclude = ["*.iso"]
//! disabled_default_excludes = ["target"]
//!
//! [destination]
//! type = "local"
//! path = "/run/media/me/Backup/argvus"
//! filesystem_uuid = "2f6c…"
//!
//! [schedule]
//! enabled = true
//! on_calendar = "*-*-* 03:00:00"
//!
//! [retention]
//! enabled = false
//! keep_daily = 7
//! keep_weekly = 4
//! keep_monthly = 6
//! ```

use crate::destination::{Destination, DestinationProblem};
use crate::exclude::{self, DefaultExclude, Pattern};
use crate::mounts::MountTable;
use crate::paths::{Paths, expand_user_path};
use crate::texts::Texts;
use crate::xdg_dirs::{UserDir, UserDirs};
use crate::{Error, Result, atomic};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Version of the preset file format written by this build.
pub const PRESET_VERSION: u32 = 1;

/// Longest preset name, in characters.
const MAX_NAME_LENGTH: usize = 80;
/// Longest preset id, in bytes (ASCII only).
const MAX_ID_LENGTH: usize = 64;

/// Stable identifier of a preset: lowercase ASCII letters, digits and `-`.
/// It names the preset file, the systemd timer instance and the restic tag,
/// so it never changes after creation; renaming changes only the name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PresetId(String);

impl PresetId {
  pub fn new(text: &str) -> std::result::Result<Self, PresetProblem> {
    let valid = !text.is_empty()
      && text.len() <= MAX_ID_LENGTH
      && !text.starts_with('-')
      && text
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid {
      Ok(Self(text.to_owned()))
    } else {
      Err(PresetProblem::InvalidId(text.to_owned()))
    }
  }

  /// An id derived from a display name: ASCII letters and digits kept, the
  /// rest turned into single dashes.
  pub fn from_name(name: &str) -> Self {
    let mut slug = String::new();
    for character in name.chars().flat_map(char::to_lowercase) {
      if character.is_ascii_alphanumeric() {
        slug.push(character);
      } else if !slug.is_empty() && !slug.ends_with('-') {
        slug.push('-');
      }
    }
    slug.truncate(MAX_ID_LENGTH);
    let slug = slug.trim_matches('-');
    Self(if slug.is_empty() {
      "preset".to_owned()
    } else {
      slug.to_owned()
    })
  }

  pub fn as_str(&self) -> &str {
    &self.0
  }

  /// The restic tag of this preset's snapshots.
  pub fn tag(&self) -> String {
    format!("argvus-preset-{}", self.0)
  }
}

impl TryFrom<String> for PresetId {
  type Error = PresetProblem;

  fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
    Self::new(&text)
  }
}

impl From<PresetId> for String {
  fn from(id: PresetId) -> Self {
    id.0
  }
}

impl fmt::Display for PresetId {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str(&self.0)
  }
}

/// Something a preset backs up.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Source {
  /// The whole home directory (`home`).
  Home,
  /// A folder of `user-dirs.dirs`, such as `xdg:documents`.
  UserDir(UserDir),
  /// The hidden files directly in HOME (`.bashrc`, `.gitconfig`…), not the
  /// hidden folders (`dotfiles`).
  Dotfiles,
  /// A file or folder, written with `~/` when it is inside HOME.
  Path(String),
}

impl Source {
  /// Parses the text form used in preset files.
  pub fn parse(text: &str) -> std::result::Result<Self, PresetProblem> {
    let text = text.trim();
    if text == "home" {
      return Ok(Self::Home);
    }
    if text == "dotfiles" {
      return Ok(Self::Dotfiles);
    }
    if let Some(name) = text.strip_prefix("xdg:") {
      return UserDir::from_name(name)
        .map(Self::UserDir)
        .ok_or_else(|| PresetProblem::InvalidSource(text.to_owned()));
    }
    if (text.starts_with('/') || text == "~" || text.starts_with("~/"))
      && !text.chars().any(char::is_control)
    {
      return Ok(Self::Path(text.to_owned()));
    }
    Err(PresetProblem::InvalidSource(text.to_owned()))
  }

  /// A source for a path picked by the user, written with `~/` inside HOME.
  pub fn from_path(path: &Path, home: &Path) -> Self {
    Self::Path(crate::paths::display_path(path, home))
  }
}

impl TryFrom<String> for Source {
  type Error = PresetProblem;

  fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
    Self::parse(&text)
  }
}

impl From<Source> for String {
  fn from(source: Source) -> Self {
    source.to_string()
  }
}

impl fmt::Display for Source {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Home => formatter.write_str("home"),
      Self::UserDir(kind) => write!(formatter, "xdg:{}", kind.name()),
      Self::Dotfiles => formatter.write_str("dotfiles"),
      Self::Path(path) => formatter.write_str(path),
    }
  }
}

/// When the systemd user timer runs the preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
  pub enabled: bool,
  /// A systemd calendar expression (`OnCalendar=`), such as `daily` or
  /// `Mon..Fri *-*-* 18:00:00`.
  pub on_calendar: String,
}

impl Schedule {
  pub const DAILY: &'static str = "*-*-* 03:00:00";
  pub const WEEKLY: &'static str = "Sun *-*-* 03:00:00";

  pub fn daily() -> Self {
    Self {
      enabled: true,
      on_calendar: Self::DAILY.to_owned(),
    }
  }

  /// The expression goes into a unit file: a newline would add directives.
  pub fn validate(&self) -> std::result::Result<(), PresetProblem> {
    let expression = self.on_calendar.trim();
    if expression.is_empty() || expression.chars().any(char::is_control) {
      return Err(PresetProblem::InvalidSchedule(self.on_calendar.clone()));
    }
    Ok(())
  }
}

/// How many snapshots `restic forget` keeps. Off by default: nothing is ever
/// removed unless the user turns it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Retention {
  pub enabled: bool,
  pub keep_daily: u32,
  pub keep_weekly: u32,
  pub keep_monthly: u32,
}

impl Default for Retention {
  fn default() -> Self {
    Self {
      enabled: false,
      keep_daily: 7,
      keep_weekly: 4,
      keep_monthly: 6,
    }
  }
}

impl Retention {
  /// At least one snapshot must be kept, or `forget` would remove them all.
  pub fn validate(&self) -> std::result::Result<(), PresetProblem> {
    if self.keep_daily + self.keep_weekly + self.keep_monthly == 0 {
      return Err(PresetProblem::KeepsNothing);
    }
    Ok(())
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
  pub version: u32,
  pub id: PresetId,
  pub name: String,
  pub include: Vec<Source>,
  #[serde(default)]
  pub exclude: Vec<Pattern>,
  #[serde(default)]
  pub disabled_default_excludes: Vec<DefaultExclude>,
  // Tables come after plain values, as TOML requires.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub destination: Option<Destination>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub schedule: Option<Schedule>,
  #[serde(default)]
  pub retention: Retention,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PresetProblem {
  #[error("{0:?} is not a valid preset id")]
  InvalidId(String),
  #[error("the preset name is empty")]
  EmptyName,
  #[error("the preset name is longer than {MAX_NAME_LENGTH} characters or has a control character")]
  InvalidName,
  #[error("the preset includes nothing")]
  NothingIncluded,
  #[error("{0:?} is not a folder, a file or a known source")]
  InvalidSource(String),
  #[error("{0:?} is not a valid schedule")]
  InvalidSchedule(String),
  #[error("the retention keeps no snapshot")]
  KeepsNothing,
  #[error("preset format version {found} is newer than this version supports ({PRESET_VERSION})")]
  NewerVersion { found: u32 },
  #[error("the file contains a password or secret ({0}); presets never carry one")]
  ContainsSecret(String),
  #[error(transparent)]
  Destination(#[from] DestinationProblem),
}

impl Preset {
  /// An empty preset with the given name, backing up nothing yet.
  pub fn new(name: &str) -> Self {
    Self {
      version: PRESET_VERSION,
      id: PresetId::from_name(name),
      name: name.trim().to_owned(),
      include: Vec::new(),
      exclude: Vec::new(),
      disabled_default_excludes: Vec::new(),
      destination: None,
      schedule: None,
      retention: Retention::default(),
    }
  }

  pub fn validate(&self) -> std::result::Result<(), PresetProblem> {
    if self.version > PRESET_VERSION {
      return Err(PresetProblem::NewerVersion {
        found: self.version,
      });
    }
    let name = self.name.trim();
    if name.is_empty() {
      return Err(PresetProblem::EmptyName);
    }
    if name.chars().count() > MAX_NAME_LENGTH || name.chars().any(char::is_control) {
      return Err(PresetProblem::InvalidName);
    }
    if self.include.is_empty() {
      return Err(PresetProblem::NothingIncluded);
    }
    if let Some(destination) = &self.destination {
      destination.validate()?;
    }
    if let Some(schedule) = &self.schedule {
      schedule.validate()?;
    }
    self.retention.validate()
  }

  /// Whether the timer of this preset should exist.
  pub fn is_scheduled(&self) -> bool {
    self
      .schedule
      .as_ref()
      .is_some_and(|schedule| schedule.enabled)
  }

  /// The preset as TOML, as written to its file and to exports.
  pub fn to_toml(&self) -> Result<String> {
    // An exclusion that cannot be turned off is not written back: an older
    // file that disabled it is cleaned on its next save or export.
    let mut preset = self.clone();
    preset
      .disabled_default_excludes
      .retain(|exclusion| exclusion.is_optional());
    toml::to_string(&preset).map_err(|error| Error::Preset {
      path: None,
      detail: error.to_string(),
    })
  }

  /// Parses and validates a preset file.
  pub fn from_toml(text: &str) -> std::result::Result<Self, String> {
    let value: toml::Value = toml::from_str(text).map_err(|error| error.message().to_owned())?;
    if let Some(key) = secret_key(&value) {
      return Err(PresetProblem::ContainsSecret(key).to_string());
    }
    let preset: Self = toml::from_str(text).map_err(|error| error.message().to_owned())?;
    preset.validate().map_err(|problem| problem.to_string())?;
    Ok(preset)
  }
}

/// The first key that looks like a secret, at any depth. `deny_unknown_fields`
/// already refuses such keys; this gives the user the precise reason.
fn secret_key(value: &toml::Value) -> Option<String> {
  const SECRET_WORDS: [&str; 4] = ["password", "passphrase", "secret", "token"];
  match value {
    toml::Value::Table(table) => table.iter().find_map(|(key, value)| {
      let lower = key.to_lowercase();
      if SECRET_WORDS.iter().any(|word| lower.contains(word)) {
        Some(key.clone())
      } else {
        secret_key(value)
      }
    }),
    toml::Value::Array(items) => items.iter().find_map(secret_key),
    _ => None,
  }
}

/// The presets shipped with ARGVUS Backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
  Home,
  Essentials,
  Settings,
  Development,
  Keys,
}

impl Builtin {
  pub const ALL: [Self; 5] = [
    Self::Home,
    Self::Essentials,
    Self::Settings,
    Self::Development,
    Self::Keys,
  ];

  pub fn id(self) -> PresetId {
    PresetId(
      match self {
        Self::Home => "home",
        Self::Essentials => "essentials",
        Self::Settings => "settings",
        Self::Development => "development",
        Self::Keys => "keys",
      }
      .to_owned(),
    )
  }

  /// The built-in for a preset id.
  pub fn of(id: &PresetId) -> Option<Self> {
    Self::ALL.into_iter().find(|builtin| builtin.id() == *id)
  }

  fn name_key(self) -> &'static str {
    match self {
      Self::Home => "preset.builtin.home",
      Self::Essentials => "preset.builtin.essentials",
      Self::Settings => "preset.builtin.settings",
      Self::Development => "preset.builtin.development",
      Self::Keys => "preset.builtin.keys",
    }
  }

  /// The preset, named in the user's language.
  pub fn preset(self, texts: &Texts) -> Preset {
    let path = |text: &str| Source::Path(text.to_owned());
    let (include, exclude) = match self {
      Self::Home => (vec![Source::Home], Vec::new()),
      Self::Essentials => (
        vec![
          Source::UserDir(UserDir::Documents),
          Source::UserDir(UserDir::Pictures),
          Source::UserDir(UserDir::Videos),
          Source::UserDir(UserDir::Music),
        ],
        Vec::new(),
      ),
      Self::Settings => (
        vec![path("~/.config"), path("~/.local/share"), Source::Dotfiles],
        Vec::new(),
      ),
      // Listed here as well as in the defaults, so turning the defaults off
      // keeps build output out of this preset.
      Self::Development => (vec![path("~/Projects")], vec!["target", "node_modules"]),
      Self::Keys => (vec![path("~/.ssh"), path("~/.gnupg")], Vec::new()),
    };
    Preset {
      version: PRESET_VERSION,
      id: self.id(),
      name: texts.tr(self.name_key()),
      include,
      exclude: exclude
        .into_iter()
        .filter_map(|pattern| Pattern::new(pattern).ok())
        .collect(),
      disabled_default_excludes: Vec::new(),
      destination: None,
      schedule: None,
      retention: Retention::default(),
    }
  }
}

/// A preset as listed: whether it is saved and whether it comes from a
/// built-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetEntry {
  pub preset: Preset,
  pub saved: bool,
  pub builtin: Option<Builtin>,
}

/// A file being imported, shown to the user before it is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPreview {
  /// The preset with a free id: an imported preset never replaces one.
  pub preset: Preset,
  /// The id in the file, when it was taken and a new one was chosen.
  pub renamed_from: Option<PresetId>,
}

/// The presets folder.
#[derive(Debug, Clone)]
pub struct PresetStore {
  directory: PathBuf,
}

impl PresetStore {
  pub fn new(paths: &Paths) -> Self {
    Self::at(paths.presets_dir())
  }

  pub fn at(directory: PathBuf) -> Self {
    Self { directory }
  }

  fn file(&self, id: &PresetId) -> PathBuf {
    self.directory.join(format!("{id}.toml"))
  }

  /// The saved presets, sorted by name. A broken file is logged and skipped,
  /// so one bad file never hides the others.
  pub fn saved(&self) -> Result<Vec<Preset>> {
    let entries = match std::fs::read_dir(&self.directory) {
      Ok(entries) => entries,
      Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
      Err(error) => return Err(Error::io("read", &self.directory, error)),
    };
    let mut presets = Vec::new();
    for entry in entries.filter_map(std::result::Result::ok) {
      let path = entry.path();
      if path.extension().is_none_or(|extension| extension != "toml") {
        continue;
      }
      match self.read(&path) {
        Ok(preset) => presets.push(preset),
        Err(error) => log::warn!("skipping a preset: {error}"),
      }
    }
    presets.sort_by_key(|preset| preset.name.to_lowercase());
    Ok(presets)
  }

  /// Built-ins first (replaced by their saved copy when there is one), then
  /// the user's own presets.
  pub fn list(&self, texts: &Texts) -> Result<Vec<PresetEntry>> {
    let mut saved = self.saved()?;
    let mut entries = Vec::new();
    for builtin in Builtin::ALL {
      let position = saved.iter().position(|preset| preset.id == builtin.id());
      let (preset, is_saved) = match position {
        Some(position) => (saved.remove(position), true),
        None => (builtin.preset(texts), false),
      };
      entries.push(PresetEntry {
        preset,
        saved: is_saved,
        builtin: Some(builtin),
      });
    }
    entries.extend(saved.into_iter().map(|preset| PresetEntry {
      preset,
      saved: true,
      builtin: None,
    }));
    Ok(entries)
  }

  /// A saved preset, or the built-in with that id.
  pub fn get(&self, id: &PresetId, texts: &Texts) -> Result<Preset> {
    let file = self.file(id);
    if file.exists() {
      return self.read(&file);
    }
    Builtin::of(id)
      .map(|builtin| builtin.preset(texts))
      .ok_or_else(|| Error::PresetNotFound(id.to_string()))
  }

  /// Finds a preset by id or, failing that, by its exact name.
  pub fn find(&self, text: &str, texts: &Texts) -> Result<Preset> {
    if let Ok(id) = PresetId::new(text)
      && let Ok(preset) = self.get(&id, texts)
    {
      return Ok(preset);
    }
    self
      .list(texts)?
      .into_iter()
      .map(|entry| entry.preset)
      .find(|preset| preset.name == text)
      .ok_or_else(|| Error::PresetNotFound(text.to_owned()))
  }

  fn read(&self, path: &Path) -> Result<Preset> {
    let text = std::fs::read_to_string(path).map_err(|error| Error::io("read", path, error))?;
    let preset = Preset::from_toml(&text).map_err(|detail| Error::Preset {
      path: Some(path.to_owned()),
      detail,
    })?;
    // The file name is the id: a copied file keeps working under its new name
    // only if both agree.
    if self.file(&preset.id) != path {
      return Err(Error::Preset {
        path: Some(path.to_owned()),
        detail: format!(
          "the file name does not match the id {:?}",
          preset.id.as_str()
        ),
      });
    }
    Ok(preset)
  }

  /// Validates and writes the preset.
  pub fn save(&self, preset: &Preset) -> Result<()> {
    preset.validate().map_err(|problem| Error::Preset {
      path: None,
      detail: problem.to_string(),
    })?;
    let path = self.file(&preset.id);
    atomic::write(&path, preset.to_toml()?.as_bytes())
      .map_err(|error| Error::io("write", &path, error))
  }

  /// Deletes the preset file. The backups in its repository are not touched.
  /// Deleting a saved built-in brings the built-in back.
  pub fn delete(&self, id: &PresetId) -> Result<()> {
    let path = self.file(id);
    match std::fs::remove_file(&path) {
      Ok(()) => Ok(()),
      Err(error) if error.kind() == io::ErrorKind::NotFound => {
        Err(Error::PresetNotFound(id.to_string()))
      }
      Err(error) => Err(Error::io("delete", &path, error)),
    }
  }

  /// Changes the name; the id, file, timer and snapshot tag stay the same.
  pub fn rename(&self, preset: &Preset, name: &str) -> Result<Preset> {
    let mut renamed = preset.clone();
    name.trim().clone_into(&mut renamed.name);
    self.save(&renamed)?;
    Ok(renamed)
  }

  /// A copy under a new name and a free id. The copy is not scheduled: two
  /// timers for the same folders are rarely wanted.
  pub fn duplicate(&self, preset: &Preset, name: &str, texts: &Texts) -> Result<Preset> {
    let mut copy = preset.clone();
    name.trim().clone_into(&mut copy.name);
    copy.id = self.free_id(&PresetId::from_name(name), texts)?;
    if let Some(schedule) = &mut copy.schedule {
      schedule.enabled = false;
    }
    self.save(&copy)?;
    Ok(copy)
  }

  /// `wanted`, or `wanted-2`, `wanted-3`… when it is taken by a saved preset
  /// or a built-in.
  pub fn free_id(&self, wanted: &PresetId, texts: &Texts) -> Result<PresetId> {
    let taken: Vec<PresetId> = self
      .list(texts)?
      .into_iter()
      .map(|entry| entry.preset.id)
      .collect();
    if !taken.contains(wanted) {
      return Ok(wanted.clone());
    }
    (2_u32..)
      .map(|number| {
        let base = &wanted.0[..wanted.0.len().min(MAX_ID_LENGTH - 6)];
        PresetId(format!("{base}-{number}"))
      })
      .find(|candidate| !taken.contains(candidate))
      .ok_or_else(|| Error::PresetNotFound(wanted.to_string()))
  }

  /// Writes the preset to a file the user picked.
  pub fn export(&self, preset: &Preset, path: &Path) -> Result<()> {
    atomic::write(path, preset.to_toml()?.as_bytes())
      .map_err(|error| Error::io("write", path, error))
  }

  /// Reads and validates a file to import. Nothing is saved: the interface
  /// shows the preview, then calls [`Self::save`].
  pub fn import_preview(&self, path: &Path, texts: &Texts) -> Result<ImportPreview> {
    let text = std::fs::read_to_string(path).map_err(|error| Error::io("read", path, error))?;
    let mut preset = Preset::from_toml(&text).map_err(|detail| Error::Preset {
      path: Some(path.to_owned()),
      detail,
    })?;
    let free = self.free_id(&preset.id, texts)?;
    let renamed_from = (free != preset.id).then(|| std::mem::replace(&mut preset.id, free));
    // An imported schedule would start backups the user has not seen run.
    if let Some(schedule) = &mut preset.schedule {
      schedule.enabled = false;
    }
    Ok(ImportPreview {
      preset,
      renamed_from,
    })
  }
}

/// Why a source of a preset is left out of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionWarning {
  /// The folder or file does not exist.
  Missing(PathBuf),
  /// `user-dirs.dirs` defines no folder of this kind.
  NoUserDir(UserDir),
}

/// What restic receives for a preset: existing paths and expanded patterns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
  pub sources: Vec<PathBuf>,
  pub excludes: Vec<String>,
  pub warnings: Vec<SelectionWarning>,
}

/// Resolves the preset's sources and exclusions for this computer.
pub fn resolve(
  preset: &Preset,
  home: &Path,
  user_dirs: &UserDirs,
  mounts: &MountTable,
) -> Selection {
  let mut selection = Selection::default();
  for source in &preset.include {
    let candidates = match source {
      Source::Home => vec![home.to_path_buf()],
      Source::UserDir(kind) => match user_dirs.get(*kind) {
        Some(path) => vec![path.to_path_buf()],
        None => {
          selection.warnings.push(SelectionWarning::NoUserDir(*kind));
          continue;
        }
      },
      Source::Dotfiles => dotfiles(home),
      Source::Path(text) => expand_user_path(text, home).into_iter().collect(),
    };
    for path in candidates {
      // `symlink_metadata`: a dangling link is still something restic saves.
      if path.symlink_metadata().is_ok() {
        selection.sources.push(path);
      } else {
        selection.warnings.push(SelectionWarning::Missing(path));
      }
    }
  }
  selection.sources.sort();
  selection.sources.dedup();
  // A source inside another one would be read twice by the estimate.
  let all = selection.sources.clone();
  selection.sources.retain(|path| {
    !all
      .iter()
      .any(|other| other != path && path.starts_with(other))
  });
  let destination = preset
    .destination
    .as_ref()
    .and_then(Destination::local_path);
  selection.excludes = exclude::default_patterns(
    &preset.disabled_default_excludes,
    home,
    &selection.sources,
    destination,
    mounts,
  );
  selection
    .excludes
    .extend(preset.exclude.iter().map(|pattern| pattern.expanded(home)));
  selection.excludes.sort();
  selection.excludes.dedup();
  selection
}

/// The hidden files directly in HOME, sorted. Hidden folders are left to the
/// presets that name them (`~/.config`, `~/.ssh`…).
fn dotfiles(home: &Path) -> Vec<PathBuf> {
  let Ok(entries) = std::fs::read_dir(home) else {
    return Vec::new();
  };
  let mut files: Vec<PathBuf> = entries
    .filter_map(std::result::Result::ok)
    .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
    .filter(|entry| {
      entry
        .file_type()
        .is_ok_and(|kind| kind.is_file() || kind.is_symlink())
    })
    .map(|entry| entry.path())
    .collect();
  files.sort();
  files
}

#[cfg(test)]
mod tests {
  use super::*;

  fn texts() -> Texts {
    Texts::for_locale("en-US")
  }

  fn sample() -> Preset {
    let mut preset = Preset::new("Photos & Music");
    preset.include = vec![
      Source::UserDir(UserDir::Pictures),
      Source::Path("~/Music".into()),
    ];
    preset.exclude = vec![Pattern::new("*.iso").expect("pattern")];
    preset.destination = Some(Destination::Local {
      path: "/mnt/backup".into(),
      filesystem_uuid: Some("UUID".into()),
    });
    preset.schedule = Some(Schedule::daily());
    preset
  }

  #[test]
  fn ids_are_derived_from_names() {
    assert_eq!(
      PresetId::from_name("Photos & Music").as_str(),
      "photos-music"
    );
    assert_eq!(PresetId::from_name("  ").as_str(), "preset");
    assert_eq!(
      PresetId::from_name("Configurações").as_str(),
      "configura-es"
    );
    assert!(PresetId::new("../etc").is_err());
    assert!(PresetId::new("-x").is_err());
  }

  #[test]
  fn presets_round_trip_through_toml() {
    let preset = sample();
    let text = preset.to_toml().expect("toml");
    assert!(text.contains("include = [\"xdg:pictures\", \"~/Music\"]"));
    assert_eq!(Preset::from_toml(&text).expect("parse"), preset);
  }

  #[test]
  fn an_older_file_that_disabled_the_destination_exclusion_still_loads() {
    let mut preset = sample();
    preset.disabled_default_excludes = vec![DefaultExclude::Destination, DefaultExclude::Target];
    let older = toml::to_string(&preset).expect("toml");
    let loaded = Preset::from_toml(&older).expect("an older file loads");
    let saved = loaded.to_toml().expect("toml");
    assert!(
      saved.contains("disabled_default_excludes = [\"target\"]"),
      "{saved}"
    );
    assert!(!saved.contains("\"destination\""), "{saved}");
  }

  #[test]
  fn files_with_a_password_are_refused() {
    let text = sample().to_toml().expect("toml") + "\n[secrets]\nrepository_password = \"x\"\n";
    let error = Preset::from_toml(&text).expect_err("refused");
    assert!(error.contains("password"), "{error}");
    let unknown = sample()
      .to_toml()
      .expect("toml")
      .replace("version = 1", "version = 1\ncolor = 1");
    assert!(
      Preset::from_toml(&unknown).is_err(),
      "unknown keys are refused"
    );
  }

  #[test]
  fn newer_versions_and_empty_presets_are_refused() {
    let mut preset = sample();
    preset.version = PRESET_VERSION + 1;
    assert!(matches!(
      preset.validate(),
      Err(PresetProblem::NewerVersion { .. })
    ));
    let mut empty = sample();
    empty.include.clear();
    assert_eq!(empty.validate(), Err(PresetProblem::NothingIncluded));
    let mut injected = sample();
    injected.schedule = Some(Schedule {
      enabled: true,
      on_calendar: "daily\nExecStart=/bin/sh".into(),
    });
    assert!(matches!(
      injected.validate(),
      Err(PresetProblem::InvalidSchedule(_))
    ));
  }

  #[test]
  fn builtins_are_listed_until_saved_and_return_when_deleted() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let store = PresetStore::at(directory.path().join("presets"));
    let texts = texts();
    let entries = store.list(&texts).expect("list");
    assert_eq!(entries.len(), Builtin::ALL.len());
    assert!(entries.iter().all(|entry| !entry.saved));
    assert!(
      !directory.path().join("presets").exists(),
      "listing writes nothing"
    );

    let mut home = store.get(&Builtin::Home.id(), &texts).expect("builtin");
    home.destination = Some(Destination::Local {
      path: "/mnt/b".into(),
      filesystem_uuid: None,
    });
    store.save(&home).expect("save");
    let entries = store.list(&texts).expect("list");
    assert_eq!(entries.len(), Builtin::ALL.len());
    assert!(entries[0].saved);
    assert_eq!(entries[0].preset.destination, home.destination);

    store.delete(&home.id).expect("delete");
    assert!(!store.list(&texts).expect("list")[0].saved);
  }

  #[test]
  fn duplicate_rename_export_and_import() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let store = PresetStore::at(directory.path().join("presets"));
    let texts = texts();
    let original = sample();
    store.save(&original).expect("save");

    let copy = store
      .duplicate(&original, "Photos & Music", &texts)
      .expect("duplicate");
    assert_eq!(copy.id.as_str(), "photos-music-2");
    assert!(!copy.is_scheduled(), "a copy starts without a timer");

    let renamed = store.rename(&copy, "Old photos").expect("rename");
    assert_eq!(renamed.id, copy.id, "renaming keeps the id");
    assert_eq!(store.get(&copy.id, &texts).expect("get").name, "Old photos");

    let exported = directory.path().join("export.toml");
    store.export(&original, &exported).expect("export");
    let preview = store.import_preview(&exported, &texts).expect("preview");
    assert_eq!(preview.renamed_from, Some(original.id.clone()));
    assert_eq!(preview.preset.id.as_str(), "photos-music-3");
    assert!(!preview.preset.is_scheduled());
    assert_eq!(
      store.saved().expect("saved").len(),
      2,
      "preview saves nothing"
    );
  }

  #[test]
  fn resolves_user_dirs_dotfiles_and_reports_missing_sources() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let home = directory.path().join("home");
    std::fs::create_dir_all(home.join("Imagens")).expect("pictures");
    std::fs::create_dir_all(home.join(".config")).expect("config");
    std::fs::write(home.join(".bashrc"), "").expect("dotfile");
    let user_dirs = UserDirs::parse("XDG_PICTURES_DIR=\"$HOME/Imagens\"\n", &home);
    let mut preset = Preset::new("Mixed");
    preset.include = vec![
      Source::UserDir(UserDir::Pictures),
      Source::UserDir(UserDir::Videos),
      Source::Dotfiles,
      Source::Path("~/Missing".into()),
    ];
    let selection = resolve(&preset, &home, &user_dirs, &MountTable::default());
    assert_eq!(
      selection.sources,
      vec![home.join(".bashrc"), home.join("Imagens")]
    );
    assert_eq!(
      selection.warnings,
      vec![
        SelectionWarning::NoUserDir(UserDir::Videos),
        SelectionWarning::Missing(home.join("Missing")),
      ]
    );
    assert!(selection.excludes.contains(&"node_modules".to_owned()));
  }

  #[test]
  fn nested_sources_are_kept_once() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let home = directory.path().to_path_buf();
    std::fs::create_dir_all(home.join(".config")).expect("config");
    let mut preset = Preset::new("Nested");
    preset.include = vec![Source::Home, Source::Path("~/.config".into())];
    let selection = resolve(&preset, &home, &UserDirs::default(), &MountTable::default());
    assert_eq!(selection.sources, vec![home]);
  }
}
