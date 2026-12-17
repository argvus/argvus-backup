//! The quick overlay (`argvus-backup quick`): a layer-shell surface over the
//! desktop listing the presets that have a destination. Enter backs up the
//! selected one and shows the progress; Esc closes. While a backup runs, the
//! first Esc asks to stop it and only a second Esc stops it. Without
//! layer-shell it is an ordinary small window.

use crate::widgets::{self, Tone};
use argvus_backup_core::engine::RepositoryState;
use argvus_backup_core::history::Outcome;
use argvus_backup_core::job::{Job, Poll};
use argvus_backup_core::preset::Preset;
use argvus_backup_core::tasks::{Task, TaskOutput};
use argvus_backup_core::{Engine, Error, format};
use argvus_theme_selector::picker;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const NAMESPACE: &str = "argvus-backup-quick";
const SIZE: (i32, i32) = (640, 440);
const POLL: Duration = Duration::from_millis(100);

pub struct Quick {
  window: gtk::Window,
  engine: Engine,
  presets: Vec<Preset>,
  list: gtk::ListBox,
  progress: gtk::ProgressBar,
  notice: gtk::Label,
  job: RefCell<Option<Job<TaskOutput>>>,
  /// Esc was pressed once while a backup runs.
  stopping: Cell<bool>,
  /// The backup finished; Enter and Esc close.
  done: Cell<bool>,
}

/// Opens the overlay. Its handlers hold weak references, so the caller keeps
/// the returned value while the application runs.
pub fn build(application: &gtk::Application, engine: Engine) -> Rc<Quick> {
  let texts = engine.shared_texts();
  let title = texts.tr("quick.title");
  let window = picker::window(NAMESPACE, &title, &texts.locale());
  window.set_application(Some(application));
  window.set_default_size(SIZE.0, SIZE.1);
  widgets::install_css(&window);
  let panel = picker::panel(&window, &title);

  let presets: Vec<Preset> = match engine.list_presets() {
    Ok(entries) => entries
      .into_iter()
      .map(|entry| entry.preset)
      .filter(|preset| preset.destination.is_some())
      .collect(),
    Err(error) => {
      log::warn!("{error}");
      Vec::new()
    }
  };
  let list = gtk::ListBox::builder()
    .selection_mode(gtk::SelectionMode::Single)
    .build();
  list.update_property(&[gtk::accessible::Property::Label(&title)]);
  let history = engine.history();
  for preset in &presets {
    let state = engine.repository_state(preset);
    let last = history.last_backup(&preset.id).map_or_else(
      || texts.tr("overview.never"),
      |record| {
        format!(
          "{} · {}",
          format::moment(&texts, record.started),
          texts.tr(record.outcome.key())
        )
      },
    );
    let mut detail = format!(
      "{} · {last}",
      preset
        .destination
        .as_ref()
        .map(|destination| destination.label())
        .unwrap_or_default()
    );
    if state != RepositoryState::Ready {
      detail = format!("{detail} · {}", texts.tr(state_key(&state)));
    }
    list.append(&picker::row(
      "drive-harddisk-symbolic",
      &preset.name,
      &detail,
      "",
    ));
  }
  let placeholder = widgets::label(&texts.tr("quick.no_presets"), "detail");
  placeholder.set_wrap(true);
  list.set_placeholder(Some(&placeholder));
  panel.append(&picker::scroll(&list));
  let progress = gtk::ProgressBar::builder()
    .show_text(true)
    .visible(false)
    .build();
  panel.append(&progress);
  let notice = widgets::notice();
  panel.append(&notice);
  picker::footer(
    &panel,
    &[
      ("↑ ↓", &texts.tr("hint.navigate")),
      ("Enter", &texts.tr("hint.run")),
      ("Esc", &texts.tr("hint.close")),
    ],
  );

  let quick = Rc::new(Quick {
    window,
    engine,
    presets,
    list,
    progress,
    notice,
    job: RefCell::new(None),
    stopping: Cell::new(false),
    done: Cell::new(false),
  });
  quick.connect_signals();
  quick.select_default();
  quick.window.present();
  if let Some(row) = quick.list.selected_row() {
    row.grab_focus();
  }
  quick
}

fn state_key(state: &RepositoryState) -> &'static str {
  match state {
    RepositoryState::NoDestination => "repository.no_destination",
    RepositoryState::Offline => "repository.offline",
    RepositoryState::NoPassword => "repository.no_password",
    RepositoryState::Ready => "repository.ready",
  }
}

