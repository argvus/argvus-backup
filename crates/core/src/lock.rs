//! One operation at a time per repository.
//!
//! restic locks repositories too, but a second backup would then fail late
//! with a stale-lock message, or two `prune` runs would wait on each other.
//! ARGVUS Backup takes an exclusive `flock(2)` on a file named after the
//! repository before it starts restic; the window, the TUI, the quick overlay
//! and the systemd timer all share it. The kernel releases the lock when the
//! process ends, so a crash never leaves it behind.

use crate::paths::create_private_dir;
use crate::{Error, Result};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Held while an operation uses the repository.
#[derive(Debug)]
pub struct RepositoryLock {
  _file: File,
  path: PathBuf,
}

impl RepositoryLock {
  /// Takes the lock of `repository` without waiting.
  pub fn acquire(directory: &Path, repository: &str) -> Result<Self> {
    create_private_dir(directory).map_err(|error| Error::io("create", directory, error))?;
    let path = directory.join(format!("{:016x}.lock", fnv1a(repository.as_bytes())));
    let file = OpenOptions::new()
      .create(true)
      .truncate(false)
      .write(true)
      .mode(0o600)
      .open(&path)
      .map_err(|error| Error::io("open", &path, error))?;
    // SAFETY: flock(2) on a descriptor owned by `file`, which outlives the call.
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if !locked {
      return Err(Error::RepositoryBusy(repository.to_owned()));
    }
    Ok(Self { _file: file, path })
  }

  pub fn path(&self) -> &Path {
    &self.path
  }

  /// Whether another process holds the lock of `repository` now.
  pub fn is_held(directory: &Path, repository: &str) -> bool {
    matches!(
      Self::acquire(directory, repository),
      Err(Error::RepositoryBusy(_))
    )
  }
}

/// FNV-1a: a hash that is the same in every build and process, unlike the
/// standard library's randomized hasher.
fn fnv1a(bytes: &[u8]) -> u64 {
  const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
  const PRIME: u64 = 0x0000_0100_0000_01b3;
  bytes.iter().fold(OFFSET, |hash, byte| {
    (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_second_operation_on_the_same_repository_is_refused() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let first = RepositoryLock::acquire(directory.path(), "/mnt/repo").expect("first");
    // flock locks belong to the open file, so a second open in the same
    // process conflicts just like another process would.
    assert!(matches!(
      RepositoryLock::acquire(directory.path(), "/mnt/repo"),
      Err(Error::RepositoryBusy(_))
    ));
    assert!(RepositoryLock::is_held(directory.path(), "/mnt/repo"));
    let other = RepositoryLock::acquire(directory.path(), "sftp:nas:/repo");
    assert!(other.is_ok(), "another repository is independent");
    drop(first);
    assert!(RepositoryLock::acquire(directory.path(), "/mnt/repo").is_ok());
  }

  #[test]
  fn the_hash_is_stable() {
    assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
  }
}
