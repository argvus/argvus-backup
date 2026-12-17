//! The command line in a sandboxed HOME. No test reaches the keyring or a
//! real repository: restic is replaced by a missing program.

use assert_cmd::Command;
use std::path::Path;

fn command(root: &Path) -> Command {
  let mut command = Command::cargo_bin("argvus-backup").expect("binary");
  command
    .env("HOME", root.join("home"))
    .env("XDG_CONFIG_HOME", root.join("config"))
    .env("XDG_STATE_HOME", root.join("state"))
    .env("XDG_RUNTIME_DIR", root.join("runtime"))
    .env("ARGVUS_BACKUP_RESTIC", root.join("no-restic"))
    .env("LANG", "en_US.UTF-8")
    .env_remove("LC_ALL")
    .env_remove("LC_MESSAGES");
  command
}

#[test]
fn lists_the_builtin_presets_without_writing_anything() {
  let root = tempfile::tempdir().expect("temporary directory");
  let output = command(root.path())
    .args(["presets", "--json"])
    .output()
    .expect("run");
  assert!(output.status.success(), "{output:?}");
  let presets: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
  let ids: Vec<&str> = presets
    .as_array()
    .expect("array")
    .iter()
    .filter_map(|preset| preset["id"].as_str())
    .collect();
  assert_eq!(
    ids,
    ["home", "essentials", "settings", "development", "keys"]
  );
  assert!(!root.path().join("config").exists(), "nothing written");
  assert!(!root.path().join("state").exists(), "nothing written");
}

#[test]
fn a_preset_without_destination_is_a_clear_error() {
  let root = tempfile::tempdir().expect("temporary directory");
  std::fs::create_dir_all(root.path().join("home")).expect("home");
  let output = command(root.path())
    .args(["run", "home"])
    .output()
    .expect("run");
  assert!(!output.status.success());
  let stderr = String::from_utf8_lossy(&output.stderr);
  assert!(stderr.contains("Choose a destination"), "{stderr}");
}

#[test]
fn an_unknown_preset_is_reported() {
  let root = tempfile::tempdir().expect("temporary directory");
  let output = command(root.path())
    .args(["snapshots", "nothing-here"])
    .output()
    .expect("run");
  assert!(!output.status.success());
  assert!(String::from_utf8_lossy(&output.stderr).contains("no preset"));
}

#[test]
fn status_without_configured_presets() {
  let root = tempfile::tempdir().expect("temporary directory");
  let output = command(root.path())
    .args(["status", "--json"])
    .output()
    .expect("run");
  assert!(output.status.success(), "{output:?}");
  let status: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
  assert_eq!(status, serde_json::json!([]));
}

#[test]
fn a_saved_preset_is_found_by_name() {
  let root = tempfile::tempdir().expect("temporary directory");
  let presets = root.path().join("config/argvus/backup/presets");
  std::fs::create_dir_all(&presets).expect("presets");
  std::fs::write(
    presets.join("photos.toml"),
    "version = 1\nid = \"photos\"\nname = \"My photos\"\ninclude = [\"xdg:pictures\"]\n",
  )
  .expect("preset");
  let output = command(root.path())
    .args(["presets"])
    .output()
    .expect("run");
  let stdout = String::from_utf8_lossy(&output.stdout);
  assert!(stdout.contains("My photos"), "{stdout}");
}
