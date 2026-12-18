//! State and keys of the terminal interface.
//!
//! Every page is a list of [`Row`]s: section titles and information rows are
//! drawn but never selected; only rows with an [`Action`] take the cursor.
//! Work that may take long goes to a [`Task`] on a background thread, which
//! [`App::tick`] polls, so the interface never freezes during a backup.

use argvus_backup_core::config::{Config, Interface};
use argvus_backup_core::destination::Destination;
use argvus_backup_core::engine::{
  DestinationWarning, PresetStatus, RepositoryState, RestoreTarget, Storage,
};
use argvus_backup_core::estimate::Estimate;
use argvus_backup_core::exclude::{DefaultExclude, Pattern};
use argvus_backup_core::history::{Outcome, RunKind, RunRecord};
use argvus_backup_core::job::{Job, Poll};
use argvus_backup_core::paths::{display_path, expand_user_path};
use argvus_backup_core::preset::{Preset, PresetEntry, PresetId, Schedule, Source};
use argvus_backup_core::restic::{ForgetPlan, Node, Progress, Snapshot};
use argvus_backup_core::review::{DestinationReview, SizeMeter};
use argvus_backup_core::secret::Password;
use argvus_backup_core::tasks::{Task, TaskKind, TaskOutput};
use argvus_backup_core::{Engine, Error, format};
use argvus_tui::confirm::{ChoiceOutcome, ChoiceState, ConfirmOutcome, ConfirmState};
use argvus_tui::text_editor::{EditorOutcome, TextEditor};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeSet;

/// Records shown in the overview's "Recent backups".
const RECENT_BACKUPS: usize = 5;
/// Records kept for the history page.
const HISTORY_LIMIT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
  Overview,
  Presets,
  Restore,
  History,
  Settings,
  /// The preset editor, opened from Presets or the overview.
  Editor,
}

impl Page {
  /// The pages of the tab bar, in order (keys 1 to 5).
  pub const TABS: [Self; 5] = [
    Self::Overview,
    Self::Presets,
    Self::Restore,
    Self::History,
    Self::Settings,
  ];

  pub fn title_key(self) -> &'static str {
    match self {
      Self::Overview => "page.overview",
      Self::Presets => "page.presets",
      Self::Restore => "page.restore",
      Self::History => "page.history",
      Self::Settings => "page.settings",
      Self::Editor => "page.editor",
    }
  }

  fn index(self) -> usize {
    match self {
      Self::Overview => 0,
      Self::Presets => 1,
      Self::Restore => 2,
      Self::History => 3,
      Self::Settings => 4,
      Self::Editor => 5,
    }
  }
}

/// Color of a row's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
  Normal,
  Muted,
  Success,
  Warning,
  Error,
}

/// Retention counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepField {
  Daily,
  Weekly,
  Monthly,
}

/// What Enter does on a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
  ChoosePreset,
  SetupRepository,
  OpenEditor,
  RunBackup,
  DryRun,
  Restore,
  Browse,
  Verify,
  Logs,
  ToggleSchedule,
  EditSchedule,
  Cleanup,
  Preset(usize),
  EditName,
  EditDestination,
  AddSource,
  Source(usize),
  AddPattern,
  Pattern(usize),
  DefaultExclude(DefaultExclude),
  ToggleRetention,
  Keep(KeepField),
  Estimate,
  Snapshot(usize),
  TopPath(usize),
  Node(usize),
  Record(usize),
  ToggleInterface,
  ToggleNotifications,
}

/// One line of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
  pub action: Option<Action>,
  pub section: bool,
  pub label: String,
  pub value: String,
  pub tone: Tone,
  /// Marked for a restore.
  pub marked: bool,
}

impl Row {
  fn section(label: String) -> Self {
    Self {
      action: None,
      section: true,
      label,
      value: String::new(),
      tone: Tone::Normal,
      marked: false,
    }
  }

  fn info(label: String, value: String) -> Self {
    Self {
      action: None,
      section: false,
      label,
      value,
      tone: Tone::Normal,
      marked: false,
    }
  }

  fn action(action: Action, label: String, value: String) -> Self {
    Self {
      action: Some(action),
      ..Self::info(label, value)
    }
  }

  fn tone(mut self, tone: Tone) -> Self {
    self.tone = tone;
    self
  }
}

/// A message under the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
  pub text: String,
  pub is_error: bool,
}

/// The task running in the background.
pub struct Running {
  pub kind: TaskKind,
  pub progress: Option<Progress>,
  job: Job<TaskOutput>,
}

/// The preset being edited.
#[derive(Debug, Clone)]
pub struct PresetEditor {
  pub preset: Preset,
  pub is_new: bool,
  pub dirty: bool,
  pub estimate: Option<Estimate>,
}

/// Snapshots, folders and marks of the restore page.
#[derive(Debug, Clone, Default)]
pub struct RestoreBrowser {
  pub snapshots: Vec<Snapshot>,
  pub loaded_for: Option<PresetId>,
  pub snapshot: Option<usize>,
  pub folder: Option<String>,
  pub nodes: Vec<Node>,
  pub marked: BTreeSet<String>,
}

impl RestoreBrowser {
  pub fn current(&self) -> Option<&Snapshot> {
    self.snapshot.and_then(|index| self.snapshots.get(index))
  }
}

#[derive(Debug, Clone)]
pub enum ConfirmPurpose {
  DeletePreset(Preset),
  Import(Preset),
  CreateRepository {
    preset: Preset,
    password: Password,
  },
  OverwriteOriginal {
    include: Vec<String>,
  },
  Forget(Preset),
  /// The destination was reviewed: size, free space and disk.
  UseDestination(DestinationReview),
  CancelTask,
  QuitWhileRunning,
  DiscardEditor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoicePurpose {
  Preset,
  Schedule,
  Destination,
  Repository,
  RestoreTarget { include: Vec<String> },
}

#[derive(Debug, Clone)]
pub enum EditPurpose {
  NewPreset,
  Rename(Preset),
  Duplicate(Preset),
  Export(Preset),
  Import,
  Name,
  LocalDestination,
  SftpDestination,
  AddSource,
  AddPattern,
  CustomSchedule,
  Keep(KeepField),
  Password { create: bool },
  PasswordRepeat { password: Password },
  RestoreFolder { include: Vec<String> },
}

pub enum Overlay {
  Help,
  Details {
    title: String,
    lines: Vec<String>,
  },
  Confirm {
    purpose: ConfirmPurpose,
    title: String,
    message: String,
    confirm: String,
    danger: bool,
    state: ConfirmState,
  },
  Choice {
    purpose: ChoicePurpose,
    title: String,
    message: String,
    options: Vec<String>,
    state: ChoiceState,
  },
  Edit {
    purpose: EditPurpose,
    editor: TextEditor,
  },
}

/// What a key asks of the loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
  Continue,
  Quit,
}

pub struct App {
  pub engine: Engine,
  pub page: Page,
  pub presets: Vec<PresetEntry>,
  /// Index in `presets` of the preset the overview and restore pages show.
  pub selected: usize,
  cursors: [usize; 6],
  pub overlay: Option<Overlay>,
  pub status: Option<StatusLine>,
  pub running: Option<Running>,
  pub overview: Option<PresetStatus>,
  pub repository: RepositoryState,
  pub storage: Option<Storage>,
  /// Sizes of the presets, measured in the background.
  pub sizes: SizeMeter,
  pub warnings: Vec<DestinationWarning>,
  pub history: Vec<RunRecord>,
  pub editor: Option<PresetEditor>,
  pub restore: RestoreBrowser,
  pub config: Config,
  pub restic_version: Result<String, String>,
}

impl App {
  /// The TUI on `engine`, with the settings read by the caller
  /// (`Config::load_with_desktop` outside tests).
  pub fn new(engine: Engine, config: Config) -> Self {
    let restic_version = engine
      .restic_version()
      .map_err(|error| engine.texts().error(&error));
    let mut app = Self {
      engine,
      page: Page::Overview,
      presets: Vec::new(),
      selected: 0,
      cursors: [0; 6],
      overlay: None,
      status: None,
      running: None,
      overview: None,
      repository: RepositoryState::NoDestination,
      storage: None,
      sizes: SizeMeter::default(),
      warnings: Vec::new(),
      history: Vec::new(),
      editor: None,
      restore: RestoreBrowser::default(),
      config,
      restic_version,
    };
    app.refresh();
    if let Some(id) = app.config.selected_preset.clone()
      && let Some(index) = app
        .presets
        .iter()
        .position(|entry| entry.preset.id.as_str() == id)
    {
      app.select_preset(index);
    }
    if let Err(message) = &app.restic_version {
      app.status = Some(StatusLine {
        text: message.clone(),
        is_error: true,
      });
    }
    app
  }

