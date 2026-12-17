//! Atomic file replacement.
//!
//! Presets, the configuration and the systemd drop-ins are written to a
//! temporary file in the same directory and renamed over the target, so a crash
//! or a full disk never leaves a half-written file where a valid one was.

use crate::paths::create_private_dir;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Permission bits of the files ARGVUS Backup writes for the user.
pub const PRIVATE_FILE_MODE: u32 = 0o600;

/// Writes `contents` to `path` atomically with mode 0600.
///
/// The parent directory is created when missing. The previous file, if any,
/// stays untouched until the new contents are fully on disk.
pub fn write(path: &Path, contents: &[u8]) -> io::Result<()> {
  let parent = path
    .parent()
    .filter(|parent| !parent.as_os_str().is_empty())
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
  create_private_dir(parent)?;
  let file_name = path
    .file_name()
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
  let mut temporary_name = std::ffi::OsString::from(".");
  temporary_name.push(file_name);
  temporary_name.push(format!(".tmp-{}", std::process::id()));
  let temporary_path = parent.join(temporary_name);

  let result = (|| {
    let mut file = OpenOptions::new()
      .write(true)
      .create(true)
      .truncate(true)
      .mode(PRIVATE_FILE_MODE)
      .open(&temporary_path)?;
    file.write_all(contents)?;
    file.sync_all()?;
    fs::rename(&temporary_path, path)
  })();
  if result.is_err() {
    // The temporary file is ours alone; a failed cleanup only leaves an orphan.
    let _ = fs::remove_file(&temporary_path);
  }
  result
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::os::unix::fs::PermissionsExt;

  #[test]
  fn replaces_an_existing_file_with_a_private_one() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let target = directory.path().join("nested").join("preset.toml");
    write(&target, b"first").expect("first write");
    write(&target, b"second").expect("second write");

    assert_eq!(fs::read(&target).expect("read back"), b"second");
    let mode = fs::metadata(&target)
      .expect("metadata")
      .permissions()
      .mode();
    assert_eq!(mode & 0o777, PRIVATE_FILE_MODE);
    let leftovers = fs::read_dir(target.parent().expect("parent"))
      .expect("list")
      .count();
    assert_eq!(leftovers, 1, "no temporary file stays behind");
  }
}
