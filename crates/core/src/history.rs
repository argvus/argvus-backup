//! The history of runs: one JSON line per run in `history/<preset>.jsonl`.
//!
//! Every backup is recorded, whatever its result, so a failed or incomplete
//! run is never mistaken for a success. Lines that cannot be read (a newer
//! format, a cut-off write) are skipped.

use crate::paths::create_private_dir;
use crate::preset::PresetId;
use crate::{Error, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Errors kept per run; restic can report thousands of unreadable files.
pub const MAX_ERRORS: usize = 50;

/// What a run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunKind {
  Backup,
  Restore,
  Check,
  Forget,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
  Success,
  /// The snapshot exists but some files could not be read.
  Incomplete,
  Failed,
  Cancelled,
}

impl Outcome {
  pub fn key(self) -> &'static str {
    match self {
      Self::Success => "outcome.success",
      Self::Incomplete => "outcome.incomplete",
      Self::Failed => "outcome.failed",
      Self::Cancelled => "outcome.cancelled",
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
  pub started: DateTime<Utc>,
  pub duration_ms: u64,
  pub preset: PresetId,
  pub kind: RunKind,
  pub outcome: Outcome,
  /// Started by the systemd timer rather than by the user.
  #[serde(default)]
  pub scheduled: bool,
  #[serde(default)]
  pub snapshot_id: Option<String>,
  /// No file existed in the repository before: the first, full backup.
  #[serde(default)]
  pub full: bool,
  #[serde(default)]
  pub files: u64,
  /// Size of the files read.
  #[serde(default)]
  pub bytes_processed: u64,
  /// New data stored in the repository, after deduplication.
  #[serde(default)]
  pub bytes_added: u64,
  #[serde(default)]
  pub errors: Vec<String>,
}

impl RunRecord {
  pub fn new(preset: PresetId, kind: RunKind, started: DateTime<Utc>) -> Self {
    Self {
      started,
      duration_ms: 0,
      preset,
      kind,
      outcome: Outcome::Success,
      scheduled: false,
      snapshot_id: None,
      full: false,
      files: 0,
      bytes_processed: 0,
      bytes_added: 0,
      errors: Vec::new(),
    }
  }

  /// Sets the duration from `started` to now.
  pub fn finish(&mut self, outcome: Outcome) {
    self.outcome = outcome;
    let elapsed = Utc::now() - self.started;
    self.duration_ms = u64::try_from(elapsed.num_milliseconds()).unwrap_or_default();
  }

  pub fn add_errors(&mut self, errors: impl IntoIterator<Item = String>) {
    for error in errors {
      if self.errors.len() >= MAX_ERRORS {
        break;
      }
      self.errors.push(error);
    }
  }
}

/// The history folder.
#[derive(Debug, Clone)]
pub struct History {
  directory: PathBuf,
}

impl History {
  pub fn at(directory: PathBuf) -> Self {
    Self { directory }
  }

  fn file(&self, preset: &PresetId) -> PathBuf {
    self.directory.join(format!("{preset}.jsonl"))
  }

  /// Appends a run. One `write` of a whole line keeps concurrent appends from
  /// interleaving.
  pub fn append(&self, record: &RunRecord) -> Result<()> {
    create_private_dir(&self.directory)
      .map_err(|error| Error::io("create", &self.directory, error))?;
    let path = self.file(&record.preset);
    let mut line = serde_json::to_string(record).map_err(|error| Error::Preset {
      path: None,
      detail: error.to_string(),
    })?;
    line.push('\n');
    let mut file = OpenOptions::new()
      .create(true)
      .append(true)
      .mode(0o600)
      .open(&path)
      .map_err(|error| Error::io("open", &path, error))?;
    file
      .write_all(line.as_bytes())
      .map_err(|error| Error::io("write", &path, error))
  }

  /// The runs of a preset, newest first.
  pub fn of(&self, preset: &PresetId) -> Vec<RunRecord> {
    let mut records = read_file(&self.file(preset));
    records.sort_by_key(|record| std::cmp::Reverse(record.started));
    records
  }

  /// The runs of every preset, newest first, at most `limit`.
  pub fn all(&self, limit: usize) -> Vec<RunRecord> {
    let Ok(entries) = std::fs::read_dir(&self.directory) else {
      return Vec::new();
    };
    let mut records: Vec<RunRecord> = entries
      .filter_map(std::result::Result::ok)
      .map(|entry| entry.path())
      .filter(|path| {
        path
          .extension()
          .is_some_and(|extension| extension == "jsonl")
      })
      .flat_map(|path| read_file(&path))
      .collect();
    records.sort_by_key(|record| std::cmp::Reverse(record.started));
    records.truncate(limit);
    records
  }

  /// The latest backup of a preset, whatever its outcome.
  pub fn last_backup(&self, preset: &PresetId) -> Option<RunRecord> {
    self
      .of(preset)
      .into_iter()
      .find(|record| record.kind == RunKind::Backup)
  }

  /// The latest backup that saved everything.
  pub fn last_success(&self, preset: &PresetId) -> Option<RunRecord> {
    self
      .of(preset)
      .into_iter()
      .find(|record| record.kind == RunKind::Backup && record.outcome == Outcome::Success)
  }
}

fn read_file(path: &Path) -> Vec<RunRecord> {
  let Ok(text) = std::fs::read_to_string(path) else {
    return Vec::new();
  };
  text
    .lines()
    .filter(|line| !line.trim().is_empty())
    .filter_map(|line| match serde_json::from_str(line) {
      Ok(record) => Some(record),
      Err(error) => {
        log::warn!("skipping a history line of {}: {error}", path.display());
        None
      }
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use chrono::TimeZone;

  fn record(preset: &str, hour: u32, outcome: Outcome) -> RunRecord {
    let mut record = RunRecord::new(
      PresetId::new(preset).expect("id"),
      RunKind::Backup,
      Utc
        .with_ymd_and_hms(2026, 12, 17, hour, 0, 0)
        .single()
        .expect("time"),
    );
    record.outcome = outcome;
    record
  }

  #[test]
  fn records_every_outcome_and_finds_the_last_success() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let history = History::at(directory.path().join("history"));
    history
      .append(&record("home", 1, Outcome::Success))
      .expect("append");
    history
      .append(&record("home", 2, Outcome::Incomplete))
      .expect("append");
    history
      .append(&record("keys", 3, Outcome::Failed))
      .expect("append");
    let home = PresetId::new("home").expect("id");

    assert_eq!(history.of(&home).len(), 2);
    assert_eq!(
      history.last_backup(&home).map(|record| record.outcome),
      Some(Outcome::Incomplete)
    );
    assert_eq!(
      history
        .last_success(&home)
        .map(|record| record.started.format("%H").to_string()),
      Some("01".to_owned()),
      "an incomplete run is not a success"
    );
    let all = history.all(10);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].preset.as_str(), "keys", "newest first");
  }

  #[test]
  fn broken_lines_are_skipped_and_errors_are_capped() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let history = History::at(directory.path().to_path_buf());
    let mut run = record("home", 1, Outcome::Incomplete);
    run.add_errors((0..100).map(|index| format!("file {index}")));
    assert_eq!(run.errors.len(), MAX_ERRORS);
    history.append(&run).expect("append");
    let path = directory.path().join("home.jsonl");
    let mut text = std::fs::read_to_string(&path).expect("read");
    text.push_str("{not json\n");
    std::fs::write(&path, text).expect("write");
    assert_eq!(history.of(&run.preset).len(), 1);
  }
}