  fn tr(&self, key: &str) -> String {
    self.engine.texts().tr(key)
  }

  /// Reads the presets, the selected preset's state and the history again.
  pub fn refresh(&mut self) {
    match self.engine.list_presets() {
      Ok(presets) => self.presets = presets,
      Err(error) => self.fail(&error),
    }
    self.selected = self.selected.min(self.presets.len().saturating_sub(1));
    let history = self.engine.history();
    if let Some(entry) = self.presets.get(self.selected).cloned() {
      self.repository = self.engine.repository_state(&entry.preset);
      self.storage = self.engine.storage(&entry.preset);
      self.warnings = self.engine.destination_warnings(&entry.preset);
      self.overview = Some(self.engine.preset_status(entry, &history));
    }
    self.history = history.all(HISTORY_LIMIT);
    self.measure_size();
  }

  /// Measures the selected preset in the background. A running task has the
  /// disk for itself; measuring goes on when it ends.
  fn measure_size(&mut self) {
    if self.running.is_none()
      && let Some(entry) = self.presets.get(self.selected)
    {
      self.sizes.measure(&self.engine, &entry.preset);
    }
  }

  /// The preset the overview, the restore page and the repository actions use.
  pub fn selected_preset(&self) -> Option<&Preset> {
    self.presets.get(self.selected).map(|entry| &entry.preset)
  }

  /// The preset under work: the one in the editor on its page, the selected
  /// one elsewhere.
  fn working_preset(&self) -> Option<Preset> {
    match (&self.page, &self.editor) {
      (Page::Editor, Some(editor)) => Some(editor.preset.clone()),
      _ => self.selected_preset().cloned(),
    }
  }

  fn select_preset(&mut self, index: usize) {
    if index >= self.presets.len() {
      return;
    }
    self.selected = index;
    self.restore = RestoreBrowser::default();
    self.config.selected_preset = Some(self.presets[index].preset.id.to_string());
    // The choice survives a restart; a failed save only loses that.
    if let Err(error) = self.config.save(&self.engine.paths().config_file()) {
      log::warn!("cannot save the selected preset: {error}");
    }
    self.refresh();
  }

  fn say(&mut self, text: String) {
    self.status = Some(StatusLine {
      text,
      is_error: false,
    });
  }

  fn fail(&mut self, error: &Error) {
    self.status = Some(StatusLine {
      text: self.engine.texts().error(error),
      is_error: true,
    });
  }

  fn fail_text(&mut self, text: String) {
    self.status = Some(StatusLine {
      text,
      is_error: true,
    });
  }

  /// Whether a text field has the keyboard.
  pub fn is_typing(&self) -> bool {
    matches!(self.overlay, Some(Overlay::Edit { .. }))
  }

  pub fn cursor(&self) -> usize {
    self.cursors[self.page.index()]
  }

  // ----- rows -----

  /// The rows of the current page.
  pub fn rows(&self) -> Vec<Row> {
    match self.page {
      Page::Overview => self.overview_rows(),
      Page::Presets => self.preset_rows(),
      Page::Restore => self.restore_rows(),
      Page::History => self.history_rows(),
      Page::Settings => self.settings_rows(),
      Page::Editor => self.editor_rows(),
    }
  }

  /// The selectable rows' actions, in order.
  pub fn actions(&self) -> Vec<Action> {
    self
      .rows()
      .into_iter()
      .filter_map(|row| row.action)
      .collect()
  }

  fn current_action(&self) -> Option<Action> {
    self.actions().into_iter().nth(self.cursor())
  }

  fn repository_row(&self) -> Row {
    let state = &self.repository;
    let value = self.tr(match state {
      RepositoryState::NoDestination => "repository.no_destination",
      RepositoryState::Offline => "repository.offline",
      RepositoryState::NoPassword => "repository.no_password",
      RepositoryState::Ready => "repository.ready",
    });
    let label = self.tr("overview.repository");
    match state {
      RepositoryState::Ready => Row::info(label, value).tone(Tone::Success),
      RepositoryState::Offline => Row::info(label, value).tone(Tone::Error),
      RepositoryState::NoPassword => {
        Row::action(Action::SetupRepository, label, value).tone(Tone::Warning)
      }
      RepositoryState::NoDestination => {
        Row::action(Action::OpenEditor, label, value).tone(Tone::Warning)
      }
    }
  }

  fn overview_rows(&self) -> Vec<Row> {
    let texts = self.engine.texts();
    let Some(preset) = self.selected_preset() else {
      return vec![Row::info(self.tr("preset.none"), String::new())];
    };
    let home = self.engine.paths().home();
    let mut rows = vec![
      Row::section(self.tr("overview.backup")),
      Row::action(
        Action::ChoosePreset,
        self.tr("overview.preset"),
        preset.name.clone(),
      ),
      Row::info(
        self.tr("overview.source"),
        format::sources(texts, &preset.include),
      ),
    ];
    let destination = preset.destination.as_ref().map_or_else(
      || self.tr("repository.no_destination"),
      |destination| match destination.local_path() {
        Some(path) => display_path(path, home),
        None => destination.label(),
      },
    );
    rows.push(Row::info(self.tr("overview.destination"), destination));
    rows.push(self.repository_row());
    for warning in &self.warnings {
      let DestinationWarning::SameDisk = warning;
      rows.push(Row::info(String::new(), self.tr("warning.same_disk")).tone(Tone::Warning));
    }
    if let Some(status) = &self.overview {
      let last = status.last.as_ref().map_or_else(
        || (self.tr("overview.never"), Tone::Muted),
        |record| {
          (
            format!(
              "{} · {}",
              format::moment(texts, record.started),
              self.tr(record.outcome.key())
            ),
            outcome_tone(record.outcome),
          )
        },
      );
      rows.push(Row::info(self.tr("overview.last_backup"), last.0).tone(last.1));
      let next = status.next_run.map_or_else(
        || self.tr("overview.not_scheduled"),
        |time| format::moment(texts, time),
      );
      let next_tone = if status.overdue {
        Tone::Error
      } else {
        Tone::Normal
      };
      let next = if status.overdue {
        format!("{next} · {}", self.tr("notify.overdue"))
      } else {
        next
      };
      rows.push(Row::info(self.tr("overview.next_backup"), next).tone(next_tone));
    }
    if let Some(storage) = self.storage {
      rows.push(Row::info(
        self.tr("overview.storage"),
        texts.tr_args(
          "overview.storage_value",
          [
            ("used", format::bytes(storage.used)),
            ("total", format::bytes(storage.total)),
          ],
        ),
      ));
    }
    let last_bytes = self
      .overview
      .as_ref()
      .and_then(|status| status.last_success.as_ref())
      .map(|record| record.bytes_processed);
    if let Some(size) = self.sizes.line(texts, &preset.id, self.storage, last_bytes) {
      let tone = if size.too_small {
        Tone::Warning
      } else {
        Tone::Normal
      };
      rows.push(Row::info(self.tr("editor.estimate"), size.text).tone(tone));
    }
    rows.push(Row::section(self.tr("overview.actions")));
    for (action, label, detail) in [
      (Action::RunBackup, "action.run", "action.run_detail"),
      (Action::DryRun, "action.dry_run", "action.dry_run_detail"),
      (Action::Restore, "action.restore", "action.restore_detail"),
      (Action::Browse, "action.browse", "action.browse_detail"),
      (Action::Verify, "action.verify", "action.verify_detail"),
      (Action::Logs, "action.logs", "action.logs_detail"),
    ] {
      rows.push(Row::action(action, self.tr(label), self.tr(detail)).tone(Tone::Muted));
    }
    rows.push(Row::section(self.tr("overview.configuration")));
    let scheduled = preset.is_scheduled();
    rows.push(
      Row::action(
        Action::ToggleSchedule,
        self.tr("config.automatic"),
        self.tr(if scheduled { "value.on" } else { "value.off" }),
      )
      .tone(if scheduled {
        Tone::Success
      } else {
        Tone::Muted
      }),
    );
    let schedule = preset.schedule.as_ref().map_or_else(
      || format::schedule(texts, &Schedule::daily()),
      |schedule| format::schedule(texts, schedule),
    );
    rows.push(Row::action(
      Action::EditSchedule,
      self.tr("config.schedule"),
      schedule,
    ));
    rows.push(Row::action(
      Action::OpenEditor,
      self.tr("config.excluded"),
      texts.tr_args(
        "config.excluded_value",
        [("count", preset.exclude.len().to_string())],
      ),
    ));
    let retention = if preset.retention.enabled {
      texts.tr_args(
        "config.retention_value",
        [
          ("daily", preset.retention.keep_daily.to_string()),
          ("weekly", preset.retention.keep_weekly.to_string()),
          ("monthly", preset.retention.keep_monthly.to_string()),
        ],
      )
    } else {
      self.tr("value.off")
    };
    rows.push(Row::action(
      Action::Cleanup,
      self.tr("config.retention"),
      retention,
    ));
    rows.push(Row::section(self.tr("overview.recent")));
    let recent: Vec<&RunRecord> = self
      .history
      .iter()
      .filter(|record| record.preset == preset.id && record.kind == RunKind::Backup)
      .take(RECENT_BACKUPS)
      .collect();
    if recent.is_empty() {
      rows.push(Row::info(self.tr("overview.no_backups"), String::new()).tone(Tone::Muted));
    }
    for record in recent {
      rows.push(
        Row::info(
          format::moment(texts, record.started),
          format!(
            "{} · {} · {}",
            self.tr(if record.full {
              "kind.full"
            } else {
              "kind.incremental"
            }),
            format::bytes(record.bytes_added),
            self.tr(record.outcome.key())
          ),
        )
        .tone(outcome_tone(record.outcome)),
      );
    }
    rows
  }

