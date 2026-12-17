//! Terminal interface of ARGVUS Backup.
//!
//! Same operations and rules as the GTK window: both call
//! `argvus-backup-core` and start the same [`Task`]s, drawn here with the
//! shared ARGVUS Ratatui chrome. Backups and restores run on a background
//! thread that the loop polls once a tick, so the keys keep working.
//!
//! [`Task`]: argvus_backup_core::tasks::Task

mod app;
mod draw;
mod hints;

pub use app::{
  Action, App, ChoicePurpose, ConfirmPurpose, EditPurpose, Flow, Overlay, Page, Row, Tone,
};

use argvus_theme::LiveTheme;
use argvus_tui::terminal::{TerminalGuard, install_panic_hook};
use crossterm::event::{self, DisableMouseCapture, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use std::time::{Duration, Instant};

/// How long the loop waits for a key before it polls the running task.
const TICK: Duration = Duration::from_millis(250);

/// What an event asks of the loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
  Quit,
  Redraw,
  Nothing,
}

fn handle(app: &mut App, event: Event) -> Outcome {
  match event {
    Event::Key(key) if matches!(key.code, KeyCode::Modifier(_)) => Outcome::Nothing,
    Event::Key(key) if key.kind != KeyEventKind::Release => match app.key(key) {
      Flow::Quit => Outcome::Quit,
      Flow::Continue => Outcome::Redraw,
    },
    Event::Paste(text) => {
      app.paste(&text);
      Outcome::Redraw
    }
    Event::Resize(..) => Outcome::Redraw,
    _ => Outcome::Nothing,
  }
}

/// Silences the log while the TUI owns the screen: its messages would be
/// printed over the page. Errors still show in the status line.
struct QuietLog(log::LevelFilter);

impl QuietLog {
  fn new() -> Self {
    let level = log::max_level();
    log::set_max_level(log::LevelFilter::Off);
    Self(level)
  }
}

impl Drop for QuietLog {
  fn drop(&mut self) {
    log::set_max_level(self.0);
  }
}

/// Runs the TUI until the user quits.
pub fn run(mut app: App) -> std::io::Result<()> {
  let mut theme = LiveTheme::default();
  install_panic_hook();
  let _quiet = QuietLog::new();
  let mut guard = TerminalGuard::new()?;
  // No mouse controls: the terminal keeps its own selection and copy.
  execute!(std::io::stdout(), DisableMouseCapture)?;
  let mut redraw = true;
  let mut checked: Option<Instant> = None;
  loop {
    if checked.is_none_or(|checked| checked.elapsed() >= TICK) {
      checked = Some(Instant::now());
      redraw |= theme.refresh();
      redraw |= app.tick();
    }
    if redraw {
      guard
        .terminal_mut()
        .draw(|frame| draw::draw(frame, &app, &theme))?;
      redraw = false;
    }
    let until_check = checked.map_or(Duration::ZERO, |checked| {
      TICK.saturating_sub(checked.elapsed())
    });
    if !event::poll(until_check)? {
      continue;
    }
    loop {
      match handle(&mut app, event::read()?) {
        Outcome::Quit => return Ok(()),
        Outcome::Redraw => redraw = true,
        Outcome::Nothing => {}
      }
      if !event::poll(Duration::ZERO)? {
        break;
      }
    }
  }
}

/// Draws one frame into a test terminal.
#[doc(hidden)]
pub fn draw_for_test(frame: &mut ratatui::Frame, app: &App, theme: &argvus_theme::Theme) {
  draw::draw(frame, app, theme);
}
