//! Sizes shown before a backup runs, so the user can pick a disk with room.
//!
//! [`DestinationReview`] is what the interfaces show when a destination is
//! chosen; [`SizeMeter`] measures the overview's preset in the background.

use crate::destination::Destination;
use crate::engine::Storage;
use crate::estimate::Estimate;
use crate::format;
use crate::job::{Job, Poll};
use crate::preset::{Preset, PresetId, Selection};
use crate::texts::Texts;
use crate::{Engine, Error};
use std::collections::HashMap;

/// A destination measured against the preset it was chosen for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationReview {
  /// The preset the destination was chosen for.
  pub preset: PresetId,
  pub destination: Destination,
  pub estimate: Estimate,
  /// Free space at the destination; `None` when it cannot be read (SFTP, or
  /// a disk that is not connected).
  pub free: Option<u64>,
  /// The destination is on the disk of the files it protects.
  pub same_disk: bool,
}

impl DestinationReview {
  /// Whether the first backup fits; `None` when the free space is unknown.
  pub fn fits(&self) -> Option<bool> {
    self.free.map(|free| self.estimate.bytes <= free)
  }

  /// Whether using the destination needs a deliberate choice.
  pub fn is_risky(&self) -> bool {
    self.same_disk || self.fits() == Some(false)
  }

  /// The text of the review: warnings first, then the sizes.
  pub fn message(&self, texts: &Texts) -> String {
    let mut lines = vec![self.destination.label(), String::new()];
    if self.fits() == Some(false) {
      lines.push(texts.tr("destination.review_too_small"));
    }
    if self.same_disk {
      lines.push(texts.tr("warning.same_disk"));
    }
    if self.is_risky() {
      lines.push(String::new());
    }
    lines.push(texts.tr_args(
      "destination.review_size",
      [
        ("size", format::bytes(self.estimate.bytes)),
        ("files", self.estimate.files.to_string()),
      ],
    ));
    lines.push(match self.free {
      Some(free) => texts.tr_args("destination.review_free", [("free", format::bytes(free))]),
      None => texts.tr("destination.review_unknown_free"),
    });
    lines.push(texts.tr("destination.review_note"));
    lines.join("\n")
  }
}

/// The overview's "Estimated size" line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeLine {
  pub text: String,
  /// The first backup would not fit at the destination.
  pub too_small: bool,
}

/// Measures one preset at a time on a background thread and remembers the
/// sizes for the session. It is separate from the interfaces' task, so
/// measuring never blocks "Run backup now".
#[derive(Default)]
pub struct SizeMeter {
  known: HashMap<PresetId, (Selection, Estimate)>,
  running: Option<(PresetId, Selection, Job<Estimate>)>,
}

impl SizeMeter {
  /// Asks for the size of `preset`. Does nothing when the same files are
  /// already measured or being measured; another measurement is cancelled.
  pub fn measure(&mut self, engine: &Engine, preset: &Preset) {
    let selection = engine.selection(preset);
    if let Some((known, _)) = self.known.get(&preset.id) {
      if *known == selection {
        self.cancel();
        return;
      }
      self.known.remove(&preset.id);
    }
    if let Some((id, running, _)) = &self.running
      && *id == preset.id
      && *running == selection
    {
      return;
    }
    self.cancel();
    let engine = engine.clone();
    let measured = preset.clone();
    let job = Job::spawn(move |cancel, _| engine.estimate(&measured, cancel));
    self.running = Some((preset.id.clone(), selection, job));
  }

  /// Stops measuring, for example because a task needs the disk.
  pub fn cancel(&mut self) {
    if let Some((_, _, job)) = self.running.take() {
      job.cancel();
    }
  }

  /// Forgets the size of a preset whose files may have changed.
  pub fn forget(&mut self, id: &PresetId) {
    self.known.remove(id);
  }

  pub fn is_measuring(&self) -> bool {
    self.running.is_some()
  }

  /// Collects a finished measurement. Returns whether one ended.
  pub fn poll(&mut self) -> bool {
    let Some((_, _, job)) = &mut self.running else {
      return false;
    };
    let result = match job.poll() {
      Poll::Running(_) => return false,
      Poll::Finished(result) => Some(result),
      Poll::Gone => None,
    };
    let finished = self.running.take();
    match (finished, result) {
      (Some((id, selection, _)), Some(Ok(estimate))) => {
        self.known.insert(id, (selection, estimate));
      }
      (_, Some(Err(error))) if !matches!(error, Error::Cancelled) => {
        log::warn!("cannot measure the preset: {error}");
      }
      _ => {}
    }
    true
  }

