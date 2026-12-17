//! Locations of ARGVUS Backup.
//!
//! The settings and presets live under the `argvus` XDG configuration
//! directory, beside the other ARGVUS applications; the history is state, so it
//! lives under `XDG_STATE_HOME`. Nothing is created before the user saves
//! something: installing or starting the application writes nothing in HOME.
//!
//! ```text
//! $XDG_CONFIG_HOME/argvus/backup/config.toml
//! $XDG_CONFIG_HOME/argvus/backup/presets/<id>.toml
//! $XDG_STATE_HOME/argvus/backup/history/<id>.jsonl
//! $XDG_RUNTIME_DIR/argvus-backup/<repository>.lock
//! $XDG_CONFIG_HOME/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
//! ```

use std::env;
use std::ffi::OsString;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

/// Directory name of ARGVUS Backup inside the `argvus` XDG directories.
const APPLICATION_DIRECTORY: &str = "backup";

/// Permission bits of the directories created for the user's data.
const PRIVATE_DIRECTORY_MODE: u32 = 0o700;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathsError {
  #[error("HOME is not set to an absolute path")]
  MissingHome,
}

/// The XDG variables the locations are resolved from, so tests and the
/// sandboxed E2E runs can pass explicit values.
#[derive(Debug, Clone, Default)]
pub struct Environment {
  pub home: Option<PathBuf>,
  pub config_home: Option<PathBuf>,
  pub state_home: Option<PathBuf>,
  pub runtime_dir: Option<PathBuf>,
}

impl Environment {
  pub fn current() -> Self {
    let read = |name: &str| env::var_os(name).map(PathBuf::from);
    Self {
      home: read("HOME"),
      config_home: read("XDG_CONFIG_HOME"),
      state_home: read("XDG_STATE_HOME"),
      runtime_dir: read("XDG_RUNTIME_DIR"),
    }
  }
}

/// Resolved locations for the current user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
  home: PathBuf,
  config_home: PathBuf,
  state_root: PathBuf,
  runtime_root: PathBuf,
}

impl Paths {
  /// Reads `HOME` and the XDG base directories.
  pub fn from_environment() -> Result<Self, PathsError> {
    Self::from_values(Environment::current())
  }

  /// Resolves the locations from explicit values. Relative XDG directories are
  /// ignored, as the XDG Base Directory specification requires.
  pub fn from_values(environment: Environment) -> Result<Self, PathsError> {
    let home = environment
      .home
      .filter(|home| home.is_absolute())
      .ok_or(PathsError::MissingHome)?;
    let absolute = |value: Option<PathBuf>| value.filter(|path| path.is_absolute());
    let config_home = absolute(environment.config_home).unwrap_or_else(|| home.join(".config"));
    let state_home =
      absolute(environment.state_home).unwrap_or_else(|| home.join(".local").join("state"));
    // Without XDG_RUNTIME_DIR (a cron-like environment) the locks go to the
    // state directory, which is private to the user as well.
    let runtime_root = absolute(environment.runtime_dir).map_or_else(
      || {
        state_home
          .join("argvus")
          .join(APPLICATION_DIRECTORY)
          .join("locks")
      },
      |runtime| runtime.join("argvus-backup"),
    );
    Ok(Self {
      state_root: state_home.join("argvus").join(APPLICATION_DIRECTORY),
      config_home,
      runtime_root,
      home,
    })
  }

  /// Locations whose HOME and XDG directories all sit under `root`, for tests.
  pub fn sandbox(root: &Path) -> Self {
    Self {
      home: root.join("home"),
      config_home: root.join("config"),
      state_root: root
        .join("state")
        .join("argvus")
        .join(APPLICATION_DIRECTORY),
      runtime_root: root.join("runtime").join("argvus-backup"),
    }
  }

  pub fn home(&self) -> &Path {
    &self.home
  }

  /// `…/argvus/backup` in the configuration directory.
  pub fn config_root(&self) -> PathBuf {
    self.config_home.join("argvus").join(APPLICATION_DIRECTORY)
  }

  pub fn config_file(&self) -> PathBuf {
    self.config_root().join("config.toml")
  }

  pub fn presets_dir(&self) -> PathBuf {
    self.config_root().join("presets")
  }

