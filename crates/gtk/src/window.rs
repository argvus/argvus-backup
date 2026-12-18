//! The main window: an ordinary application window themed with the shared
//! ARGVUS picker frame. Pages: Overview (as the prototype), Presets, Restore,
//! History and Settings, plus the preset editor.
//!
//! restic never runs on the GTK thread: every operation is a core
//! [`Task`] on its own thread, polled with a GLib timer, so the window keeps
//! drawing and answering keys during a backup.

use crate::dialogs::{self, Ask};
use crate::widgets::{self, ActionList, Tone};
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
use argvus_backup_core::preset::{
  Preset, PresetEntry, PresetId, Schedule, SelectionWarning, Source,
};
use argvus_backup_core::restic::{ForgetPlan, Node, Progress, Snapshot};
use argvus_backup_core::review::{DestinationReview, SizeMeter};
use argvus_backup_core::secret::Password;
use argvus_backup_core::tasks::{Task, TaskKind, TaskOutput};
use argvus_backup_core::texts::Texts;
use argvus_backup_core::{Engine, Error, format};
use argvus_theme_selector::picker;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const WINDOW_TITLE: &str = "ARGVUS Backup";
/// How often a running task is polled.
const POLL: Duration = Duration::from_millis(100);
const RECENT_BACKUPS: usize = 5;
const HISTORY_LIMIT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
  Overview,
  Presets,
  Restore,
  History,
  Settings,
  Editor,
}

impl Page {
  const TABS: [Self; 5] = [
    Self::Overview,
    Self::Presets,
    Self::Restore,
    Self::History,
    Self::Settings,
  ];

  fn name(self) -> &'static str {
    match self {
      Self::Overview => "overview",
      Self::Presets => "presets",
      Self::Restore => "restore",
      Self::History => "history",
      Self::Settings => "settings",
      Self::Editor => "editor",
    }
  }

  fn title_key(self) -> &'static str {
    match self {
      Self::Overview => "page.overview",
      Self::Presets => "page.presets",
      Self::Restore => "page.restore",
      Self::History => "page.history",
      Self::Settings => "page.settings",
      Self::Editor => "page.editor",
    }
  }
}

struct Running {
  kind: TaskKind,
  job: Job<TaskOutput>,
}

#[derive(Default)]
struct Browser {
  snapshots: Vec<Snapshot>,
  loaded_for: Option<PresetId>,
  snapshot: Option<usize>,
  folder: Option<String>,
  nodes: Vec<Node>,
  marked: BTreeSet<String>,
}

impl Browser {
  fn current(&self) -> Option<&Snapshot> {
    self.snapshot.and_then(|index| self.snapshots.get(index))
  }
}

struct EditorState {
  preset: Preset,
  dirty: bool,
  estimate: Option<Estimate>,
}

struct State {
  page: Page,
  presets: Vec<PresetEntry>,
  selected: usize,
  status: Option<PresetStatus>,
  repository: RepositoryState,
  storage: Option<Storage>,
  warnings: Vec<DestinationWarning>,
  history: Vec<RunRecord>,
  config: Config,
  restic_version: Result<String, String>,
  running: Option<Running>,
  browser: Browser,
  editor: Option<EditorState>,
}

/// Widgets of the overview, refreshed in place.
struct Overview {
  status_icon: gtk::Image,
  status_label: gtk::Label,
  preset: gtk::DropDown,
  source: gtk::Label,
  destination: gtk::Label,
  repository: gtk::Label,
  repository_button: gtk::Button,
  last: gtk::Label,
  next: gtk::Label,
  storage: gtk::Label,
  storage_bar: gtk::ProgressBar,
  size: gtk::Label,
  automatic: gtk::Switch,
  schedule: gtk::DropDown,
  excluded: gtk::Label,
  retention: gtk::Label,
  recent: gtk::Grid,
}

struct TaskBar {
  root: gtk::Box,
  label: gtk::Label,
  progress: gtk::ProgressBar,
}

struct RestorePage {
  list: Rc<ActionList>,
  path: gtk::Label,
  up: gtk::Button,
  selected: gtk::Button,
  all: gtk::Button,
}

pub struct Ui {
  window: gtk::ApplicationWindow,
  engine: Engine,
  texts: Arc<Texts>,
  state: RefCell<State>,
  /// Sizes of the presets, measured in the background.
  sizes: RefCell<SizeMeter>,
  /// Whether a timeout is polling `sizes`.
  polling_sizes: Cell<bool>,
  /// Set while widgets are filled from the state, so their signals do not
  /// write the state back.
  updating: Cell<bool>,
  stack: gtk::Stack,
  page_buttons: Vec<(Page, gtk::ToggleButton)>,
  notice: gtk::Label,
  footer: gtk::Box,
  task: TaskBar,
  overview: Overview,
  presets: Rc<ActionList>,
  restore: RestorePage,
  history: Rc<ActionList>,
  settings: Rc<ActionList>,
  editor: Rc<ActionList>,
}

fn window_of(ui: &Ui) -> gtk::Window {
  ui.window.clone().upcast()
}

impl Ui {
  pub fn build(application: &gtk::Application, engine: Engine) -> Rc<Self> {
    let texts = engine.shared_texts();
    let config = Config::load_with_desktop(&engine.paths().config_file());
    let restic_version = engine.restic_version().map_err(|error| texts.error(&error));
    let window = gtk::ApplicationWindow::builder()
      .application(application)
      .title(WINDOW_TITLE)
      .decorated(false)
      .build();
    let toplevel: &gtk::Window = window.upcast_ref();
    picker::style_toplevel(toplevel, &texts.locale());
    let (width, height) = picker::APPLICATION_WINDOW_SIZE;
    toplevel.set_default_size(width, height);
    widgets::install_css(toplevel);
    let panel = picker::panel(toplevel, &texts.tr("app.title"));

    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tabs.add_css_class("backup-pages");
    let mut page_buttons: Vec<(Page, gtk::ToggleButton)> = Vec::new();
    for (index, page) in Page::TABS.iter().enumerate() {
      let button = gtk::ToggleButton::builder()
        .label(texts.tr(page.title_key()))
        .tooltip_text(format!("Alt+{}", index + 1))
        .build();
      if let Some((_, first)) = page_buttons.first() {
        button.set_group(Some(first));
      }
      tabs.append(&button);
      page_buttons.push((*page, button));
    }
    panel.append(&tabs);

    let stack = gtk::Stack::builder()
      .vexpand(true)
      .transition_type(gtk::StackTransitionType::None)
      .build();
    let (overview_page, overview, overview_buttons) = overview_page(&texts);
    stack.add_named(&overview_page, Some(Page::Overview.name()));
    let presets = ActionList::new(&texts.tr("page.presets"));
    let presets_page = list_page(
      &presets,
      &[
        (texts.tr("preset.new"), "list-add-symbolic"),
        (texts.tr("preset.import"), "document-open-symbolic"),
      ],
    );
    stack.add_named(&presets_page.0, Some(Page::Presets.name()));
    let restore = ActionList::new(&texts.tr("page.restore"));
    let (restore_page, restore) = restore_page(&texts, restore);
    stack.add_named(&restore_page, Some(Page::Restore.name()));
    let history = ActionList::new(&texts.tr("page.history"));
    stack.add_named(&list_page(&history, &[]).0, Some(Page::History.name()));
    let settings = ActionList::new(&texts.tr("page.settings"));
    stack.add_named(&list_page(&settings, &[]).0, Some(Page::Settings.name()));
    let editor = ActionList::new(&texts.tr("page.editor"));
    let editor_page = list_page(
      &editor,
      &[
        (texts.tr("editor.save"), "document-save-symbolic"),
        (texts.tr("confirm.cancel"), "go-previous-symbolic"),
      ],
    );
    stack.add_named(&editor_page.0, Some(Page::Editor.name()));
    panel.append(&stack);

    let (task, cancel) = task_bar(&texts);
    panel.append(&task.root);
    let notice = widgets::notice();
    panel.append(&notice);
    let footer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.append(&footer);

    let ui = Rc::new(Self {
      window,
      engine,
      texts,
      state: RefCell::new(State {
        page: Page::Overview,
        presets: Vec::new(),
        selected: 0,
        status: None,
        repository: RepositoryState::NoDestination,
        storage: None,
        warnings: Vec::new(),
        history: Vec::new(),
        config,
        restic_version,
        running: None,
        browser: Browser::default(),
        editor: None,
      }),
      sizes: RefCell::default(),
      polling_sizes: Cell::new(false),
      updating: Cell::new(false),
      stack,
      page_buttons,
      notice,
      footer,
      task,
      overview,
      presets,
      restore,
      history,
      settings,
      editor,
    });
    ui.connect_signals(&presets_page.1, &editor_page.1);
    ui.connect_buttons(&overview_buttons, &cancel);
    ui.refresh();
    let selected = ui.state.borrow().config.selected_preset.clone();
    if let Some(id) = selected {
      let index = ui
        .state
        .borrow()
        .presets
        .iter()
        .position(|entry| entry.preset.id.as_str() == id);
      if let Some(index) = index {
        ui.state.borrow_mut().selected = index;
        ui.refresh();
      }
    }
    if let Err(message) = ui.state.borrow().restic_version.clone() {
      ui.say(&message, Tone::Error);
    }
    ui.show_page(Page::Overview);
    ui
  }

  pub fn present(&self) {
    self.window.present();
  }

  // ----- signals -----

