//! The operations of ARGVUS Backup, shared by the command line, the TUI, the
//! window and the quick overlay.
//!
//! [`Engine`] ties the pieces together: it resolves a preset's selection,
//! checks the destination, reads the password from the Secret Service, takes
//! the repository lock, runs restic and records the run. It is cheap to clone
//! and `Send`, so a clone goes to each background [`crate::job::Job`].

use crate::config::Config;
use crate::destination::{Destination, DestinationProblem, SystemProbe};
use crate::estimate::{self, Estimate};
use crate::history::{History, Outcome, RunKind, RunRecord};
use crate::job::CancelToken;
use crate::lock::RepositoryLock;
use crate::notify;
use crate::paths::{Paths, env_nonempty};
use crate::preset::{self, Preset, PresetEntry, PresetStore, Selection};
use crate::process::{Runner, SystemRunner};
use crate::restic::{
  BackupRequest, ForgetPlan, Keep, Node, Progress, Repository, Restic, RestoreRequest, Snapshot,
};
use crate::review::DestinationReview;
use crate::schedule::Scheduler;
use crate::secret::{Password, SecretService, SecretStore};
use crate::texts::Texts;
use crate::xdg_dirs::UserDirs;
use crate::{Error, Result};
use chrono::{DateTime, Local, Utc};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Overrides the restic program (tests, a restic outside PATH).
const RESTIC_VARIABLE: &str = "ARGVUS_BACKUP_RESTIC";

/// How the mount table and disks are read; replaced in tests.
type ProbeSource = Arc<dyn Fn() -> SystemProbe + Send + Sync>;

/// Whether a preset's repository can be used now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepositoryState {
  /// The preset has no destination yet.
  NoDestination,
  /// The destination's disk is not connected.
  Offline,
  /// No password is stored: the repository must be created or connected.
  NoPassword,
  /// Destination reachable and password stored.
  Ready,
}

/// Warnings about a destination, shown before a backup and when it is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestinationWarning {
  /// The backup is on the same physical disk as the files it protects.
  SameDisk,
}

/// Where a restore writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreTarget {
  /// A new, empty folder: the default. Created when missing.
  NewFolder(PathBuf),
  /// Over the original files. Only after the user confirmed overwriting.
  Original,
}

/// Disk space at a local destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Storage {
  pub used: u64,
  pub total: u64,
}

impl Storage {
  pub fn free(self) -> u64 {
    self.total.saturating_sub(self.used)
  }
}

/// The overview of one preset.
#[derive(Debug, Clone)]
pub struct PresetStatus {
  pub entry: PresetEntry,
  pub last: Option<RunRecord>,
  pub last_success: Option<RunRecord>,
  /// When the timer runs next; `None` when the preset is not scheduled.
  pub next_run: Option<DateTime<Utc>>,
  /// Scheduled, but no successful backup for longer than one interval.
  pub overdue: bool,
}

#[derive(Clone)]
pub struct Engine {
  paths: Paths,
  texts: Arc<Texts>,
  runner: Arc<dyn Runner>,
  secrets: Arc<dyn SecretStore>,
  probe: ProbeSource,
  restic_program: PathBuf,
}

impl Engine {
  /// The engine for this user: real restic, Secret Service and mount table.
  pub fn new(paths: Paths, texts: Texts) -> Self {
    let restic_program =
      env_nonempty(RESTIC_VARIABLE).map_or_else(|| PathBuf::from("restic"), PathBuf::from);
    Self {
      paths,
      texts: Arc::new(texts),
      runner: Arc::new(SystemRunner),
      secrets: Arc::new(SecretService),
      probe: Arc::new(SystemProbe::current),
      restic_program,
    }
  }

  /// An engine with every outside dependency given, for tests.
  pub fn with_parts(
    paths: Paths,
    texts: Texts,
    runner: Arc<dyn Runner>,
    secrets: Arc<dyn SecretStore>,
    probe: ProbeSource,
    restic_program: PathBuf,
  ) -> Self {
    Self {
      paths,
      texts: Arc::new(texts),
      runner,
      secrets,
      probe,
      restic_program,
    }
  }

