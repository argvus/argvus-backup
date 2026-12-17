//! restic commands and their JSON output.
//!
//! Every command gets the repository with `-r` and the password in
//! `RESTIC_PASSWORD`; the variables that could override either are removed.
//! Long commands (`backup`, `restore`) print one JSON object per line, which
//! becomes [`Progress`]; the others print one JSON document.
//!
//! Exit codes (restic 0.17 and later): 0 success, 1 fatal error, 3 snapshot
//! created but some files could not be read, 10 no repository, 11 the
//! repository is locked, 12 wrong password, 130 interrupted.

use crate::job::CancelToken;
use crate::process::{CommandSpec, EnvValue, Exit, RESTIC_OVERRIDES, Runner};
use crate::secret::Password;
use crate::{Error, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

/// Tag added to every snapshot made by ARGVUS Backup.
pub const APPLICATION_TAG: &str = "argvus-backup";

const EXIT_INCOMPLETE: i32 = 3;
const EXIT_NO_REPOSITORY: i32 = 10;
const EXIT_LOCKED: i32 = 11;
const EXIT_WRONG_PASSWORD: i32 = 12;
const EXIT_INTERRUPTED: i32 = 130;

/// A repository and how to open it.
#[derive(Debug, Clone)]
pub struct Repository {
  /// The `-r` value: a folder or `sftp:host:path`.
  pub location: String,
  /// Extra options, such as the SFTP ssh arguments.
  pub options: Vec<OsString>,
  pub password: Password,
}

/// The restic program and the runner that starts it.
pub struct Restic<'a> {
  runner: &'a dyn Runner,
  program: &'a Path,
}

/// Progress of a backup or a restore.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
  /// 0.0 to 1.0.
  pub fraction: f64,
  pub files_done: u64,
  pub total_files: u64,
  pub bytes_done: u64,
  pub total_bytes: u64,
  pub current: Option<String>,
}

/// The end of a backup.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupSummary {
  pub snapshot_id: Option<String>,
  pub files_new: u64,
  pub files_changed: u64,
  pub files_unmodified: u64,
  pub data_added: u64,
  pub total_files_processed: u64,
  pub total_bytes_processed: u64,
  /// Files restic could not read: a snapshot with errors is incomplete.
  pub errors: Vec<String>,
  pub incomplete: bool,
}

/// One snapshot of `restic snapshots`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
  pub id: String,
  pub short_id: String,
  pub time: DateTime<Utc>,
  #[serde(default)]
  pub paths: Vec<String>,
  #[serde(default)]
  pub tags: Vec<String>,
  #[serde(default)]
  pub hostname: String,
  #[serde(default)]
  pub summary: Option<SnapshotSummary>,
}

/// The size information restic 0.17 records in each snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotSummary {
  #[serde(default)]
  pub data_added: u64,
  #[serde(default)]
  pub total_files_processed: u64,
  #[serde(default)]
  pub total_bytes_processed: u64,
}

/// An entry of `restic ls`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
  pub name: String,
  #[serde(rename = "type")]
  pub kind: String,
  pub path: String,
  #[serde(default)]
  pub size: u64,
  #[serde(default)]
  pub mtime: Option<DateTime<Utc>>,
}

impl Node {
  pub fn is_dir(&self) -> bool {
    self.kind == "dir"
  }
}

/// What `restic forget --dry-run` would keep and remove.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForgetPlan {
  pub keep: Vec<Snapshot>,
  pub remove: Vec<Snapshot>,
}

/// The end of a restore.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoreSummary {
  pub files_restored: u64,
  pub bytes_restored: u64,
  pub errors: Vec<String>,
}

/// Retention rules passed to `forget`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keep {
  pub daily: u32,
  pub weekly: u32,
  pub monthly: u32,
}

impl<'a> Restic<'a> {
  pub fn new(runner: &'a dyn Runner, program: &'a Path) -> Self {
    Self { runner, program }
  }

