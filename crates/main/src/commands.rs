//! The subcommands and the choice of interface.

use crate::{Command, interrupt};
use argvus_backup_core::config::{Config, Interface};
use argvus_backup_core::desktop;
use argvus_backup_core::engine::{BackupOptions, RepositoryState, RestoreTarget};
use argvus_backup_core::history::{Outcome, RunRecord};
use argvus_backup_core::job::{Job, Poll};
use argvus_backup_core::paths::Paths;
use argvus_backup_core::restic::Progress;
use argvus_backup_core::texts::Texts;
use argvus_backup_core::{Engine, Error, format};
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// Exit code of a backup that saved a snapshot but missed some files, the
/// same code restic uses.
const EXIT_INCOMPLETE: u8 = 3;
/// Exit code after Ctrl+C, as a shell reports SIGINT.
const EXIT_CANCELLED: u8 = 130;
/// How often the command line checks a running job and Ctrl+C.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

fn engine() -> Result<Engine, ExitCode> {
  let texts = Texts::load();
  match Paths::from_environment() {
    Ok(paths) => Ok(Engine::new(paths, texts)),
    Err(error) => Err(fail(&texts, &Error::from(error))),
  }
}

/// Window class of the TUI when it opens its own terminal window.
const TUI_WINDOW_CLASS: &str = "argvus-backup-tui";

fn has_display() -> bool {
  ["WAYLAND_DISPLAY", "DISPLAY"]
    .iter()
    .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// No flag given: the interface chosen in the ARGVUS Control Center, or in
/// `config.toml` without ARGVUS; the window when there is a display, the TUI
/// otherwise (SSH, text console). Like the other ARGVUS applications, the
/// floating window mode of ARGVUS opens the window instead of the TUI.
pub fn default_interface() -> ExitCode {
  let engine = match engine() {
    Ok(engine) => engine,
    Err(code) => return code,
  };
  let config = Config::load_with_desktop(&engine.paths().config_file());
  let interface = match config.interface {
    Interface::Tui if config.shares_interface() && !desktop::allows_terminal_applications() => {
      Interface::Gui
    }
    interface => interface,
  };
  match interface {
    Interface::Gui if has_display() => gui_with(engine),
    Interface::Gui | Interface::Tui => tui(),
  }
}

pub fn gui() -> ExitCode {
  match engine() {
    Ok(engine) => gui_with(engine),
    Err(code) => code,
  }
}

fn gui_with(engine: Engine) -> ExitCode {
  // One window: an open one is focused, and Hyprland switches to its workspace.
  if argvus_single_instance::focus_existing(argvus_single_instance::Target::Class(
    argvus_backup_core::APPLICATION_ID,
  )) {
    return ExitCode::SUCCESS;
  }
  argvus_backup_gtk::run(engine)
}

pub fn quick() -> ExitCode {
  match engine() {
    Ok(engine) => argvus_backup_gtk::run_quick(engine),
    Err(code) => code,
  }
}

pub fn tui() -> ExitCode {
  let texts = Texts::load();
  if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
    let engine = match engine() {
      Ok(engine) => engine,
      Err(code) => return code,
    };
    let config = Config::load_with_desktop(&engine.paths().config_file());
    let app = argvus_backup_tui::App::new(engine, config);
    return match argvus_backup_tui::run(app) {
      Ok(()) => ExitCode::SUCCESS,
      Err(error) => fail_text(&texts.tr("error.terminal"), &error.to_string()),
    };
  }
  // Started from a menu or a key binding: open a terminal window through the
  // ARGVUS terminal wrapper, which picks the configured terminal backend.
  let Ok(executable) = std::env::current_exe() else {
    return fail_text(&texts.tr("error.tui_needs_terminal"), "");
  };
  // One terminal window: an open one is focused instead of starting another.
  let mut command = std::process::Command::new("argvus");
  command
    .args([
      "tui-terminal",
      "--class",
      TUI_WINDOW_CLASS,
      "--title",
      "ARGVUS Backup",
      "--profile",
      "tui-app",
      "--",
    ])
    .arg(executable)
    .arg("--tui");
  match argvus_single_instance::spawn_once(
    "backup-tui",
    argvus_single_instance::Target::Class(TUI_WINDOW_CLASS),
    &mut command,
  ) {
    Ok(argvus_single_instance::Spawned::Started(Some(status))) if !status.success() => {
      ExitCode::FAILURE
    }
    Ok(_) => ExitCode::SUCCESS,
    Err(error) => fail_text(&texts.tr("error.tui_needs_terminal"), &error.to_string()),
  }
}

