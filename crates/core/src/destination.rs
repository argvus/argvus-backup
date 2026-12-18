//! Where a preset's backups go, and the checks made before restic runs.
//!
//! The first version supports a local folder (internal or external disk) and
//! SFTP. For a local folder the UUID of its file system is recorded when the
//! destination is chosen; every run checks that the same file system is
//! mounted there. An external disk that is not connected leaves an empty
//! mount point on the root file system, so its UUID differs and the run stops
//! with [`DestinationProblem::Offline`] instead of writing a repository on the
//! wrong disk.

use crate::mounts::{Mount, MountTable};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// Default location of the file system UUID links.
pub const BY_UUID_DIR: &str = "/dev/disk/by-uuid";
/// Default location of the block devices in sysfs.
pub const SYS_CLASS_BLOCK: &str = "/sys/class/block";
/// Folders where removable disks are mounted. A destination inside one of
/// them needs a disk mounted there: an empty mount point is on the system disk.
const REMOVABLE_MEDIA_ROOTS: [&str; 3] = ["/run/media", "/media", "/mnt"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Destination {
  /// A folder on a disk of this computer.
  Local {
    path: PathBuf,
    /// The file system the folder must be on; `None` skips the check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filesystem_uuid: Option<String>,
  },
  /// A folder on an SSH server. Authentication uses the user's SSH keys
  /// (agent or key files): restic cannot answer a password prompt.
  Sftp {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    user: Option<String>,
    host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    port: Option<u16>,
    path: String,
  },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DestinationProblem {
  #[error("the destination folder must be an absolute path")]
  RelativePath,
  #[error("the SSH host name is not valid")]
  InvalidHost,
  #[error("the SSH user name is not valid")]
  InvalidUser,
  #[error("the remote folder is empty or contains a control character")]
  InvalidRemotePath,
  #[error("the disk of {} is not connected", path.display())]
  Offline { path: PathBuf },
}

impl Destination {
  /// Checks the fields; a destination loaded from a file or typed by the user
  /// goes through here before it is used.
  pub fn validate(&self) -> Result<(), DestinationProblem> {
    match self {
      Self::Local { path, .. } => {
        if path.is_absolute() {
          Ok(())
        } else {
          Err(DestinationProblem::RelativePath)
        }
      }
      Self::Sftp {
        user, host, path, ..
      } => {
        // A leading `-` would turn the value into an ssh option.
        let host_ok = !host.is_empty()
          && !host.starts_with('-')
          && host
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || ".-:[]_".contains(character));
        if !host_ok {
          return Err(DestinationProblem::InvalidHost);
        }
        if let Some(user) = user {
          let user_ok = !user.is_empty()
            && !user.starts_with('-')
            && user
              .chars()
              .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character));
          if !user_ok {
            return Err(DestinationProblem::InvalidUser);
          }
        }
        if path.trim().is_empty() || path.chars().any(char::is_control) {
          return Err(DestinationProblem::InvalidRemotePath);
        }
        Ok(())
      }
    }
  }

  /// Parses an SFTP destination typed as `user@host:/path`,
  /// `user@host:2222:/path` or `host:path` (an optional `sftp:` prefix is
  /// accepted), then validates it.
  pub fn parse_sftp(text: &str) -> Result<Self, DestinationProblem> {
    let text = text.trim();
    let text = text
      .strip_prefix("sftp://")
      .or_else(|| text.strip_prefix("sftp:"))
      .unwrap_or(text);
    let (user, rest) = match text.split_once('@') {
      Some((user, rest)) => (Some(user.to_owned()), rest),
      None => (None, text),
    };
    let (host, remainder) = rest
      .split_once(':')
      .ok_or(DestinationProblem::InvalidRemotePath)?;
    let (port, path) = match remainder.split_once(':') {
      Some((port, path)) if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) => {
        let port = port
          .parse::<u16>()
          .map_err(|_| DestinationProblem::InvalidHost)?;
        (Some(port), path)
      }
      _ => (None, remainder),
    };
    let destination = Self::Sftp {
      user,
      host: host.to_owned(),
      port,
      path: path.to_owned(),
    };
    destination.validate()?;
    Ok(destination)
  }

  /// The repository location restic understands (`-r`).
  pub fn repository(&self) -> String {
    match self {
      Self::Local { path, .. } => path.display().to_string(),
      Self::Sftp {
        user,
        host,
        port,
        path,
      } => {
        let account = user
          .as_ref()
          .map_or_else(|| host.clone(), |user| format!("{user}@{host}"));
        match port {
          // The URL form is the only one that carries a port; an absolute
          // folder then needs a second slash (`sftp://host:2222//srv/repo`).
          Some(port) => format!("sftp://{account}:{port}/{path}"),
          None => format!("sftp:{account}:{path}"),
        }
      }
    }
  }

  /// Extra restic options: SFTP runs ssh without prompts, so a missing key or
  /// an unknown host key fails at once instead of waiting for input nobody
  /// can type.
  pub fn restic_options(&self) -> Vec<OsString> {
    match self {
      Self::Local { .. } => Vec::new(),
      Self::Sftp { .. } => vec!["-o".into(), "sftp.args=-o BatchMode=yes".into()],
    }
  }

  /// The local folder, `None` for a remote destination.
  pub fn local_path(&self) -> Option<&Path> {
    match self {
      Self::Local { path, .. } => Some(path),
      Self::Sftp { .. } => None,
    }
  }

  /// The first of `sources` that is this local destination or sits inside
  /// it. restic would mix its repository with those files, so such a
  /// destination is refused. A destination *inside* a source is fine: it is
  /// always excluded from the backup.
  pub fn holds_source<'a>(&self, sources: &'a [PathBuf]) -> Option<&'a Path> {
    let destination = resolved(self.local_path()?);
    sources
      .iter()
      .find(|source| resolved(source).starts_with(&destination))
      .map(PathBuf::as_path)
  }

  /// Short text for lists: the folder, or `user@host:path`.
  pub fn label(&self) -> String {
    match self {
      Self::Local { path, .. } => path.display().to_string(),
      Self::Sftp {
        user, host, path, ..
      } => match user {
        Some(user) => format!("{user}@{host}:{path}"),
        None => format!("{host}:{path}"),
      },
    }
  }
}