  fn connect_signals(
    self: &Rc<Self>,
    presets_buttons: &[gtk::Button],
    editor_buttons: &[gtk::Button],
  ) {
    for (page, button) in &self.page_buttons {
      let ui = Rc::downgrade(self);
      let page = *page;
      button.connect_toggled(move |button| {
        if button.is_active()
          && let Some(ui) = ui.upgrade()
          && !ui.updating.get()
        {
          ui.open_page(page);
        }
      });
    }
    let overview = &self.overview;
    let ui = Rc::downgrade(self);
    overview.preset.connect_selected_notify(move |dropdown| {
      let Some(ui) = ui.upgrade() else { return };
      if ui.updating.get() {
        return;
      }
      if let Ok(index) = usize::try_from(dropdown.selected()) {
        ui.select_preset(index);
      }
    });
    let ui = Rc::downgrade(self);
    overview.repository_button.connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.repository_action();
      }
    });
    let ui = Rc::downgrade(self);
    overview.automatic.connect_active_notify(move |switch| {
      let Some(ui) = ui.upgrade() else { return };
      if ui.updating.get() {
        return;
      }
      let on = switch.is_active();
      ui.change_selected(|preset| {
        let mut schedule = preset.schedule.clone().unwrap_or_else(Schedule::daily);
        schedule.enabled = on;
        preset.schedule = Some(schedule);
      });
    });
    let ui = Rc::downgrade(self);
    overview.schedule.connect_selected_notify(move |dropdown| {
      let Some(ui) = ui.upgrade() else { return };
      if ui.updating.get() {
        return;
      }
      ui.schedule_chosen(dropdown.selected());
    });

    let ui = Rc::downgrade(self);
    presets_buttons[0].connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.new_preset();
      }
    });
    let ui = Rc::downgrade(self);
    presets_buttons[1].connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.import_preset();
      }
    });
    let ui = Rc::downgrade(self);
    editor_buttons[0].connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.save_editor();
      }
    });
    let ui = Rc::downgrade(self);
    editor_buttons[1].connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.leave_editor();
      }
    });
    let ui = Rc::downgrade(self);
    self.restore.up.connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.restore_up();
      }
    });
    let ui = Rc::downgrade(self);
    self.restore.selected.connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        let include: Vec<String> = ui.state.borrow().browser.marked.iter().cloned().collect();
        if !include.is_empty() {
          ui.choose_restore_target(include);
        }
      }
    });
    let ui = Rc::downgrade(self);
    self.restore.all.connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.choose_restore_target(Vec::new());
      }
    });

    let keys = gtk::EventControllerKey::new();
    let ui = Rc::downgrade(self);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
      let Some(ui) = ui.upgrade() else {
        return glib::Propagation::Proceed;
      };
      if ui.key(key, modifiers) {
        glib::Propagation::Stop
      } else {
        glib::Propagation::Proceed
      }
    });
    self.window.add_controller(keys);

    let ui = Rc::downgrade(self);
    self.window.connect_close_request(move |window| {
      let Some(ui) = ui.upgrade() else {
        return glib::Propagation::Proceed;
      };
      let long = ui
        .state
        .borrow()
        .running
        .as_ref()
        .is_some_and(|running| running.kind.is_long());
      if !long {
        return glib::Propagation::Proceed;
      }
      let texts = Arc::clone(&ui.texts);
      let weak = Rc::downgrade(&ui);
      let parent: gtk::Window = window.clone().upcast();
      let window = window.clone();
      dialogs::confirm(
        &parent,
        &texts,
        &texts.tr("quit.title"),
        &texts.tr("quit.message"),
        &texts.tr("quit.confirm"),
        move || {
          if let Some(ui) = weak.upgrade() {
            ui.stop_and_wait();
          }
          window.destroy();
        },
      );
      glib::Propagation::Stop
    });
  }

  /// Window keys. Returns whether the key was used.
  fn key(self: &Rc<Self>, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
    let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
    let page = self.state.borrow().page;
    if alt
      && let Some(digit) = key
        .to_unicode()
        .and_then(|character| character.to_digit(10))
      && (1..=5).contains(&digit)
      && page != Page::Editor
    {
      let index = usize::try_from(digit - 1).unwrap_or(0);
      self.open_page(Page::TABS[index]);
      return true;
    }
    match key {
      gdk::Key::Escape => {
        match page {
          Page::Editor => self.leave_editor(),
          Page::Restore if self.state.borrow().browser.snapshot.is_some() => self.restore_up(),
          Page::Overview => self.window.close(),
          _ => self.open_page(Page::Overview),
        }
        true
      }
      gdk::Key::s if control && page == Page::Editor => {
        self.save_editor();
        true
      }
      gdk::Key::r if control => {
        self.run_backup(false);
        true
      }
      gdk::Key::q if control => {
        self.window.close();
        true
      }
      _ => false,
    }
  }

  // ----- state -----

  fn tr(&self, key: &str) -> String {
    self.texts.tr(key)
  }

  fn say(&self, text: &str, tone: Tone) {
    widgets::show_notice(&self.notice, Some((text, tone)));
  }

  fn fail(&self, error: &Error) {
    log::warn!("{error}");
    self.say(&self.texts.error(error), Tone::Error);
  }

  fn selected_preset(&self) -> Option<Preset> {
    let state = self.state.borrow();
    state
      .presets
      .get(state.selected)
      .map(|entry| entry.preset.clone())
  }

  /// The preset under work: the one in the editor on its page, the selected
  /// one elsewhere.
  fn working_preset(&self) -> Option<Preset> {
    let state = self.state.borrow();
    match (&state.page, &state.editor) {
      (Page::Editor, Some(editor)) => Some(editor.preset.clone()),
      _ => state
        .presets
        .get(state.selected)
        .map(|entry| entry.preset.clone()),
    }
  }

  fn refresh(self: &Rc<Self>) {
    let presets = match self.engine.list_presets() {
      Ok(presets) => presets,
      Err(error) => {
        self.fail(&error);
        Vec::new()
      }
    };
    let history = self.engine.history();
    {
      let mut state = self.state.borrow_mut();
      state.presets = presets;
      state.selected = state.selected.min(state.presets.len().saturating_sub(1));
      if let Some(entry) = state.presets.get(state.selected).cloned() {
        state.repository = self.engine.repository_state(&entry.preset);
        state.storage = self.engine.storage(&entry.preset);
        state.warnings = self.engine.destination_warnings(&entry.preset);
        state.status = Some(self.engine.preset_status(entry, &history));
      }
      state.history = history.all(HISTORY_LIMIT);
    }
    self.measure_size();
    self.render();
  }

  /// Measures the selected preset in the background. A running task has the
  /// disk for itself; measuring goes on when it ends.
  fn measure_size(self: &Rc<Self>) {
    if self.state.borrow().running.is_some() {
      return;
    }
    let Some(preset) = self.selected_preset() else {
      return;
    };
    self.sizes.borrow_mut().measure(&self.engine, &preset);
    if !self.sizes.borrow().is_measuring() || self.polling_sizes.replace(true) {
      return;
    }
    let ui = Rc::downgrade(self);
    glib::timeout_add_local(POLL, move || {
      let Some(ui) = ui.upgrade() else {
        return glib::ControlFlow::Break;
      };
      if ui.sizes.borrow_mut().poll() {
        ui.render_size();
      }
      if ui.sizes.borrow().is_measuring() {
        glib::ControlFlow::Continue
      } else {
        ui.polling_sizes.set(false);
        glib::ControlFlow::Break
      }
    });
  }

  fn render(self: &Rc<Self>) {
    self.updating.set(true);
    let page = self.state.borrow().page;
    match page {
      Page::Overview => self.render_overview(),
      Page::Presets => self.render_presets(),
      Page::Restore => self.render_restore(),
      Page::History => self.render_history(),
      Page::Settings => self.render_settings(),
      Page::Editor => self.render_editor(),
    }
    self.render_task();
    self.render_footer();
    self.updating.set(false);
  }

  fn show_page(self: &Rc<Self>, page: Page) {
    self.state.borrow_mut().page = page;
    self.updating.set(true);
    let tab = if page == Page::Editor {
      Page::Presets
    } else {
      page
    };
    for (candidate, button) in &self.page_buttons {
      button.set_active(*candidate == tab);
      button.set_sensitive(page != Page::Editor);
    }
    self.updating.set(false);
    self.stack.set_visible_child_name(page.name());
    self.render();
    let list = match page {
      Page::Overview => None,
      Page::Presets => Some(&self.presets),
      Page::Restore => Some(&self.restore.list),
      Page::History => Some(&self.history),
      Page::Settings => Some(&self.settings),
      Page::Editor => Some(&self.editor),
    };
    if let Some(list) = list {
      if list.list.selected_row().is_none() {
        list.select_near(0);
      }
      if let Some(row) = list.list.selected_row() {
        row.grab_focus();
      }
    }
  }

  fn open_page(self: &Rc<Self>, page: Page) {
    widgets::show_notice(&self.notice, None);
    match page {
      Page::Restore => self.load_snapshots(false),
      Page::History => {
        self.state.borrow_mut().history = self.engine.history().all(HISTORY_LIMIT);
      }
      _ => {}
    }
    self.show_page(page);
  }

  fn select_preset(self: &Rc<Self>, index: usize) {
    {
      let mut state = self.state.borrow_mut();
      if index >= state.presets.len() || index == state.selected {
        return;
      }
      state.selected = index;
      state.browser = Browser::default();
      state.config.selected_preset = Some(state.presets[index].preset.id.to_string());
      if let Err(error) = state.config.save(&self.engine.paths().config_file()) {
        log::warn!("cannot save the selected preset: {error}");
      }
    }
    self.refresh();
  }

  /// Changes the selected preset and saves it at once, with its timer.
  fn change_selected(self: &Rc<Self>, change: impl FnOnce(&mut Preset)) {
    let Some(mut preset) = self.selected_preset() else {
      return;
    };
    change(&mut preset);
    match self.engine.save_preset(&preset) {
      Ok(()) => self.say(&self.tr("preset.saved"), Tone::Success),
      Err(error) => self.fail(&error),
    }
    self.refresh();
  }

  /// Changes the preset under work: in the editor it only marks it changed.
  fn change_working(self: &Rc<Self>, change: impl FnOnce(&mut Preset)) {
    let in_editor = self.state.borrow().page == Page::Editor;
    if in_editor {
      if let Some(editor) = &mut self.state.borrow_mut().editor {
        change(&mut editor.preset);
        editor.dirty = true;
        editor.estimate = None;
      }
      self.render();
    } else {
      self.change_selected(change);
    }
  }

  // ----- overview -----

  /// The "Estimated size" line alone: the rest of the overview may be in use
  /// while the size arrives.
  fn render_size(&self) {
    let state = self.state.borrow();
    let Some(entry) = state.presets.get(state.selected) else {
      return;
    };
    let last_bytes = state
      .status
      .as_ref()
      .and_then(|status| status.last_success.as_ref())
      .map(|record| record.bytes_processed);
    let line = self
      .sizes
      .borrow()
      .line(&self.texts, &entry.preset.id, state.storage, last_bytes);
    let label = &self.overview.size;
    label.set_text(line.as_ref().map_or("", |line| line.text.as_str()));
    let too_small = line.is_some_and(|line| line.too_small);
    widgets::set_tone(
      label,
      if too_small {
        Tone::Warning
      } else {
        Tone::Muted
      },
    );
  }

  fn render_overview(&self) {
    let state = self.state.borrow();
    let texts = &*self.texts;
    let widgets = &self.overview;
    let names: Vec<String> = state
      .presets
      .iter()
      .map(|entry| entry.preset.name.clone())
      .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    widgets.preset.set_model(Some(&gtk::StringList::new(&refs)));
    widgets
      .preset
      .set_selected(u32::try_from(state.selected).unwrap_or(0));
    let Some(entry) = state.presets.get(state.selected) else {
      return;
    };
    let preset = &entry.preset;
    let home = self.engine.paths().home();
    widgets
      .source
      .set_text(&format::sources(texts, &preset.include));
    widgets
      .destination
      .set_text(&preset.destination.as_ref().map_or_else(
        || texts.tr("repository.no_destination"),
        |destination| match destination.local_path() {
          Some(path) => display_path(path, home),
          None => destination.label(),
        },
      ));
    let (repository, tone, button) = match state.repository {
      RepositoryState::Ready => ("repository.ready", Tone::Success, None),
      RepositoryState::Offline => ("repository.offline", Tone::Error, None),
      RepositoryState::NoPassword => (
        "repository.no_password",
        Tone::Warning,
        Some("repository.setup"),
      ),
      RepositoryState::NoDestination => (
        "repository.no_destination",
        Tone::Warning,
        Some("destination.choose"),
      ),
    };
    let mut repository = texts.tr(repository);
    if state.warnings.contains(&DestinationWarning::SameDisk) {
      repository = format!("{repository}\n{}", texts.tr("warning.same_disk"));
    }
    widgets.repository.set_text(&repository);
    widgets::set_tone(&widgets.repository, tone);
    widgets.repository_button.set_visible(button.is_some());
    if let Some(key) = button {
      widgets.repository_button.set_label(&texts.tr(key));
    }

    let status = state.status.as_ref();
    let last = status.and_then(|status| status.last.as_ref());
    let (icon, text, tone) = match last.map(|record| record.outcome) {
      None => (
        "dialog-information-symbolic",
        texts.tr("status.never"),
        Tone::Muted,
      ),
      Some(Outcome::Success) => (
        "emblem-ok-symbolic",
        texts.tr("status.success"),
        Tone::Success,
      ),
      Some(Outcome::Incomplete) => (
        "dialog-warning-symbolic",
        texts.tr("status.incomplete"),
        Tone::Warning,
      ),
      Some(Outcome::Cancelled) => (
        "dialog-warning-symbolic",
        texts.tr("status.cancelled"),
        Tone::Warning,
      ),
      Some(Outcome::Failed) => (
        "dialog-error-symbolic",
        texts.tr("status.failed"),
        Tone::Error,
      ),
    };
    let (icon, text, tone) = if status.is_some_and(|status| status.overdue) {
      (
        "dialog-warning-symbolic",
        texts.tr("notify.overdue"),
        Tone::Error,
      )
    } else {
      (icon, text, tone)
    };
    widgets.status_icon.set_icon_name(Some(icon));
    widgets::set_tone(&widgets.status_icon, tone);
    widgets.status_label.set_text(&text);
    widgets.last.set_text(&last.map_or_else(
      || texts.tr("overview.never"),
      |record| format::moment(texts, record.started),
    ));
    widgets
      .next
      .set_text(&status.and_then(|status| status.next_run).map_or_else(
        || texts.tr("overview.not_scheduled"),
        |time| format::moment(texts, time),
      ));
    match state.storage {
      Some(storage) => {
        widgets.storage.set_text(&texts.tr_args(
          "overview.storage_value",
          [
            ("used", format::bytes(storage.used)),
            ("total", format::bytes(storage.total)),
          ],
        ));
        let fraction = if storage.total == 0 {
          0.0
        } else {
          storage.used as f64 / storage.total as f64
        };
        widgets.storage_bar.set_fraction(fraction.clamp(0.0, 1.0));
        widgets.storage_bar.set_visible(true);
      }
      None => {
        widgets
          .storage
          .set_text(&texts.tr("overview.storage_unknown"));
        widgets.storage_bar.set_visible(false);
      }
    }
    self.render_size();
    widgets.automatic.set_active(preset.is_scheduled());
    let expression = preset
      .schedule
      .as_ref()
      .map_or(Schedule::DAILY, |schedule| schedule.on_calendar.as_str());
    let position = format::SCHEDULE_CHOICES
      .iter()
      .position(|(_, candidate)| *candidate == expression.trim())
      .unwrap_or(format::SCHEDULE_CHOICES.len());
    widgets
      .schedule
      .set_selected(u32::try_from(position).unwrap_or(0));
    widgets.excluded.set_text(&texts.tr_args(
      "config.excluded_value",
      [("count", preset.exclude.len().to_string())],
    ));
    widgets.retention.set_text(&if preset.retention.enabled {
      texts.tr_args(
        "config.retention_value",
        [
          ("daily", preset.retention.keep_daily.to_string()),
          ("weekly", preset.retention.keep_weekly.to_string()),
          ("monthly", preset.retention.keep_monthly.to_string()),
        ],
      )
    } else {
      texts.tr("value.off")
    });

    let grid = &widgets.recent;
    while let Some(child) = grid.first_child() {
      grid.remove(&child);
    }
    for (column, key) in ["table.date", "table.type", "table.size", "table.status"]
      .iter()
      .enumerate()
    {
      let header = widgets::label(&texts.tr(key), "backup-table-header");
      header.set_hexpand(true);
      grid.attach(&header, i32::try_from(column).unwrap_or(0), 0, 1, 1);
    }
    let recent: Vec<&RunRecord> = state
      .history
      .iter()
      .filter(|record| record.preset == preset.id && record.kind == RunKind::Backup)
      .take(RECENT_BACKUPS)
      .collect();
    if recent.is_empty() {
      let empty = widgets::label(&texts.tr("overview.no_backups"), "backup-table-row");
      widgets::set_tone(&empty, Tone::Muted);
      grid.attach(&empty, 0, 1, 4, 1);
    }
    for (index, record) in recent.iter().enumerate() {
      let row = i32::try_from(index + 1).unwrap_or(1);
      let kind = texts.tr(if record.full {
        "kind.full"
      } else {
        "kind.incremental"
      });
      let cells = [
        format::moment(texts, record.started),
        kind,
        format::bytes(record.bytes_added),
      ];
      for (column, text) in cells.iter().enumerate() {
        grid.attach(
          &widgets::label(text, "backup-table-row"),
          i32::try_from(column).unwrap_or(0),
          row,
          1,
          1,
        );
      }
      let status = gtk::Box::new(gtk::Orientation::Horizontal, 8);
      status.add_css_class("backup-table-row");
      let (icon, tone) = outcome_icon(record.outcome);
      let image = gtk::Image::from_icon_name(icon);
      widgets::set_tone(&image, tone);
      status.append(&image);
      status.append(&widgets::label(&texts.tr(record.outcome.key()), ""));
      grid.attach(&status, 3, row, 1, 1);
    }
  }

  fn overview_action(self: &Rc<Self>, action: OverviewAction) {
    match action {
      OverviewAction::Run => self.run_backup(false),
      OverviewAction::DryRun => self.run_backup(true),
      OverviewAction::Restore => self.open_page(Page::Restore),
      OverviewAction::Browse => self.browse(),
      OverviewAction::Verify => {
        if let Some(preset) = self.selected_preset() {
          self.start(Task::Verify { preset });
        }
      }
      OverviewAction::Logs => self.open_page(Page::History),
      OverviewAction::Excluded => {
        if let Some(preset) = self.selected_preset() {
          self.open_editor(preset);
        }
      }
      OverviewAction::Retention => {
        if let Some(preset) = self.working_preset() {
          self.start(Task::ForgetPreview { preset });
        }
      }
    }
  }

  fn run_backup(self: &Rc<Self>, dry_run: bool) {
    if let Some(preset) = self.selected_preset() {
      self.start(Task::Backup { preset, dry_run });
    }
  }

  /// Opens the local destination in the file manager; a remote one shows
  /// its snapshots.
  fn browse(self: &Rc<Self>) {
    let path = self
      .selected_preset()
      .and_then(|preset| preset.destination)
      .and_then(|destination| destination.local_path().map(std::path::Path::to_path_buf));
    match path {
      Some(path) if path.is_dir() => {
        let uri = gio::File::for_path(&path).uri();
        let ui = Rc::downgrade(self);
        gtk::UriLauncher::new(&uri).launch(
          Some(&self.window),
          gio::Cancellable::NONE,
          move |result| {
            if let (Err(error), Some(ui)) = (result, ui.upgrade()) {
              ui.say(&error.to_string(), Tone::Error);
            }
          },
        );
      }
      _ => self.open_page(Page::Restore),
    }
  }

  fn schedule_chosen(self: &Rc<Self>, position: u32) {
    let index = usize::try_from(position).unwrap_or(usize::MAX);
    if let Some((_, expression)) = format::SCHEDULE_CHOICES.get(index) {
      let expression = (*expression).to_owned();
      self.change_working(|preset| {
        preset.schedule = Some(Schedule {
          enabled: true,
          on_calendar: expression,
        });
      });
      return;
    }
    let current = self
      .working_preset()
      .and_then(|preset| preset.schedule)
      .map(|schedule| schedule.on_calendar)
      .unwrap_or_default();
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("schedule.custom"),
        prompt: &self.tr("schedule.custom_title"),
        initial: &current,
        password: false,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        let expression = text.trim().to_owned();
        if let Err(error) = ui.engine.scheduler().validate(&expression) {
          ui.fail(&error);
          ui.render();
          return;
        }
        ui.change_working(|preset| {
          preset.schedule = Some(Schedule {
            enabled: true,
            on_calendar: expression,
          });
        });
      },
    );
  }

  /// The button next to the repository state: choose a destination or set
  /// up the repository.
  fn repository_action(self: &Rc<Self>) {
    let state = self.state.borrow().repository.clone();
    match state {
      RepositoryState::NoDestination => {
        if let Some(preset) = self.selected_preset() {
          self.open_editor(preset);
          self.choose_destination();
        }
      }
      RepositoryState::NoPassword => self.setup_repository(),
      RepositoryState::Offline | RepositoryState::Ready => {}
    }
  }

  /// Creates a repository or connects to one, asking for its password.
  fn setup_repository(self: &Rc<Self>) {
    let ui = Rc::downgrade(self);
    dialogs::choose(
      &window_of(self),
      &self.texts,
      &self.tr("repository.setup"),
      &self.tr("repository.setup_message"),
      &[self.tr("repository.create"), self.tr("repository.connect")],
      move |index| {
        if let Some(ui) = ui.upgrade() {
          ui.ask_password(index == 0);
        }
      },
    );
  }

  fn ask_password(self: &Rc<Self>, create: bool) {
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr(if create {
          "repository.create"
        } else {
          "repository.connect"
        }),
        prompt: &self.tr("repository.password"),
        initial: "",
        password: true,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        if text.is_empty() {
          ui.say(&ui.tr("repository.password_empty"), Tone::Error);
          return;
        }
        let password = Password::new(text);
        if create {
          ui.ask_password_again(password);
        } else if let Some(preset) = ui.working_preset() {
          ui.start(Task::ConnectRepository { preset, password });
        }
      },
    );
  }

  fn ask_password_again(self: &Rc<Self>, password: Password) {
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("repository.create"),
        prompt: &self.tr("repository.password_repeat"),
        initial: "",
        password: true,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        if password.expose() != text {
          ui.say(&ui.tr("repository.password_mismatch"), Tone::Error);
          return;
        }
        let Some(preset) = ui.working_preset() else {
          return;
        };
        // The last step before `restic init`: a lost password cannot be
        // recovered and a backup on the same disk does not survive it, and
        // the user must say they understood.
        let mut message = ui.tr("repository.password_warning");
        if ui
          .engine
          .destination_warnings(&preset)
          .contains(&DestinationWarning::SameDisk)
        {
          message.push_str("\n\n");
          message.push_str(&ui.tr("warning.same_disk"));
        }
        let weak = Rc::downgrade(&ui);
        let password = password.clone();
        dialogs::confirm(
          &window_of(&ui),
          &ui.texts,
          &ui.tr("repository.create"),
          &message,
          &ui.tr("repository.understood"),
          move || {
            if let Some(ui) = weak.upgrade() {
              ui.start(Task::CreateRepository { preset, password });
            }
          },
        );
      },
    );
  }

  // ----- presets -----

  fn render_presets(self: &Rc<Self>) {
    let texts = &*self.texts;
    let list = &self.presets;
    let position = list.selected_index();
    list.clear();
    let state = self.state.borrow();
    for (index, entry) in state.presets.iter().enumerate() {
      let preset = &entry.preset;
      let mut details = vec![format::sources(texts, &preset.include)];
      if let Some(destination) = &preset.destination {
        details.push(format!("→ {}", destination.label()));
      }
      if preset.is_scheduled()
        && let Some(schedule) = &preset.schedule
      {
        details.push(format::schedule(texts, schedule));
      }
      if !entry.saved {
        details.push(texts.tr("preset.builtin"));
      }
      let icon = if index == state.selected {
        "object-select-symbolic"
      } else {
        "folder-symbolic"
      };
      let (row, _) = widgets::row(icon, &preset.name, &details.join(" · "), None);
      let ui = Rc::downgrade(self);
      list.push(
        &row,
        Some(Rc::new(move || {
          if let Some(ui) = ui.upgrade() {
            ui.preset_menu(index);
          }
        })),
      );
    }
    drop(state);
    list.select_near(position);
  }

  fn preset_menu(self: &Rc<Self>, index: usize) {
    let Some(entry) = self.state.borrow().presets.get(index).cloned() else {
      return;
    };
    let options = vec![
      self.tr("preset.use"),
      self.tr("preset.edit"),
      self.tr("preset.duplicate"),
      self.tr("preset.rename"),
      self.tr("preset.export"),
      self.tr("preset.delete"),
    ];
    let ui = Rc::downgrade(self);
    let name = entry.preset.name.clone();
    dialogs::choose(
      &window_of(self),
      &self.texts,
      &name,
      &format::sources(&self.texts, &entry.preset.include),
      &options,
      move |choice| {
        let Some(ui) = ui.upgrade() else { return };
        match choice {
          0 => {
            ui.select_preset(index);
            ui.open_page(Page::Overview);
          }
          1 => ui.open_editor(entry.preset),
          2 => ui.duplicate_preset(entry.preset),
          3 => ui.rename_preset(entry.preset),
          4 => ui.export_preset(entry.preset),
          _ => ui.delete_preset(entry),
        }
      },
    );
  }

  fn new_preset(self: &Rc<Self>) {
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("preset.new"),
        prompt: &self.tr("editor.name"),
        initial: "",
        password: false,
      },
      move |name| {
        let Some(ui) = ui.upgrade() else { return };
        let mut preset = Preset::new(&name);
        if preset.name.is_empty() {
          ui.say(&ui.tr("error.preset"), Tone::Error);
          return;
        }
        match ui.engine.presets().free_id(&preset.id, &ui.texts) {
          Ok(id) => preset.id = id,
          Err(error) => return ui.fail(&error),
        }
        ui.open_editor(preset);
        if let Some(editor) = &mut ui.state.borrow_mut().editor {
          editor.dirty = true;
        }
      },
    );
  }

  fn duplicate_preset(self: &Rc<Self>, preset: Preset) {
    let name = self
      .texts
      .tr_args("preset.copy_name", [("name", preset.name.clone())]);
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("preset.duplicate"),
        prompt: &self.tr("editor.name"),
        initial: &name,
        password: false,
      },
      move |name| {
        let Some(ui) = ui.upgrade() else { return };
        match ui.engine.presets().duplicate(&preset, &name, &ui.texts) {
          Ok(_) => ui.say(&ui.tr("preset.saved"), Tone::Success),
          Err(error) => ui.fail(&error),
        }
        ui.refresh();
      },
    );
  }

  fn rename_preset(self: &Rc<Self>, preset: Preset) {
    let ui = Rc::downgrade(self);
    let name = preset.name.clone();
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("preset.rename"),
        prompt: &self.tr("editor.name"),
        initial: &name,
        password: false,
      },
      move |name| {
        let Some(ui) = ui.upgrade() else { return };
        match ui.engine.presets().rename(&preset, &name) {
          Ok(_) => ui.say(&ui.tr("preset.saved"), Tone::Success),
          Err(error) => ui.fail(&error),
        }
        ui.refresh();
      },
    );
  }

  fn export_preset(self: &Rc<Self>, preset: Preset) {
    let dialog = gtk::FileDialog::builder()
      .title(self.tr("preset.export"))
      .modal(true)
      .initial_name(format!("{}.toml", preset.id))
      .initial_folder(&gio::File::for_path(self.engine.paths().home()))
      .build();
    let ui = Rc::downgrade(self);
    dialog.save(Some(&self.window), gio::Cancellable::NONE, move |result| {
      let Some(ui) = ui.upgrade() else { return };
      if let Some(path) = result.ok().and_then(|file| file.path()) {
        match ui.engine.presets().export(&preset, &path) {
          Ok(()) => ui.say(
            &ui.texts.tr_args(
              "preset.exported",
              [("path", display_path(&path, ui.engine.paths().home()))],
            ),
            Tone::Success,
          ),
          Err(error) => ui.fail(&error),
        }
      }
    });
  }

  /// Imports a preset file: it is validated and shown before it is saved.
  fn import_preset(self: &Rc<Self>) {
    let dialog = gtk::FileDialog::builder()
      .title(self.tr("preset.import"))
      .modal(true)
      .initial_folder(&gio::File::for_path(self.engine.paths().home()))
      .build();
    let ui = Rc::downgrade(self);
    dialog.open(Some(&self.window), gio::Cancellable::NONE, move |result| {
      let Some(ui) = ui.upgrade() else { return };
      let Some(path) = result.ok().and_then(|file| file.path()) else {
        return;
      };
      match ui.engine.presets().import_preview(&path, &ui.texts) {
        Ok(preview) => {
          let preset = preview.preset;
          let mut message = ui.texts.tr_args(
            "preset.import_message",
            [
              ("name", preset.name.clone()),
              ("sources", format::sources(&ui.texts, &preset.include)),
              (
                "destination",
                preset
                  .destination
                  .as_ref()
                  .map_or_else(|| ui.tr("repository.no_destination"), Destination::label),
              ),
            ],
          );
          if preview.renamed_from.is_some() {
            message.push('\n');
            message.push_str(&ui.tr("preset.import_renamed"));
          }
          let weak = Rc::downgrade(&ui);
          dialogs::confirm(
            &window_of(&ui),
            &ui.texts,
            &ui.tr("preset.import"),
            &message,
            &ui.tr("preset.import_confirm"),
            move || {
              let Some(ui) = weak.upgrade() else { return };
              match ui.engine.save_preset(&preset) {
                Ok(()) => ui.say(&ui.tr("preset.imported"), Tone::Success),
                Err(error) => ui.fail(&error),
              }
              ui.refresh();
            },
          );
        }
        Err(error) => ui.fail(&error),
      }
    });
  }

  /// Deletes a saved preset and its timer; its backups stay.
  fn delete_preset(self: &Rc<Self>, entry: PresetEntry) {
    if !entry.saved {
      self.say(&self.tr("preset.builtin_not_saved"), Tone::Error);
      return;
    }
    let preset = entry.preset;
    let message = self
      .texts
      .tr_args("preset.delete_message", [("name", preset.name.clone())]);
    let ui = Rc::downgrade(self);
    dialogs::confirm(
      &window_of(self),
      &self.texts,
      &self.tr("preset.delete"),
      &message,
      &self.tr("preset.delete"),
      move || {
        let Some(ui) = ui.upgrade() else { return };
        match ui.engine.delete_preset(&preset) {
          Ok(()) => ui.say(&ui.tr("preset.deleted"), Tone::Success),
          Err(error) => ui.fail(&error),
        }
        ui.refresh();
      },
    );
  }

  // ----- editor -----

  fn open_editor(self: &Rc<Self>, preset: Preset) {
    self.state.borrow_mut().editor = Some(EditorState {
      preset,
      dirty: false,
      estimate: None,
    });
    self.editor.clear();
    widgets::show_notice(&self.notice, None);
    self.show_page(Page::Editor);
  }

  fn leave_editor(self: &Rc<Self>) {
    let dirty = self
      .state
      .borrow()
      .editor
      .as_ref()
      .is_some_and(|editor| editor.dirty);
    if !dirty {
      self.close_editor();
      return;
    }
    let ui = Rc::downgrade(self);
    dialogs::confirm(
      &window_of(self),
      &self.texts,
      &self.tr("editor.discard_title"),
      &self.tr("editor.discard_message"),
      &self.tr("editor.discard"),
      move || {
        if let Some(ui) = ui.upgrade() {
          ui.close_editor();
        }
      },
    );
  }

  fn close_editor(self: &Rc<Self>) {
    self.state.borrow_mut().editor = None;
    self.refresh();
    self.show_page(Page::Presets);
  }

  fn save_editor(self: &Rc<Self>) {
    let Some(preset) = self
      .state
      .borrow()
      .editor
      .as_ref()
      .map(|editor| editor.preset.clone())
    else {
      return;
    };
    match self.engine.save_preset(&preset) {
      Ok(()) => {
        self.state.borrow_mut().editor = None;
        self.refresh();
        self.show_page(Page::Presets);
        self.say(&self.tr("preset.saved"), Tone::Success);
      }
      Err(error) => self.fail(&error),
    }
  }

  fn render_editor(self: &Rc<Self>) {
    let Some((preset, estimate)) = self
      .state
      .borrow()
      .editor
      .as_ref()
      .map(|editor| (editor.preset.clone(), editor.estimate))
    else {
      return;
    };
    let texts = Arc::clone(&self.texts);
    let list = &self.editor;
    let position = list.selected_index();
    list.clear();
    let action = |run: fn(&Rc<Self>)| -> widgets::RowAction {
      let ui = Rc::downgrade(self);
      Some(Rc::new(move || {
        if let Some(ui) = ui.upgrade() {
          run(&ui);
        }
      }))
    };

    list.push_caption(&texts.tr("editor.general"));
    let (row, _) = widgets::row(
      "document-edit-symbolic",
      &texts.tr("editor.name"),
      &preset.name,
      None,
    );
    list.push(&row, action(Self::edit_name));
    let destination = preset
      .destination
      .as_ref()
      .map_or_else(|| texts.tr("repository.no_destination"), Destination::label);
    let (row, _) = widgets::row(
      "drive-harddisk-symbolic",
      &texts.tr("overview.destination"),
      &destination,
      None,
    );
    list.push(&row, action(Self::choose_destination));
    if preset.destination.is_some() {
      let state = self.engine.repository_state(&preset);
      let (key, tone) = match state {
        RepositoryState::Ready => ("repository.ready", Tone::Success),
        RepositoryState::Offline => ("repository.offline", Tone::Error),
        RepositoryState::NoPassword => ("repository.no_password", Tone::Warning),
        RepositoryState::NoDestination => ("repository.no_destination", Tone::Warning),
      };
      let (row, detail) = widgets::row(
        "security-high-symbolic",
        &texts.tr("overview.repository"),
        &texts.tr(key),
        None,
      );
      widgets::set_tone(&detail, tone);
      let setup = (state == RepositoryState::NoPassword)
        .then(|| action(Self::setup_repository))
        .flatten();
      list.push(&row, setup);
      if self
        .engine
        .destination_warnings(&preset)
        .contains(&DestinationWarning::SameDisk)
      {
        let (row, detail) = widgets::row(
          "dialog-warning-symbolic",
          "",
          &texts.tr("warning.same_disk"),
          None,
        );
        widgets::set_tone(&detail, Tone::Warning);
        list.push(&row, None);
      }
    }

    list.push_caption(&texts.tr("editor.included"));
    for (index, source) in preset.include.iter().enumerate() {
      let (row, _) = widgets::row("folder-symbolic", &format::source(&texts, source), "", None);
      let ui = Rc::downgrade(self);
      list.push(
        &row,
        Some(Rc::new(move || {
          if let Some(ui) = ui.upgrade() {
            ui.remove_item(true, index);
          }
        })),
      );
    }
    let (row, _) = widgets::row(
      "folder-new-symbolic",
      &texts.tr("editor.add_folder"),
      "",
      None,
    );
    list.push(&row, action(Self::add_folder));
    let (row, _) = widgets::row(
      "list-add-symbolic",
      &texts.tr("editor.add_source"),
      &texts.tr("editor.add_source_detail"),
      None,
    );
    list.push(&row, action(Self::add_source));

    list.push_caption(&texts.tr("editor.excluded"));
    for (index, pattern) in preset.exclude.iter().enumerate() {
      let (row, _) = widgets::row("action-unavailable-symbolic", pattern.as_str(), "", None);
      let ui = Rc::downgrade(self);
      list.push(
        &row,
        Some(Rc::new(move || {
          if let Some(ui) = ui.upgrade() {
            ui.remove_item(false, index);
          }
        })),
      );
    }
    let (row, _) = widgets::row(
      "list-add-symbolic",
      &texts.tr("editor.add_pattern"),
      "",
      None,
    );
    list.push(&row, action(Self::add_pattern));

    list.push_caption(&texts.tr("editor.default_excludes"));
    for exclusion in DefaultExclude::ALL {
      if !exclusion.is_optional() {
        let (row, _) = widgets::row(
          "",
          &texts.tr(&format!("exclude.{}", exclusion.key())),
          &texts.tr("exclude.destination_always"),
          None,
        );
        list.push(&row, None);
        continue;
      }
      let enabled = !preset.disabled_default_excludes.contains(&exclusion);
      let switch = gtk::Switch::builder()
        .active(enabled)
        .can_focus(false)
        .can_target(false)
        .build();
      let (row, _) = widgets::row(
        "",
        &texts.tr(&format!("exclude.{}", exclusion.key())),
        "",
        Some(switch.upcast_ref()),
      );
      let ui = Rc::downgrade(self);
      list.push(
        &row,
        Some(Rc::new(move || {
          let Some(ui) = ui.upgrade() else { return };
          ui.change_working(|preset| {
            let disabled = &mut preset.disabled_default_excludes;
            if let Some(position) = disabled.iter().position(|item| *item == exclusion) {
              disabled.remove(position);
            } else {
              disabled.push(exclusion);
            }
          });
        })),
      );
    }

    list.push_caption(&texts.tr("editor.schedule"));
    let switch = gtk::Switch::builder()
      .active(preset.is_scheduled())
      .can_focus(false)
      .can_target(false)
      .build();
    let (row, _) = widgets::row(
      "emblem-system-symbolic",
      &texts.tr("config.automatic"),
      &texts.tr("config.automatic_detail"),
      Some(switch.upcast_ref()),
    );
    list.push(
      &row,
      action(|ui| {
        ui.change_working(|preset| {
          let mut schedule = preset.schedule.clone().unwrap_or_else(Schedule::daily);
          schedule.enabled = !preset.is_scheduled();
          preset.schedule = Some(schedule);
        });
      }),
    );
    let schedule = preset.schedule.as_ref().map_or_else(
      || format::schedule(&texts, &Schedule::daily()),
      |schedule| format::schedule(&texts, schedule),
    );
    let (row, _) = widgets::row(
      "x-office-calendar-symbolic",
      &texts.tr("config.schedule"),
      &schedule,
      None,
    );
    list.push(&row, action(Self::choose_schedule));

    list.push_caption(&texts.tr("config.retention"));
    let switch = gtk::Switch::builder()
      .active(preset.retention.enabled)
      .can_focus(false)
      .can_target(false)
      .build();
    let (row, _) = widgets::row(
      "edit-clear-all-symbolic",
      &texts.tr("editor.retention_enabled"),
      &texts.tr("editor.retention_detail"),
      Some(switch.upcast_ref()),
    );
    list.push(
      &row,
      action(|ui| {
        ui.change_working(|preset| preset.retention.enabled = !preset.retention.enabled);
      }),
    );
    for (field, key, value) in [
      (0_u8, "editor.keep_daily", preset.retention.keep_daily),
      (1, "editor.keep_weekly", preset.retention.keep_weekly),
      (2, "editor.keep_monthly", preset.retention.keep_monthly),
    ] {
      let (row, _) = widgets::row("", &texts.tr(key), &value.to_string(), None);
      let ui = Rc::downgrade(self);
      list.push(
        &row,
        Some(Rc::new(move || {
          if let Some(ui) = ui.upgrade() {
            ui.edit_keep(field, value);
          }
        })),
      );
    }

    list.push_caption(&texts.tr("editor.size"));
    let estimate = estimate.map_or_else(
      || texts.tr("editor.estimate_hint"),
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
    let (row, _) = widgets::row(
      "drive-harddisk-symbolic",
      &texts.tr("editor.estimate"),
      &estimate,
      None,
    );
    list.push(
      &row,
      action(|ui| {
        if let Some(preset) = ui.working_preset() {
          ui.start(Task::Estimate { preset });
        }
      }),
    );
    for warning in &self.engine.selection(&preset).warnings {
      let text = match warning {
        SelectionWarning::Missing(path) => texts.tr_args(
          "warning.missing_source",
          [("path", display_path(path, self.engine.paths().home()))],
        ),
        SelectionWarning::NoUserDir(kind) => texts.tr_args(
          "warning.no_user_dir",
          [("name", texts.tr(&format!("source.{}", kind.name())))],
        ),
      };
      let (row, detail) = widgets::row("dialog-warning-symbolic", "", &text, None);
      widgets::set_tone(&detail, Tone::Warning);
      list.push(&row, None);
    }
    list.select_near(position);
  }

  fn edit_name(self: &Rc<Self>) {
    let name = self
      .working_preset()
      .map(|preset| preset.name)
      .unwrap_or_default();
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("editor.name"),
        prompt: &self.tr("editor.name"),
        initial: &name,
        password: false,
      },
      move |text| {
        if let Some(ui) = ui.upgrade() {
          ui.change_working(|preset| preset.name = text.trim().to_owned());
        }
      },
    );
  }

  fn choose_destination(self: &Rc<Self>) {
    let ui = Rc::downgrade(self);
    dialogs::choose(
      &window_of(self),
      &self.texts,
      &self.tr("overview.destination"),
      &self.tr("destination.message"),
      &[self.tr("destination.local"), self.tr("destination.sftp")],
      move |index| {
        let Some(ui) = ui.upgrade() else { return };
        if index == 0 {
          ui.choose_local_destination();
        } else {
          ui.ask_sftp_destination();
        }
      },
    );
  }

  /// Measures the preset against a destination the user just chose; the
  /// destination is used only after [`Self::confirm_destination`].
  fn review_destination(self: &Rc<Self>, destination: Destination) {
    let Some(mut preset) = self.working_preset() else {
      return;
    };
    preset.destination = Some(destination);
    self.start(Task::ReviewDestination { preset });
  }

  /// Shows the size, the free space and the risks of a chosen destination.
  fn confirm_destination(self: &Rc<Self>, review: DestinationReview) {
    if self
      .working_preset()
      .is_none_or(|preset| preset.id != review.preset)
    {
      // The user went on to another preset while this one was measured.
      return;
    }
    let ui = Rc::downgrade(self);
    dialogs::review(
      &window_of(self),
      &self.texts,
      &self.tr("destination.review_title"),
      &review.message(&self.texts),
      &self.tr("destination.review_confirm"),
      review.is_risky(),
      move || {
        if let Some(ui) = ui.upgrade() {
          ui.change_working(|preset| preset.destination = Some(review.destination));
        }
      },
    );
  }

  fn choose_local_destination(self: &Rc<Self>) {
    let dialog = gtk::FileDialog::builder()
      .title(self.tr("destination.local_title"))
      .modal(true)
      .build();
    let ui = Rc::downgrade(self);
    dialog.select_folder(Some(&self.window), gio::Cancellable::NONE, move |result| {
      let Some(ui) = ui.upgrade() else { return };
      if let Some(path) = result.ok().and_then(|file| file.path()) {
        let destination = ui.engine.local_destination(path);
        ui.review_destination(destination);
      }
    });
  }

  fn ask_sftp_destination(self: &Rc<Self>) {
    let current = match self.working_preset().and_then(|preset| preset.destination) {
      Some(destination @ Destination::Sftp { .. }) => destination.label(),
      _ => String::new(),
    };
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("destination.sftp"),
        prompt: &self.tr("destination.sftp_title"),
        initial: &current,
        password: false,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        match Destination::parse_sftp(&text) {
          Ok(destination) => ui.review_destination(destination),
          Err(problem) => ui.fail(&Error::Destination(problem)),
        }
      },
    );
  }

  fn add_folder(self: &Rc<Self>) {
    let dialog = gtk::FileDialog::builder()
      .title(self.tr("editor.add_folder"))
      .modal(true)
      .initial_folder(&gio::File::for_path(self.engine.paths().home()))
      .build();
    let ui = Rc::downgrade(self);
    dialog.select_folder(Some(&self.window), gio::Cancellable::NONE, move |result| {
      let Some(ui) = ui.upgrade() else { return };
      if let Some(path) = result.ok().and_then(|file| file.path()) {
        let source = Source::from_path(&path, ui.engine.paths().home());
        ui.change_working(|preset| {
          if !preset.include.contains(&source) {
            preset.include.push(source);
          }
        });
      }
    });
  }

  fn add_source(self: &Rc<Self>) {
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("editor.add_source"),
        prompt: &self.tr("editor.add_source_title"),
        initial: "~/",
        password: false,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        match Source::parse(&text) {
          Ok(source) => ui.change_working(|preset| {
            if !preset.include.contains(&source) {
              preset.include.push(source);
            }
          }),
          Err(problem) => ui.say(
            &format!("{}\n{problem}", ui.tr("error.preset")),
            Tone::Error,
          ),
        }
      },
    );
  }

  fn add_pattern(self: &Rc<Self>) {
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("editor.add_pattern"),
        prompt: &self.tr("editor.add_pattern_title"),
        initial: "",
        password: false,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        match Pattern::new(&text) {
          Ok(pattern) => ui.change_working(|preset| {
            if !preset.exclude.contains(&pattern) {
              preset.exclude.push(pattern);
            }
          }),
          Err(problem) => ui.say(
            &format!("{}\n{problem}", ui.tr("error.preset")),
            Tone::Error,
          ),
        }
      },
    );
  }

  /// Asks before removing a source (`include`) or an exclusion.
  fn remove_item(self: &Rc<Self>, include: bool, index: usize) {
    let ui = Rc::downgrade(self);
    dialogs::choose(
      &window_of(self),
      &self.texts,
      &self.tr("editor.remove_title"),
      "",
      &[self.tr("editor.remove")],
      move |_| {
        let Some(ui) = ui.upgrade() else { return };
        ui.change_working(|preset| {
          if include && index < preset.include.len() {
            preset.include.remove(index);
          } else if !include && index < preset.exclude.len() {
            preset.exclude.remove(index);
          }
        });
      },
    );
  }

  fn choose_schedule(self: &Rc<Self>) {
    let mut options: Vec<String> = format::SCHEDULE_CHOICES
      .iter()
      .map(|(key, _)| self.tr(key))
      .collect();
    options.push(self.tr("schedule.custom"));
    let ui = Rc::downgrade(self);
    dialogs::choose(
      &window_of(self),
      &self.texts,
      &self.tr("config.schedule"),
      "",
      &options,
      move |index| {
        if let Some(ui) = ui.upgrade() {
          ui.schedule_chosen(u32::try_from(index).unwrap_or(u32::MAX));
        }
      },
    );
  }

  fn edit_keep(self: &Rc<Self>, field: u8, value: u32) {
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("config.retention"),
        prompt: &self.tr("editor.keep_title"),
        initial: &value.to_string(),
        password: false,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        match text.trim().parse::<u32>() {
          Ok(value) => ui.change_working(|preset| match field {
            0 => preset.retention.keep_daily = value,
            1 => preset.retention.keep_weekly = value,
            _ => preset.retention.keep_monthly = value,
          }),
          Err(_) => ui.say(&ui.tr("editor.keep_invalid"), Tone::Error),
        }
      },
    );
  }

  // ----- restore -----

  fn load_snapshots(self: &Rc<Self>, force: bool) {
    let Some(preset) = self.selected_preset() else {
      return;
    };
    {
      let state = self.state.borrow();
      if !force && state.browser.loaded_for.as_ref() == Some(&preset.id) {
        return;
      }
      if state.repository != RepositoryState::Ready {
        return;
      }
    }
    self.start(Task::Snapshots { preset });
  }

  fn render_restore(self: &Rc<Self>) {
    let texts = Arc::clone(&self.texts);
    let page = &self.restore;
    let list = &page.list;
    let position = list.selected_index();
    list.clear();
    let state = self.state.borrow();
    let browser = &state.browser;
    let preset_name = state
      .presets
      .get(state.selected)
      .map(|entry| entry.preset.name.clone())
      .unwrap_or_default();
    let in_snapshot = browser.current().is_some();
    page.up.set_sensitive(in_snapshot);
    page.all.set_sensitive(in_snapshot);
    page.selected.set_sensitive(!browser.marked.is_empty());
    page.selected.set_label(&texts.tr_args(
      "restore.selected",
      [("count", browser.marked.len().to_string())],
    ));
    match (browser.current(), &browser.folder) {
      (None, _) => {
        page.path.set_text(&format!(
          "{preset_name} · {}",
          texts.tr("restore.snapshots")
        ));
        if state.repository != RepositoryState::Ready {
          let (row, detail) = widgets::row(
            "dialog-information-symbolic",
            "",
            &texts.tr("restore.not_ready"),
            None,
          );
          widgets::set_tone(&detail, Tone::Muted);
          list.push(&row, None);
        } else if browser.loaded_for.is_some() && browser.snapshots.is_empty() {
          let (row, detail) = widgets::row(
            "dialog-information-symbolic",
            "",
            &texts.tr("cli.no_snapshots"),
            None,
          );
          widgets::set_tone(&detail, Tone::Muted);
          list.push(&row, None);
        }
        for (index, snapshot) in browser.snapshots.iter().enumerate() {
          let (row, _) = widgets::row(
            "document-open-recent-symbolic",
            &format::moment(&texts, snapshot.time),
            &format::snapshot(&texts, snapshot),
            None,
          );
          let ui = Rc::downgrade(self);
          list.push(
            &row,
            Some(Rc::new(move || {
              let Some(ui) = ui.upgrade() else { return };
              {
                let mut state = ui.state.borrow_mut();
                state.browser.snapshot = Some(index);
                state.browser.folder = None;
                state.browser.marked.clear();
              }
              ui.restore.list.clear();
              ui.render();
            })),
          );
        }
      }
      (Some(snapshot), folder) => {
        let place = folder.clone().unwrap_or_default();
        page
          .path
          .set_text(&format!("{} {place}", format::snapshot(&texts, snapshot)));
        let entries: Vec<(String, String, bool, u64)> = match folder {
          None => snapshot
            .paths
            .iter()
            .map(|path| (path.clone(), path.clone(), true, 0))
            .collect(),
          Some(_) => browser
            .nodes
            .iter()
            .map(|node| {
              (
                node.name.clone(),
                node.path.clone(),
                node.is_dir(),
                node.size,
              )
            })
            .collect(),
        };
        if entries.is_empty() {
          let (row, detail) = widgets::row("", "", &texts.tr("restore.empty_folder"), None);
          widgets::set_tone(&detail, Tone::Muted);
          list.push(&row, None);
        }
        for (name, path, is_dir, size) in entries {
          let check = gtk::CheckButton::builder()
            .active(browser.marked.contains(&path))
            .can_focus(false)
            .tooltip_text(texts.tr("hint.mark"))
            .build();
          let ui = Rc::downgrade(self);
          let marked_path = path.clone();
          check.connect_toggled(move |check| {
            let Some(ui) = ui.upgrade() else { return };
            if ui.updating.get() {
              return;
            }
            {
              let marked = &mut ui.state.borrow_mut().browser.marked;
              if check.is_active() {
                marked.insert(marked_path.clone());
              } else {
                marked.remove(&marked_path);
              }
            }
            ui.render();
          });
          let (icon, detail) = if is_dir {
            ("folder-symbolic", String::new())
          } else {
            ("text-x-generic-symbolic", format::bytes(size))
          };
          let (row, _) = widgets::row(icon, &name, &detail, Some(check.upcast_ref()));
          let ui = Rc::downgrade(self);
          list.push(
            &row,
            Some(Rc::new(move || {
              let Some(ui) = ui.upgrade() else { return };
              if is_dir {
                ui.list_folder(path.clone());
              } else {
                {
                  let marked = &mut ui.state.borrow_mut().browser.marked;
                  if !marked.remove(&path) {
                    marked.insert(path.clone());
                  }
                }
                ui.render();
              }
            })),
          );
        }
      }
    }
    drop(state);
    list.select_near(position);
  }

  fn list_folder(self: &Rc<Self>, folder: String) {
    let (Some(preset), Some(snapshot)) = (
      self.selected_preset(),
      self
        .state
        .borrow()
        .browser
        .current()
        .map(|snapshot| snapshot.id.clone()),
    ) else {
      return;
    };
    self.start(Task::List {
      preset,
      snapshot,
      folder,
    });
  }

  fn restore_up(self: &Rc<Self>) {
    let (snapshot, folder) = {
      let state = self.state.borrow();
      (
        state.browser.current().cloned(),
        state.browser.folder.clone(),
      )
    };
    let Some(snapshot) = snapshot else {
      return;
    };
    match folder {
      None => {
        let mut state = self.state.borrow_mut();
        state.browser.snapshot = None;
        state.browser.marked.clear();
      }
      Some(folder) if snapshot.paths.contains(&folder) => {
        let mut state = self.state.borrow_mut();
        state.browser.folder = None;
        state.browser.nodes.clear();
      }
      Some(folder) => {
        let parent = std::path::Path::new(&folder)
          .parent()
          .map(|parent| parent.display().to_string())
          .unwrap_or_default();
        self.list_folder(parent);
        return;
      }
    }
    self.restore.list.clear();
    self.render();
  }

  fn choose_restore_target(self: &Rc<Self>, include: Vec<String>) {
    if self.state.borrow().browser.current().is_none() {
      return;
    }
    let ui = Rc::downgrade(self);
    dialogs::choose(
      &window_of(self),
      &self.texts,
      &self.tr("restore.where"),
      &self.tr("restore.where_message"),
      &[self.tr("restore.new_folder"), self.tr("restore.original")],
      move |index| {
        let Some(ui) = ui.upgrade() else { return };
        if index == 0 {
          ui.ask_restore_folder(include);
        } else {
          let weak = Rc::downgrade(&ui);
          dialogs::confirm(
            &window_of(&ui),
            &ui.texts,
            &ui.tr("restore.original"),
            &ui.tr("restore.overwrite_message"),
            &ui.tr("restore.overwrite"),
            move || {
              if let Some(ui) = weak.upgrade() {
                ui.start_restore(include, RestoreTarget::Original);
              }
            },
          );
        }
      },
    );
  }

  fn ask_restore_folder(self: &Rc<Self>, include: Vec<String>) {
    let home = self.engine.paths().home().to_path_buf();
    let folder = display_path(&self.engine.default_restore_folder(), &home);
    let ui = Rc::downgrade(self);
    dialogs::ask_text(
      &window_of(self),
      &self.texts,
      &Ask {
        title: &self.tr("restore.new_folder"),
        prompt: &self.tr("restore.folder_title"),
        initial: &folder,
        password: false,
      },
      move |text| {
        let Some(ui) = ui.upgrade() else { return };
        if let Some(folder) = expand_user_path(&text, &home) {
          ui.start_restore(include.clone(), RestoreTarget::NewFolder(folder));
        }
      },
    );
  }

  fn start_restore(self: &Rc<Self>, include: Vec<String>, target: RestoreTarget) {
    let (Some(preset), Some(snapshot)) = (
      self.selected_preset(),
      self
        .state
        .borrow()
        .browser
        .current()
        .map(|snapshot| snapshot.id.clone()),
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

  // ----- history and settings -----

  fn render_history(self: &Rc<Self>) {
    let texts = Arc::clone(&self.texts);
    let list = &self.history;
    let position = list.selected_index();
    list.clear();
    let state = self.state.borrow();
    if state.history.is_empty() {
      let (row, detail) = widgets::row("", "", &texts.tr("overview.no_backups"), None);
      widgets::set_tone(&detail, Tone::Muted);
      list.push(&row, None);
    }
    for record in &state.history {
      let preset = state
        .presets
        .iter()
        .find(|entry| entry.preset.id == record.preset)
        .map_or_else(
          || record.preset.to_string(),
          |entry| entry.preset.name.clone(),
        );
      let (icon, tone) = outcome_icon(record.outcome);
      let title = format!(
        "{} · {}",
        format::moment(&texts, record.started),
        texts.tr(kind_key(record.kind))
      );
      let detail = format!(
        "{preset} · {} · {} · {}",
        format::duration_ms(record.duration_ms),
        format::bytes(record.bytes_processed),
        texts.tr(record.outcome.key())
      );
      let (row, detail_label) = widgets::row(icon, &title, &detail, None);
      widgets::set_tone(&detail_label, tone);
      let ui = Rc::downgrade(self);
      let record = record.clone();
      list.push(
        &row,
        Some(Rc::new(move || {
          if let Some(ui) = ui.upgrade() {
            ui.show_record(&record);
          }
        })),
      );
    }
    drop(state);
    list.select_near(position);
  }

  fn show_record(&self, record: &RunRecord) {
    let texts = &*self.texts;
    let mut lines = vec![
      format!(
        "{}: {}",
        texts.tr("record.started"),
        format::moment(texts, record.started)
      ),
      format!(
        "{}: {}",
        texts.tr("record.duration"),
        format::duration_ms(record.duration_ms)
      ),
      format!(
        "{}: {}",
        texts.tr("record.kind"),
        texts.tr(kind_key(record.kind))
      ),
      format!(
        "{}: {}",
        texts.tr("record.outcome"),
        texts.tr(record.outcome.key())
      ),
      format!("{}: {}", texts.tr("record.files"), record.files),
      format!(
        "{}: {}",
        texts.tr("record.size"),
        format::bytes(record.bytes_processed)
      ),
      format!(
        "{}: {}",
        texts.tr("record.added"),
        format::bytes(record.bytes_added)
      ),
    ];
    if let Some(snapshot) = &record.snapshot_id {
      lines.push(format!("{}: {snapshot}", texts.tr("record.snapshot")));
    }
    if record.scheduled {
      lines.push(texts.tr("record.scheduled"));
    }
    if !record.errors.is_empty() {
      lines.push(String::new());
      lines.push(format!("{}:", texts.tr("record.errors")));
      lines.extend(record.errors.iter().map(|error| format!("  {error}")));
    }
    dialogs::details(
      &window_of(self),
      texts,
      &texts.tr("record.title"),
      &lines.join("\n"),
    );
  }

  fn render_settings(self: &Rc<Self>) {
    let texts = Arc::clone(&self.texts);
    let list = &self.settings;
    let position = list.selected_index();
    list.clear();
    let state = self.state.borrow();
    let mut interface = texts.tr(match state.config.interface {
      Interface::Gui => "settings.window",
      Interface::Tui => "settings.terminal",
    });
    if state.config.shares_interface() {
      interface = format!("{interface} · {}", texts.tr("settings.shared"));
    }
    let (row, _) = widgets::row(
      "preferences-desktop-display-symbolic",
      &texts.tr("settings.interface"),
      &interface,
      None,
    );
    let ui = Rc::downgrade(self);
    list.push(
      &row,
      Some(Rc::new(move || {
        let Some(ui) = ui.upgrade() else { return };
        let path = ui.engine.paths().config_file();
        let result = ui.state.borrow_mut().config.toggle_interface(&path);
        match result {
          Ok(()) => ui.say(&ui.tr("settings.saved"), Tone::Success),
          Err(error) => ui.fail(&error),
        }
        ui.render();
      })),
    );
    let switch = gtk::Switch::builder()
      .active(state.config.notifications)
      .can_focus(false)
      .can_target(false)
      .build();
    let (row, _) = widgets::row(
      "preferences-system-notifications-symbolic",
      &texts.tr("settings.notifications"),
      &texts.tr("settings.notifications_detail"),
      Some(switch.upcast_ref()),
    );
    let ui = Rc::downgrade(self);
    list.push(
      &row,
      Some(Rc::new(move || {
        let Some(ui) = ui.upgrade() else { return };
        let result = {
          let mut state = ui.state.borrow_mut();
          state.config.notifications = !state.config.notifications;
          state.config.save(&ui.engine.paths().config_file())
        };
        match result {
          Ok(()) => ui.say(&ui.tr("settings.saved"), Tone::Success),
          Err(error) => ui.fail(&error),
        }
        ui.render();
      })),
    );
    list.push_caption(&texts.tr("settings.about"));
    let (version, tone) = match &state.restic_version {
      Ok(version) => (version.clone(), Tone::Normal),
      Err(message) => (message.clone(), Tone::Error),
    };
    let (row, detail) = widgets::row("system-run-symbolic", "restic", &version, None);
    widgets::set_tone(&detail, tone);
    list.push(&row, None);
    let home = self.engine.paths().home();
    for (key, path) in [
      ("settings.presets_folder", self.engine.paths().presets_dir()),
      ("settings.history_folder", self.engine.paths().history_dir()),
    ] {
      let (row, _) = widgets::row(
        "folder-symbolic",
        &texts.tr(key),
        &display_path(&path, home),
        None,
      );
      list.push(&row, None);
    }
    drop(state);
    list.select_near(position);
  }

  fn render_footer(&self) {
    let texts = &*self.texts;
    let hint = |key: &'static str, label: &str| (key, texts.tr(label));
    let page = self.state.borrow().page;
    let mut hints = vec![hint("↑ ↓", "hint.navigate"), hint("Enter", "hint.select")];
    match page {
      Page::Overview => hints.push(hint("Ctrl+R", "hint.run")),
      Page::Editor => hints.push(hint("Ctrl+S", "hint.save")),
      _ => {}
    }
    if page != Page::Editor {
      hints.push(hint("Alt+1…5", "hint.pages"));
    }
    hints.push(hint("Esc", "hint.back"));
    widgets::set_footer(&self.footer, &hints);
  }

  // ----- background work -----

  fn start(self: &Rc<Self>, task: Task) {
    if self.state.borrow().running.is_some() {
      self.say(&self.tr("task.busy"), Tone::Error);
      return;
    }
    let kind = task.kind();
    widgets::show_notice(&self.notice, None);
    self.sizes.borrow_mut().cancel();
    self.state.borrow_mut().running = Some(Running {
      kind,
      job: task.start(&self.engine),
    });
    self.render_task();
    let ui = Rc::downgrade(self);
    glib::timeout_add_local(POLL, move || {
      let Some(ui) = ui.upgrade() else {
        return glib::ControlFlow::Break;
      };
      if ui.poll() {
        glib::ControlFlow::Continue
      } else {
        glib::ControlFlow::Break
      }
    });
  }

  /// Polls the running task; returns whether it still runs.
  fn poll(self: &Rc<Self>) -> bool {
    let polled = {
      let mut state = self.state.borrow_mut();
      let Some(running) = &mut state.running else {
        return false;
      };
      (running.kind, running.job.poll())
    };
    match polled {
      (_, Poll::Running(progress)) => {
        if let Some(progress) = progress {
          self.show_progress(&progress);
        }
        true
      }
      (kind, Poll::Finished(result)) => {
        self.state.borrow_mut().running = None;
        self.finished(kind, result);
        self.measure_size();
        false
      }
      (_, Poll::Gone) => {
        self.state.borrow_mut().running = None;
        self.render_task();
        false
      }
    }
  }

  fn stop_and_wait(&self) {
    let running = self.state.borrow_mut().running.take();
    if let Some(running) = running {
      running.job.cancel();
      // Wait for restic to stop, so it never runs on without the window.
      let _ = running.job.wait(&mut |_| {});
    }
  }

  fn render_task(&self) {
    let state = self.state.borrow();
    let bar = &self.task;
    match &state.running {
      Some(running) => {
        bar.root.set_visible(true);
        bar
          .label
          .set_text(&self.texts.tr(running.kind.running_key()));
        bar.progress.set_fraction(0.0);
        bar.progress.set_text(None);
      }
      None => bar.root.set_visible(false),
    }
  }

  fn show_progress(&self, progress: &Progress) {
    let bar = &self.task;
    bar.progress.set_fraction(progress.fraction.clamp(0.0, 1.0));
    bar.progress.set_text(Some(&format!(
      "{} · {}",
      format::bytes(progress.bytes_done),
      self
        .texts
        .tr_args("task.files", [("count", progress.files_done.to_string())])
    )));
    if let (Some(current), Some(running)) = (&progress.current, &self.state.borrow().running) {
      bar.label.set_text(&format!(
        "{} {current}",
        self.texts.tr(running.kind.running_key())
      ));
    }
  }

  fn ask_cancel(self: &Rc<Self>) {
    let ui = Rc::downgrade(self);
    dialogs::confirm(
      &window_of(self),
      &self.texts,
      &self.tr("task.cancel_title"),
      &self.tr("task.cancel_message"),
      &self.tr("task.cancel"),
      move || {
        if let Some(ui) = ui.upgrade()
          && let Some(running) = &ui.state.borrow().running
        {
          running.job.cancel();
        }
      },
    );
  }

  fn finished(self: &Rc<Self>, kind: TaskKind, result: argvus_backup_core::Result<TaskOutput>) {
    let output = match result {
      Ok(output) => output,
      Err(Error::Cancelled) => {
        self.refresh();
        self.say(&self.tr("outcome.cancelled"), Tone::Warning);
        return;
      }
      Err(error) => {
        if kind == TaskKind::Snapshots {
          let mut state = self.state.borrow_mut();
          state.browser.loaded_for = state
            .presets
            .get(state.selected)
            .map(|entry| entry.preset.id.clone());
          state.browser.snapshots.clear();
        }
        self.refresh();
        self.fail(&error);
        return;
      }
    };
    let texts = Arc::clone(&self.texts);
    match output {
      TaskOutput::Record(record) => {
        let text = match kind {
          TaskKind::DryRun => texts.tr_args(
            "status.dry_run",
            [
              ("files", record.files.to_string()),
              ("size", format::bytes(record.bytes_processed)),
            ],
          ),
          TaskKind::Restore => {
            texts.tr_args("status.restored", [("files", record.files.to_string())])
          }
          TaskKind::Verify => texts.tr("status.verified"),
          TaskKind::Forget => texts.tr("status.forgotten"),
          _ => texts.tr(record.outcome.key()),
        };
        if matches!(kind, TaskKind::Backup | TaskKind::Forget) {
          self.state.borrow_mut().browser.loaded_for = None;
          self.sizes.borrow_mut().forget(&record.preset);
        }
        self.refresh();
        let tone = if record.outcome == Outcome::Success {
          Tone::Success
        } else {
          Tone::Warning
        };
        self.say(&text, tone);
      }
      TaskOutput::Snapshots(snapshots) => {
        {
          let mut state = self.state.borrow_mut();
          let loaded_for = state
            .presets
            .get(state.selected)
            .map(|entry| entry.preset.id.clone());
          state.browser = Browser {
            snapshots,
            loaded_for,
            ..Browser::default()
          };
        }
        self.restore.list.clear();
        self.render();
      }
      TaskOutput::Nodes { folder, nodes } => {
        {
          let mut state = self.state.borrow_mut();
          state.browser.folder = Some(folder);
          state.browser.nodes = nodes;
        }
        self.restore.list.clear();
        self.render();
      }
      TaskOutput::Estimate(estimate) => {
        if let Some(editor) = &mut self.state.borrow_mut().editor {
          editor.estimate = Some(estimate);
        }
        self.render();
      }
      TaskOutput::DestinationReview(review) => {
        self.render_task();
        self.confirm_destination(review);
      }
      TaskOutput::ForgetPlan(plan) => {
        self.render_task();
        self.confirm_forget(plan);
      }
      TaskOutput::RepositoryReady => {
        self.refresh();
        self.say(&self.tr("repository.ready_message"), Tone::Success);
      }
    }
  }

  /// Shows what the retention would remove before anything is removed.
  fn confirm_forget(self: &Rc<Self>, plan: ForgetPlan) {
    let Some(preset) = self.working_preset() else {
      return;
    };
    let texts = &*self.texts;
    if plan.remove.is_empty() {
      self.say(&texts.tr("forget.nothing"), Tone::Success);
      return;
    }
    let mut message = texts.tr_args(
      "forget.message",
      [
        ("remove", plan.remove.len().to_string()),
        ("keep", plan.keep.len().to_string()),
      ],
    );
    for snapshot in plan.remove.iter().take(12) {
      message.push_str(&format!("\n  - {}", format::snapshot(texts, snapshot)));
    }
    if plan.remove.len() > 12 {
      message.push_str("\n  …");
    }
    let ui = Rc::downgrade(self);
    dialogs::confirm(
      &window_of(self),
      texts,
      &texts.tr("forget.title"),
      &message,
      &texts.tr("forget.confirm"),
      move || {
        if let Some(ui) = ui.upgrade() {
          ui.start(Task::Forget { preset });
        }
      },
    );
  }

  /// Connects the overview's action buttons and the task bar's Cancel.
  fn connect_buttons(
    self: &Rc<Self>,
    actions: &[(OverviewAction, gtk::Button)],
    cancel: &gtk::Button,
  ) {
    for (action, button) in actions {
      let ui = Rc::downgrade(self);
      let action = *action;
      button.connect_clicked(move |_| {
        if let Some(ui) = ui.upgrade() {
          ui.overview_action(action);
        }
      });
    }
    let ui = Rc::downgrade(self);
    cancel.connect_clicked(move |_| {
      if let Some(ui) = ui.upgrade() {
        ui.ask_cancel();
      }
    });
  }
}

/// What a button of the overview does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverviewAction {
  Run,
  DryRun,
  Restore,
  Browse,
  Verify,
  Logs,
  Excluded,
  Retention,
}