  pub fn get(&self, id: &PresetId) -> Option<Estimate> {
    self.known.get(id).map(|(_, estimate)| *estimate)
  }

  /// The overview's line for a preset, or `None` when nothing is known and
  /// nothing is being measured. `last_bytes` is the size of its last
  /// successful backup: once there is one, later runs store only changes, so
  /// the free space is not compared any more.
  pub fn line(
    &self,
    texts: &Texts,
    id: &PresetId,
    storage: Option<Storage>,
    last_bytes: Option<u64>,
  ) -> Option<SizeLine> {
    let plain = |text: String| SizeLine {
      text,
      too_small: false,
    };
    let Some(estimate) = self.get(id) else {
      return match (last_bytes, self.is_measuring()) {
        (Some(bytes), _) => Some(plain(
          texts.tr_args("overview.estimate_last", [("size", format::bytes(bytes))]),
        )),
        (None, true) => Some(plain(texts.tr("overview.estimate_pending"))),
        (None, false) => None,
      };
    };
    let size = format::bytes(estimate.bytes);
    let Some(storage) = storage else {
      return Some(plain(size));
    };
    let too_small = last_bytes.is_none() && estimate.bytes > storage.free();
    let key = if too_small {
      "overview.estimate_too_small"
    } else {
      "overview.estimate_value"
    };
    Some(SizeLine {
      text: texts.tr_args(
        key,
        [("size", size), ("free", format::bytes(storage.free()))],
      ),
      too_small,
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn review(bytes: u64, free: Option<u64>, same_disk: bool) -> DestinationReview {
    DestinationReview {
      preset: Preset::new("Docs").id,
      destination: Destination::Local {
        path: "/mnt/usb".into(),
        filesystem_uuid: None,
      },
      estimate: Estimate {
        files: 2,
        bytes,
        ..Estimate::default()
      },
      free,
      same_disk,
    }
  }

  #[test]
  fn a_review_is_risky_when_it_does_not_fit_or_shares_the_disk() {
    assert_eq!(review(10, Some(10), false).fits(), Some(true));
    assert!(!review(10, Some(10), false).is_risky());
    assert_eq!(review(11, Some(10), false).fits(), Some(false));
    assert!(review(11, Some(10), false).is_risky());
    assert!(review(1, Some(10), true).is_risky());
    assert_eq!(review(1, None, false).fits(), None);
    assert!(!review(1, None, false).is_risky());
  }

  #[test]
  fn the_review_names_the_sizes_and_each_risk() {
    let texts = Texts::for_locale("en-US");
    let text = review(2048, Some(1024), true).message(&texts);
    assert!(text.contains("2.0 KiB"), "{text}");
    assert!(text.contains("1.0 KiB"), "{text}");
    assert!(text.contains(&texts.tr("warning.same_disk")), "{text}");
    assert!(
      text.contains(&texts.tr("destination.review_too_small")),
      "{text}"
    );
    let safe = review(1, None, false).message(&texts);
    assert!(safe.contains(&texts.tr("destination.review_unknown_free")));
    assert!(!safe.contains(&texts.tr("warning.same_disk")));
  }

  #[test]
  fn the_free_space_only_matters_before_the_first_backup() {
    let texts = Texts::for_locale("en-US");
    let preset = Preset::new("Docs");
    let mut meter = SizeMeter::default();
    let storage = Some(Storage {
      used: 90,
      total: 100,
    });
    assert_eq!(meter.line(&texts, &preset.id, storage, None), None);
    let last = meter
      .line(&texts, &preset.id, storage, Some(50))
      .expect("last size");
    assert!(last.text.contains("50 B"), "{}", last.text);
    meter.known.insert(
      preset.id.clone(),
      (
        Selection::default(),
        Estimate {
          bytes: 50,
          ..Estimate::default()
        },
      ),
    );
    let line = |last| {
      meter
        .line(&texts, &preset.id, storage, last)
        .expect("measured")
    };
    assert!(line(None).too_small);
    assert!(!line(Some(50)).too_small);
  }
}
