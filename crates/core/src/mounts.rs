//! Mounted file systems, read from `/proc/self/mountinfo`.
//!
//! Used to keep FUSE mounts (such as the ARGVUS Connect drive) out of a backup,
//! to tell whether an external disk is really mounted before restic touches
//! its folder, and to find the physical disk under a path.

use std::path::{Path, PathBuf};

/// Default location of the mount table of this process.
pub const MOUNTINFO: &str = "/proc/self/mountinfo";

/// One line of the mount table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
  /// `major:minor` of the mounted device (`0:52` for btrfs subvolumes and FUSE).
  pub device: String,
  pub mount_point: PathBuf,
  pub fs_type: String,
  /// The mount source, such as `/dev/nvme0n1p2`.
  pub source: String,
}

impl Mount {
  /// FUSE file systems: `fuse`, `fuse.sshfs`, `fuse.argvus-connect`, `fuseblk`
  /// is excluded because it is a block device (NTFS disks) the user may back up.
  pub fn is_fuse(&self) -> bool {
    self.fs_type == "fuse" || self.fs_type.starts_with("fuse.")
  }
}

/// The mount table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MountTable {
  mounts: Vec<Mount>,
}

impl MountTable {
  /// Reads the table of this process; an unreadable table is empty.
  pub fn current() -> Self {
    Self::load(Path::new(MOUNTINFO))
  }

  pub fn load(path: &Path) -> Self {
    match std::fs::read_to_string(path) {
      Ok(text) => Self::parse(&text),
      Err(error) => {
        log::warn!("cannot read {}: {error}", path.display());
        Self::default()
      }
    }
  }

  /// Parses `mountinfo` lines:
  /// `36 35 98:0 /root /mnt/point rw,noatime master:1 - ext3 /dev/root rw`.
  pub fn parse(text: &str) -> Self {
    let mounts = text.lines().filter_map(parse_line).collect();
    Self { mounts }
  }

  pub fn mounts(&self) -> &[Mount] {
    &self.mounts
  }

  /// The mount that holds `path`: the one with the longest mount point that is
  /// a prefix of it. Later lines win on equal mount points (the top of a stack).
  pub fn mount_of(&self, path: &Path) -> Option<&Mount> {
    self
      .mounts
      .iter()
      .filter(|mount| path.starts_with(&mount.mount_point))
      .max_by_key(|mount| mount.mount_point.components().count())
  }

  /// FUSE mount points inside `root` (or `root` itself).
  pub fn fuse_mounts_under(&self, root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = self
      .mounts
      .iter()
      .filter(|mount| mount.is_fuse() && mount.mount_point.starts_with(root))
      .map(|mount| mount.mount_point.clone())
      .collect();
    found.sort();
    found.dedup();
    found
  }
}

fn parse_line(line: &str) -> Option<Mount> {
  let (before, after) = line.split_once(" - ")?;
  let fields: Vec<&str> = before.split(' ').collect();
  let device = (*fields.get(2)?).to_owned();
  let mount_point = PathBuf::from(unescape(fields.get(4)?));
  let mut after = after.split(' ');
  let fs_type = after.next()?.to_owned();
  let source = unescape(after.next().unwrap_or_default());
  Some(Mount {
    device,
    mount_point,
    fs_type,
    source,
  })
}

/// Undoes the octal escapes of `mountinfo` (`\040` for a space, `\011` for a tab,
/// `\012` for a newline and `\134` for a backslash).
fn unescape(field: &str) -> String {
  let bytes = field.as_bytes();
  let mut output = Vec::with_capacity(bytes.len());
  let mut index = 0;
  while index < bytes.len() {
    let escape = bytes.get(index + 1..index + 4);
    if bytes[index] == b'\\'
      && let Some(digits) = escape
      && digits.iter().all(|digit| (b'0'..=b'7').contains(digit))
      && let Ok(value) = u8::try_from(
        digits
          .iter()
          .fold(0_u32, |value, digit| value * 8 + u32::from(digit - b'0')),
      )
    {
      output.push(value);
      index += 4;
      continue;
    }
    output.push(bytes[index]);
    index += 1;
  }
  String::from_utf8_lossy(&output).into_owned()
}

#[cfg(test)]
mod tests {
  use super::*;

  const TABLE: &str = "\
22 1 259:2 / / rw,relatime shared:1 - btrfs /dev/nvme0n1p2 rw
23 22 0:40 /@home /home rw,relatime shared:2 - btrfs /dev/nvme0n1p2 rw
40 23 0:55 / /home/user/Google\\040Drive rw,nosuid shared:30 - fuse.argvus-connect argvus-connect rw
41 22 8:17 / /run/media/user/Backup\\040Disk rw,relatime shared:31 - ext4 /dev/sdb1 rw
42 23 0:60 / /home/user/remote rw shared:32 - fuse.sshfs user@host: rw
43 22 8:33 / /mnt/windows rw shared:33 - fuseblk /dev/sdc1 rw
";

  #[test]
  fn parses_escaped_mount_points() {
    let table = MountTable::parse(TABLE);
    assert_eq!(table.mounts().len(), 6);
    assert_eq!(
      table.mounts()[3].mount_point,
      PathBuf::from("/run/media/user/Backup Disk")
    );
    assert_eq!(table.mounts()[3].source, "/dev/sdb1");
    assert_eq!(table.mounts()[3].device, "8:17");
  }

  #[test]
  fn finds_the_mount_of_a_path() {
    let table = MountTable::parse(TABLE);
    let mount = table
      .mount_of(Path::new("/run/media/user/Backup Disk/argvus"))
      .expect("mount");
    assert_eq!(mount.fs_type, "ext4");
    let home = table
      .mount_of(Path::new("/home/user/Documents"))
      .expect("mount");
    assert_eq!(home.mount_point, PathBuf::from("/home"));
  }

  #[test]
  fn lists_fuse_mounts_but_not_fuseblk_disks() {
    let table = MountTable::parse(TABLE);
    assert_eq!(
      table.fuse_mounts_under(Path::new("/home/user")),
      vec![
        PathBuf::from("/home/user/Google Drive"),
        PathBuf::from("/home/user/remote"),
      ]
    );
    assert!(table.fuse_mounts_under(Path::new("/mnt")).is_empty());
  }
}