/// `path` with the symbolic links of its existing part resolved, so two
/// spellings of a folder compare equal even before the folder is created.
pub(crate) fn resolved(path: &Path) -> PathBuf {
  for ancestor in path.ancestors() {
    if let Ok(real) = fs::canonicalize(ancestor) {
      return match path.strip_prefix(ancestor) {
        Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
        _ => real,
      };
    }
  }
  path.to_path_buf()
}

/// Reads the mount table, the UUID links and sysfs. Tests point it at fake
/// trees.
#[derive(Debug, Clone)]
pub struct SystemProbe {
  pub mounts: MountTable,
  by_uuid_dir: PathBuf,
  sys_class_block: PathBuf,
}

impl SystemProbe {
  pub fn current() -> Self {
    Self::new(
      MountTable::current(),
      PathBuf::from(BY_UUID_DIR),
      PathBuf::from(SYS_CLASS_BLOCK),
    )
  }

  pub fn new(mounts: MountTable, by_uuid_dir: PathBuf, sys_class_block: PathBuf) -> Self {
    Self {
      mounts,
      by_uuid_dir,
      sys_class_block,
    }
  }

  /// A local destination for `path`, with the UUID of the file system that
  /// holds it (or its nearest existing parent) recorded.
  pub fn local_destination(&self, path: PathBuf) -> Destination {
    let existing = path.ancestors().find(|ancestor| ancestor.exists());
    let filesystem_uuid = existing.and_then(|existing| self.filesystem_uuid(existing));
    Destination::Local {
      path,
      filesystem_uuid,
    }
  }

  /// The UUID of the file system mounted under `path`.
  pub fn filesystem_uuid(&self, path: &Path) -> Option<String> {
    let mount = self.mounts.mount_of(path)?;
    let device = fs::canonicalize(&mount.source).ok()?;
    fs::read_dir(&self.by_uuid_dir)
      .ok()?
      .filter_map(Result::ok)
      .find(|entry| fs::canonicalize(entry.path()).is_ok_and(|target| target == device))
      .map(|entry| entry.file_name().to_string_lossy().into_owned())
  }