pub fn run(command: Command) -> ExitCode {
  match command {
    Command::Quick => quick(),
    Command::Presets { json } => presets(json),
    Command::Run {
      preset,
      dry_run,
      scheduled,
    } => backup(&preset, BackupOptions { dry_run, scheduled }),
    Command::Snapshots { preset, json } => snapshots(&preset, json),
    Command::Restore {
      snapshot,
      target,
      preset,
      include,
      yes,
    } => restore(&snapshot, &target, preset.as_deref(), &include, yes),
    Command::Status { json, notify } => status(json, notify),
  }
}

fn presets(json: bool) -> ExitCode {
  let engine = match engine() {
    Ok(engine) => engine,
    Err(code) => return code,
  };
  let texts = engine.texts();
  let entries = match engine.list_presets() {
    Ok(entries) => entries,
    Err(error) => return fail(texts, &error),
  };
  if json {
    let list: Vec<serde_json::Value> = entries
      .iter()
      .map(|entry| {
        serde_json::json!({
          "id": entry.preset.id.as_str(),
          "name": entry.preset.name,
          "saved": entry.saved,
          "builtin": entry.builtin.is_some(),
          "include": entry.preset.include.iter().map(ToString::to_string).collect::<Vec<_>>(),
          "exclude": entry.preset.exclude.iter().map(ToString::to_string).collect::<Vec<_>>(),
          "destination": entry.preset.destination.as_ref().map(|destination| destination.label()),
          "scheduled": entry.preset.is_scheduled(),
          "on_calendar": entry.preset.schedule.as_ref().map(|schedule| schedule.on_calendar.clone()),
        })
      })
      .collect();
    return print_json(&serde_json::Value::Array(list));
  }
  for entry in &entries {
    let destination = entry.preset.destination.as_ref().map_or_else(
      || texts.tr("cli.no_destination"),
      |destination| destination.label(),
    );
    let schedule = match &entry.preset.schedule {
      Some(schedule) if schedule.enabled => schedule.on_calendar.clone(),
      _ => texts.tr("cli.not_scheduled"),
    };
    println!(
      "{:<16} {:<28} {:<36} {}",
      entry.preset.id, entry.preset.name, destination, schedule
    );
  }
  ExitCode::SUCCESS
}

fn backup(preset_name: &str, options: BackupOptions) -> ExitCode {
  let engine = match engine() {
    Ok(engine) => engine,
    Err(code) => return code,
  };
  let preset = match engine.find_preset(preset_name) {
    Ok(preset) => preset,
    Err(error) => return fail(engine.texts(), &error),
  };
  for warning in engine.destination_warnings(&preset) {
    eprintln!("{}", engine.texts().tr(warning_key(warning)));
  }
  interrupt::install();
  let worker = engine.clone();
  let job = Job::spawn(move |cancel, report| {
    if options.scheduled {
      worker.run_scheduled(&preset, cancel)
    } else {
      worker.run_backup(&preset, options, cancel, report)
    }
  });
  let result = follow(job, engine.texts());
  let texts = engine.texts();
  match result {
    Ok(record) => {
      print_record(texts, &record, options.dry_run);
      if record.outcome == Outcome::Incomplete {
        ExitCode::from(EXIT_INCOMPLETE)
      } else {
        ExitCode::SUCCESS
      }
    }
    Err(Error::Cancelled) => {
      eprintln!("{}", texts.tr("outcome.cancelled"));
      ExitCode::from(EXIT_CANCELLED)
    }
    Err(error) => fail(texts, &error),
  }
}

fn warning_key(warning: argvus_backup_core::engine::DestinationWarning) -> &'static str {
  match warning {
    argvus_backup_core::engine::DestinationWarning::SameDisk => "warning.same_disk",
  }
}

/// Waits for a job, drawing its progress on a terminal and cancelling it on
/// Ctrl+C.
fn follow<T: Send + 'static>(mut job: Job<T>, texts: &Texts) -> argvus_backup_core::Result<T> {
  let interactive = std::io::stderr().is_terminal();
  loop {
    if interrupt::requested() && !job.is_cancelled() {
      job.cancel();
    }
    match job.poll() {
      Poll::Running(Some(progress)) if interactive => draw_progress(texts, &progress),
      Poll::Running(_) => {}
      Poll::Finished(result) => {
        if interactive {
          eprint!("\r\x1b[2K");
        }
        return result;
      }
      Poll::Gone => return Err(Error::Cancelled),
    }
    std::thread::sleep(POLL_INTERVAL);
  }
}

