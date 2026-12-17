//! The engine with a scripted restic, an in-memory keyring and a sandboxed
//! HOME: nothing here touches the real HOME, keyring or a real repository.

use argvus_backup_core::destination::{Destination, SystemProbe};
use argvus_backup_core::engine::{BackupOptions, RepositoryState, RestoreTarget};
use argvus_backup_core::history::{Outcome, RunKind};
use argvus_backup_core::job::{CancelToken, Job};
use argvus_backup_core::lock::RepositoryLock;
use argvus_backup_core::mounts::MountTable;
use argvus_backup_core::paths::Paths;
use argvus_backup_core::preset::{Preset, Source};
use argvus_backup_core::process::{FakeRunner, FakeScript};
use argvus_backup_core::secret::{MemorySecrets, Password, SecretStore};
use argvus_backup_core::texts::Texts;
use argvus_backup_core::{Engine, Error};
use std::path::PathBuf;
use std::sync::Arc;

const SUMMARY: &str = r#"{"message_type":"status","percent_done":1.0,"total_files":2,"files_done":2,"total_bytes":10,"bytes_done":10}
{"message_type":"summary","files_new":2,"files_changed":0,"files_unmodified":0,"data_added":10,"total_files_processed":2,"total_bytes_processed":10,"snapshot_id":"0123456789abcdef"}
"#;

struct Sandbox {
  _root: tempfile::TempDir,
  paths: Paths,
  repository: PathBuf,
}

impl Sandbox {
  fn new() -> Self {
    let root = tempfile::tempdir().expect("temporary directory");
    let paths = Paths::sandbox(root.path());
    std::fs::create_dir_all(paths.home().join("Documents")).expect("home");
    std::fs::write(paths.home().join("Documents/a.txt"), "hello").expect("file");
    let repository = root.path().join("repository");
    Self {
      paths,
      repository,
      _root: root,
    }
  }

  fn preset(&self) -> Preset {
    let mut preset = Preset::new("Docs");
    preset.include = vec![Source::Path("~/Documents".into())];
    preset.destination = Some(Destination::Local {
      path: self.repository.clone(),
      filesystem_uuid: None,
    });
    preset
  }

  fn engine(&self, runner: Arc<FakeRunner>, secrets: Arc<MemorySecrets>) -> Engine {
    Engine::with_parts(
      self.paths.clone(),
      Texts::for_locale("en-US"),
      runner,
      secrets,
      Arc::new(|| SystemProbe::new(MountTable::default(), PathBuf::new(), PathBuf::new())),
      PathBuf::from("restic"),
    )
  }

  fn secrets(&self) -> Arc<MemorySecrets> {
    Arc::new(MemorySecrets::with(
      &self.repository.display().to_string(),
      "pw",
    ))
  }
}

#[test]
fn a_backup_is_run_with_the_preset_and_recorded() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([FakeScript::ok(SUMMARY)]));
  let engine = sandbox.engine(Arc::clone(&runner), sandbox.secrets());
  let preset = sandbox.preset();
  assert_eq!(engine.repository_state(&preset), RepositoryState::Ready);

  let record = engine
    .run_backup(
      &preset,
      BackupOptions::default(),
      &CancelToken::default(),
      &mut |_| {},
    )
    .expect("backup");
  assert_eq!(record.outcome, Outcome::Success);
  assert_eq!(record.snapshot_id.as_deref(), Some("0123456789abcdef"));
  assert!(record.full, "the first backup stores every file");

  let arguments = runner.calls()[0].args_lossy();
  let documents = sandbox.paths.home().join("Documents").display().to_string();
  assert_eq!(arguments.last(), Some(&documents));
  assert!(arguments.contains(&"argvus-preset-docs".to_owned()));
  let cache = format!(
    "--exclude={}",
    sandbox.paths.home().join(".cache").display()
  );
  assert!(arguments.contains(&cache));

  let history = engine.history().of(&preset.id);
  assert_eq!(history.len(), 1);
  assert_eq!(history[0].kind, RunKind::Backup);
}

