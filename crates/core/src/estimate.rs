//! Size of a preset before it is saved or run.
//!
//! Walks the resolved sources with the same exclusions restic gets, without
//! following symbolic links (restic saves the link, not its target). The first
//! backup to a repository stores about this much; later ones store only the
//! changes, and restic's compression and deduplication shrink both.

use crate::Result;
use crate::exclude::Matcher;
use crate::job::CancelToken;
use crate::preset::Selection;
use walkdir::WalkDir;

/// Entries walked between two cancellation checks.
const CHECK_EVERY: u64 = 512;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Estimate {
  pub files: u64,
  pub folders: u64,
  pub bytes: u64,
  /// Entries that could not be read; restic would report them too.
  pub unreadable: u64,
}

/// Measures `selection`. Cancelling returns [`crate::Error::Cancelled`].
pub fn estimate(selection: &Selection, cancel: &CancelToken) -> Result<Estimate> {
  let matcher = Matcher::new(selection.excludes.iter().map(String::as_str));
  let mut total = Estimate::default();
  let mut walked = 0_u64;
  for source in &selection.sources {
    let walker = WalkDir::new(source)
      .follow_links(false)
      .into_iter()
      .filter_entry(|entry| !matcher.is_excluded(entry.path()));
    for entry in walker {
      walked += 1;
      if walked.is_multiple_of(CHECK_EVERY) {
        cancel.check()?;
      }
      let entry = match entry {
        Ok(entry) => entry,
        Err(_) => {
          total.unreadable += 1;
          continue;
        }
      };
      if entry.file_type().is_dir() {
        total.folders += 1;
        continue;
      }
      total.files += 1;
      match entry.metadata() {
        Ok(metadata) if entry.file_type().is_file() => total.bytes += metadata.len(),
        Ok(_) => {}
        Err(_) => total.unreadable += 1,
      }
    }
  }
  cancel.check()?;
  Ok(total)
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::fs;

  #[test]
  fn counts_files_outside_the_exclusions() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let root = directory.path().join("home");
    fs::create_dir_all(root.join("project/node_modules/lib")).expect("tree");
    fs::create_dir_all(root.join(".cache")).expect("cache");
    fs::write(root.join("notes.txt"), vec![0_u8; 100]).expect("file");
    fs::write(root.join("project/main.rs"), vec![0_u8; 20]).expect("file");
    fs::write(root.join("project/disk.iso"), vec![0_u8; 5000]).expect("file");
    fs::write(root.join("project/node_modules/lib/x.js"), vec![0_u8; 999]).expect("file");
    fs::write(root.join(".cache/big"), vec![0_u8; 999]).expect("file");
    std::os::unix::fs::symlink("/nonexistent", root.join("link")).expect("link");

    let selection = Selection {
      sources: vec![root.clone()],
      excludes: vec![
        "node_modules".to_owned(),
        "*.iso".to_owned(),
        root.join(".cache").display().to_string(),
      ],
      warnings: Vec::new(),
    };
    let estimate = estimate(&selection, &CancelToken::default()).expect("estimate");
    assert_eq!(estimate.bytes, 120);
    assert_eq!(estimate.files, 3, "two files and the link");
    assert_eq!(estimate.folders, 2);
  }

  #[test]
  fn can_be_cancelled() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let selection = Selection {
      sources: vec![directory.path().to_path_buf()],
      ..Selection::default()
    };
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(matches!(
      estimate(&selection, &cancel),
      Err(crate::Error::Cancelled)
    ));
  }
}