impl Quick {
  fn connect_signals(self: &Rc<Self>) {
    let quick = Rc::downgrade(self);
    self.list.connect_row_activated(move |list, row| {
      list.select_row(Some(row));
      if let Some(quick) = quick.upgrade() {
        quick.activate();
      }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let quick = Rc::downgrade(self);
    keys.connect_key_pressed(move |_, key, _, _| {
      let Some(quick) = quick.upgrade() else {
        return glib::Propagation::Proceed;
      };
      match key {
        gdk::Key::Escape => {
          quick.escape();
          glib::Propagation::Stop
        }
        gdk::Key::Return | gdk::Key::KP_Enter if quick.done.get() => {
          quick.window.close();
          glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
      }
    });
    self.window.add_controller(keys);
    let quick = Rc::downgrade(self);
    self.window.connect_close_request(move |_| {
      // Closing the overlay never leaves restic running unseen.
      if let Some(quick) = quick.upgrade()
        && let Some(job) = quick.job.borrow_mut().take()
      {
        job.cancel();
        let _ = job.wait(&mut |_| {});
      }
      glib::Propagation::Proceed
    });
  }

  /// Selects the preset chosen in the window, or the first one.
  fn select_default(&self) {
    let selected = self.engine.config().selected_preset;
    let index = selected
      .and_then(|id| {
        self
          .presets
          .iter()
          .position(|preset| preset.id.as_str() == id)
      })
      .unwrap_or(0);
    let row = self.list.row_at_index(i32::try_from(index).unwrap_or(0));
    self.list.select_row(row.as_ref());
  }

  fn escape(&self) {
    if self.job.borrow().is_none() {
      self.window.close();
      return;
    }
    let texts = self.engine.texts();
    if self.stopping.replace(true) {
      if let Some(job) = &*self.job.borrow() {
        job.cancel();
      }
      widgets::show_notice(
        &self.notice,
        Some((&texts.tr("quick.stopping"), Tone::Warning)),
      );
    } else {
      widgets::show_notice(
        &self.notice,
        Some((&texts.tr("quick.stop_again"), Tone::Warning)),
      );
    }
  }

  fn activate(self: &Rc<Self>) {
    if self.done.get() {
      self.window.close();
      return;
    }
    if self.job.borrow().is_some() {
      return;
    }
    let preset = self
      .list
      .selected_row()
      .and_then(|row| usize::try_from(row.index()).ok())
      .and_then(|index| self.presets.get(index))
      .cloned();
    let Some(preset) = preset else {
      return;
    };
    let job = Task::Backup {
      preset,
      dry_run: false,
    }
    .start(&self.engine);
    *self.job.borrow_mut() = Some(job);
    self.list.set_sensitive(false);
    self.progress.set_visible(true);
    self.progress.set_fraction(0.0);
    self
      .progress
      .set_text(Some(&self.engine.texts().tr("task.backup")));
    widgets::show_notice(&self.notice, None);
    let quick = Rc::downgrade(self);
    glib::timeout_add_local(POLL, move || {
      let Some(quick) = quick.upgrade() else {
        return glib::ControlFlow::Break;
      };
      if quick.poll() {
        glib::ControlFlow::Continue
      } else {
        glib::ControlFlow::Break
      }
    });
  }

  /// Polls the backup; returns whether it still runs.
  fn poll(&self) -> bool {
    let polled = match &mut *self.job.borrow_mut() {
      Some(job) => job.poll(),
      None => return false,
    };
    let texts = self.engine.texts();
    match polled {
      Poll::Running(Some(progress)) => {
        self
          .progress
          .set_fraction(progress.fraction.clamp(0.0, 1.0));
        self.progress.set_text(Some(&format!(
          "{} · {}",
          format::bytes(progress.bytes_done),
          texts.tr_args("task.files", [("count", progress.files_done.to_string())])
        )));
        true
      }
      Poll::Running(None) => true,
      Poll::Finished(result) => {
        self.job.borrow_mut().take();
        self.finished(result);
        false
      }
      Poll::Gone => {
        self.job.borrow_mut().take();
        false
      }
    }
  }

  fn finished(&self, result: argvus_backup_core::Result<TaskOutput>) {
    let texts = self.engine.texts();
    self.done.set(true);
    self.list.set_sensitive(true);
    let (text, tone) = match result {
      Ok(TaskOutput::Record(record)) => match record.outcome {
        Outcome::Success => {
          self.progress.set_fraction(1.0);
          (texts.tr("status.success"), Tone::Success)
        }
        Outcome::Incomplete => (texts.tr("status.incomplete"), Tone::Warning),
        Outcome::Cancelled => (texts.tr("status.cancelled"), Tone::Warning),
        Outcome::Failed => (texts.tr("status.failed"), Tone::Error),
      },
      Ok(_) => (texts.tr("status.success"), Tone::Success),
      Err(Error::Cancelled) => (texts.tr("status.cancelled"), Tone::Warning),
      Err(error) => (texts.error(&error), Tone::Error),
    };
    widgets::show_notice(&self.notice, Some((&text, tone)));
  }
}