  fn preset_rows(&self) -> Vec<Row> {
    let texts = self.engine.texts();
    let mut rows = vec![Row::section(self.tr("page.presets"))];
    for (index, entry) in self.presets.iter().enumerate() {
      let mut details = vec![format::sources(texts, &entry.preset.include)];
      if let Some(destination) = &entry.preset.destination {
        details.push(format!("→ {}", destination.label()));
      }
      if entry.preset.is_scheduled()
        && let Some(schedule) = &entry.preset.schedule
      {
        details.push(format::schedule(texts, schedule));
      }
      let mut name = entry.preset.name.clone();
      if index == self.selected {
        name = format!("● {name}");
      }
      rows.push(
        Row::action(Action::Preset(index), name, details.join(" · ")).tone(if entry.saved {
          Tone::Normal
        } else {
          Tone::Muted
        }),
      );
    }
    rows
  }

  fn restore_rows(&self) -> Vec<Row> {
    let texts = self.engine.texts();
    let mut rows = vec![Row::action(
      Action::ChoosePreset,
      self.tr("overview.preset"),
      self
        .selected_preset()
        .map(|preset| preset.name.clone())
        .unwrap_or_default(),
    )];
    let browser = &self.restore;
    match (browser.current(), &browser.folder) {
      (None, _) => {
        rows.push(Row::section(self.tr("restore.snapshots")));
        if browser.loaded_for.is_none() {
          let text = if self
            .running
            .as_ref()
            .is_some_and(|running| running.kind == TaskKind::Snapshots)
          {
            self.tr("task.reading")
          } else {
            self.tr("restore.not_loaded")
          };
          rows.push(Row::info(text, String::new()).tone(Tone::Muted));
        } else if browser.snapshots.is_empty() {
          rows.push(Row::info(self.tr("cli.no_snapshots"), String::new()).tone(Tone::Muted));
        }
        for (index, snapshot) in browser.snapshots.iter().enumerate() {
          rows.push(Row::action(
            Action::Snapshot(index),
            format::moment(texts, snapshot.time),
            format::snapshot(texts, snapshot),
          ));
        }
      }
      (Some(snapshot), None) => {
        rows.push(Row::section(format::snapshot(texts, snapshot)));
        for (index, path) in snapshot.paths.iter().enumerate() {
          let mut row = Row::action(Action::TopPath(index), format!("{path}/"), String::new());
          row.marked = browser.marked.contains(path);
          rows.push(row);
        }
      }
      (Some(snapshot), Some(folder)) => {
        rows.push(Row::section(format!(
          "{} · {folder}",
          format::snapshot(texts, snapshot)
        )));
        if browser.nodes.is_empty() {
          rows.push(Row::info(self.tr("restore.empty_folder"), String::new()).tone(Tone::Muted));
        }
        for (index, node) in browser.nodes.iter().enumerate() {
          let (name, size) = if node.is_dir() {
            (format!("{}/", node.name), String::new())
          } else {
            (node.name.clone(), format::bytes(node.size))
          };
          let mut row = Row::action(Action::Node(index), name, size);
          row.marked = browser.marked.contains(&node.path);
          rows.push(row);
        }
      }
    }
    if !browser.marked.is_empty() {
      rows.push(
        Row::info(
          self.engine.texts().tr_args(
            "restore.marked",
            [("count", browser.marked.len().to_string())],
          ),
          String::new(),
        )
        .tone(Tone::Warning),
      );
    }
    rows
  }

  fn history_rows(&self) -> Vec<Row> {
    let texts = self.engine.texts();
    let mut rows = vec![Row::section(self.tr("page.history"))];
    if self.history.is_empty() {
      rows.push(Row::info(self.tr("overview.no_backups"), String::new()).tone(Tone::Muted));
    }
    for (index, record) in self.history.iter().enumerate() {
      let preset = self
        .presets
        .iter()
        .find(|entry| entry.preset.id == record.preset)
        .map_or_else(
          || record.preset.to_string(),
          |entry| entry.preset.name.clone(),
        );
      rows.push(
        Row::action(
          Action::Record(index),
          format!(
            "{} · {}",
            format::moment(texts, record.started),
            self.tr(kind_key(record.kind))
          ),
          format!(
            "{preset} · {} · {} · {}",
            format::duration_ms(record.duration_ms),
            format::bytes(record.bytes_processed),
            self.tr(record.outcome.key())
          ),
        )
        .tone(outcome_tone(record.outcome)),
      );
    }
    rows
  }

  fn settings_rows(&self) -> Vec<Row> {
    let interface = match self.config.interface {
      Interface::Gui => "settings.window",
      Interface::Tui => "settings.terminal",
    };
    let mut rows = vec![
      Row::section(self.tr("page.settings")),
      Row::action(
        Action::ToggleInterface,
        self.tr("settings.interface"),
        self.tr(interface),
      ),
      Row::action(
        Action::ToggleNotifications,
        self.tr("settings.notifications"),
        self.tr(if self.config.notifications {
          "value.on"
        } else {
          "value.off"
        }),
      ),
      Row::section(self.tr("settings.about")),
    ];
    let (version, tone) = match &self.restic_version {
      Ok(version) => (version.clone(), Tone::Normal),
      Err(message) => (
        message.lines().next().unwrap_or_default().to_owned(),
        Tone::Error,
      ),
    };
    rows.push(Row::info("restic".to_owned(), version).tone(tone));
    let home = self.engine.paths().home();
    rows.push(Row::info(
      self.tr("settings.presets_folder"),
      display_path(&self.engine.paths().presets_dir(), home),
    ));
    rows.push(Row::info(
      self.tr("settings.history_folder"),
      display_path(&self.engine.paths().history_dir(), home),
    ));
    rows
  }