fn outcome_icon(outcome: Outcome) -> (&'static str, Tone) {
  match outcome {
    Outcome::Success => ("emblem-ok-symbolic", Tone::Success),
    Outcome::Incomplete | Outcome::Cancelled => ("dialog-warning-symbolic", Tone::Warning),
    Outcome::Failed => ("dialog-error-symbolic", Tone::Error),
  }
}

fn kind_key(kind: RunKind) -> &'static str {
  match kind {
    RunKind::Backup => "kind.backup",
    RunKind::Restore => "kind.restore",
    RunKind::Check => "kind.check",
    RunKind::Forget => "kind.forget",
  }
}

/// A big action button: icon, title and detail, as in the prototype.
fn action_button(icon: &str, title: &str, detail: &str, primary: bool) -> gtk::Button {
  let content = gtk::Box::new(gtk::Orientation::Horizontal, 14);
  let image = gtk::Image::from_icon_name(icon);
  image.add_css_class("row-icon");
  content.append(&image);
  let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
  labels.append(&widgets::label(title, "row-title"));
  labels.append(&widgets::label(detail, "detail"));
  content.append(&labels);
  let button = gtk::Button::builder().child(&content).hexpand(true).build();
  button.add_css_class("backup-action");
  if primary {
    button.add_css_class("backup-primary");
  }
  button.update_property(&[
    gtk::accessible::Property::Label(title),
    gtk::accessible::Property::Description(detail),
  ]);
  button
}