fn draw_progress(texts: &Texts, progress: &Progress) {
  let line = texts.tr_args(
    "cli.progress",
    [
      ("percent", format!("{:.0}", progress.fraction * 100.0)),
      ("done", format::bytes(progress.bytes_done)),
      ("total", format::bytes(progress.total_bytes)),
      ("files", progress.files_done.to_string()),
    ],
  );
  eprint!("\r\x1b[2K{line}");
  let _ = std::io::stderr().flush();
}

fn print_record(texts: &Texts, record: &RunRecord, dry_run: bool) {
  let key = if dry_run {
    "cli.dry_run_done"
  } else {
    record.outcome.key()
  };
  println!("{}", texts.tr(key));
  println!(
    "{}",
    texts.tr_args(
      "cli.run_summary",
      [
        ("files", record.files.to_string()),
        ("size", format::bytes(record.bytes_processed)),
        ("added", format::bytes(record.bytes_added)),
        ("duration", format::duration_ms(record.duration_ms)),
      ],
    )
  );
  if let Some(snapshot) = &record.snapshot_id {
    println!(
      "{}",
      texts.tr_args("cli.snapshot", [("id", snapshot.clone())])
    );
  }
  for error in &record.errors {
    eprintln!("  {error}");
  }
}

fn snapshots(preset_name: &str, json: bool) -> ExitCode {
  let engine = match engine() {
    Ok(engine) => engine,
    Err(code) => return code,
  };
  let texts = engine.texts();
  let result = engine
    .find_preset(preset_name)
    .and_then(|preset| engine.snapshots(&preset));
  let snapshots = match result {
    Ok(snapshots) => snapshots,
    Err(error) => return fail(texts, &error),
  };
  if json {
    return match serde_json::to_value(&snapshots) {
      Ok(value) => print_json(&value),
      Err(error) => fail_text(&texts.tr("error.io"), &error.to_string()),
    };
  }
  if snapshots.is_empty() {
    println!("{}", texts.tr("cli.no_snapshots"));
  }
  for snapshot in &snapshots {
    let added = snapshot
      .summary
      .as_ref()
      .map(|summary| format::bytes(summary.data_added))
      .unwrap_or_default();
    println!(
      "{:<10} {:<24} {:>10}  {}",
      snapshot.short_id,
      format::moment(texts, snapshot.time),
      added,
      snapshot.paths.join(", ")
    );
  }
  ExitCode::SUCCESS
}

fn restore(
  snapshot_id: &str,
  target: &Path,
  preset_name: Option<&str>,
  include: &[String],
  yes: bool,
) -> ExitCode {
  let engine = match engine() {
    Ok(engine) => engine,
    Err(code) => return code,
  };
  let texts = engine.texts();
  let preset = match preset_name.map(|name| engine.find_preset(name)).transpose() {
    Ok(preset) => preset,
    Err(error) => return fail(texts, &error),
  };
  let (preset, snapshot) = match engine.find_snapshot(snapshot_id, preset.as_ref()) {
    Ok(found) => found,
    Err(error) => return fail(texts, &error),
  };
  let target = if target == Path::new("/") {
    if !yes && !confirm(texts, &texts.tr("restore.overwrite_question")) {
      eprintln!("{}", texts.tr("outcome.cancelled"));
      return ExitCode::from(EXIT_CANCELLED);
    }
    RestoreTarget::Original
  } else {
    RestoreTarget::NewFolder(absolute(target))
  };
  interrupt::install();
  let worker = engine.clone();
  let snapshot_id = snapshot.id.clone();
  let include = include.to_vec();
  let job_target = target.clone();
  let job = Job::spawn(move |cancel, report| {
    worker.restore(&preset, &snapshot_id, &include, &job_target, cancel, report)
  });
  match follow(job, texts) {
    Ok(record) => {
      let folder = match &target {
        RestoreTarget::NewFolder(folder) => folder.display().to_string(),
        RestoreTarget::Original => "/".to_owned(),
      };
      println!(
        "{}",
        texts.tr_args(
          "cli.restore_done",
          [("files", record.files.to_string()), ("folder", folder)]
        )
      );
      for error in &record.errors {
        eprintln!("  {error}");
      }
      if record.outcome == Outcome::Incomplete {
        ExitCode::from(EXIT_INCOMPLETE)
      } else {
        ExitCode::SUCCESS
      }
    }
    Err(Error::Cancelled) => {
      eprintln!("{}", texts.tr("outcome.cancelled"));
      ExitCode::from(EXIT_CANCELLED)
    }
    Err(error) => fail(texts, &error),
  }
}

/// `path` made absolute against the current folder.
fn absolute(path: &Path) -> PathBuf {
  if path.is_absolute() {
    return path.to_path_buf();
  }
  std::env::current_dir().map_or_else(|_| path.to_path_buf(), |current| current.join(path))
}