  /// The command for `repository` with the global options in place.
  fn command(&self, repository: &Repository) -> CommandSpec {
    let mut spec = CommandSpec::new(self.program.as_os_str())
      .arg("-r")
      .arg(&repository.location)
      .args(repository.options.iter().cloned());
    spec.env_remove = RESTIC_OVERRIDES.iter().map(OsString::from).collect();
    spec.env.push((
      "RESTIC_PASSWORD".into(),
      EnvValue::new(repository.password.expose()),
    ));
    spec
  }

  /// `restic version`, to tell whether restic is installed.
  pub fn version(&self) -> Result<String> {
    let spec = CommandSpec::new(self.program.as_os_str()).arg("version");
    let output = crate::process::run_to_end(self.runner, &spec)
      .map_err(|error| Error::ResticMissing(error.to_string()))?;
    if !output.exit.success() {
      return Err(Error::ResticMissing(output.stderr.trim().to_owned()));
    }
    Ok(output.stdout.trim().to_owned())
  }

  /// Creates the repository. The caller has confirmed that the user knows a
  /// lost password means lost backups.
  pub fn init(&self, repository: &Repository) -> Result<()> {
    let spec = self.command(repository).arg("init");
    self.run(repository, &spec, &CancelToken::default())?;
    Ok(())
  }

  /// Whether the repository exists and opens with the password.
  pub fn exists(&self, repository: &Repository) -> Result<bool> {
    let spec = self.command(repository).args(["cat", "config"]);
    match self.run(repository, &spec, &CancelToken::default()) {
      Ok(_) => Ok(true),
      Err(Error::RepositoryMissing(_)) => Ok(false),
      Err(error) => Err(error),
    }
  }

  /// Runs a backup, reporting progress. A cancelled backup leaves no snapshot.
  pub fn backup(
    &self,
    repository: &Repository,
    request: &BackupRequest<'_>,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
  ) -> Result<BackupSummary> {
    let mut spec = self
      .command(repository)
      .args(["backup", "--json", "--tag", APPLICATION_TAG, "--tag"])
      .arg(request.tag);
    if request.dry_run {
      spec = spec.arg("--dry-run");
    }
    // The `--exclude=value` form keeps a pattern that starts with `-` a value.
    for pattern in request.excludes {
      spec = spec.arg(format!("--exclude={pattern}"));
    }
    spec = spec
      .arg("--")
      .args(request.sources.iter().map(|source| source.as_os_str()));

    let mut summary = BackupSummary::default();
    let outcome = self.stream(&spec, cancel, &mut |line| match parse_backup_line(line) {
      Some(BackupLine::Status(progress)) => on_progress(progress),
      Some(BackupLine::Error(message)) => summary.errors.push(message),
      Some(BackupLine::Summary(end)) => {
        let errors = std::mem::take(&mut summary.errors);
        summary = end;
        summary.errors = errors;
      }
      None => {}
    })?;
    match outcome.exit.code() {
      0 => Ok(summary),
      EXIT_INCOMPLETE => {
        summary.incomplete = true;
        if summary.errors.is_empty() {
          summary.errors.push(outcome.stderr.trim().to_owned());
        }
        Ok(summary)
      }
      _ => Err(exit_error(
        &repository.location,
        outcome.exit,
        &outcome.stderr,
      )),
    }
  }

  /// The snapshots with `tag`, oldest first (`None` for all of them).
  pub fn snapshots(&self, repository: &Repository, tag: Option<&str>) -> Result<Vec<Snapshot>> {
    let mut spec = self.command(repository).args(["snapshots", "--json"]);
    if let Some(tag) = tag {
      spec = spec.args(["--tag", tag]);
    }
    let stdout = self.run(repository, &spec, &CancelToken::default())?;
    let mut snapshots: Vec<Snapshot> = serde_json::from_str(stdout.trim())
      .map_err(|error| Error::ResticOutput(error.to_string()))?;
    snapshots.sort_by_key(|snapshot| snapshot.time);
    Ok(snapshots)
  }