/// One line of the Backup card: icon, title and the value below it.
fn info(card: &gtk::Box, icon: &str, title: &str) -> gtk::Label {
  let line = gtk::Box::new(gtk::Orientation::Horizontal, 14);
  let image = gtk::Image::from_icon_name(icon);
  image.add_css_class("row-icon");
  image.set_valign(gtk::Align::Start);
  line.append(&image);
  let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
  labels.set_hexpand(true);
  labels.append(&widgets::label(title, "row-title"));
  let value = widgets::label("", "detail");
  value.set_ellipsize(gtk::pango::EllipsizeMode::None);
  value.set_wrap(true);
  value.set_selectable(true);
  labels.append(&value);
  line.append(&labels);
  card.append(&line);
  value
}

/// The overview, with its buttons for [`Ui::connect_buttons`].
fn overview_page(
  texts: &Texts,
) -> (
  gtk::ScrolledWindow,
  Overview,
  Vec<(OverviewAction, gtk::Button)>,
) {
  let page = gtk::Box::new(gtk::Orientation::Vertical, 14);
  let status = gtk::Box::new(gtk::Orientation::Horizontal, 10);
  status.add_css_class("backup-status");
  let status_icon = gtk::Image::from_icon_name("emblem-ok-symbolic");
  let status_label = widgets::label("", "");
  status_label.set_accessible_role(gtk::AccessibleRole::Status);
  status.append(&status_icon);
  status.append(&status_label);
  page.append(&status);

  let top = gtk::Box::new(gtk::Orientation::Horizontal, 24);
  let backup = gtk::Box::new(gtk::Orientation::Vertical, 10);
  backup.set_hexpand(true);
  backup.append(&widgets::section(&texts.tr("overview.backup")));
  let preset_line = gtk::Box::new(gtk::Orientation::Horizontal, 14);
  let preset_icon = gtk::Image::from_icon_name("view-list-symbolic");
  preset_icon.add_css_class("row-icon");
  preset_line.append(&preset_icon);
  let preset_label = widgets::label(&texts.tr("overview.preset"), "row-title");
  preset_label.set_hexpand(true);
  preset_line.append(&preset_label);
  let preset = gtk::DropDown::from_strings(&[]);
  preset.update_property(&[gtk::accessible::Property::Label(
    &texts.tr("overview.preset"),
  )]);
  preset_line.append(&preset);
  backup.append(&preset_line);
  let source = info(&backup, "folder-symbolic", &texts.tr("overview.source"));
  let destination = info(
    &backup,
    "drive-harddisk-symbolic",
    &texts.tr("overview.destination"),
  );
  let repository_line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
  let repository = info(
    &repository_line,
    "security-high-symbolic",
    &texts.tr("overview.repository"),
  );
  let repository_button = gtk::Button::with_label("");
  repository_button.add_css_class("backup-small");
  repository_button.set_valign(gtk::Align::Center);
  repository_line.append(&repository_button);
  backup.append(&repository_line);
  let last = info(
    &backup,
    "document-open-recent-symbolic",
    &texts.tr("overview.last_backup"),
  );
  let next = info(
    &backup,
    "x-office-calendar-symbolic",
    &texts.tr("overview.next_backup"),
  );
  let storage = info(
    &backup,
    "drive-multidisk-symbolic",
    &texts.tr("overview.storage"),
  );
  let storage_bar = gtk::ProgressBar::new();
  storage_bar.set_margin_start(42);
  storage_bar.update_property(&[gtk::accessible::Property::Label(
    &texts.tr("overview.storage"),
  )]);
  backup.append(&storage_bar);
  let size = info(
    &backup,
    "drive-harddisk-symbolic",
    &texts.tr("editor.estimate"),
  );
  top.append(&backup);
  top.append(&gtk::Separator::new(gtk::Orientation::Vertical));

  let actions = gtk::Box::new(gtk::Orientation::Vertical, 10);
  actions.set_hexpand(true);
  actions.append(&widgets::section(&texts.tr("overview.actions")));
  let run = action_button(
    "view-refresh-symbolic",
    &texts.tr("action.run"),
    &texts.tr("action.run_detail"),
    true,
  );
  actions.append(&run);
  let grid = gtk::Grid::builder()
    .row_spacing(10)
    .column_spacing(10)
    .column_homogeneous(true)
    .build();
  let restore = action_button(
    "document-revert-symbolic",
    &texts.tr("action.restore"),
    &texts.tr("action.restore_detail"),
    false,
  );
  let browse = action_button(
    "folder-open-symbolic",
    &texts.tr("action.browse"),
    &texts.tr("action.browse_detail"),
    false,
  );
  let verify = action_button(
    "security-high-symbolic",
    &texts.tr("action.verify"),
    &texts.tr("action.verify_detail"),
    false,
  );
  let logs = action_button(
    "text-x-generic-symbolic",
    &texts.tr("action.logs"),
    &texts.tr("action.logs_detail"),
    false,
  );
  let dry_run = action_button(
    "system-search-symbolic",
    &texts.tr("action.dry_run"),
    &texts.tr("action.dry_run_detail"),
    false,
  );
  let retention = action_button(
    "edit-clear-all-symbolic",
    &texts.tr("action.cleanup"),
    &texts.tr("action.cleanup_detail"),
    false,
  );
  grid.attach(&restore, 0, 0, 1, 1);
  grid.attach(&browse, 1, 0, 1, 1);
  grid.attach(&verify, 0, 1, 1, 1);
  grid.attach(&logs, 1, 1, 1, 1);
  grid.attach(&dry_run, 0, 2, 1, 1);
  grid.attach(&retention, 1, 2, 1, 1);
  actions.append(&grid);
  top.append(&actions);
  page.append(&top);

  page.append(&widgets::section(&texts.tr("overview.configuration")));
  let configuration = gtk::ListBox::builder()
    .selection_mode(gtk::SelectionMode::None)
    .build();
  configuration.add_css_class("backup-card");
  let automatic = gtk::Switch::new();
  automatic.update_property(&[gtk::accessible::Property::Label(
    &texts.tr("config.automatic"),
  )]);
  let (row, _) = widgets::row(
    "emblem-system-symbolic",
    &texts.tr("config.automatic"),
    &texts.tr("config.automatic_detail"),
    Some(automatic.upcast_ref()),
  );
  row.set_activatable(false);
  configuration.append(&row);
  let mut choices: Vec<String> = format::SCHEDULE_CHOICES
    .iter()
    .map(|(key, _)| texts.tr(key))
    .collect();
  choices.push(texts.tr("schedule.custom"));
  let refs: Vec<&str> = choices.iter().map(String::as_str).collect();
  let schedule = gtk::DropDown::from_strings(&refs);
  schedule.update_property(&[gtk::accessible::Property::Label(
    &texts.tr("config.schedule"),
  )]);
  let (row, _) = widgets::row(
    "x-office-calendar-symbolic",
    &texts.tr("config.schedule"),
    &texts.tr("config.schedule_detail"),
    Some(schedule.upcast_ref()),
  );
  row.set_activatable(false);
  configuration.append(&row);
  let excluded_button = gtk::Button::with_label(&texts.tr("config.manage"));
  excluded_button.add_css_class("backup-small");
  let (row, excluded) = widgets::row(
    "action-unavailable-symbolic",
    &texts.tr("config.excluded"),
    "",
    Some(excluded_button.upcast_ref()),
  );
  row.set_activatable(false);
  configuration.append(&row);
  let retention_button = gtk::Button::with_label(&texts.tr("config.review"));
  retention_button.add_css_class("backup-small");
  let (row, retention_label) = widgets::row(
    "edit-clear-all-symbolic",
    &texts.tr("config.retention"),
    "",
    Some(retention_button.upcast_ref()),
  );
  row.set_activatable(false);
  configuration.append(&row);
  excluded.set_visible(true);
  retention_label.set_visible(true);
  page.append(&configuration);

  page.append(&widgets::section(&texts.tr("overview.recent")));
  let recent = gtk::Grid::builder().column_homogeneous(true).build();
  recent.add_css_class("backup-card");
  page.append(&recent);

  let buttons = vec![
    (OverviewAction::Run, run),
    (OverviewAction::Restore, restore),
    (OverviewAction::Browse, browse),
    (OverviewAction::Verify, verify),
    (OverviewAction::Logs, logs),
    (OverviewAction::DryRun, dry_run),
    (OverviewAction::Excluded, excluded_button),
    (OverviewAction::Retention, retention_button),
  ];

  let scrolled = gtk::ScrolledWindow::builder()
    .hscrollbar_policy(gtk::PolicyType::Never)
    .vexpand(true)
    .child(&page)
    .build();
  (
    scrolled,
    Overview {
      status_icon,
      status_label,
      preset,
      source,
      destination,
      repository,
      repository_button,
      last,
      next,
      storage,
      storage_bar,
      size,
      automatic,
      schedule,
      excluded,
      retention: retention_label,
      recent,
    },
    buttons,
  )
}