  pub fn history_dir(&self) -> PathBuf {
    self.state_root.join("history")
  }

  pub fn locks_dir(&self) -> &Path {
    &self.runtime_root
  }

  /// `$XDG_CONFIG_HOME/systemd/user`, where the schedule drop-ins go.
  pub fn systemd_user_dir(&self) -> PathBuf {
    self.config_home.join("systemd").join("user")
  }

  /// `$XDG_CONFIG_HOME/user-dirs.dirs`, written by `xdg-user-dirs-update`.
  pub fn user_dirs_file(&self) -> PathBuf {
    self.config_home.join("user-dirs.dirs")
  }
}

/// A path typed by the user: trimmed, with a leading `~/` replaced by the
/// home directory. `None` for an empty text.
pub fn expand_user_path(text: &str, home: &Path) -> Option<PathBuf> {
  let text = text.trim();
  if text.is_empty() {
    return None;
  }
  if text == "~" {
    return Some(home.to_path_buf());
  }
  match text.strip_prefix("~/") {
    Some(rest) => Some(home.join(rest)),
    None => Some(PathBuf::from(text)),
  }
}

/// `path` with the home directory written as `~`, for display.
pub fn display_path(path: &Path, home: &Path) -> String {
  match path.strip_prefix(home) {
    Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
    Ok(rest) => format!("~/{}", rest.display()),
    Err(_) => path.display().to_string(),
  }
}

/// Creates `directory` and its missing parents with mode 0700.
pub(crate) fn create_private_dir(directory: &Path) -> io::Result<()> {
  DirBuilder::new()
    .recursive(true)
    .mode(PRIVATE_DIRECTORY_MODE)
    .create(directory)
}

/// The value of an environment variable, when it is set and not empty.
pub(crate) fn env_nonempty(name: &str) -> Option<OsString> {
  env::var_os(name).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn environment(home: &str) -> Environment {
    Environment {
      home: Some(home.into()),
      ..Environment::default()
    }
  }

  #[test]
  fn defaults_follow_the_xdg_specification() {
    let paths = Paths::from_values(Environment {
      runtime_dir: Some("/run/user/1000".into()),
      ..environment("/home/user")
    })
    .expect("paths");
    assert_eq!(
      paths.config_file(),
      PathBuf::from("/home/user/.config/argvus/backup/config.toml")
    );
    assert_eq!(
      paths.presets_dir(),
      PathBuf::from("/home/user/.config/argvus/backup/presets")
    );
    assert_eq!(
      paths.history_dir(),
      PathBuf::from("/home/user/.local/state/argvus/backup/history")
    );
    assert_eq!(paths.locks_dir(), Path::new("/run/user/1000/argvus-backup"));
    assert_eq!(
      paths.systemd_user_dir(),
      PathBuf::from("/home/user/.config/systemd/user")
    );
  }

  #[test]
  fn relative_xdg_directories_are_ignored() {
    let paths = Paths::from_values(Environment {
      config_home: Some("relative".into()),
      state_home: Some("also-relative".into()),
      ..environment("/home/user")
    })
    .expect("paths");
    assert_eq!(
      paths.config_root(),
      PathBuf::from("/home/user/.config/argvus/backup")
    );
    assert_eq!(
      paths.locks_dir(),
      Path::new("/home/user/.local/state/argvus/backup/locks")
    );
  }

  #[test]
  fn needs_an_absolute_home() {
    assert_eq!(
      Paths::from_values(Environment::default()),
      Err(PathsError::MissingHome)
    );
    assert_eq!(
      Paths::from_values(environment("home")),
      Err(PathsError::MissingHome)
    );
  }

  #[test]
  fn expands_and_shortens_the_home_directory() {
    let home = Path::new("/home/user");
    assert_eq!(
      expand_user_path(" ~/Projects ", home),
      Some(PathBuf::from("/home/user/Projects"))
    );
    assert_eq!(expand_user_path("~", home), Some(home.to_path_buf()));
    assert_eq!(expand_user_path("  ", home), None);
    assert_eq!(display_path(Path::new("/home/user/.ssh"), home), "~/.ssh");
    assert_eq!(display_path(home, home), "~");
    assert_eq!(display_path(Path::new("/mnt/disk"), home), "/mnt/disk");
  }
}