  pub fn paths(&self) -> &Paths {
    &self.paths
  }

  pub fn texts(&self) -> &Texts {
    &self.texts
  }

  /// The texts, shared, for code that keeps them while it changes the
  /// caller.
  pub fn shared_texts(&self) -> Arc<Texts> {
    Arc::clone(&self.texts)
  }

  pub fn presets(&self) -> PresetStore {
    PresetStore::new(&self.paths)
  }

  pub fn history(&self) -> History {
    History::at(self.paths.history_dir())
  }

  pub fn config(&self) -> Config {
    Config::load_or_default(&self.paths.config_file())
  }

  fn restic(&self) -> Restic<'_> {
    Restic::new(self.runner.as_ref(), &self.restic_program)
  }

  /// `restic version`, or why restic cannot run.
  pub fn restic_version(&self) -> Result<String> {
    self.restic().version()
  }

  pub fn list_presets(&self) -> Result<Vec<PresetEntry>> {
    self.presets().list(&self.texts)
  }

  /// A preset by id or name.
  pub fn find_preset(&self, text: &str) -> Result<Preset> {
    self.presets().find(text, &self.texts)
  }

  /// The preset the overview shows first: the one last selected, or the
  /// whole HOME.
  pub fn selected_preset(&self) -> Result<Preset> {
    let config = self.config();
    if let Some(preset) = config
      .selected_preset
      .as_deref()
      .and_then(|id| self.find_preset(id).ok())
    {
      return Ok(preset);
    }
    self.find_preset("home")
  }

  /// The files and exclusions of a preset on this computer.
  pub fn selection(&self, preset: &Preset) -> Selection {
    let home = self.paths.home();
    let user_dirs = UserDirs::load(&self.paths.user_dirs_file(), home);
    preset::resolve(preset, home, &user_dirs, &(self.probe)().mounts)
  }

  /// The size of a preset, for the editor. Cancellable.
  pub fn estimate(&self, preset: &Preset, cancel: &CancelToken) -> Result<Estimate> {
    estimate::estimate(&self.selection(preset), cancel)
  }

  /// A local destination for `path`, with its disk recorded.
  pub fn local_destination(&self, path: PathBuf) -> Destination {
    (self.probe)().local_destination(path)
  }

  /// Measures a preset against the destination it carries, before the user
  /// settles on it. Cancellable: the sources are walked.
  pub fn review_destination(
    &self,
    preset: &Preset,
    cancel: &CancelToken,
  ) -> Result<DestinationReview> {
    let destination = preset
      .destination
      .clone()
      .ok_or_else(|| Error::NoDestination(preset.name.clone()))?;
    destination.validate()?;
    let selection = self.selection(preset);
    refuse_destination_over_source(&destination, &selection)?;
    Ok(DestinationReview {
      preset: preset.id.clone(),
      estimate: estimate::estimate(&selection, cancel)?,
      free: self.storage(preset).map(Storage::free),
      same_disk: (self.probe)().shares_disk(&selection.sources, &destination),
      destination,
    })
  }

  /// Warnings about a preset's destination.
  pub fn destination_warnings(&self, preset: &Preset) -> Vec<DestinationWarning> {
    let Some(destination) = &preset.destination else {
      return Vec::new();
    };
    let selection = self.selection(preset);
    if (self.probe)().shares_disk(&selection.sources, destination) {
      vec![DestinationWarning::SameDisk]
    } else {
      Vec::new()
    }
  }

  /// Whether the repository can be used now. Reads the Secret Service but
  /// never starts restic, so it is quick enough for a refresh.
  pub fn repository_state(&self, preset: &Preset) -> RepositoryState {
    let Some(destination) = &preset.destination else {
      return RepositoryState::NoDestination;
    };
    if (self.probe)().check_online(destination).is_err() {
      return RepositoryState::Offline;
    }
    match self.secrets.contains(&destination.repository()) {
      Ok(true) => RepositoryState::Ready,
      Ok(false) => RepositoryState::NoPassword,
      Err(error) => {
        log::warn!("cannot read the Secret Service: {error}");
        RepositoryState::NoPassword
      }
    }
  }

  /// The destination, checked: valid and, for a local disk, connected.
  fn checked_destination(&self, preset: &Preset) -> Result<Destination> {
    let destination = preset
      .destination
      .clone()
      .ok_or_else(|| Error::NoDestination(preset.name.clone()))?;
    destination.validate()?;
    (self.probe)().check_online(&destination)?;
    Ok(destination)
  }

  /// The repository of a preset with its stored password.
  pub fn repository(&self, preset: &Preset) -> Result<Repository> {
    let destination = self.checked_destination(preset)?;
    let location = destination.repository();
    let password = self
      .secrets
      .get(&location)?
      .ok_or_else(|| Error::NoPassword(location.clone()))?;
    Ok(Repository {
      options: destination.restic_options(),
      location,
      password,
    })
  }

  fn lock(&self, repository: &Repository) -> Result<RepositoryLock> {
    RepositoryLock::acquire(self.paths.locks_dir(), &repository.location)
  }

  /// Whether another operation is using the preset's repository now.
  pub fn is_busy(&self, preset: &Preset) -> bool {
    preset.destination.as_ref().is_some_and(|destination| {
      RepositoryLock::is_held(self.paths.locks_dir(), &destination.repository())
    })
  }

  /// Creates the repository and stores its password. The interface must have
  /// explained that a lost password means lost backups and had the user
  /// confirm (`understood_password_loss`).
  pub fn create_repository(
    &self,
    preset: &Preset,
    password: &Password,
    understood_password_loss: bool,
  ) -> Result<()> {
    if !understood_password_loss {
      return Err(Error::Cancelled);
    }
    let destination = self.checked_destination(preset)?;
    refuse_destination_over_source(&destination, &self.selection(preset))?;
    let repository = Repository {
      options: destination.restic_options(),
      location: destination.repository(),
      password: password.clone(),
    };
    let _lock = self.lock(&repository)?;
    self.restic().init(&repository)?;
    // Stored only after restic accepted it: the keyring never holds the
    // password of a repository that does not exist.
    self.secrets.set(
      &repository.location,
      &self.password_label(&destination),
      password,
    )
  }

  /// Stores the password of an existing repository after checking that it
  /// opens the repository.
  pub fn connect_repository(&self, preset: &Preset, password: &Password) -> Result<()> {
    let destination = self.checked_destination(preset)?;
    let repository = Repository {
      options: destination.restic_options(),
      location: destination.repository(),
      password: password.clone(),
    };
    if !self.restic().exists(&repository)? {
      return Err(Error::RepositoryMissing(repository.location));
    }
    self.secrets.set(
      &repository.location,
      &self.password_label(&destination),
      password,
    )
  }

  fn password_label(&self, destination: &Destination) -> String {
    self
      .texts
      .tr_args("secret.label", [("repository", destination.label())])
  }

  /// Backs up a preset and records the run, whatever its outcome. A dry run
  /// reads everything but stores nothing and is not recorded.
  pub fn run_backup(
    &self,
    preset: &Preset,
    options: BackupOptions,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
  ) -> Result<RunRecord> {
    let mut record = RunRecord::new(preset.id.clone(), RunKind::Backup, Utc::now());
    record.scheduled = options.scheduled;
    let result = self.backup_inner(preset, options, cancel, on_progress, &mut record);
    let outcome = match &result {
      Ok(()) if !record.errors.is_empty() => Outcome::Incomplete,
      Ok(()) => Outcome::Success,
      Err(Error::Cancelled) => Outcome::Cancelled,
      Err(error) => {
        record.add_errors([error.to_string()]);
        Outcome::Failed
      }
    };
    record.finish(outcome);
    if !options.dry_run
      && let Err(error) = self.history().append(&record)
    {
      log::error!("cannot record the run: {error}");
    }
    result.map(|()| record)
  }

  fn backup_inner(
    &self,
    preset: &Preset,
    options: BackupOptions,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
    record: &mut RunRecord,
  ) -> Result<()> {
    let selection = self.selection(preset);
    if let Some(destination) = &preset.destination {
      refuse_destination_over_source(destination, &selection)?;
    }
    let repository = self.repository(preset)?;
    for warning in &selection.warnings {
      log::warn!("{}: {warning:?}", preset.id);
    }
    if selection.sources.is_empty() {
      return Err(Error::NothingToBackUp(preset.name.clone()));
    }
    let _lock = self.lock(&repository)?;
    cancel.check()?;
    let tag = preset.id.tag();
    let request = BackupRequest {
      sources: &selection.sources,
      excludes: &selection.excludes,
      tag: &tag,
      dry_run: options.dry_run,
    };
    let summary = self
      .restic()
      .backup(&repository, &request, cancel, on_progress)?;
    record.snapshot_id = summary.snapshot_id;
    record.files = summary.total_files_processed;
    record.bytes_processed = summary.total_bytes_processed;
    record.bytes_added = summary.data_added;
    record.full = summary.files_unmodified == 0 && summary.files_changed == 0;
    // restic exits with 3 when files could not be read; the errors alone are
    // not enough because restic may report none on that path.
    if summary.incomplete && summary.errors.is_empty() {
      record.add_errors([self.texts.tr("outcome.incomplete")]);
    }
    record.add_errors(summary.errors);
    Ok(())
  }

  /// The snapshots of a preset, newest first.
  pub fn snapshots(&self, preset: &Preset) -> Result<Vec<Snapshot>> {
    let repository = self.repository(preset)?;
    let mut snapshots = self
      .restic()
      .snapshots(&repository, Some(&preset.id.tag()))?;
    snapshots.reverse();
    Ok(snapshots)
  }

  /// Finds a snapshot by id or short id in the presets that have a
  /// repository, newest first when `id` is `latest`.
  pub fn find_snapshot(&self, id: &str, preset: Option<&Preset>) -> Result<(Preset, Snapshot)> {
    let presets = match preset {
      Some(preset) => vec![preset.clone()],
      None => self
        .list_presets()?
        .into_iter()
        .filter(|entry| entry.preset.destination.is_some())
        .map(|entry| entry.preset)
        .collect(),
    };
    for preset in presets {
      let Ok(snapshots) = self.snapshots(&preset) else {
        continue;
      };
      let found = if id == "latest" {
        snapshots.into_iter().next()
      } else {
        snapshots
          .into_iter()
          .find(|snapshot| snapshot.id.starts_with(id) || snapshot.short_id == id)
      };
      if let Some(snapshot) = found {
        return Ok((preset, snapshot));
      }
    }
    Err(Error::Restic {
      code: 1,
      detail: format!("no snapshot {id:?} was found"),
    })
  }

  /// The entries directly inside `folder` of a snapshot.
  pub fn list_snapshot(&self, preset: &Preset, snapshot: &str, folder: &str) -> Result<Vec<Node>> {
    let repository = self.repository(preset)?;
    self.restic().list(&repository, snapshot, folder)
  }

  /// A new folder name for a restore, in HOME: `Restored 2026-12-17 16-40`,
  /// with a number added when it exists.
  pub fn default_restore_folder(&self) -> PathBuf {
    let stamp = Local::now().format("%Y-%m-%d %H-%M").to_string();
    let base = self.texts.tr_args("restore.folder_name", [("date", stamp)]);
    let home = self.paths.home();
    let first = home.join(&base);
    if !first.exists() {
      return first;
    }
    (2..)
      .map(|number| home.join(format!("{base} ({number})")))
      .find(|candidate| !candidate.exists())
      .unwrap_or(first)
  }

  /// Restores `include` (paths in the snapshot; empty for everything).
  pub fn restore(
    &self,
    preset: &Preset,
    snapshot: &str,
    include: &[String],
    target: &RestoreTarget,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
  ) -> Result<RunRecord> {
    let mut record = RunRecord::new(preset.id.clone(), RunKind::Restore, Utc::now());
    record.snapshot_id = Some(snapshot.to_owned());
    let result = (|| {
      let repository = self.repository(preset)?;
      let target_path = match target {
        RestoreTarget::NewFolder(folder) => {
          prepare_new_folder(folder)?;
          folder.clone()
        }
        // Snapshots store absolute paths, so `/` puts each file back where it was.
        RestoreTarget::Original => PathBuf::from("/"),
      };
      let _lock = self.lock(&repository)?;
      let request = RestoreRequest {
        snapshot,
        target: &target_path,
        include,
      };
      let summary = self
        .restic()
        .restore(&repository, &request, cancel, on_progress)?;
      record.files = summary.files_restored;
      record.bytes_processed = summary.bytes_restored;
      record.add_errors(summary.errors);
      Ok(())
    })();
    let outcome = match &result {
      Ok(()) if record.errors.is_empty() => Outcome::Success,
      Ok(()) => Outcome::Incomplete,
      Err(Error::Cancelled) => Outcome::Cancelled,
      Err(error) => {
        record.add_errors([error.to_string()]);
        Outcome::Failed
      }
    };
    record.finish(outcome);
    if let Err(error) = self.history().append(&record) {
      log::error!("cannot record the run: {error}");
    }
    result.map(|()| record)
  }

  /// `restic check`, recorded in the history.
  pub fn verify(&self, preset: &Preset, cancel: &CancelToken) -> Result<RunRecord> {
    let mut record = RunRecord::new(preset.id.clone(), RunKind::Check, Utc::now());
    let result = self.repository(preset).and_then(|repository| {
      let _lock = self.lock(&repository)?;
      self.restic().check(&repository, cancel)
    });
    let outcome = match &result {
      Ok(()) => Outcome::Success,
      Err(Error::Cancelled) => Outcome::Cancelled,
      Err(error) => {
        record.add_errors([error.to_string()]);
        Outcome::Failed
      }
    };
    record.finish(outcome);
    if let Err(error) = self.history().append(&record) {
      log::error!("cannot record the run: {error}");
    }
    result.map(|()| record)
  }

  fn keep(preset: &Preset) -> Keep {
    Keep {
      daily: preset.retention.keep_daily,
      weekly: preset.retention.keep_weekly,
      monthly: preset.retention.keep_monthly,
    }
  }

  /// The snapshots the retention would remove, without removing anything.
  pub fn forget_preview(&self, preset: &Preset) -> Result<ForgetPlan> {
    preset
      .retention
      .validate()
      .map_err(|problem| Error::Preset {
        path: None,
        detail: problem.to_string(),
      })?;
    let repository = self.repository(preset)?;
    let _lock = self.lock(&repository)?;
    self
      .restic()
      .forget_preview(&repository, &preset.id.tag(), Self::keep(preset))
  }

  /// Removes the snapshots outside the retention and prunes. The interface
  /// shows [`Self::forget_preview`] and asks first; a schedule runs it only
  /// when the user turned retention on.
  pub fn forget(&self, preset: &Preset, cancel: &CancelToken) -> Result<RunRecord> {
    let mut record = RunRecord::new(preset.id.clone(), RunKind::Forget, Utc::now());
    let result = (|| {
      preset
        .retention
        .validate()
        .map_err(|problem| Error::Preset {
          path: None,
          detail: problem.to_string(),
        })?;
      let repository = self.repository(preset)?;
      let _lock = self.lock(&repository)?;
      self
        .restic()
        .forget_and_prune(&repository, &preset.id.tag(), Self::keep(preset), cancel)
    })();
    let outcome = match &result {
      Ok(plan) => {
        record.files = plan.remove.len() as u64;
        Outcome::Success
      }
      Err(Error::Cancelled) => Outcome::Cancelled,
      Err(error) => {
        record.add_errors([error.to_string()]);
        Outcome::Failed
      }
    };
    record.finish(outcome);
    if let Err(error) = self.history().append(&record) {
      log::error!("cannot record the run: {error}");
    }
    result.map(|_| record)
  }

  /// Used and total space of a local destination's disk.
  pub fn storage(&self, preset: &Preset) -> Option<Storage> {
    let path = preset.destination.as_ref()?.local_path()?;
    if (self.probe)()
      .check_online(preset.destination.as_ref()?)
      .is_err()
    {
      return None;
    }
    let existing = path.ancestors().find(|ancestor| ancestor.exists())?;
    disk_space(existing)
  }

  /// The overview of every preset that has a destination, plus the selected
  /// one.
  pub fn status(&self) -> Result<Vec<PresetStatus>> {
    let history = self.history();
    let selected = self.config().selected_preset;
    Ok(
      self
        .list_presets()?
        .into_iter()
        .filter(|entry| {
          entry.preset.destination.is_some()
            || selected.as_deref() == Some(entry.preset.id.as_str())
        })
        .map(|entry| self.preset_status(entry, &history))
        .collect(),
    )
  }

  /// The overview of one preset.
  pub fn preset_status(&self, entry: PresetEntry, history: &History) -> PresetStatus {
    let scheduler = self.scheduler();
    let scheduled = entry.preset.is_scheduled();
    PresetStatus {
      last: history.last_backup(&entry.preset.id),
      last_success: history.last_success(&entry.preset.id),
      next_run: scheduled
        .then(|| scheduler.next_run(&entry.preset.id))
        .flatten(),
      overdue: scheduled && scheduler.is_overdue(&entry.preset, history, Utc::now()),
      entry,
    }
  }

  pub fn scheduler(&self) -> Scheduler<'_> {
    Scheduler::new(self.runner.as_ref(), &self.paths)
  }

  /// Saves a preset and brings its systemd timer in line with its schedule.
  /// An invalid schedule, or a destination that holds the preset's own
  /// files, is refused before anything is written.
  pub fn save_preset(&self, preset: &Preset) -> Result<()> {
    if let Some(destination) = &preset.destination {
      refuse_destination_over_source(destination, &self.selection(preset))?;
    }
    if let Some(schedule) = preset.schedule.as_ref().filter(|schedule| schedule.enabled) {
      self.scheduler().validate(&schedule.on_calendar)?;
    }
    self.presets().save(preset)?;
    self.sync_schedule(preset)
  }

  /// Deletes a preset and its timer. Its backups stay in the repository.
  pub fn delete_preset(&self, preset: &Preset) -> Result<()> {
    self.scheduler().remove(&preset.id)?;
    self.presets().delete(&preset.id)?;
    let any_scheduled = self.any_scheduled()?;
    let mut unscheduled = preset.clone();
    unscheduled.schedule = None;
    self.scheduler().apply(&unscheduled, any_scheduled)
  }

  fn sync_schedule(&self, preset: &Preset) -> Result<()> {
    let any_scheduled = self.any_scheduled()?;
    // Unscheduled presets that never had a timer need no systemd call.
    let has_drop_in = self
      .paths
      .systemd_user_dir()
      .join(format!("{}.d", crate::schedule::timer_unit(&preset.id)))
      .exists();
    if preset.is_scheduled() || has_drop_in {
      self.scheduler().apply(preset, any_scheduled)?;
    }
    Ok(())
  }

  fn any_scheduled(&self) -> Result<bool> {
    Ok(self.presets().saved()?.iter().any(Preset::is_scheduled))
  }

  /// The run started by the timer: the backup, then the retention when the
  /// user turned it on, and a notification when something needs attention.
  pub fn run_scheduled(&self, preset: &Preset, cancel: &CancelToken) -> Result<RunRecord> {
    let options = BackupOptions {
      dry_run: false,
      scheduled: true,
    };
    let result = self.run_backup(preset, options, cancel, &mut |_| {});
    let record = match &result {
      Ok(record) => Some(record.clone()),
      // The failed run was recorded; notify with that record.
      Err(_) => self.history().last_backup(&preset.id),
    };
    if let Some(record) = &record {
      self.notify_run(preset, record);
    }
    if result.is_ok() && preset.retention.enabled {
      match self.forget(preset, cancel) {
        Ok(_) => {}
        Err(error) => log::warn!("the retention of {} failed: {error}", preset.id),
      }
    }
    result
  }

  /// Notifies about a run that failed or is incomplete, if notifications are
  /// on.
  pub fn notify_run(&self, preset: &Preset, record: &RunRecord) {
    if !self.config().notifications {
      return;
    }
    if let Some(message) = notify::for_run(&self.texts, preset, record) {
      notify::send(&self.texts, &message);
    }
  }

  /// Notifies about every overdue scheduled preset; returns how many.
  pub fn notify_overdue(&self) -> Result<usize> {
    let history = self.history();
    let overdue: Vec<PresetStatus> = self
      .list_presets()?
      .into_iter()
      .filter(|entry| entry.preset.is_scheduled())
      .map(|entry| self.preset_status(entry, &history))
      .filter(|status| status.overdue)
      .collect();
    if self.config().notifications {
      for status in &overdue {
        notify::send(
          &self.texts,
          &notify::for_overdue(&self.texts, &status.entry.preset),
        );
      }
    }
    Ok(overdue.len())
  }

  /// Whether a problem means the disk is missing, for a friendlier message.
  pub fn is_offline(error: &Error) -> bool {
    matches!(
      error,
      Error::Destination(DestinationProblem::Offline { .. })
    )
  }
}