/// A page with buttons on top and an action list below.
fn list_page(list: &Rc<ActionList>, buttons: &[(String, &str)]) -> (gtk::Box, Vec<gtk::Button>) {
  let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
  let mut made = Vec::new();
  if !buttons.is_empty() {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    for (label, icon) in buttons {
      let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
      content.append(&gtk::Image::from_icon_name(icon));
      content.append(&gtk::Label::new(Some(label)));
      let button = gtk::Button::builder().child(&content).build();
      button.add_css_class("backup-small");
      button.update_property(&[gtk::accessible::Property::Label(label)]);
      bar.append(&button);
      made.push(button);
    }
    page.append(&bar);
  }
  page.append(&picker::scroll(&list.list));
  (page, made)
}

fn restore_page(texts: &Texts, list: Rc<ActionList>) -> (gtk::Box, RestorePage) {
  let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
  let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
  let up = gtk::Button::from_icon_name("go-up-symbolic");
  up.add_css_class("backup-small");
  up.set_tooltip_text(Some(&texts.tr("restore.up")));
  up.update_property(&[gtk::accessible::Property::Label(&texts.tr("restore.up"))]);
  let path = widgets::label("", "row-title");
  path.set_hexpand(true);
  let selected = gtk::Button::with_label("");
  selected.add_css_class("backup-small");
  let all = gtk::Button::with_label(&texts.tr("restore.all"));
  all.add_css_class("backup-small");
  bar.append(&up);
  bar.append(&path);
  bar.append(&selected);
  bar.append(&all);
  page.append(&bar);
  page.append(&picker::scroll(&list.list));
  (
    page,
    RestorePage {
      list,
      path,
      up,
      selected,
      all,
    },
  )
}

/// The task bar and its Cancel button.
fn task_bar(texts: &Texts) -> (TaskBar, gtk::Button) {
  let root = gtk::Box::new(gtk::Orientation::Horizontal, 12);
  root.add_css_class("backup-task");
  root.set_visible(false);
  let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
  column.set_hexpand(true);
  let label = widgets::label("", "row-title");
  label.set_accessible_role(gtk::AccessibleRole::Status);
  let progress = gtk::ProgressBar::builder().show_text(true).build();
  column.append(&label);
  column.append(&progress);
  root.append(&column);
  let cancel = gtk::Button::with_label(&texts.tr("task.cancel"));
  cancel.add_css_class("backup-small");
  cancel.set_valign(gtk::Align::Center);
  root.append(&cancel);
  (
    TaskBar {
      root,
      label,
      progress,
    },
    cancel,
  )
}