  /// The entries directly inside `folder` of a snapshot.
  pub fn list(&self, repository: &Repository, snapshot: &str, folder: &str) -> Result<Vec<Node>> {
    let spec = self
      .command(repository)
      .args(["ls", "--json", snapshot, "--", folder]);
    let stdout = self.run(repository, &spec, &CancelToken::default())?;
    let mut nodes: Vec<Node> = stdout
      .lines()
      .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
      .filter(|value| {
        let kind = value
          .get("struct_type")
          .or_else(|| value.get("message_type"))
          .and_then(serde_json::Value::as_str);
        kind == Some("node")
      })
      .filter_map(|value| serde_json::from_value::<Node>(value).ok())
      // Only the direct children: some restic versions also print the folder
      // itself and its parents.
      .filter(|node| Path::new(&node.path).parent() == Some(Path::new(folder)))
      .collect();
    nodes.sort_by(|left, right| {
      right
        .is_dir()
        .cmp(&left.is_dir())
        .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    Ok(nodes)
  }

  /// Restores `include` (or everything) of a snapshot into `target`.
  pub fn restore(
    &self,
    repository: &Repository,
    request: &RestoreRequest<'_>,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
  ) -> Result<RestoreSummary> {
    let mut spec = self
      .command(repository)
      .args(["restore", "--json", "--target"])
      .arg(request.target.as_os_str());
    for path in request.include {
      spec = spec.arg(format!("--include={path}"));
    }
    spec = spec.arg("--").arg(request.snapshot);
    let mut summary = RestoreSummary::default();
    let outcome = self.stream(&spec, cancel, &mut |line| match parse_restore_line(line) {
      Some(RestoreLine::Status(progress)) => on_progress(progress),
      Some(RestoreLine::Error(message)) => summary.errors.push(message),
      Some(RestoreLine::Summary { files, bytes }) => {
        summary.files_restored = files;
        summary.bytes_restored = bytes;
      }
      None => {}
    })?;
    if outcome.exit.success() {
      Ok(summary)
    } else {
      Err(exit_error(
        &repository.location,
        outcome.exit,
        &outcome.stderr,
      ))
    }
  }

  /// `restic check`: reads the repository structure.
  pub fn check(&self, repository: &Repository, cancel: &CancelToken) -> Result<()> {
    let spec = self.command(repository).arg("check");
    self.run(repository, &spec, cancel)?;
    Ok(())
  }

  /// What `forget` would keep and remove for `tag`, without removing anything.
  pub fn forget_preview(
    &self,
    repository: &Repository,
    tag: &str,
    keep: Keep,
  ) -> Result<ForgetPlan> {
    let spec = self.forget_command(repository, tag, keep).arg("--dry-run");
    let stdout = self.run(repository, &spec, &CancelToken::default())?;
    parse_forget(&stdout)
  }

  /// Removes the snapshots outside the retention and prunes the data only
  /// they used. Called only after the user saw [`Self::forget_preview`], or
  /// from a schedule the user turned on.
  pub fn forget_and_prune(
    &self,
    repository: &Repository,
    tag: &str,
    keep: Keep,
    cancel: &CancelToken,
  ) -> Result<ForgetPlan> {
    let spec = self.forget_command(repository, tag, keep).arg("--prune");
    let stdout = self.run(repository, &spec, cancel)?;
    // With --prune, prune's text report follows the JSON; the parser reads the
    // first JSON value only. The removal already happened, so an unreadable
    // report is logged instead of failing the run.
    Ok(parse_forget(&stdout).unwrap_or_else(|error| {
      log::warn!("cannot read the forget report: {error}");
      ForgetPlan::default()
    }))
  }

  fn forget_command(&self, repository: &Repository, tag: &str, keep: Keep) -> CommandSpec {
    self
      .command(repository)
      .args(["forget", "--json", "--tag", tag])
      .args(["--keep-daily", &keep.daily.to_string()])
      .args(["--keep-weekly", &keep.weekly.to_string()])
      .args(["--keep-monthly", &keep.monthly.to_string()])
  }

  /// Size of the repository on its storage, in bytes.
  pub fn repository_size(&self, repository: &Repository) -> Result<u64> {
    let spec = self
      .command(repository)
      .args(["stats", "--json", "--mode", "raw-data"]);
    let stdout = self.run(repository, &spec, &CancelToken::default())?;
    let value: serde_json::Value = serde_json::from_str(stdout.trim())
      .map_err(|error| Error::ResticOutput(error.to_string()))?;
    Ok(
      value
        .get("total_size")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_default(),
    )
  }

  /// Runs a short command and returns its standard output.
  fn run(
    &self,
    repository: &Repository,
    spec: &CommandSpec,
    cancel: &CancelToken,
  ) -> Result<String> {
    let mut stdout = String::new();
    let outcome = self.stream(spec, cancel, &mut |line| {
      stdout.push_str(line);
      stdout.push('\n');
    })?;
    if outcome.exit.success() {
      Ok(stdout)
    } else {
      Err(exit_error(
        &repository.location,
        outcome.exit,
        &outcome.stderr,
      ))
    }
  }

  /// Starts `spec`, hands each line of standard output to `on_line`, and
  /// waits. Cancelling sends SIGINT; restic then removes its lock and exits.
  fn stream(
    &self,
    spec: &CommandSpec,
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(&str),
  ) -> Result<Outcome> {
    log::debug!("starting {:?} {:?}", spec.program, spec.args_lossy());
    let mut process = self
      .runner
      .start(spec)
      .map_err(|error| Error::ResticMissing(error.to_string()))?;
    let _registration = cancel.register(process.interrupter());
    let stderr_reader = process.take_stderr().map(|mut stderr| {
      std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
      })
    });
    if let Some(stdout) = process.take_stdout() {
      for line in stdout.lines() {
        match line {
          Ok(line) => on_line(&line),
          Err(error) => {
            log::warn!("cannot read restic output: {error}");
            break;
          }
        }
      }
    }
    let exit = process
      .wait()
      .map_err(|error| Error::ResticMissing(error.to_string()))?;
    let stderr = stderr_reader
      .and_then(|reader| reader.join().ok())
      .unwrap_or_default();
    if cancel.is_cancelled() {
      return Err(Error::Cancelled);
    }
    Ok(Outcome { exit, stderr })
  }
}

