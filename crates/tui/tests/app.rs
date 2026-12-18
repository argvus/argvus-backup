//! The TUI driven by key presses, with a scripted restic, an in-memory
//! keyring and a sandboxed HOME: nothing here touches the real HOME, keyring,
//! systemd or a real repository.

use argvus_backup_core::Engine;
use argvus_backup_core::config::Config;
use argvus_backup_core::destination::{Destination, SystemProbe};
use argvus_backup_core::history::Outcome;
use argvus_backup_core::mounts::MountTable;
use argvus_backup_core::paths::Paths;
use argvus_backup_core::preset::{Preset, Source};
use argvus_backup_core::process::{FakeRunner, FakeScript};
use argvus_backup_core::secret::{MemorySecrets, SecretStore};
use argvus_backup_core::texts::Texts;
use argvus_backup_tui::{Action, App, Flow, Overlay, Page};
use argvus_theme::Theme;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::path::PathBuf;
use std::sync::Arc;

const VERSION: &str = "restic 0.18.1 compiled with go1.25 on linux/amd64\n";
const SUMMARY: &str = r#"{"message_type":"status","percent_done":1.0,"total_files":1,"files_done":1,"total_bytes":5,"bytes_done":5}
{"message_type":"summary","files_new":1,"files_changed":0,"files_unmodified":0,"data_added":5,"total_files_processed":1,"total_bytes_processed":5,"snapshot_id":"0123456789abcdef"}
"#;
const SNAPSHOTS: &str = r#"[{"time":"2026-12-17T03:00:00Z","tree":"t","paths":["/home/u/Documents"],"hostname":"pc","tags":["argvus-backup","argvus-preset-docs"],"id":"bbbb","short_id":"bb"}]"#;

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

  fn repository_key(&self) -> String {
    self.repository.display().to_string()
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

  /// An engine on a fake system where every folder is on one disk.
  fn single_disk_engine(&self, runner: Arc<FakeRunner>) -> Engine {
    let system = self._root.path().join("system");
    for folder in ["dev", "class", "devices/sda"] {
      std::fs::create_dir_all(system.join(folder)).expect("fake system");
    }
    std::fs::write(system.join("dev/sda"), "").expect("device");
    std::os::unix::fs::symlink(system.join("devices/sda"), system.join("class/sda"))
      .expect("class link");
    let mounts = format!("1 0 8:0 / / rw - ext4 {}/dev/sda rw\n", system.display());
    Engine::with_parts(
      self.paths.clone(),
      Texts::for_locale("en-US"),
      runner,
      self.secrets(),
      Arc::new(move || {
        SystemProbe::new(
          MountTable::parse(&mounts),
          PathBuf::new(),
          system.join("class"),
        )
      }),
      PathBuf::from("restic"),
    )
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

  /// The app on the saved "Docs" preset; `scripts` follow `restic version`.
  fn app(
    &self,
    scripts: impl IntoIterator<Item = FakeScript>,
    secrets: Arc<MemorySecrets>,
  ) -> (App, Arc<FakeRunner>) {
    let runner = Arc::new(FakeRunner::new(
      std::iter::once(FakeScript::ok(VERSION)).chain(scripts),
    ));
    let engine = self.engine(Arc::clone(&runner), secrets);
    engine.save_preset(&self.preset()).expect("save preset");
    let mut config = Config::default();
    config.selected_preset = Some("docs".into());
    (App::new(engine, config), runner)
  }

  fn secrets(&self) -> Arc<MemorySecrets> {
    Arc::new(MemorySecrets::with(&self.repository_key(), "pw"))
  }
}

fn press(app: &mut App, code: KeyCode) -> Flow {
  app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn control(app: &mut App, character: char) -> Flow {
  app.key(KeyEvent::new(
    KeyCode::Char(character),
    KeyModifiers::CONTROL,
  ))
}

fn type_text(app: &mut App, text: &str) {
  for character in text.chars() {
    press(app, KeyCode::Char(character));
  }
}

/// The call of restic `command`, after the global options.
fn call_of(runner: &FakeRunner, command: &str) -> Option<String> {
  calls(runner)
    .into_iter()
    .find(|call| call.split(' ').any(|word| word == command))
}

/// Moves the cursor to the row with `action`.
fn go_to(app: &mut App, action: &Action) {
  press(app, KeyCode::Home);
  let position = app
    .actions()
    .iter()
    .position(|candidate| candidate == action)
    .unwrap_or_else(|| panic!("no {action:?} on {:?}", app.page));
  for _ in 0..position {
    press(app, KeyCode::Char('j'));
  }
}

fn calls(runner: &FakeRunner) -> Vec<String> {
  runner
    .calls()
    .iter()
    .map(|call| call.args_lossy().join(" "))
    .collect()
}

fn screen(app: &App) -> String {
  let theme = Theme::load_for_theme_name_and_accent("argvus-dark", None);
  let mut terminal = Terminal::new(TestBackend::new(100, 40)).expect("terminal");
  terminal
    .draw(|frame| argvus_backup_tui::draw_for_test(frame, app, &theme))
    .expect("draw");
  let buffer = terminal.backend().buffer().clone();
  let mut text = String::new();
  for y in 0..buffer.area.height {
    for x in 0..buffer.area.width {
      text.push_str(buffer[(x, y)].symbol());
    }
    text.push('\n');
  }
  text
}

#[test]
fn read_only_rows_never_take_the_cursor() {
  let sandbox = Sandbox::new();
  let (mut app, _) = sandbox.app([], sandbox.secrets());
  let rows = app.rows();
  assert!(rows.iter().any(|row| row.section && row.action.is_none()));
  assert!(rows.iter().any(|row| !row.section && row.action.is_none()));
  // The cursor walks the actions only: every step lands on one.
  let count = app.actions().len();
  for _ in 0..count + 3 {
    press(&mut app, KeyCode::Down);
  }
  assert_eq!(app.cursor(), count - 1, "stops on the last action");
  press(&mut app, KeyCode::Char('k'));
  assert_eq!(app.cursor(), count - 2);
}

#[test]
fn pages_open_with_tab_and_digits() {
  let sandbox = Sandbox::new();
  let (mut app, _) = sandbox.app([FakeScript::ok(SNAPSHOTS)], sandbox.secrets());
  press(&mut app, KeyCode::Tab);
  assert_eq!(app.page, Page::Presets);
  press(&mut app, KeyCode::Char('4'));
  assert_eq!(app.page, Page::History);
  press(&mut app, KeyCode::BackTab);
  assert_eq!(app.page, Page::Restore);
  app.wait_for_task();
  press(&mut app, KeyCode::Esc);
  assert_eq!(app.page, Page::Overview);
  press(&mut app, KeyCode::Char('?'));
  assert!(matches!(app.overlay, Some(Overlay::Help)));
  press(&mut app, KeyCode::Esc);
  assert!(app.overlay.is_none());
}

#[test]
fn a_backup_runs_in_the_background_and_lands_in_the_history() {
  let sandbox = Sandbox::new();
  let (mut app, runner) = sandbox.app([FakeScript::ok(SUMMARY)], sandbox.secrets());
  press(&mut app, KeyCode::Char('r'));
  assert!(app.running.is_some(), "the key returns at once");
  app.wait_for_task();
  let status = app.status.clone().expect("status");
  assert!(!status.is_error, "{}", status.text);
  assert_eq!(app.history.len(), 1);
  assert_eq!(app.history[0].outcome, Outcome::Success);
  let backup = call_of(&runner, "backup").expect("restic backup");
  assert!(backup.contains("--json"), "{backup}");
  assert!(!backup.contains("pw"), "the password never is an argument");
  assert!(screen(&app).contains("Docs"));
}

#[test]
fn an_incomplete_backup_is_never_shown_as_success() {
  let sandbox = Sandbox::new();
  let incomplete = FakeScript {
    stdout: SUMMARY.into(),
    stderr: "error: open /x: permission denied\n".into(),
    code: 3,
    wait_for_interrupt: false,
  };
  let (mut app, _) = sandbox.app([incomplete], sandbox.secrets());
  press(&mut app, KeyCode::Char('r'));
  app.wait_for_task();
  assert_eq!(app.history[0].outcome, Outcome::Incomplete);
  assert!(app.status.clone().expect("status").is_error);
}

#[test]
fn a_running_backup_is_cancelled_only_after_confirming() {
  let sandbox = Sandbox::new();
  let endless = FakeScript {
    wait_for_interrupt: true,
    ..FakeScript::ok("")
  };
  let (mut app, _) = sandbox.app([endless], sandbox.secrets());
  press(&mut app, KeyCode::Char('r'));
  press(&mut app, KeyCode::Char('s'));
  assert!(matches!(app.overlay, Some(Overlay::Confirm { .. })));
  // Cancel has the focus: Enter keeps the backup running.
  press(&mut app, KeyCode::Enter);
  assert!(app.running.is_some());
  press(&mut app, KeyCode::Char('s'));
  press(&mut app, KeyCode::Char('y'));
  app.wait_for_task();
  assert_eq!(app.history[0].outcome, Outcome::Cancelled);
}

#[test]
fn restoring_over_the_originals_needs_a_deliberate_choice() {
  let sandbox = Sandbox::new();
  let (mut app, runner) = sandbox.app([FakeScript::ok(SNAPSHOTS)], sandbox.secrets());
  press(&mut app, KeyCode::Char('3'));
  app.wait_for_task();
  go_to(&mut app, &Action::Snapshot(0));
  press(&mut app, KeyCode::Enter);
  press(&mut app, KeyCode::Char('a'));
  let Some(Overlay::Choice { .. }) = &app.overlay else {
    panic!("the target is asked first");
  };
  // Second option: the original place.
  press(&mut app, KeyCode::Down);
  press(&mut app, KeyCode::Down);
  press(&mut app, KeyCode::Enter);
  let Some(Overlay::Confirm { danger, .. }) = &app.overlay else {
    panic!("overwriting asks for confirmation");
  };
  assert!(danger);
  let before = runner.calls().len();
  press(&mut app, KeyCode::Enter);
  assert!(app.overlay.is_none());
  assert!(
    app.running.is_none(),
    "Enter on the focused Cancel restores nothing"
  );
  assert_eq!(runner.calls().len(), before);
}

#[test]
fn a_restore_goes_to_a_new_folder_by_default() {
  let sandbox = Sandbox::new();
  let (mut app, runner) = sandbox.app(
    [
      FakeScript::ok(SNAPSHOTS),
      FakeScript::ok(r#"{"message_type":"summary","total_files":1,"files_restored":1,"total_bytes":5,"bytes_restored":5}"#),
    ],
    sandbox.secrets(),
  );
  press(&mut app, KeyCode::Char('3'));
  app.wait_for_task();
  go_to(&mut app, &Action::Snapshot(0));
  press(&mut app, KeyCode::Enter);
  press(&mut app, KeyCode::Char('a'));
  press(&mut app, KeyCode::Down);
  press(&mut app, KeyCode::Enter);
  assert!(app.is_typing(), "the new folder can be changed");
  press(&mut app, KeyCode::Enter);
  app.wait_for_task();
  let restore = call_of(&runner, "restore").expect("restic restore");
  let home = sandbox.paths.home().display().to_string();
  assert!(restore.contains(&format!("--target {home}/")), "{restore}");
  assert!(!restore.contains("--target /home/u"), "{restore}");
}

#[test]
fn creating_a_repository_needs_the_password_twice_and_a_warning() {
  let sandbox = Sandbox::new();
  let secrets = Arc::new(MemorySecrets::default());
  let (mut app, runner) = sandbox.app([FakeScript::ok("")], Arc::clone(&secrets));
  go_to(&mut app, &Action::SetupRepository);
  press(&mut app, KeyCode::Enter);
  // First option: create.
  press(&mut app, KeyCode::Down);
  press(&mut app, KeyCode::Enter);
  type_text(&mut app, "secret");
  press(&mut app, KeyCode::Enter);
  type_text(&mut app, "secret");
  press(&mut app, KeyCode::Enter);
  let Some(Overlay::Confirm { danger, .. }) = &app.overlay else {
    panic!("the password-loss warning comes before restic init");
  };
  assert!(danger);
  // Cancel has the focus.
  press(&mut app, KeyCode::Enter);
  assert!(app.running.is_none());
  assert_eq!(calls(&runner).len(), 1, "only restic version ran");
  assert!(
    secrets
      .get(&sandbox.repository_key())
      .expect("keyring")
      .is_none()
  );
}

#[test]
fn a_new_preset_is_edited_and_saved_without_a_password() {
  let sandbox = Sandbox::new();
  let (mut app, _) = sandbox.app([], sandbox.secrets());
  press(&mut app, KeyCode::Char('2'));
  press(&mut app, KeyCode::Char('n'));
  type_text(&mut app, "Photos");
  press(&mut app, KeyCode::Enter);
  assert_eq!(app.page, Page::Editor);
  go_to(&mut app, &Action::AddSource);
  press(&mut app, KeyCode::Enter);
  type_text(&mut app, "Pictures");
  press(&mut app, KeyCode::Enter);
  go_to(&mut app, &Action::AddPattern);
  press(&mut app, KeyCode::Enter);
  type_text(&mut app, "*.tmp");
  press(&mut app, KeyCode::Enter);
  control(&mut app, 's');
  assert_eq!(app.page, Page::Presets);
  let text =
    std::fs::read_to_string(sandbox.paths.presets_dir().join("photos.toml")).expect("saved preset");
  assert!(text.contains("~/Pictures"), "{text}");
  assert!(text.contains("*.tmp"), "{text}");
  assert!(!text.to_lowercase().contains("password"), "{text}");
}

#[test]
fn leaving_a_changed_preset_asks_first() {
  let sandbox = Sandbox::new();
  let (mut app, _) = sandbox.app([], sandbox.secrets());
  press(&mut app, KeyCode::Char('2'));
  press(&mut app, KeyCode::Enter);
  assert_eq!(app.page, Page::Editor);
  go_to(&mut app, &Action::ToggleRetention);
  press(&mut app, KeyCode::Enter);
  press(&mut app, KeyCode::Esc);
  assert!(matches!(app.overlay, Some(Overlay::Confirm { .. })));
  press(&mut app, KeyCode::Enter);
  assert_eq!(app.page, Page::Editor, "Cancel keeps the changes");
}

#[test]
fn a_builtin_preset_cannot_be_deleted_and_a_saved_one_keeps_its_backups() {
  let sandbox = Sandbox::new();
  let (mut app, runner) = sandbox.app([], sandbox.secrets());
  press(&mut app, KeyCode::Char('2'));
  let docs = app
    .presets
    .iter()
    .position(|entry| entry.preset.id.as_str() == "docs")
    .expect("docs");
  let builtin = app
    .presets
    .iter()
    .position(|entry| !entry.saved)
    .expect("a built-in preset");
  go_to(&mut app, &Action::Preset(builtin));
  press(&mut app, KeyCode::Char('d'));
  assert!(app.overlay.is_none());
  assert!(app.status.clone().expect("status").is_error);

  go_to(&mut app, &Action::Preset(docs));
  press(&mut app, KeyCode::Char('d'));
  press(&mut app, KeyCode::Char('y'));
  assert!(!sandbox.paths.presets_dir().join("docs.toml").exists());
  assert!(
    call_of(&runner, "forget").is_none(),
    "deleting a preset never deletes backups"
  );
}

#[test]
fn a_small_terminal_shows_the_minimum_size() {
  let sandbox = Sandbox::new();
  let (app, _) = sandbox.app([], sandbox.secrets());
  let theme = Theme::load_for_theme_name_and_accent("argvus-dark", None);
  let mut terminal = Terminal::new(TestBackend::new(40, 10)).expect("terminal");
  terminal
    .draw(|frame| argvus_backup_tui::draw_for_test(frame, &app, &theme))
    .expect("draw");
}

/// Opens the editor of "Docs" and types `path` as its local destination.
fn choose_local_destination(app: &mut App, path: &std::path::Path) {
  press(app, KeyCode::Char('2'));
  let docs = app
    .presets
    .iter()
    .position(|entry| entry.preset.id.as_str() == "docs")
    .expect("docs");
  go_to(app, &Action::Preset(docs));
  press(app, KeyCode::Enter);
  go_to(app, &Action::EditDestination);
  press(app, KeyCode::Enter);
  // First option: a folder.
  press(app, KeyCode::Down);
  press(app, KeyCode::Enter);
  // The field starts with the current folder.
  for _ in 0..editor_destination(app).as_os_str().len() {
    press(app, KeyCode::Backspace);
  }
  app.paste(&path.display().to_string());
  press(app, KeyCode::Enter);
  app.wait_for_task();
}

fn editor_destination(app: &App) -> PathBuf {
  app
    .editor
    .as_ref()
    .and_then(|editor| editor.preset.destination.as_ref())
    .and_then(Destination::local_path)
    .expect("a local destination")
    .to_path_buf()
}

#[test]
fn a_chosen_destination_is_reviewed_before_it_is_used() {
  let sandbox = Sandbox::new();
  let (mut app, _) = sandbox.app([], sandbox.secrets());
  let chosen = sandbox._root.path().join("other");
  choose_local_destination(&mut app, &chosen);
  let Some(Overlay::Confirm {
    danger, message, ..
  }) = &app.overlay
  else {
    panic!("the size and the free space are shown first");
  };
  assert!(!danger);
  assert!(message.contains("5 B in 1 files"), "{message}");
  assert_eq!(editor_destination(&app), sandbox.repository);
  // Without a risk the confirm row has the focus.
  press(&mut app, KeyCode::Enter);
  assert_eq!(editor_destination(&app), chosen);
}

#[test]
fn a_destination_on_the_same_disk_needs_a_deliberate_choice() {
  let sandbox = Sandbox::new();
  let runner = Arc::new(FakeRunner::new([FakeScript::ok(VERSION)]));
  let engine = sandbox.single_disk_engine(runner);
  engine.save_preset(&sandbox.preset()).expect("save preset");
  let mut app = App::new(engine, Config::default());
  let chosen = sandbox._root.path().join("other");
  choose_local_destination(&mut app, &chosen);
  let Some(Overlay::Confirm {
    danger, message, ..
  }) = &app.overlay
  else {
    panic!("the risk is shown first");
  };
  assert!(danger);
  assert!(message.contains("same disk"), "{message}");
  press(&mut app, KeyCode::Enter);
  assert_eq!(
    editor_destination(&app),
    sandbox.repository,
    "Enter on the focused Cancel keeps the old destination"
  );
  press(&mut app, KeyCode::Esc);
  choose_local_destination(&mut app, &chosen);
  press(&mut app, KeyCode::Char('y'));
  assert_eq!(editor_destination(&app), chosen);
}

#[test]
fn a_destination_over_the_sources_is_refused() {
  let sandbox = Sandbox::new();
  let (mut app, _) = sandbox.app([], sandbox.secrets());
  choose_local_destination(&mut app, sandbox.paths.home());
  assert!(app.overlay.is_none());
  assert!(app.status.clone().expect("status").is_error);
  assert_eq!(editor_destination(&app), sandbox.repository);
}

#[test]
fn the_overview_shows_the_measured_size() {
  let sandbox = Sandbox::new();
  let (mut app, _) = sandbox.app([], sandbox.secrets());
  let size = |app: &App| {
    app
      .rows()
      .into_iter()
      .find(|row| row.label == "Estimated size")
      .expect("the size row")
      .value
  };
  assert_eq!(size(&app), "Measuring…");
  while app.sizes.is_measuring() {
    app.tick();
    std::thread::sleep(std::time::Duration::from_millis(2));
  }
  assert!(size(&app).starts_with("5 B · "), "{}", size(&app));
}