  /// Fails when a local destination's disk is not connected: its recorded file
  /// system is not the one under the folder, or the folder sits in a
  /// removable-media directory (`/run/media`, `/media`, `/mnt`) without a
  /// disk mounted there.
  pub fn check_online(&self, destination: &Destination) -> Result<(), DestinationProblem> {
    let Destination::Local {
      path,
      filesystem_uuid,
    } = destination
    else {
      return Ok(());
    };
    let offline = || Err(DestinationProblem::Offline { path: path.clone() });
    let existing = path.ancestors().find(|ancestor| ancestor.exists());
    if let Some(uuid) = filesystem_uuid {
      let found = existing.and_then(|existing| self.filesystem_uuid(existing));
      if found.as_deref() != Some(uuid.as_str()) {
        return offline();
      }
    }
    if let Some(media_root) = REMOVABLE_MEDIA_ROOTS
      .iter()
      .map(Path::new)
      .find(|root| path.starts_with(root))
    {
      let mounted_below_root = self.mounts.mount_of(path).is_some_and(|mount| {
        mount.mount_point.starts_with(media_root) && mount.mount_point != media_root
      });
      if !mounted_below_root {
        return offline();
      }
    }
    Ok(())
  }

  /// Whether a local destination is on the same physical disk as one of the
  /// sources: a dead disk would then take the originals and the backup.
  pub fn shares_disk(&self, sources: &[PathBuf], destination: &Destination) -> bool {
    let Some(target) = destination
      .local_path()
      .and_then(|path| path.ancestors().find(|ancestor| ancestor.exists()))
      .and_then(|path| self.physical_disk(path))
    else {
      return false;
    };
    sources
      .iter()
      .filter_map(|source| self.physical_disk(source))
      .any(|disk| disk == target)
  }

  /// The whole-disk device name (`nvme0n1`, `sda`) under `path`. Partitions
  /// resolve to their disk and device-mapper volumes (LUKS, LVM) to the disk
  /// below them.
  pub fn physical_disk(&self, path: &Path) -> Option<String> {
    let mount: &Mount = self.mounts.mount_of(path)?;
    let device = fs::canonicalize(&mount.source).ok()?;
    let name = device.file_name()?.to_string_lossy().into_owned();
    self.disk_of(&name, 0)
  }