/// What restic backs up.
#[derive(Debug, Clone)]
pub struct BackupRequest<'a> {
  pub sources: &'a [PathBuf],
  pub excludes: &'a [String],
  pub tag: &'a str,
  pub dry_run: bool,
}

/// What restic restores.
#[derive(Debug, Clone)]
pub struct RestoreRequest<'a> {
  pub snapshot: &'a str,
  pub target: &'a Path,
  /// Paths inside the snapshot; empty restores everything.
  pub include: &'a [String],
}

struct Outcome {
  exit: Exit,
  stderr: String,
}

/// The error for a failed restic run, from its exit code and, for restic
/// versions before 0.17, its message.
fn exit_error(location: &str, exit: Exit, stderr: &str) -> Error {
  let detail = last_lines(stderr);
  let lower = stderr.to_lowercase();
  match exit.code() {
    EXIT_NO_REPOSITORY => Error::RepositoryMissing(location.to_owned()),
    EXIT_LOCKED => Error::RepositoryBusy(location.to_owned()),
    EXIT_WRONG_PASSWORD => Error::WrongPassword,
    EXIT_INTERRUPTED => Error::Cancelled,
    _ if lower.contains("wrong password") => Error::WrongPassword,
    _ if lower.contains("repository does not exist")
      || lower.contains("is there a repository at the following location") =>
    {
      Error::RepositoryMissing(location.to_owned())
    }
    code => Error::Restic { code, detail },
  }
}