#[test]
fn incomplete_failed_and_cancelled_runs_are_never_successes() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([
    FakeScript {
      stdout: SUMMARY.into(),
      code: 3,
      ..FakeScript::default()
    },
    FakeScript::failing(1, "Fatal: unable to save snapshot: disk full\n"),
  ]));
  let engine = sandbox.engine(Arc::clone(&runner), sandbox.secrets());
  let preset = sandbox.preset();

  let incomplete = engine
    .run_backup(
      &preset,
      BackupOptions::default(),
      &CancelToken::default(),
      &mut |_| {},
    )
    .expect("an incomplete snapshot is a result");
  assert_eq!(incomplete.outcome, Outcome::Incomplete);

  let failed = engine.run_backup(
    &preset,
    BackupOptions::default(),
    &CancelToken::default(),
    &mut |_| {},
  );
  assert!(matches!(failed, Err(Error::Restic { code: 1, .. })));

  runner.push(FakeScript {
    stdout: "{\"message_type\":\"status\",\"percent_done\":0.2}\n".into(),
    wait_for_interrupt: true,
    ..FakeScript::default()
  });
  let worker = engine.clone();
  let worker_preset = preset.clone();
  let job = Job::spawn(move |cancel, report| {
    worker.run_backup(&worker_preset, BackupOptions::default(), cancel, report)
  });
  let (sender, receiver) = std::sync::mpsc::channel();
  let token = job.cancel_token();
  std::thread::spawn(move || {
    // Cancel once restic is running.
    std::thread::sleep(std::time::Duration::from_millis(50));
    token.cancel();
    let _ = sender.send(());
  });
  let cancelled = job.wait(&mut |_| {});
  receiver.recv().expect("cancelled");
  assert!(matches!(cancelled, Err(Error::Cancelled)));

  let outcomes: Vec<Outcome> = engine
    .history()
    .of(&preset.id)
    .into_iter()
    .map(|record| record.outcome)
    .collect();
  assert_eq!(outcomes.len(), 3);
  assert!(outcomes.contains(&Outcome::Incomplete));
  assert!(outcomes.contains(&Outcome::Failed));
  assert!(outcomes.contains(&Outcome::Cancelled));
  assert!(engine.history().last_success(&preset.id).is_none());
}

#[test]
fn a_dry_run_is_not_recorded() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([FakeScript::ok(SUMMARY)]));
  let engine = sandbox.engine(Arc::clone(&runner), sandbox.secrets());
  let options = BackupOptions {
    dry_run: true,
    scheduled: false,
  };
  engine
    .run_backup(
      &sandbox.preset(),
      options,
      &CancelToken::default(),
      &mut |_| {},
    )
    .expect("dry run");
  assert!(
    runner.calls()[0]
      .args_lossy()
      .contains(&"--dry-run".to_owned())
  );
  assert!(engine.history().all(10).is_empty());
}

#[test]
fn a_second_operation_on_the_repository_is_refused() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([]));
  let engine = sandbox.engine(Arc::clone(&runner), sandbox.secrets());
  let preset = sandbox.preset();
  let _held = RepositoryLock::acquire(
    sandbox.paths.locks_dir(),
    &sandbox.repository.display().to_string(),
  )
  .expect("lock");
  assert!(engine.is_busy(&preset));
  let result = engine.run_backup(
    &preset,
    BackupOptions::default(),
    &CancelToken::default(),
    &mut |_| {},
  );
  assert!(matches!(result, Err(Error::RepositoryBusy(_))));
  assert!(runner.calls().is_empty(), "restic never started");
}

