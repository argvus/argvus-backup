//! Desktop notifications for runs that need the user's attention: a failed
//! backup, an incomplete one and an overdue schedule. Successful runs stay
//! quiet; their result is in the history.

use crate::history::{Outcome, RunRecord};
use crate::preset::Preset;
use crate::texts::Texts;

/// Icon of the notifications, installed by the package.
const ICON: &str = "org.argvus.Backup";

/// What to tell the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
  pub summary: String,
  pub body: String,
  pub urgent: bool,
}

/// The message for a finished backup, or `None` when it needs no attention.
pub fn for_run(texts: &Texts, preset: &Preset, record: &RunRecord) -> Option<Message> {
  let (summary_key, urgent) = match record.outcome {
    Outcome::Success | Outcome::Cancelled => return None,
    Outcome::Incomplete => ("notify.incomplete", false),
    Outcome::Failed => ("notify.failed", true),
  };
  let mut body = texts.tr_args("notify.preset", [("name", preset.name.clone())]);
  if let Some(first) = record.errors.first() {
    body.push('\n');
    body.push_str(first);
  }
  Some(Message {
    summary: texts.tr(summary_key),
    body,
    urgent,
  })
}

/// The message for a scheduled preset whose backups are overdue.
pub fn for_overdue(texts: &Texts, preset: &Preset) -> Message {
  Message {
    summary: texts.tr("notify.overdue"),
    body: texts.tr_args("notify.overdue_body", [("name", preset.name.clone())]),
    urgent: false,
  }
}

/// Shows `message` through the desktop's notification server. A missing
/// server (a text console, an SSH session) is logged, never an error.
pub fn send(texts: &Texts, message: &Message) {
  let urgency = if message.urgent {
    notify_rust::Urgency::Critical
  } else {
    notify_rust::Urgency::Normal
  };
  let result = notify_rust::Notification::new()
    .appname(&texts.tr("app.name"))
    .summary(&message.summary)
    .body(&message.body)
    .icon(ICON)
    .urgency(urgency)
    .show();
  if let Err(error) = result {
    log::warn!("cannot show a notification: {error}");
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::history::RunKind;

  #[test]
  fn only_failures_and_incomplete_runs_notify() {
    let texts = Texts::for_locale("en-US");
    let mut preset = Preset::new("Docs");
    preset.include = vec![crate::preset::Source::Home];
    let mut record = RunRecord::new(preset.id.clone(), RunKind::Backup, chrono::Utc::now());
    assert_eq!(for_run(&texts, &preset, &record), None);
    record.outcome = Outcome::Incomplete;
    record.add_errors(["/home/u/x: permission denied".to_owned()]);
    let message = for_run(&texts, &preset, &record).expect("incomplete notifies");
    assert!(!message.urgent);
    assert!(message.body.contains("permission denied"));
    record.outcome = Outcome::Failed;
    assert!(for_run(&texts, &preset, &record).expect("failed").urgent);
  }
}