/// The end of restic's error output, which holds the reason.
fn last_lines(text: &str) -> String {
  let lines: Vec<&str> = text
    .lines()
    .filter(|line| !line.trim().is_empty())
    .collect();
  lines[lines.len().saturating_sub(3)..].join("\n")
}

enum BackupLine {
  Status(Progress),
  Error(String),
  Summary(BackupSummary),
}

fn parse_backup_line(line: &str) -> Option<BackupLine> {
  let value: serde_json::Value = serde_json::from_str(line).ok()?;
  match value.get("message_type")?.as_str()? {
    "status" => Some(BackupLine::Status(Progress {
      fraction: number(&value, "percent_done").clamp(0.0, 1.0),
      files_done: count(&value, "files_done"),
      total_files: count(&value, "total_files"),
      bytes_done: count(&value, "bytes_done"),
      total_bytes: count(&value, "total_bytes"),
      current: value
        .get("current_files")
        .and_then(serde_json::Value::as_array)
        .and_then(|files| files.first())
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned),
    })),
    "error" => Some(BackupLine::Error(error_message(&value))),
    "summary" => Some(BackupLine::Summary(BackupSummary {
      snapshot_id: value
        .get("snapshot_id")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned),
      files_new: count(&value, "files_new"),
      files_changed: count(&value, "files_changed"),
      files_unmodified: count(&value, "files_unmodified"),
      data_added: count(&value, "data_added"),
      total_files_processed: count(&value, "total_files_processed"),
      total_bytes_processed: count(&value, "total_bytes_processed"),
      errors: Vec::new(),
      incomplete: false,
    })),
    _ => None,
  }
}

enum RestoreLine {
  Status(Progress),
  Error(String),
  Summary { files: u64, bytes: u64 },
}

fn parse_restore_line(line: &str) -> Option<RestoreLine> {
  let value: serde_json::Value = serde_json::from_str(line).ok()?;
  match value.get("message_type")?.as_str()? {
    "status" => Some(RestoreLine::Status(Progress {
      fraction: number(&value, "percent_done").clamp(0.0, 1.0),
      files_done: count(&value, "files_restored"),
      total_files: count(&value, "total_files"),
      bytes_done: count(&value, "bytes_restored"),
      total_bytes: count(&value, "total_bytes"),
      current: None,
    })),
    "error" => Some(RestoreLine::Error(error_message(&value))),
    "summary" => Some(RestoreLine::Summary {
      files: count(&value, "files_restored"),
      bytes: count(&value, "bytes_restored"),
    }),
    _ => None,
  }
}

/// `item: message` of a JSON error line.
fn error_message(value: &serde_json::Value) -> String {
  let message = value
    .get("error")
    .and_then(|error| error.get("message").or(Some(error)))
    .and_then(serde_json::Value::as_str)
    .unwrap_or("unknown error");
  match value.get("item").and_then(serde_json::Value::as_str) {
    Some(item) if !item.is_empty() => format!("{item}: {message}"),
    _ => message.to_owned(),
  }
}

fn count(value: &serde_json::Value, key: &str) -> u64 {
  value
    .get(key)
    .and_then(serde_json::Value::as_u64)
    .unwrap_or_default()
}

fn number(value: &serde_json::Value, key: &str) -> f64 {
  value
    .get(key)
    .and_then(serde_json::Value::as_f64)
    .unwrap_or_default()
}