/// Options of a backup run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackupOptions {
  pub dry_run: bool,
  /// Started by the systemd timer.
  pub scheduled: bool,
}

/// Creates `folder` when missing; an existing folder must be empty, so a
/// restore never mixes with other files.
fn prepare_new_folder(folder: &Path) -> Result<()> {
  match std::fs::read_dir(folder) {
    Ok(mut entries) => {
      if entries.next().is_some() {
        return Err(Error::TargetNotEmpty(folder.to_owned()));
      }
      Ok(())
    }
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
      std::fs::create_dir_all(folder).map_err(|error| Error::io("create", folder, error))
    }
    Err(error) => Err(Error::io("read", folder, error)),
  }
}

/// Refuses to write a repository over, or around, the files it protects.
/// Reading such a repository stays allowed, so older backups can be restored.
fn refuse_destination_over_source(destination: &Destination, selection: &Selection) -> Result<()> {
  match destination.holds_source(&selection.sources) {
    Some(_) => Err(Error::DestinationInSource(
      destination
        .local_path()
        .map(Path::to_path_buf)
        .unwrap_or_default(),
    )),
    None => Ok(()),
  }
}

/// statvfs(3) of the file system holding `path`.
fn disk_space(path: &Path) -> Option<Storage> {
  use std::os::unix::ffi::OsStrExt;
  let mut bytes = path.as_os_str().as_bytes().to_vec();
  bytes.push(0);
  let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
  // SAFETY: `bytes` is a NUL-terminated path that lives through the call and
  // `stats` points to writable memory of the right type.
  let result = unsafe { libc::statvfs(bytes.as_ptr().cast(), stats.as_mut_ptr()) };
  if result != 0 {
    return None;
  }
  // SAFETY: statvfs returned 0, so it filled the structure.
  let stats = unsafe { stats.assume_init() };
  let block = stats.f_frsize;
  let used = stats.f_blocks.saturating_sub(stats.f_bfree) * block;
  // Blocks reserved for root are left out, as `df` does: the total is what
  // the user can fill.
  let available = stats.f_bavail * block;
  Some(Storage {
    used,
    total: used + available,
  })
}