#[test]
fn missing_password_destination_and_sources_are_clear_errors() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([]));
  let engine = sandbox.engine(Arc::clone(&runner), Arc::new(MemorySecrets::default()));
  let preset = sandbox.preset();
  assert_eq!(
    engine.repository_state(&preset),
    RepositoryState::NoPassword
  );
  let result = engine.run_backup(
    &preset,
    BackupOptions::default(),
    &CancelToken::default(),
    &mut |_| {},
  );
  assert!(matches!(result, Err(Error::NoPassword(_))));

  let mut without_destination = preset.clone();
  without_destination.destination = None;
  assert_eq!(
    engine.repository_state(&without_destination),
    RepositoryState::NoDestination
  );

  let engine = sandbox.engine(Arc::clone(&runner), sandbox.secrets());
  let mut missing = preset;
  missing.include = vec![Source::Path("~/Nowhere".into())];
  let result = engine.run_backup(
    &missing,
    BackupOptions::default(),
    &CancelToken::default(),
    &mut |_| {},
  );
  assert!(matches!(result, Err(Error::NothingToBackUp(_))));
  assert!(runner.calls().is_empty());
}

#[test]
fn a_disconnected_disk_stops_the_backup_before_restic() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([]));
  let engine = sandbox.engine(Arc::clone(&runner), sandbox.secrets());
  let mut preset = sandbox.preset();
  preset.destination = Some(Destination::Local {
    path: "/run/media/nobody/Backup/argvus".into(),
    filesystem_uuid: Some("1234".into()),
  });
  assert_eq!(engine.repository_state(&preset), RepositoryState::Offline);
  let result = engine.run_backup(
    &preset,
    BackupOptions::default(),
    &CancelToken::default(),
    &mut |_| {},
  );
  assert!(result.as_ref().is_err_and(Engine::is_offline), "{result:?}");
  assert!(runner.calls().is_empty());
}

#[test]
fn creating_a_repository_needs_the_confirmation_and_stores_the_password_after_init() {
  let sandbox = Sandbox::new();
  let secrets = Arc::new(MemorySecrets::default());
  let runner = Arc::new(FakeRunner::new([
    FakeScript::failing(1, "Fatal: create repository failed: permission denied\n"),
    FakeScript::ok("created restic repository\n"),
  ]));
  let engine = sandbox.engine(Arc::clone(&runner), Arc::clone(&secrets));
  let preset = sandbox.preset();
  let password = Password::new("long passphrase");
  let location = sandbox.repository.display().to_string();

  assert!(matches!(
    engine.create_repository(&preset, &password, false),
    Err(Error::Cancelled)
  ));
  assert!(runner.calls().is_empty());

  assert!(engine.create_repository(&preset, &password, true).is_err());
  assert_eq!(
    secrets.get(&location).expect("get"),
    None,
    "failed init stores nothing"
  );

  engine
    .create_repository(&preset, &password, true)
    .expect("init");
  assert_eq!(secrets.get(&location).expect("get"), Some(password));
  let init = &runner.calls()[1];
  assert!(
    init
      .args_lossy()
      .iter()
      .all(|argument| !argument.contains("passphrase"))
  );
}

#[test]
fn a_restore_goes_to_a_new_empty_folder_by_default() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([FakeScript::ok(
    "{\"message_type\":\"summary\",\"files_restored\":1,\"bytes_restored\":5}\n",
  )]));
  let engine = sandbox.engine(Arc::clone(&runner), sandbox.secrets());
  let preset = sandbox.preset();

  let folder = engine.default_restore_folder();
  assert!(folder.starts_with(sandbox.paths.home()));
  assert!(!folder.exists());
  let record = engine
    .restore(
      &preset,
      "0123456789abcdef",
      &["/home/u/Documents/a.txt".to_owned()],
      &RestoreTarget::NewFolder(folder.clone()),
      &CancelToken::default(),
      &mut |_| {},
    )
    .expect("restore");
  assert_eq!(record.files, 1);
  assert!(folder.is_dir());
  let arguments = runner.calls()[0].args_lossy();
  assert!(arguments.contains(&format!("{}", folder.display())));
  assert!(arguments.contains(&"--include=/home/u/Documents/a.txt".to_owned()));

  // A folder with files in it is refused: a restore never mixes with them.
  let busy = sandbox.paths.home().join("Documents");
  let result = engine.restore(
    &preset,
    "0123456789abcdef",
    &[],
    &RestoreTarget::NewFolder(busy),
    &CancelToken::default(),
    &mut |_| {},
  );
  assert!(matches!(result, Err(Error::TargetNotEmpty(_))));
}