/// Parses `forget --json`: one group per host, paths and tags.
fn parse_forget(text: &str) -> Result<ForgetPlan> {
  #[derive(Deserialize)]
  struct Group {
    #[serde(default)]
    keep: Option<Vec<Snapshot>>,
    #[serde(default)]
    remove: Option<Vec<Snapshot>>,
  }
  let start = text.find('[').unwrap_or(0);
  let mut stream = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Vec<Group>>();
  let groups = match stream.next() {
    Some(Ok(groups)) => groups,
    Some(Err(error)) => return Err(Error::ResticOutput(error.to_string())),
    None => Vec::new(),
  };
  let mut plan = ForgetPlan::default();
  for group in groups {
    plan.keep.extend(group.keep.unwrap_or_default());
    plan.remove.extend(group.remove.unwrap_or_default());
  }
  plan.keep.sort_by_key(|snapshot| snapshot.time);
  plan.remove.sort_by_key(|snapshot| snapshot.time);
  Ok(plan)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::process::{FakeRunner, FakeScript};

  fn repository() -> Repository {
    Repository {
      location: "/mnt/backup/repo".into(),
      options: Vec::new(),
      password: Password::new("pw"),
    }
  }

  const BACKUP_OUTPUT: &str = r#"{"message_type":"status","percent_done":0.5,"total_files":4,"files_done":2,"total_bytes":400,"bytes_done":200,"current_files":["/home/u/a.txt"]}
{"message_type":"error","error":{"message":"open /home/u/secret: permission denied"},"during":"archival","item":"/home/u/secret"}
{"message_type":"summary","files_new":3,"files_changed":0,"files_unmodified":0,"data_added":1234,"total_files_processed":3,"total_bytes_processed":400,"snapshot_id":"abcdef1234"}
"#;

  #[test]
  fn backup_arguments_never_hold_the_password() {
    let runner = FakeRunner::new([FakeScript::ok(BACKUP_OUTPUT)]);
    let program = PathBuf::from("restic");
    let restic = Restic::new(&runner, &program);
    let sources = [PathBuf::from("/home/u")];
    let excludes = ["-weird".to_owned(), "/home/u/.cache".to_owned()];
    let request = BackupRequest {
      sources: &sources,
      excludes: &excludes,
      tag: "argvus-preset-home",
      dry_run: false,
    };
    let mut progress = Vec::new();
    let summary = restic
      .backup(
        &repository(),
        &request,
        &CancelToken::default(),
        &mut |step| progress.push(step),
      )
      .expect("backup");
    assert_eq!(summary.snapshot_id.as_deref(), Some("abcdef1234"));
    assert_eq!(summary.data_added, 1234);
    assert_eq!(summary.errors.len(), 1);
    assert!(!summary.incomplete);
    assert_eq!(progress.len(), 1);
    assert!((progress[0].fraction - 0.5).abs() < f64::EPSILON);

    let call = &runner.calls()[0];
    let arguments = call.args_lossy();
    assert_eq!(
      arguments,
      [
        "-r",
        "/mnt/backup/repo",
        "backup",
        "--json",
        "--tag",
        "argvus-backup",
        "--tag",
        "argvus-preset-home",
        "--exclude=-weird",
        "--exclude=/home/u/.cache",
        "--",
        "/home/u",
      ]
    );
    assert!(arguments.iter().all(|argument| !argument.contains("pw")));
    assert!(
      call
        .env
        .iter()
        .any(|(name, value)| name == "RESTIC_PASSWORD" && value.as_os_str() == "pw")
    );
    assert!(
      call
        .env_remove
        .iter()
        .any(|name| name == "RESTIC_PASSWORD_FILE")
    );
  }

  #[test]
  fn unreadable_files_make_an_incomplete_backup() {
    let runner = FakeRunner::new([FakeScript {
      stdout: BACKUP_OUTPUT.into(),
      code: 3,
      ..FakeScript::default()
    }]);
    let program = PathBuf::from("restic");
    let restic = Restic::new(&runner, &program);
    let request = BackupRequest {
      sources: &[],
      excludes: &[],
      tag: "t",
      dry_run: false,
    };
    let summary = restic
      .backup(
        &repository(),
        &request,
        &CancelToken::default(),
        &mut |_| {},
      )
      .expect("an incomplete snapshot is still a result");
    assert!(summary.incomplete);
    assert_eq!(
      summary.errors,
      ["/home/u/secret: open /home/u/secret: permission denied"]
    );
  }

  #[test]
  fn exit_codes_become_specific_errors() {
    let location = "/repo";
    assert!(matches!(
      exit_error(location, Exit::Code(10), ""),
      Error::RepositoryMissing(_)
    ));
    assert!(matches!(
      exit_error(location, Exit::Code(11), ""),
      Error::RepositoryBusy(_)
    ));
    assert!(matches!(
      exit_error(location, Exit::Code(12), ""),
      Error::WrongPassword
    ));
    assert!(matches!(
      exit_error(
        location,
        Exit::Code(1),
        "Fatal: wrong password or no key found\n"
      ),
      Error::WrongPassword
    ));
    assert!(matches!(
      exit_error(location, Exit::Code(1), "x\ny\nz\nFatal: boom\n"),
      Error::Restic { code: 1, ref detail } if detail == "y\nz\nFatal: boom"
    ));
  }

  #[test]
  fn parses_snapshots_and_nodes() {
    let runner = FakeRunner::new([
      FakeScript::ok(
        r#"[{"time":"2026-12-17T03:00:00.5+01:00","tree":"t","paths":["/home/u"],"hostname":"pc","tags":["argvus-backup"],"id":"bbbb","short_id":"bb"},
{"time":"2026-12-16T03:00:00Z","paths":["/home/u"],"hostname":"pc","id":"aaaa","short_id":"aa","summary":{"data_added":10}}]"#,
      ),
      FakeScript::ok(
        r#"{"time":"2026-12-17T03:00:00Z","id":"bbbb","short_id":"bb","struct_type":"snapshot"}
{"name":"u","type":"dir","path":"/home/u","struct_type":"node"}
{"name":"b.txt","type":"file","path":"/home/u/b.txt","size":5,"struct_type":"node"}
{"name":"Docs","type":"dir","path":"/home/u/Docs","message_type":"node"}
"#,
      ),
    ]);
    let program = PathBuf::from("restic");
    let restic = Restic::new(&runner, &program);
    let snapshots = restic
      .snapshots(&repository(), Some("argvus-preset-home"))
      .expect("snapshots");
    assert_eq!(snapshots[0].short_id, "aa", "oldest first");
    assert_eq!(
      snapshots[0]
        .summary
        .as_ref()
        .map(|summary| summary.data_added),
      Some(10)
    );
    let nodes = restic.list(&repository(), "bbbb", "/home/u").expect("ls");
    let names: Vec<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(
      names,
      ["Docs", "b.txt"],
      "folders first, the folder itself left out"
    );
  }

  #[test]
  fn parses_the_forget_plan() {
    let plan = parse_forget(
      r#"[{"tags":["t"],"host":"pc","paths":["/home/u"],
"keep":[{"time":"2026-12-17T03:00:00Z","id":"k","short_id":"k"}],
"remove":[{"time":"2026-11-01T03:00:00Z","id":"r","short_id":"r"}]}]"#,
    )
    .expect("plan");
    assert_eq!(plan.keep.len(), 1);
    assert_eq!(plan.remove[0].id, "r");
    assert_eq!(parse_forget("[]").expect("empty"), ForgetPlan::default());
  }

  #[test]
  fn cancelling_interrupts_restic() {
    let runner = std::sync::Arc::new(FakeRunner::new([FakeScript {
      stdout: "{\"message_type\":\"status\",\"percent_done\":0.1}\n".into(),
      wait_for_interrupt: true,
      ..FakeScript::default()
    }]));
    let cancel = CancelToken::default();
    let worker_cancel = cancel.clone();
    let worker_runner = std::sync::Arc::clone(&runner);
    let (started, ready) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
      let program = PathBuf::from("restic");
      let restic = Restic::new(worker_runner.as_ref(), &program);
      let request = BackupRequest {
        sources: &[],
        excludes: &[],
        tag: "t",
        dry_run: false,
      };
      restic.backup(&repository(), &request, &worker_cancel, &mut |_| {
        let _ = started.send(());
      })
    });
    ready.recv().expect("restic reported progress");
    cancel.cancel();
    let result = worker.join().expect("worker");
    assert!(matches!(result, Err(Error::Cancelled)));
  }
}