  fn editor_rows(&self) -> Vec<Row> {
    let Some(editor) = &self.editor else {
      return Vec::new();
    };
    let texts = self.engine.texts();
    let preset = &editor.preset;
    let mut rows = vec![
      Row::section(self.tr("editor.general")),
      Row::action(
        Action::EditName,
        self.tr("editor.name"),
        preset.name.clone(),
      ),
      Row::action(
        Action::EditDestination,
        self.tr("overview.destination"),
        preset
          .destination
          .as_ref()
          .map_or_else(|| self.tr("repository.no_destination"), Destination::label),
      ),
    ];
    if preset.destination.is_some() {
      let state = self.engine.repository_state(preset);
      let value = self.tr(match state {
        RepositoryState::NoDestination => "repository.no_destination",
        RepositoryState::Offline => "repository.offline",
        RepositoryState::NoPassword => "repository.no_password",
        RepositoryState::Ready => "repository.ready",
      });
      let row = if state == RepositoryState::NoPassword {
        Row::action(
          Action::SetupRepository,
          self.tr("overview.repository"),
          value,
        )
        .tone(Tone::Warning)
      } else {
        Row::info(self.tr("overview.repository"), value).tone(match state {
          RepositoryState::Ready => Tone::Success,
          _ => Tone::Error,
        })
      };
      rows.push(row);
      if self
        .engine
        .destination_warnings(preset)
        .contains(&DestinationWarning::SameDisk)
      {
        rows.push(Row::info(String::new(), self.tr("warning.same_disk")).tone(Tone::Warning));
      }
    }
    rows.push(Row::section(self.tr("editor.included")));
    for (index, source) in preset.include.iter().enumerate() {
      rows.push(Row::action(
        Action::Source(index),
        format::source(texts, source),
        String::new(),
      ));
    }
    rows.push(
      Row::action(
        Action::AddSource,
        self.tr("editor.add_source"),
        String::new(),
      )
      .tone(Tone::Muted),
    );
    rows.push(Row::section(self.tr("editor.excluded")));
    for (index, pattern) in preset.exclude.iter().enumerate() {
      rows.push(Row::action(
        Action::Pattern(index),
        pattern.to_string(),
        String::new(),
      ));
    }
    rows.push(
      Row::action(
        Action::AddPattern,
        self.tr("editor.add_pattern"),
        String::new(),
      )
      .tone(Tone::Muted),
    );
    rows.push(Row::section(self.tr("editor.default_excludes")));
    for exclusion in DefaultExclude::ALL {
      if !exclusion.is_optional() {
        rows.push(Row::info(
          self.tr(&format!("exclude.{}", exclusion.key())),
          self.tr("exclude.destination_always"),
        ));
        continue;
      }
      let enabled = !preset.disabled_default_excludes.contains(&exclusion);
      rows.push(
        Row::action(
          Action::DefaultExclude(exclusion),
          self.tr(&format!("exclude.{}", exclusion.key())),
          self.tr(if enabled { "value.on" } else { "value.off" }),
        )
        .tone(if enabled { Tone::Normal } else { Tone::Muted }),
      );
    }
    rows.push(Row::section(self.tr("editor.schedule")));
    let scheduled = preset.is_scheduled();
    rows.push(Row::action(
      Action::ToggleSchedule,
      self.tr("config.automatic"),
      self.tr(if scheduled { "value.on" } else { "value.off" }),
    ));
    rows.push(Row::action(
      Action::EditSchedule,
      self.tr("config.schedule"),
      preset.schedule.as_ref().map_or_else(
        || format::schedule(texts, &Schedule::daily()),
        |schedule| format::schedule(texts, schedule),
      ),
    ));
    rows.push(Row::section(self.tr("config.retention")));
    rows.push(Row::action(
      Action::ToggleRetention,
      self.tr("editor.retention_enabled"),
      self.tr(if preset.retention.enabled {
        "value.on"
      } else {
        "value.off"
      }),
    ));
    for (field, key, value) in [
      (
        KeepField::Daily,
        "editor.keep_daily",
        preset.retention.keep_daily,
      ),
      (
        KeepField::Weekly,
        "editor.keep_weekly",
        preset.retention.keep_weekly,
      ),
      (
        KeepField::Monthly,
        "editor.keep_monthly",
        preset.retention.keep_monthly,
      ),
    ] {
      rows.push(Row::action(
        Action::Keep(field),
        self.tr(key),
        value.to_string(),
      ));
    }
    rows.push(Row::section(self.tr("editor.size")));
    let estimate = editor.estimate.map_or_else(
      || self.tr("editor.estimate_hint"),
      |estimate| {
        texts.tr_args(
          "editor.estimate_value",
          [
            ("size", format::bytes(estimate.bytes)),
            ("files", estimate.files.to_string()),
          ],
        )
      },
    );
    rows.push(Row::action(
      Action::Estimate,
      self.tr("editor.estimate"),
      estimate,
    ));
    for warning in &self.engine.selection(preset).warnings {
      let text = match warning {
        argvus_backup_core::preset::SelectionWarning::Missing(path) => texts.tr_args(
          "warning.missing_source",
          [("path", display_path(path, self.engine.paths().home()))],
        ),
        argvus_backup_core::preset::SelectionWarning::NoUserDir(kind) => texts.tr_args(
          "warning.no_user_dir",
          [("name", texts.tr(&format!("source.{}", kind.name())))],
        ),
      };
      rows.push(Row::info(String::new(), text).tone(Tone::Warning));
    }
    rows
  }

  // ----- keys -----

