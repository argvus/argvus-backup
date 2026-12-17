//! The keys shown in the footer and the full list shown by `?`. They match
//! the keys `app.rs` handles.

use crate::app::{Action, App, Overlay, Page};
use argvus_backup_core::texts::Texts;

/// `(key, translated label)` pairs for the footer.
pub fn footer(app: &App) -> Vec<(&'static str, String)> {
  let texts = app.engine.texts();
  let hint = |key: &'static str, label: &str| (key, texts.tr(label));
  match &app.overlay {
    Some(Overlay::Help | Overlay::Details { .. }) => return vec![hint("Esc", "hint.close")],
    Some(Overlay::Confirm { .. } | Overlay::Choice { .. }) => {
      return vec![
        hint("↑↓", "hint.navigate"),
        hint("Enter", "hint.select"),
        hint("Esc", "hint.cancel"),
      ];
    }
    // The editor shows its own keys on its border.
    Some(Overlay::Edit { .. }) => return Vec::new(),
    None => {}
  }
  let mut hints = vec![hint("↑↓", "hint.navigate"), hint("Enter", "hint.select")];
  let action = app.actions().into_iter().nth(app.cursor());
  match app.page {
    Page::Overview => hints.push(hint("r", "hint.run")),
    Page::Presets => hints.extend([
      hint("u", "hint.use"),
      hint("n", "hint.new"),
      hint("c", "hint.duplicate"),
      hint("r", "hint.rename"),
      hint("d", "hint.delete"),
      hint("e", "hint.export"),
      hint("i", "hint.import"),
    ]),
    Page::Editor => {
      if matches!(action, Some(Action::Source(_) | Action::Pattern(_))) {
        hints.push(hint("d", "hint.remove"));
      }
      hints.push(hint("Ctrl+S", "hint.save"));
    }
    Page::Restore => {
      if app.restore.current().is_some() {
        hints.extend([
          hint("Space", "hint.mark"),
          hint("r", "hint.restore"),
          hint("a", "hint.restore_all"),
        ]);
      } else {
        hints.push(hint("l", "hint.reload"));
      }
    }
    Page::History | Page::Settings => {}
  }
  if app.running.is_some() {
    hints.push(hint("s", "hint.stop"));
  }
  if app.page != Page::Editor {
    hints.push(hint("Tab", "hint.pages"));
  }
  hints.extend([hint("?", "hint.help"), hint("Esc", "hint.back")]);
  hints
}

/// Every key, for the help popup.
pub fn help_lines(texts: &Texts) -> Vec<String> {
  let line = |key: &str, label: &str| format!("{key:<12} {}", texts.tr(label));
  vec![
    line("↑↓ j k", "hint.navigate"),
    line("Enter", "hint.select"),
    line("Tab 1-5", "hint.pages"),
    line("r", "help.run"),
    line("s", "hint.stop"),
    line("u n c r d e i", "help.presets"),
    line("d Ctrl+S", "help.editor"),
    line("Space r a", "help.restore"),
    line("?", "hint.help"),
    line("Esc", "hint.back"),
    line("q Ctrl+C", "hint.quit"),
  ]
}