/// Asks a yes/no question on the terminal; anything but an explicit yes is no.
/// Asks a yes/no question on the terminal; no answer, or no terminal, is no.
/// `y` and `yes` always count, with the answers of the user's language
/// (`cli.yes_answers`, such as `s,sim`).
fn confirm(texts: &Texts, question: &str) -> bool {
  if !std::io::stdin().is_terminal() {
    return false;
  }
  eprint!("{question} ");
  let _ = std::io::stderr().flush();
  let mut answer = String::new();
  if std::io::stdin().lock().read_line(&mut answer).is_err() {
    return false;
  }
  let answer = answer.trim().to_lowercase();
  let translated = texts.tr("cli.yes_answers");
  ["y", "yes"].contains(&answer.as_str())
    || translated
      .split(',')
      .any(|word| !word.trim().is_empty() && word.trim().to_lowercase() == answer)
}

fn status(json: bool, notify: bool) -> ExitCode {
  let engine = match engine() {
    Ok(engine) => engine,
    Err(code) => return code,
  };
  let texts = engine.texts();
  if notify && let Err(error) = engine.notify_overdue() {
    return fail(texts, &error);
  }
  let statuses = match engine.status() {
    Ok(statuses) => statuses,
    Err(error) => return fail(texts, &error),
  };
  if json {
    let list: Vec<serde_json::Value> = statuses
      .iter()
      .map(|status| {
        let preset = &status.entry.preset;
        serde_json::json!({
          "id": preset.id.as_str(),
          "name": preset.name,
          "destination": preset.destination.as_ref().map(|destination| destination.label()),
          "repository": state_name(&engine.repository_state(preset)),
          "scheduled": preset.is_scheduled(),
          "last": status.last,
          "last_success": status.last_success,
          // Size of the files read by the last successful backup; a status
          // never walks the files itself.
          "estimated_bytes": status.last_success.as_ref().map(|record| record.bytes_processed),
          "next_run": status.next_run,
          "overdue": status.overdue,
        })
      })
      .collect();
    return print_json(&serde_json::Value::Array(list));
  }
  if statuses.is_empty() {
    println!("{}", texts.tr("cli.no_configured_presets"));
  }
  for status in &statuses {
    let preset = &status.entry.preset;
    println!("{}", preset.name);
    let destination = preset.destination.as_ref().map_or_else(
      || texts.tr("cli.no_destination"),
      |destination| destination.label(),
    );
    println!("  {}: {destination}", texts.tr("overview.destination"));
    let state = engine.repository_state(preset);
    println!(
      "  {}: {}",
      texts.tr("overview.repository"),
      texts.tr(state_key(&state))
    );
    let last = status.last.as_ref().map_or_else(
      || texts.tr("overview.never"),
      |record| {
        format!(
          "{} ({})",
          format::moment(texts, record.started),
          texts.tr(record.outcome.key())
        )
      },
    );
    println!("  {}: {last}", texts.tr("overview.last_backup"));
    let next = status.next_run.map_or_else(
      || texts.tr("overview.not_scheduled"),
      |time| format::moment(texts, time),
    );
    println!("  {}: {next}", texts.tr("overview.next_backup"));
    if status.overdue {
      println!("  {}", texts.tr("notify.overdue"));
    }
  }
  ExitCode::SUCCESS
}

fn state_name(state: &RepositoryState) -> &'static str {
  match state {
    RepositoryState::NoDestination => "no-destination",
    RepositoryState::Offline => "offline",
    RepositoryState::NoPassword => "no-password",
    RepositoryState::Ready => "ready",
  }
}

fn state_key(state: &RepositoryState) -> &'static str {
  match state {
    RepositoryState::NoDestination => "repository.no_destination",
    RepositoryState::Offline => "repository.offline",
    RepositoryState::NoPassword => "repository.no_password",
    RepositoryState::Ready => "repository.ready",
  }
}

fn print_json(value: &serde_json::Value) -> ExitCode {
  match serde_json::to_string_pretty(value) {
    Ok(text) => {
      println!("{text}");
      ExitCode::SUCCESS
    }
    Err(error) => fail_text("cannot write JSON", &error.to_string()),
  }
}

fn fail(texts: &Texts, error: &Error) -> ExitCode {
  fail_text(&texts.tr(error.message_key()), &error.to_string())
}

fn fail_text(message: &str, detail: &str) -> ExitCode {
  if detail.is_empty() {
    eprintln!("argvus-backup: {message}");
  } else {
    eprintln!("argvus-backup: {message}\n  {detail}");
  }
  ExitCode::FAILURE
}