  fn disk_of(&self, name: &str, depth: usize) -> Option<String> {
    // Stacks of device-mapper volumes are shallow; the limit only guards
    // against a cycle in a broken sysfs.
    const MAX_DEPTH: usize = 8;
    if depth > MAX_DEPTH {
      return None;
    }
    let node = fs::canonicalize(self.sys_class_block.join(name)).ok()?;
    let slave = fs::read_dir(node.join("slaves"))
      .ok()
      .and_then(|mut entries| entries.next())
      .and_then(Result::ok);
    if let Some(slave) = slave {
      return self.disk_of(&slave.file_name().to_string_lossy(), depth + 1);
    }
    if node.join("partition").exists() {
      let parent = node.parent()?;
      return Some(parent.file_name()?.to_string_lossy().into_owned());
    }
    Some(node.file_name()?.to_string_lossy().into_owned())
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::os::unix::fs::symlink;

  /// A fake `/dev`, `/dev/disk/by-uuid` and `/sys/class/block` with an NVMe
  /// disk (two partitions, the second under LUKS) and a USB disk.
  struct FakeSystem {
    root: tempfile::TempDir,
  }

  impl FakeSystem {
    fn new() -> Self {
      let root = tempfile::tempdir().expect("temporary directory");
      let base = root.path();
      for directory in [
        "dev/mapper",
        "by-uuid",
        "class",
        "devices/nvme0n1/nvme0n1p1",
        "devices/nvme0n1/nvme0n1p2",
        "devices/sdb/sdb1",
        "devices/dm-0/slaves",
        "mnt/usb",
        "home",
      ] {
        fs::create_dir_all(base.join(directory)).expect("directory");
      }
      for device in ["nvme0n1p1", "nvme0n1p2", "sdb1", "dm-0"] {
        fs::write(base.join("dev").join(device), "").expect("device");
      }
      symlink(base.join("dev/dm-0"), base.join("dev/mapper/root")).expect("link");
      for (name, path) in [
        ("nvme0n1p1", "devices/nvme0n1/nvme0n1p1"),
        ("nvme0n1p2", "devices/nvme0n1/nvme0n1p2"),
        ("sdb1", "devices/sdb/sdb1"),
        ("dm-0", "devices/dm-0"),
      ] {
        symlink(base.join(path), base.join("class").join(name)).expect("class link");
      }
      for partition in [
        "devices/nvme0n1/nvme0n1p1",
        "devices/nvme0n1/nvme0n1p2",
        "devices/sdb/sdb1",
      ] {
        fs::write(base.join(partition).join("partition"), "1").expect("partition");
      }
      symlink(
        base.join("devices/nvme0n1/nvme0n1p2"),
        base.join("devices/dm-0/slaves/nvme0n1p2"),
      )
      .expect("slave");
      symlink(base.join("dev/dm-0"), base.join("by-uuid/ROOT-UUID")).expect("uuid");
      symlink(base.join("dev/sdb1"), base.join("by-uuid/USB-UUID")).expect("uuid");
      Self { root }
    }

    fn path(&self, relative: &str) -> PathBuf {
      self.root.path().join(relative)
    }

    /// The probe with `/` on the LUKS volume and, when `usb` is true, the USB
    /// disk mounted on `mnt/usb`.
    fn probe(&self, usb: bool) -> SystemProbe {
      let base = self.root.path().display().to_string();
      let mut table = format!("1 0 254:0 / {base} rw - ext4 {base}/dev/mapper/root rw\n");
      if usb {
        table.push_str(&format!(
          "2 1 8:17 / {base}/mnt/usb rw - ext4 {base}/dev/sdb1 rw\n"
        ));
      }
      SystemProbe::new(
        MountTable::parse(&table),
        self.path("by-uuid"),
        self.path("class"),
      )
    }
  }

  #[test]
  fn repository_locations_for_restic() {
    let local = Destination::Local {
      path: "/mnt/usb/backup".into(),
      filesystem_uuid: None,
    };
    assert_eq!(local.repository(), "/mnt/usb/backup");
    let sftp = Destination::Sftp {
      user: Some("me".into()),
      host: "nas.local".into(),
      port: None,
      path: "/srv/backup".into(),
    };
    assert_eq!(sftp.repository(), "sftp:me@nas.local:/srv/backup");
    let with_port = Destination::Sftp {
      user: None,
      host: "nas".into(),
      port: Some(2222),
      path: "/srv/backup".into(),
    };
    assert_eq!(with_port.repository(), "sftp://nas:2222//srv/backup");
    assert_eq!(with_port.restic_options().len(), 2);
  }

  #[test]
  fn parses_typed_sftp_destinations() {
    assert_eq!(
      Destination::parse_sftp("me@nas.local:/srv/backup"),
      Ok(Destination::Sftp {
        user: Some("me".into()),
        host: "nas.local".into(),
        port: None,
        path: "/srv/backup".into(),
      })
    );
    assert_eq!(
      Destination::parse_sftp("sftp:nas:2222:/srv/backup"),
      Ok(Destination::Sftp {
        user: None,
        host: "nas".into(),
        port: Some(2222),
        path: "/srv/backup".into(),
      })
    );
    assert_eq!(
      Destination::parse_sftp("nas"),
      Err(DestinationProblem::InvalidRemotePath)
    );
    assert_eq!(
      Destination::parse_sftp("-x@nas:/a"),
      Err(DestinationProblem::InvalidUser)
    );
  }

  #[test]
  fn rejects_values_that_could_become_ssh_options() {
    let host = |host: &str| Destination::Sftp {
      user: None,
      host: host.into(),
      port: None,
      path: "backup".into(),
    };
    assert_eq!(
      host("-oProxyCommand=x").validate(),
      Err(DestinationProblem::InvalidHost)
    );
    assert_eq!(
      host("nas local").validate(),
      Err(DestinationProblem::InvalidHost)
    );
    assert!(host("192.168.0.10").validate().is_ok());
    let relative = Destination::Local {
      path: "backup".into(),
      filesystem_uuid: None,
    };
    assert_eq!(relative.validate(), Err(DestinationProblem::RelativePath));
  }

  #[test]
  fn a_disconnected_disk_is_offline() {
    let system = FakeSystem::new();
    let destination = system
      .probe(true)
      .local_destination(system.path("mnt/usb/argvus"));
    let Destination::Local {
      filesystem_uuid, ..
    } = &destination
    else {
      panic!("local destination expected");
    };
    assert_eq!(filesystem_uuid.as_deref(), Some("USB-UUID"));
    assert_eq!(system.probe(true).check_online(&destination), Ok(()));
    assert!(matches!(
      system.probe(false).check_online(&destination),
      Err(DestinationProblem::Offline { .. })
    ));
  }

  #[test]
  fn an_empty_media_mount_point_is_offline() {
    let destination = Destination::Local {
      path: "/run/media/u/Disk/argvus".into(),
      filesystem_uuid: None,
    };
    let probe =
      |table: &str| SystemProbe::new(MountTable::parse(table), PathBuf::new(), PathBuf::new());
    let root_only = probe("1 0 259:2 / / rw - ext4 /dev/nvme0n1p2 rw\n");
    assert!(matches!(
      root_only.check_online(&destination),
      Err(DestinationProblem::Offline { .. })
    ));
    let mounted = probe(
      "1 0 259:2 / / rw - ext4 /dev/nvme0n1p2 rw\n2 1 8:17 / /run/media/u/Disk rw - ext4 /dev/sdb1 rw\n",
    );
    assert_eq!(mounted.check_online(&destination), Ok(()));
    let internal = Destination::Local {
      path: "/srv/backup".into(),
      filesystem_uuid: None,
    };
    assert_eq!(root_only.check_online(&internal), Ok(()));
  }

  #[test]
  fn detects_the_same_physical_disk_through_luks() {
    let system = FakeSystem::new();
    let probe = system.probe(true);
    assert_eq!(
      probe.physical_disk(&system.path("home")).as_deref(),
      Some("nvme0n1")
    );
    let same = probe.local_destination(system.path("home/backup"));
    let external = probe.local_destination(system.path("mnt/usb/backup"));
    let sources = [system.path("home")];
    assert!(probe.shares_disk(&sources, &same));
    assert!(!probe.shares_disk(&sources, &external));
  }

  #[test]
  fn a_destination_that_is_or_holds_a_source_is_found() {
    let local = |path: &str| Destination::Local {
      path: path.into(),
      filesystem_uuid: None,
    };
    let sources = [
      PathBuf::from("/home/u/Documents"),
      PathBuf::from("/srv/data"),
    ];
    assert_eq!(
      local("/home/u").holds_source(&sources),
      Some(Path::new("/home/u/Documents")),
      "a parent of a source"
    );
    assert_eq!(
      local("/srv/data").holds_source(&sources),
      Some(Path::new("/srv/data")),
      "the source itself"
    );
    assert_eq!(
      local("/home/u/Documents/backup").holds_source(&sources),
      None,
      "inside a source: excluded from the backup instead"
    );
    assert_eq!(
      local("/home/u/Doc").holds_source(&sources),
      None,
      "whole components only"
    );
    let sftp = Destination::Sftp {
      user: None,
      host: "nas".into(),
      port: None,
      path: "/".into(),
    };
    assert_eq!(sftp.holds_source(&sources), None);
  }

  #[test]
  fn a_link_to_a_source_is_the_same_folder() {
    let root = tempfile::tempdir().expect("temporary directory");
    let source = root.path().join("data");
    fs::create_dir(&source).expect("source");
    let link = root.path().join("alias");
    symlink(&source, &link).expect("link");
    let destination = Destination::Local {
      path: link,
      filesystem_uuid: None,
    };
    assert!(destination.holds_source(&[source]).is_some());
    assert_eq!(
      resolved(&root.path().join("alias/new/folder")),
      resolved(root.path()).join("data/new/folder"),
      "a folder still to be created"
    );
  }

  #[test]
  fn destinations_round_trip_through_toml() {
    let destination = Destination::Sftp {
      user: Some("me".into()),
      host: "nas".into(),
      port: Some(22),
      path: "backup".into(),
    };
    let text = toml::to_string(&destination).expect("serialize");
    assert_eq!(
      toml::from_str::<Destination>(&text).expect("parse"),
      destination
    );
  }
}
