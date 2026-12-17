//! End to end with the real restic: create a repository, back up, browse,
//! restore everything and one file, and compare the bytes.
//!
//! Everything lives in a temporary folder: the sources, the repository, the
//! restores, the configuration and the history. The password stays in memory.
//! The test is skipped, with a message, when restic is not installed.

use argvus_backup_core::destination::{Destination, SystemProbe};
use argvus_backup_core::engine::{BackupOptions, RestoreTarget};
use argvus_backup_core::history::Outcome;
use argvus_backup_core::job::CancelToken;
use argvus_backup_core::mounts::MountTable;
use argvus_backup_core::paths::Paths;
use argvus_backup_core::preset::{Preset, Retention, Source};
use argvus_backup_core::process::SystemRunner;
use argvus_backup_core::secret::{MemorySecrets, Password};
use argvus_backup_core::texts::Texts;
use argvus_backup_core::{Engine, Error};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn find_restic() -> Option<PathBuf> {
  std::env::var_os("PATH").and_then(|path| {
    std::env::split_paths(&path)
      .map(|directory| directory.join("restic"))
      .find(|candidate| candidate.is_file())
  })
}

/// Every regular file under `root`, relative, with its bytes.
fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
  let mut files: Vec<(PathBuf, Vec<u8>)> = walkdir_files(root)
    .into_iter()
    .map(|path| {
      let bytes = std::fs::read(&path).expect("read");
      (
        path.strip_prefix(root).expect("inside").to_path_buf(),
        bytes,
      )
    })
    .collect();
  files.sort();
  files
}

fn walkdir_files(root: &Path) -> Vec<PathBuf> {
  let mut found = Vec::new();
  let mut pending = vec![root.to_path_buf()];
  while let Some(directory) = pending.pop() {
    for entry in std::fs::read_dir(&directory).expect("list") {
      let entry = entry.expect("entry");
      let kind = entry.file_type().expect("type");
      if kind.is_dir() {
        pending.push(entry.path());
      } else if kind.is_file() {
        found.push(entry.path());
      }
    }
  }
  found
}

#[test]
fn backup_and_restore_with_real_restic() {
  let Some(restic) = find_restic() else {
    eprintln!("SKIPPED: restic is not installed (sudo pacman -S restic)");
    return;
  };
  let root = tempfile::tempdir().expect("temporary directory");
  let paths = Paths::sandbox(root.path());
  let documents = paths.home().join("Documents");
  std::fs::create_dir_all(documents.join("nested/deeper")).expect("sources");
  std::fs::create_dir_all(documents.join("node_modules")).expect("excluded");
  std::fs::write(documents.join("a.txt"), "first file\n").expect("file");
  std::fs::write(
    documents.join("nested/b.bin"),
    (0..=255_u8).cycle().take(300_000).collect::<Vec<_>>(),
  )
  .expect("file");
  std::fs::write(documents.join("nested/deeper/ação ü.txt"), "unicode name\n").expect("file");
  std::fs::write(documents.join("node_modules/skip.js"), "excluded\n").expect("file");
  std::fs::write(documents.join("image.iso"), "excluded by pattern\n").expect("file");

  let repository = root.path().join("repository");
  let mut preset = Preset::new("Real");
  preset.include = vec![Source::Path("~/Documents".into())];
  preset.exclude = vec![argvus_backup_core::exclude::Pattern::new("*.iso").expect("pattern")];
  preset.destination = Some(Destination::Local {
    path: repository.clone(),
    filesystem_uuid: None,
  });
  preset.retention = Retention {
    enabled: true,
    keep_daily: 1,
    keep_weekly: 0,
    keep_monthly: 0,
  };

  let engine = Engine::with_parts(
    paths.clone(),
    Texts::for_locale("en-US"),
    Arc::new(SystemRunner),
    Arc::new(MemorySecrets::default()),
    Arc::new(|| SystemProbe::new(MountTable::default(), PathBuf::new(), PathBuf::new())),
    restic,
  );
  let cancel = CancelToken::default();

  // Before init, the repository does not exist.
  assert!(matches!(
    engine.connect_repository(&preset, &Password::new("x")),
    Err(Error::RepositoryMissing(_))
  ));
  engine
    .create_repository(&preset, &Password::new("a long test passphrase"), true)
    .expect("init");
  assert!(repository.join("config").is_file());

  let mut steps = 0;
  let first = engine
    .run_backup(&preset, BackupOptions::default(), &cancel, &mut |_| {
      steps += 1
    })
    .expect("first backup");
  assert_eq!(first.outcome, Outcome::Success, "{:?}", first.errors);
  assert!(first.full);
  std::fs::write(documents.join("a.txt"), "changed\n").expect("change");
  let second = engine
    .run_backup(&preset, BackupOptions::default(), &cancel, &mut |_| {})
    .expect("second backup");
  assert!(!second.full, "the second backup is incremental");

  let snapshots = engine.snapshots(&preset).expect("snapshots");
  assert_eq!(snapshots.len(), 2);
  let older = snapshots[1].id.clone();

  let listed = engine
    .list_snapshot(&preset, &older, &documents.display().to_string())
    .expect("ls");
  let names: Vec<&str> = listed.iter().map(|node| node.name.as_str()).collect();
  assert_eq!(
    names,
    ["nested", "a.txt"],
    "folders first, exclusions absent"
  );

  // Everything, from the first snapshot, into a new folder.
  let full_target = root.path().join("restore-all");
  engine
    .restore(
      &preset,
      &older,
      &[],
      &RestoreTarget::NewFolder(full_target.clone()),
      &cancel,
      &mut |_| {},
    )
    .expect("restore");
  let restored_documents = full_target.join(documents.strip_prefix("/").expect("absolute"));
  let mut expected = tree(&documents);
  expected.retain(|(path, _)| !path.starts_with("node_modules") && path != Path::new("image.iso"));
  let a_txt = expected
    .iter_mut()
    .find(|(path, _)| path == Path::new("a.txt"))
    .expect("a.txt");
  a_txt.1 = b"first file\n".to_vec();
  assert_eq!(tree(&restored_documents), expected);

  // One file, from the newest snapshot.
  let one_target = root.path().join("restore-one");
  let wanted = documents.join("nested/deeper/ação ü.txt");
  engine
    .restore(
      &preset,
      &snapshots[0].id,
      &[wanted.display().to_string()],
      &RestoreTarget::NewFolder(one_target.clone()),
      &cancel,
      &mut |_| {},
    )
    .expect("restore one");
  let restored = tree(&one_target);
  assert_eq!(restored.len(), 1);
  assert_eq!(restored[0].1, b"unicode name\n");

  // Retention: keeping one daily snapshot removes the older one of today.
  let plan = engine.forget_preview(&preset).expect("preview");
  assert_eq!(plan.keep.len(), 1);
  assert_eq!(plan.remove.len(), 1);
  assert_eq!(
    engine.snapshots(&preset).expect("unchanged").len(),
    2,
    "a preview removes nothing"
  );
  engine.forget(&preset, &cancel).expect("forget");
  assert_eq!(engine.snapshots(&preset).expect("after").len(), 1);

  engine.verify(&preset, &cancel).expect("check");
}