  pub fn key(&mut self, key: KeyEvent) -> Flow {
    if self.overlay.is_some() {
      return self.overlay_key(key);
    }
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
      KeyCode::Char('c') if control => return self.quit(),
      KeyCode::Char('q') if self.page != Page::Editor => return self.quit(),
      KeyCode::Char('s') if control && self.page == Page::Editor => {
        self.save_editor();
        return Flow::Continue;
      }
      KeyCode::Char('?') => {
        self.overlay = Some(Overlay::Help);
        return Flow::Continue;
      }
      KeyCode::Char('s') if self.running.is_some() => {
        self.ask_cancel_task();
        return Flow::Continue;
      }
      KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
      KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
      KeyCode::Home => self.cursors[self.page.index()] = 0,
      KeyCode::End => {
        self.cursors[self.page.index()] = self.actions().len().saturating_sub(1);
      }
      KeyCode::PageUp => self.move_cursor(-10),
      KeyCode::PageDown => self.move_cursor(10),
      KeyCode::Tab if self.page != Page::Editor => self.next_tab(1),
      KeyCode::BackTab if self.page != Page::Editor => self.next_tab(-1),
      KeyCode::Char(digit @ '1'..='5') if self.page != Page::Editor => {
        let index = usize::from(digit as u8 - b'1');
        self.open_page(Page::TABS[index]);
      }
      KeyCode::Enter => {
        if let Some(action) = self.current_action() {
          self.activate(action);
        }
      }
      KeyCode::Esc => return self.back(),
      _ => self.page_key(key),
    }
    Flow::Continue
  }

  fn move_cursor(&mut self, delta: isize) {
    let count = self.actions().len();
    if count == 0 {
      return;
    }
    let cursor = self.cursor() as isize + delta;
    self.cursors[self.page.index()] = cursor.clamp(0, count as isize - 1) as usize;
  }

  fn next_tab(&mut self, delta: isize) {
    let position = Page::TABS
      .iter()
      .position(|page| *page == self.page)
      .unwrap_or(0) as isize;
    let count = Page::TABS.len() as isize;
    let next = (position + delta).rem_euclid(count) as usize;
    self.open_page(Page::TABS[next]);
  }

  pub fn open_page(&mut self, page: Page) {
    self.page = page;
    let count = self.actions().len();
    self.cursors[page.index()] = self.cursors[page.index()].min(count.saturating_sub(1));
    if page == Page::Restore {
      self.load_snapshots(false);
    }
    if page == Page::History {
      self.history = self.engine.history().all(HISTORY_LIMIT);
    }
  }

  fn back(&mut self) -> Flow {
    match self.page {
      Page::Editor => {
        if self.editor.as_ref().is_some_and(|editor| editor.dirty) {
          self.confirm(
            ConfirmPurpose::DiscardEditor,
            "editor.discard_title",
            self.tr("editor.discard_message"),
            "editor.discard",
            true,
          );
        } else {
          self.close_editor();
        }
      }
      Page::Restore if self.restore.snapshot.is_some() => self.restore_up(),
      Page::Overview => return self.quit(),
      _ => self.open_page(Page::Overview),
    }
    Flow::Continue
  }

  fn quit(&mut self) -> Flow {
    if self
      .running
      .as_ref()
      .is_some_and(|running| running.kind.is_long())
    {
      self.confirm(
        ConfirmPurpose::QuitWhileRunning,
        "quit.title",
        self.tr("quit.message"),
        "quit.confirm",
        true,
      );
      return Flow::Continue;
    }
    Flow::Quit
  }

  /// Keys that only mean something on the current page.
  fn page_key(&mut self, key: KeyEvent) {
    let action = self.current_action();
    match (self.page, key.code) {
      (Page::Overview, KeyCode::Char('r')) => self.activate(Action::RunBackup),
      (Page::Presets, KeyCode::Char('u')) => {
        if let Some(Action::Preset(index)) = action {
          self.select_preset(index);
        }
      }
      (Page::Presets, KeyCode::Char('n')) => self.edit(
        EditPurpose::NewPreset,
        TextEditor::single_line(self.tr("preset.new"), ""),
      ),
      (Page::Presets, KeyCode::Char('c' | 'r' | 'd' | 'e')) => {
        if let Some(Action::Preset(index)) = action {
          self.preset_command(index, key.code);
        }
      }
      (Page::Presets, KeyCode::Char('i')) => self.edit(
        EditPurpose::Import,
        TextEditor::single_line(self.tr("preset.import"), "~/"),
      ),
      (Page::Editor, KeyCode::Char('d') | KeyCode::Delete) => self.remove_editor_item(action),
      (Page::Restore, KeyCode::Char(' ')) => self.toggle_mark(action),
      (Page::Restore, KeyCode::Backspace | KeyCode::Left) => self.restore_up(),
      (Page::Restore, KeyCode::Char('r')) => self.restore_selection(action),
      (Page::Restore, KeyCode::Char('a')) => {
        if self.restore.current().is_some() {
          self.choose_restore_target(Vec::new());
        }
      }
      (Page::Restore, KeyCode::Char('l')) => self.load_snapshots(true),
      _ => {}
    }
  }

  fn preset_command(&mut self, index: usize, code: KeyCode) {
    let Some(entry) = self.presets.get(index).cloned() else {
      return;
    };
    let preset = entry.preset;
    match code {
      KeyCode::Char('c') => {
        let name = self
          .engine
          .texts()
          .tr_args("preset.copy_name", [("name", preset.name.clone())]);
        self.edit(
          EditPurpose::Duplicate(preset),
          TextEditor::single_line(self.tr("preset.duplicate"), &name),
        );
      }
      KeyCode::Char('r') => {
        let name = preset.name.clone();
        self.edit(
          EditPurpose::Rename(preset),
          TextEditor::single_line(self.tr("preset.rename"), &name),
        );
      }
      KeyCode::Char('d') => {
        if !entry.saved {
          self.fail_text(self.tr("preset.builtin_not_saved"));
          return;
        }
        let message = self
          .engine
          .texts()
          .tr_args("preset.delete_message", [("name", preset.name.clone())]);
        self.confirm(
          ConfirmPurpose::DeletePreset(preset),
          "preset.delete",
          message,
          "preset.delete",
          true,
        );
      }
      KeyCode::Char('e') => {
        let path = format!("~/{}.toml", preset.id);
        self.edit(
          EditPurpose::Export(preset),
          TextEditor::single_line(self.tr("preset.export"), &path),
        );
      }
      _ => {}
    }
  }

  fn activate(&mut self, action: Action) {
    match action {
      Action::ChoosePreset => {
        let options = self
          .presets
          .iter()
          .map(|entry| entry.preset.name.clone())
          .collect();
        self.choose(
          ChoicePurpose::Preset,
          "overview.preset",
          String::new(),
          options,
        );
      }
      Action::SetupRepository => self.choose(
        ChoicePurpose::Repository,
        "repository.setup",
        self.tr("repository.setup_message"),
        vec![self.tr("repository.create"), self.tr("repository.connect")],
      ),
      Action::OpenEditor => {
        if let Some(entry) = self.presets.get(self.selected).cloned() {
          self.open_editor(entry.preset, false);
        }
      }
      Action::RunBackup | Action::DryRun => {
        if let Some(preset) = self.selected_preset().cloned() {
          self.start(Task::Backup {
            preset,
            dry_run: action == Action::DryRun,
          });
        }
      }
      Action::Restore => self.open_page(Page::Restore),
      Action::Browse => self.browse(),
      Action::Verify => {
        if let Some(preset) = self.selected_preset().cloned() {
          self.start(Task::Verify { preset });
        }
      }
      Action::Logs => self.open_page(Page::History),
      Action::ToggleSchedule => self.change_preset(|preset| {
        let mut schedule = preset.schedule.clone().unwrap_or_else(Schedule::daily);
        schedule.enabled = !preset.is_scheduled();
        preset.schedule = Some(schedule);
      }),
      Action::EditSchedule => {
        let mut options: Vec<String> = format::SCHEDULE_CHOICES
          .iter()
          .map(|(key, _)| self.tr(key))
          .collect();
        options.push(self.tr("schedule.custom"));
        self.choose(
          ChoicePurpose::Schedule,
          "config.schedule",
          String::new(),
          options,
        );
      }
      Action::Cleanup => {
        if let Some(preset) = self.working_preset() {
          self.start(Task::ForgetPreview { preset });
        }
      }
      Action::Preset(index) => {
        if let Some(entry) = self.presets.get(index).cloned() {
          self.open_editor(entry.preset, false);
        }
      }
      Action::EditName => {
        let name = self
          .editor_preset()
          .map(|preset| preset.name.clone())
          .unwrap_or_default();
        self.edit(
          EditPurpose::Name,
          TextEditor::single_line(self.tr("editor.name"), &name),
        );
      }
      Action::EditDestination => self.choose(
        ChoicePurpose::Destination,
        "overview.destination",
        self.tr("destination.message"),
        vec![self.tr("destination.local"), self.tr("destination.sftp")],
      ),
      Action::AddSource => self.edit(
        EditPurpose::AddSource,
        TextEditor::single_line(self.tr("editor.add_source_title"), "~/"),
      ),
      Action::AddPattern => self.edit(
        EditPurpose::AddPattern,
        TextEditor::single_line(self.tr("editor.add_pattern_title"), ""),
      ),
      Action::Source(_) | Action::Pattern(_) => {
        self.say(self.tr("editor.remove_hint"));
      }
      Action::DefaultExclude(exclusion) => self.change_preset(|preset| {
        let disabled = &mut preset.disabled_default_excludes;
        if let Some(position) = disabled.iter().position(|item| *item == exclusion) {
          disabled.remove(position);
        } else {
          disabled.push(exclusion);
        }
      }),
      Action::ToggleRetention => self.change_preset(|preset| {
        preset.retention.enabled = !preset.retention.enabled;
      }),
      Action::Keep(field) => {
        let value = self
          .editor_preset()
          .map(|preset| keep_value(preset, field))
          .unwrap_or_default();
        self.edit(
          EditPurpose::Keep(field),
          TextEditor::single_line(self.tr("editor.keep_title"), &value.to_string()),
        );
      }
      Action::Estimate => {
        if let Some(preset) = self.editor_preset().cloned() {
          self.start(Task::Estimate { preset });
        }
      }
      Action::Snapshot(index) => {
        self.restore.snapshot = Some(index);
        self.restore.folder = None;
        self.restore.marked.clear();
        self.cursors[Page::Restore.index()] = 1;
      }
      Action::TopPath(index) => {
        if let Some(path) = self
          .restore
          .current()
          .and_then(|snapshot| snapshot.paths.get(index))
          .cloned()
        {
          self.list_folder(path);
        }
      }
      Action::Node(index) => {
        if let Some(node) = self.restore.nodes.get(index).cloned() {
          if node.is_dir() {
            self.list_folder(node.path);
          } else {
            self.toggle_mark(Some(Action::Node(index)));
          }
        }
      }
      Action::Record(index) => self.show_record(index),
      Action::ToggleInterface => {
        let path = self.engine.paths().config_file();
        match self.config.toggle_interface(&path) {
          Ok(()) => self.say(self.tr("settings.saved")),
          Err(error) => self.fail(&error),
        }
      }
      Action::ToggleNotifications => {
        self.config.notifications = !self.config.notifications;
        match self.config.save(&self.engine.paths().config_file()) {
          Ok(()) => self.say(self.tr("settings.saved")),
          Err(error) => self.fail(&error),
        }
      }
    }
  }

  /// Opens the destination folder in the file manager, or the snapshots
  /// when there is no local folder or no display to open it on.
  fn browse(&mut self) {
    let path = self
      .selected_preset()
      .and_then(|preset| preset.destination.as_ref())
      .and_then(Destination::local_path)
      .map(std::path::Path::to_path_buf);
    let has_display = ["WAYLAND_DISPLAY", "DISPLAY"]
      .iter()
      .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    match path {
      Some(path) if has_display && path.is_dir() => {
        let opened = std::process::Command::new("xdg-open")
          .arg(&path)
          .stdin(std::process::Stdio::null())
          .stdout(std::process::Stdio::null())
          .stderr(std::process::Stdio::null())
          .spawn();
        if let Err(error) = opened {
          self.fail_text(format!("xdg-open: {error}"));
        }
      }
      _ => self.open_page(Page::Restore),
    }
  }

  fn editor_preset(&self) -> Option<&Preset> {
    self.editor.as_ref().map(|editor| &editor.preset)
  }

  /// Changes the preset under work: in the editor it only marks it changed;
  /// elsewhere it is saved at once, with its timer.
  fn change_preset(&mut self, change: impl FnOnce(&mut Preset)) {
    if self.page == Page::Editor {
      if let Some(editor) = &mut self.editor {
        change(&mut editor.preset);
        editor.dirty = true;
        editor.estimate = None;
      }
      return;
    }
    let Some(mut preset) = self.selected_preset().cloned() else {
      return;
    };
    change(&mut preset);
    match self.engine.save_preset(&preset) {
      Ok(()) => {
        self.say(self.tr("preset.saved"));
        self.refresh();
      }
      Err(error) => self.fail(&error),
    }
  }

  fn open_editor(&mut self, preset: Preset, is_new: bool) {
    self.editor = Some(PresetEditor {
      preset,
      is_new,
      dirty: is_new,
      estimate: None,
    });
    self.page = Page::Editor;
    self.cursors[Page::Editor.index()] = 0;
  }

  fn close_editor(&mut self) {
    self.editor = None;
    self.page = Page::Presets;
  }

  fn save_editor(&mut self) {
    let Some(editor) = &self.editor else {
      return;
    };
    let preset = editor.preset.clone();
    match self.engine.save_preset(&preset) {
      Ok(()) => {
        self.close_editor();
        self.refresh();
        if let Some(index) = self
          .presets
          .iter()
          .position(|entry| entry.preset.id == preset.id)
        {
          self.cursors[Page::Presets.index()] = index;
        }
        self.say(self.tr("preset.saved"));
      }
      Err(error) => self.fail(&error),
    }
  }

  fn remove_editor_item(&mut self, action: Option<Action>) {
    match action {
      Some(Action::Source(index)) => self.change_preset(|preset| {
        if index < preset.include.len() {
          preset.include.remove(index);
        }
      }),
      Some(Action::Pattern(index)) => self.change_preset(|preset| {
        if index < preset.exclude.len() {
          preset.exclude.remove(index);
        }
      }),
      _ => {}
    }
  }

  fn load_snapshots(&mut self, force: bool) {
    let Some(preset) = self.selected_preset().cloned() else {
      return;
    };
    if !force && self.restore.loaded_for.as_ref() == Some(&preset.id) {
      return;
    }
    if self.repository != RepositoryState::Ready {
      return;
    }
    self.start(Task::Snapshots { preset });
  }

  fn list_folder(&mut self, folder: String) {
    let (Some(preset), Some(snapshot)) = (
      self.selected_preset().cloned(),
      self.restore.current().map(|snapshot| snapshot.id.clone()),
    ) else {
      return;
    };
    self.start(Task::List {
      preset,
      snapshot,
      folder,
    });
  }

  /// One level up in the restore browser.
  fn restore_up(&mut self) {
    let Some(snapshot) = self.restore.current().cloned() else {
      return;
    };
    match self.restore.folder.clone() {
      None => {
        self.restore.snapshot = None;
        self.restore.marked.clear();
      }
      Some(folder) if snapshot.paths.contains(&folder) => {
        self.restore.folder = None;
        self.restore.nodes.clear();
      }
      Some(folder) => {
        let parent = std::path::Path::new(&folder)
          .parent()
          .map(|parent| parent.display().to_string())
          .unwrap_or_default();
        self.list_folder(parent);
      }
    }
    self.cursors[Page::Restore.index()] = 1;
  }

  fn toggle_mark(&mut self, action: Option<Action>) {
    let path = match action {
      Some(Action::Node(index)) => self.restore.nodes.get(index).map(|node| node.path.clone()),
      Some(Action::TopPath(index)) => self
        .restore
        .current()
        .and_then(|snapshot| snapshot.paths.get(index).cloned()),
      _ => None,
    };
    if let Some(path) = path
      && !self.restore.marked.remove(&path)
    {
      self.restore.marked.insert(path);
    }
  }

  /// Restores the marked items, or the item under the cursor.
  fn restore_selection(&mut self, action: Option<Action>) {
    let mut include: Vec<String> = self.restore.marked.iter().cloned().collect();
    if include.is_empty() {
      let path = match action {
        Some(Action::Node(index)) => self.restore.nodes.get(index).map(|node| node.path.clone()),
        Some(Action::TopPath(index)) => self
          .restore
          .current()
          .and_then(|snapshot| snapshot.paths.get(index).cloned()),
        _ => None,
      };
      include.extend(path);
    }
    if include.is_empty() {
      return;
    }
    self.choose_restore_target(include);
  }

  fn choose_restore_target(&mut self, include: Vec<String>) {
    self.choose(
      ChoicePurpose::RestoreTarget { include },
      "restore.where",
      self.tr("restore.where_message"),
      vec![self.tr("restore.new_folder"), self.tr("restore.original")],
    );
  }

  fn show_record(&mut self, index: usize) {
    let Some(record) = self.history.get(index).cloned() else {
      return;
    };
    let texts = self.engine.texts();
    let mut lines = vec![
      format!(
        "{}: {}",
        self.tr("record.started"),
        format::moment(texts, record.started)
      ),
      format!(
        "{}: {}",
        self.tr("record.duration"),
        format::duration_ms(record.duration_ms)
      ),
      format!(
        "{}: {}",
        self.tr("record.kind"),
        self.tr(kind_key(record.kind))
      ),
      format!(
        "{}: {}",
        self.tr("record.outcome"),
        self.tr(record.outcome.key())
      ),
      format!("{}: {}", self.tr("record.files"), record.files),
      format!(
        "{}: {}",
        self.tr("record.size"),
        format::bytes(record.bytes_processed)
      ),
      format!(
        "{}: {}",
        self.tr("record.added"),
        format::bytes(record.bytes_added)
      ),
    ];
    if let Some(snapshot) = &record.snapshot_id {
      lines.push(format!("{}: {snapshot}", self.tr("record.snapshot")));
    }
    if record.scheduled {
      lines.push(self.tr("record.scheduled"));
    }
    if !record.errors.is_empty() {
      lines.push(String::new());
      lines.push(format!("{}:", self.tr("record.errors")));
      lines.extend(record.errors.iter().map(|error| format!("  {error}")));
    }
    self.overlay = Some(Overlay::Details {
      title: self.tr("record.title"),
      lines,
    });
  }

  // ----- overlays -----

  fn confirm(
    &mut self,
    purpose: ConfirmPurpose,
    title_key: &str,
    message: String,
    confirm_key: &str,
    danger: bool,
  ) {
    self.overlay = Some(Overlay::Confirm {
      purpose,
      title: self.tr(title_key),
      message,
      confirm: self.tr(confirm_key),
      danger,
      state: ConfirmState::new(),
    });
  }

  fn choose(
    &mut self,
    purpose: ChoicePurpose,
    title_key: &str,
    message: String,
    options: Vec<String>,
  ) {
    self.overlay = Some(Overlay::Choice {
      purpose,
      title: self.tr(title_key),
      message,
      options,
      state: ChoiceState::new(),
    });
  }

  fn edit(&mut self, purpose: EditPurpose, editor: TextEditor) {
    self.overlay = Some(Overlay::Edit { purpose, editor });
  }

  fn ask_cancel_task(&mut self) {
    self.confirm(
      ConfirmPurpose::CancelTask,
      "task.cancel_title",
      self.tr("task.cancel_message"),
      "task.cancel",
      true,
    );
  }

  fn overlay_key(&mut self, key: KeyEvent) -> Flow {
    let Some(overlay) = self.overlay.take() else {
      return Flow::Continue;
    };
    match overlay {
      Overlay::Help | Overlay::Details { .. } => {
        if !matches!(
          key.code,
          KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?')
        ) {
          self.overlay = Some(overlay);
        }
      }
      Overlay::Confirm {
        purpose,
        title,
        message,
        confirm,
        danger,
        mut state,
      } => match state.handle(key.code) {
        ConfirmOutcome::Pending => {
          self.overlay = Some(Overlay::Confirm {
            purpose,
            title,
            message,
            confirm,
            danger,
            state,
          });
        }
        ConfirmOutcome::Cancelled => {}
        ConfirmOutcome::Confirmed => return self.confirmed(purpose),
      },
      Overlay::Choice {
        purpose,
        title,
        message,
        options,
        mut state,
      } => match state.handle(key.code, options.len()) {
        ChoiceOutcome::Pending => {
          self.overlay = Some(Overlay::Choice {
            purpose,
            title,
            message,
            options,
            state,
          });
        }
        ChoiceOutcome::Cancelled => {}
        ChoiceOutcome::Chosen(index) => self.chosen(purpose, index),
      },
      Overlay::Edit {
        purpose,
        mut editor,
      } => match editor.handle(key) {
        EditorOutcome::Pending => self.overlay = Some(Overlay::Edit { purpose, editor }),
        EditorOutcome::Cancelled => {}
        EditorOutcome::Saved(text) => self.edited(purpose, text),
      },
    }
    Flow::Continue
  }

  pub fn paste(&mut self, text: &str) {
    if let Some(Overlay::Edit { editor, .. }) = &mut self.overlay {
      editor.paste(text);
    }
  }

  fn confirmed(&mut self, purpose: ConfirmPurpose) -> Flow {
    match purpose {
      ConfirmPurpose::DeletePreset(preset) => match self.engine.delete_preset(&preset) {
        Ok(()) => {
          self.refresh();
          self.say(self.tr("preset.deleted"));
        }
        Err(error) => self.fail(&error),
      },
      ConfirmPurpose::Import(preset) => match self.engine.save_preset(&preset) {
        Ok(()) => {
          self.refresh();
          self.say(self.tr("preset.imported"));
        }
        Err(error) => self.fail(&error),
      },
      ConfirmPurpose::CreateRepository { preset, password } => {
        self.start(Task::CreateRepository { preset, password });
      }
      ConfirmPurpose::OverwriteOriginal { include } => {
        self.start_restore(include, RestoreTarget::Original)
      }
      ConfirmPurpose::Forget(preset) => self.start(Task::Forget { preset }),
      ConfirmPurpose::UseDestination(review) => {
        self.change_preset(|preset| preset.destination = Some(review.destination));
      }
      ConfirmPurpose::CancelTask => {
        if let Some(running) = &self.running {
          running.job.cancel();
        }
      }
      ConfirmPurpose::QuitWhileRunning => {
        if let Some(running) = self.running.take() {
          running.job.cancel();
          // Wait for restic to stop, so it never runs on without us.
          let _ = running.job.wait(&mut |_| {});
        }
        return Flow::Quit;
      }
      ConfirmPurpose::DiscardEditor => self.close_editor(),
    }
    Flow::Continue
  }

  fn chosen(&mut self, purpose: ChoicePurpose, index: usize) {
    match purpose {
      ChoicePurpose::Preset => self.select_preset(index),
      ChoicePurpose::Schedule => {
        if let Some((_, expression)) = format::SCHEDULE_CHOICES.get(index) {
          let expression = (*expression).to_owned();
          self.change_preset(|preset| {
            preset.schedule = Some(Schedule {
              enabled: true,
              on_calendar: expression,
            });
          });
        } else {
          let current = self
            .working_preset()
            .and_then(|preset| preset.schedule)
            .map(|schedule| schedule.on_calendar)
            .unwrap_or_default();
          self.edit(
            EditPurpose::CustomSchedule,
            TextEditor::single_line(self.tr("schedule.custom_title"), &current),
          );
        }
      }
      ChoicePurpose::Destination => {
        let current = self
          .editor_preset()
          .and_then(|preset| preset.destination.clone());
        if index == 0 {
          let text = match current {
            Some(Destination::Local { path, .. }) => path.display().to_string(),
            _ => String::new(),
          };
          self.edit(
            EditPurpose::LocalDestination,
            TextEditor::single_line(self.tr("destination.local_title"), &text),
          );
        } else {
          let text = match &current {
            Some(destination @ Destination::Sftp { .. }) => destination.label(),
            _ => String::new(),
          };
          self.edit(
            EditPurpose::SftpDestination,
            TextEditor::single_line(self.tr("destination.sftp_title"), &text),
          );
        }
      }
      ChoicePurpose::Repository => self.edit(
        EditPurpose::Password { create: index == 0 },
        TextEditor::single_line(self.tr("repository.password"), "").masked(),
      ),
      ChoicePurpose::RestoreTarget { include } => {
        if index == 0 {
          let folder = self.engine.default_restore_folder();
          let text = display_path(&folder, self.engine.paths().home());
          self.edit(
            EditPurpose::RestoreFolder { include },
            TextEditor::single_line(self.tr("restore.folder_title"), &text),
          );
        } else {
          let message = self.tr("restore.overwrite_message");
          // Cancel has the focus: overwriting needs a deliberate choice.
          self.confirm(
            ConfirmPurpose::OverwriteOriginal { include },
            "restore.original",
            message,
            "restore.overwrite",
            true,
          );
        }
      }
    }
  }

  fn edited(&mut self, purpose: EditPurpose, text: String) {
    let home = self.engine.paths().home().to_path_buf();
    let texts = self.engine.shared_texts();
    match purpose {
      EditPurpose::NewPreset => {
        let mut preset = Preset::new(&text);
        match self.engine.presets().free_id(&preset.id, &texts) {
          Ok(id) => preset.id = id,
          Err(error) => return self.fail(&error),
        }
        if preset.name.is_empty() {
          return self.fail_text(self.tr("error.preset"));
        }
        self.open_editor(preset, true);
      }
      EditPurpose::Rename(preset) => match self.engine.presets().rename(&preset, &text) {
        Ok(_) => {
          self.refresh();
          self.say(self.tr("preset.saved"));
        }
        Err(error) => self.fail(&error),
      },
      EditPurpose::Duplicate(preset) => {
        match self.engine.presets().duplicate(&preset, &text, &texts) {
          Ok(_) => {
            self.refresh();
            self.say(self.tr("preset.saved"));
          }
          Err(error) => self.fail(&error),
        }
      }
      EditPurpose::Export(preset) => {
        let Some(path) = expand_user_path(&text, &home) else {
          return;
        };
        match self.engine.presets().export(&preset, &path) {
          Ok(()) => {
            self.say(texts.tr_args("preset.exported", [("path", display_path(&path, &home))]))
          }
          Err(error) => self.fail(&error),
        }
      }
      EditPurpose::Import => {
        let Some(path) = expand_user_path(&text, &home) else {
          return;
        };
        match self.engine.presets().import_preview(&path, &texts) {
          Ok(preview) => {
            let preset = preview.preset;
            let mut message = texts.tr_args(
              "preset.import_message",
              [
                ("name", preset.name.clone()),
                ("sources", format::sources(&texts, &preset.include)),
                (
                  "destination",
                  preset
                    .destination
                    .as_ref()
                    .map_or_else(|| self.tr("repository.no_destination"), Destination::label),
                ),
              ],
            );
            if preview.renamed_from.is_some() {
              message.push('\n');
              message.push_str(&self.tr("preset.import_renamed"));
            }
            self.confirm(
              ConfirmPurpose::Import(preset),
              "preset.import",
              message,
              "preset.import_confirm",
              false,
            );
          }
          Err(error) => self.fail(&error),
        }
      }
      EditPurpose::Name => self.change_preset(|preset| preset.name = text.trim().to_owned()),
      EditPurpose::LocalDestination => {
        let Some(path) = expand_user_path(&text, &home) else {
          return;
        };
        if !path.is_absolute() {
          return self.fail_text(self.tr("error.destination_invalid"));
        }
        let destination = self.engine.local_destination(path);
        self.review_destination(destination);
      }
      EditPurpose::SftpDestination => match Destination::parse_sftp(&text) {
        Ok(destination) => self.review_destination(destination),
        Err(problem) => self.fail(&Error::Destination(problem)),
      },
      EditPurpose::AddSource => match Source::parse(&text) {
        Ok(source) => self.change_preset(|preset| {
          if !preset.include.contains(&source) {
            preset.include.push(source);
          }
        }),
        Err(problem) => self.fail_text(format!("{}\n{problem}", self.tr("error.preset"))),
      },
      EditPurpose::AddPattern => match Pattern::new(&text) {
        Ok(pattern) => self.change_preset(|preset| {
          if !preset.exclude.contains(&pattern) {
            preset.exclude.push(pattern);
          }
        }),
        Err(problem) => self.fail_text(format!("{}\n{problem}", self.tr("error.preset"))),
      },
      EditPurpose::CustomSchedule => {
        let expression = text.trim().to_owned();
        if let Err(error) = self.engine.scheduler().validate(&expression) {
          return self.fail(&error);
        }
        self.change_preset(|preset| {
          preset.schedule = Some(Schedule {
            enabled: true,
            on_calendar: expression,
          });
        });
      }
      EditPurpose::Keep(field) => match text.trim().parse::<u32>() {
        Ok(value) => self.change_preset(|preset| match field {
          KeepField::Daily => preset.retention.keep_daily = value,
          KeepField::Weekly => preset.retention.keep_weekly = value,
          KeepField::Monthly => preset.retention.keep_monthly = value,
        }),
        Err(_) => self.fail_text(self.tr("editor.keep_invalid")),
      },
      EditPurpose::Password { create } => {
        if text.is_empty() {
          return self.fail_text(self.tr("repository.password_empty"));
        }
        let password = Password::new(text);
        if create {
          self.edit(
            EditPurpose::PasswordRepeat { password },
            TextEditor::single_line(self.tr("repository.password_repeat"), "").masked(),
          );
        } else if let Some(preset) = self.working_preset() {
          self.start(Task::ConnectRepository { preset, password });
        }
      }
      EditPurpose::PasswordRepeat { password } => {
        if password.expose() != text {
          return self.fail_text(self.tr("repository.password_mismatch"));
        }
        let Some(preset) = self.working_preset() else {
          return;
        };
        // The last step before `restic init`: the user must acknowledge that
        // a lost password cannot be recovered, and that a backup on the same
        // disk does not survive it. Cancel has the focus.
        let mut message = self.tr("repository.password_warning");
        if self
          .engine
          .destination_warnings(&preset)
          .contains(&DestinationWarning::SameDisk)
        {
          message.push_str("\n\n");
          message.push_str(&self.tr("warning.same_disk"));
        }
        self.confirm(
          ConfirmPurpose::CreateRepository { preset, password },
          "repository.create",
          message,
          "repository.understood",
          true,
        );
      }
      EditPurpose::RestoreFolder { include } => {
        let Some(folder) = expand_user_path(&text, &home) else {
          return;
        };
        self.start_restore(include, RestoreTarget::NewFolder(folder));
      }
    }
  }

  fn start_restore(&mut self, include: Vec<String>, target: RestoreTarget) {
    let (Some(preset), Some(snapshot)) = (
      self.selected_preset().cloned(),
      self.restore.current().map(|snapshot| snapshot.id.clone()),
    ) else {
      return;
    };
    self.start(Task::Restore {
      preset,
      snapshot,
      include,
      target,
    });
  }

  // ----- background work -----

  fn start(&mut self, task: Task) {
    if self.running.is_some() {
      self.fail_text(self.tr("task.busy"));
      return;
    }
    let kind = task.kind();
    self.status = None;
    self.sizes.cancel();
    self.running = Some(Running {
      kind,
      progress: None,
      job: task.start(&self.engine),
    });
  }

  /// Polls the running task. Returns whether the screen changed.
  pub fn tick(&mut self) -> bool {
    let Some(running) = &mut self.running else {
      return self.sizes.poll();
    };
    match running.job.poll() {
      Poll::Running(Some(progress)) => {
        running.progress = Some(progress);
        true
      }
      Poll::Running(None) => false,
      Poll::Finished(result) => {
        let kind = running.kind;
        self.running = None;
        self.finished(kind, result);
        self.measure_size();
        true
      }
      Poll::Gone => {
        self.running = None;
        true
      }
    }
  }

  /// Waits for the running task, for tests.
  #[doc(hidden)]
  pub fn wait_for_task(&mut self) {
    while self.running.is_some() {
      self.tick();
      std::thread::sleep(std::time::Duration::from_millis(2));
    }
  }

  fn finished(&mut self, kind: TaskKind, result: argvus_backup_core::Result<TaskOutput>) {
    let output = match result {
      Ok(output) => output,
      Err(Error::Cancelled) => {
        self.say(self.tr("outcome.cancelled"));
        self.refresh();
        return;
      }
      Err(error) => {
        self.fail(&error);
        if matches!(kind, TaskKind::Snapshots) {
          self.restore.loaded_for = self.selected_preset().map(|preset| preset.id.clone());
          self.restore.snapshots.clear();
        }
        self.refresh();
        return;
      }
    };
    let texts = self.engine.shared_texts();
    match output {
      TaskOutput::Record(record) => {
        let text = match (kind, record.outcome) {
          (TaskKind::DryRun, _) => texts.tr_args(
            "status.dry_run",
            [
              ("files", record.files.to_string()),
              ("size", format::bytes(record.bytes_processed)),
            ],
          ),
          (TaskKind::Restore, _) => {
            texts.tr_args("status.restored", [("files", record.files.to_string())])
          }
          (TaskKind::Verify, _) => texts.tr("status.verified"),
          (TaskKind::Forget, _) => texts.tr("status.forgotten"),
          (_, outcome) => texts.tr(outcome.key()),
        };
        let is_error = record.outcome != Outcome::Success;
        self.status = Some(StatusLine { text, is_error });
        if matches!(kind, TaskKind::Backup | TaskKind::Forget) {
          self.restore.loaded_for = None;
          self.sizes.forget(&record.preset);
        }
        self.refresh();
      }
      TaskOutput::Snapshots(snapshots) => {
        self.restore = RestoreBrowser {
          snapshots,
          loaded_for: self.selected_preset().map(|preset| preset.id.clone()),
          ..RestoreBrowser::default()
        };
        self.cursors[Page::Restore.index()] = 1.min(self.actions().len().saturating_sub(1));
      }
      TaskOutput::Nodes { folder, nodes } => {
        self.restore.folder = Some(folder);
        self.restore.nodes = nodes;
        self.cursors[Page::Restore.index()] = 1.min(self.actions().len().saturating_sub(1));
      }
      TaskOutput::Estimate(estimate) => {
        if let Some(editor) = &mut self.editor {
          editor.estimate = Some(estimate);
        }
      }
      TaskOutput::DestinationReview(review) => self.confirm_destination(review),
      TaskOutput::ForgetPlan(plan) => self.confirm_forget(plan),
      TaskOutput::RepositoryReady => {
        self.say(self.tr("repository.ready_message"));
        self.refresh();
      }
    }
  }

  /// Measures the preset against a destination the user just chose; the
  /// destination is used only after [`Self::confirm_destination`].
  fn review_destination(&mut self, destination: Destination) {
    let Some(mut preset) = self.working_preset() else {
      return;
    };
    preset.destination = Some(destination);
    self.start(Task::ReviewDestination { preset });
  }

  /// Shows the size, the free space and the risks of a chosen destination.
  /// Cancel has the focus when there is a risk.
  fn confirm_destination(&mut self, review: DestinationReview) {
    if self
      .working_preset()
      .is_none_or(|preset| preset.id != review.preset)
    {
      // The user went on to another preset while this one was measured.
      return;
    }
    let mut state = ConfirmState::new();
    if !review.is_risky() {
      // `Up` moves the focus to the confirm row.
      state.handle(KeyCode::Up);
    }
    self.overlay = Some(Overlay::Confirm {
      title: self.tr("destination.review_title"),
      message: review.message(self.engine.texts()),
      confirm: self.tr("destination.review_confirm"),
      danger: review.is_risky(),
      state,
      purpose: ConfirmPurpose::UseDestination(review),
    });
  }

  fn confirm_forget(&mut self, plan: ForgetPlan) {
    let Some(preset) = self.working_preset() else {
      return;
    };
    let texts = self.engine.texts();
    if plan.remove.is_empty() {
      self.say(self.tr("forget.nothing"));
      return;
    }
    let mut message = texts.tr_args(
      "forget.message",
      [
        ("remove", plan.remove.len().to_string()),
        ("keep", plan.keep.len().to_string()),
      ],
    );
    for snapshot in plan.remove.iter().take(8) {
      message.push_str(&format!("\n  - {}", format::snapshot(texts, snapshot)));
    }
    if plan.remove.len() > 8 {
      message.push_str("\n  …");
    }
    self.confirm(
      ConfirmPurpose::Forget(preset),
      "forget.title",
      message,
      "forget.confirm",
      true,
    );
  }
}

fn keep_value(preset: &Preset, field: KeepField) -> u32 {
  match field {
    KeepField::Daily => preset.retention.keep_daily,
    KeepField::Weekly => preset.retention.keep_weekly,
    KeepField::Monthly => preset.retention.keep_monthly,
  }
}

fn outcome_tone(outcome: Outcome) -> Tone {
  match outcome {
    Outcome::Success => Tone::Success,
    Outcome::Incomplete | Outcome::Cancelled => Tone::Warning,
    Outcome::Failed => Tone::Error,
  }
}

pub fn kind_key(kind: RunKind) -> &'static str {
  match kind {
    RunKind::Backup => "kind.backup",
    RunKind::Restore => "kind.restore",
    RunKind::Check => "kind.check",
    RunKind::Forget => "kind.forget",
  }
}
