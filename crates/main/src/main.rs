//! `argvus-backup`: the window, the TUI and the command line of ARGVUS Backup.

mod commands;
mod interrupt;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
  name = "argvus-backup",
  version,
  about = "Backups of your files with restic, in a window or a terminal"
)]
struct Cli {
  /// Open the GTK window.
  #[arg(long, conflicts_with = "tui")]
  gui: bool,
  /// Open the terminal interface.
  #[arg(long)]
  tui: bool,
  #[command(subcommand)]
  command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
  /// Open the quick backup overlay: pick a preset, start and follow it.
  Quick,
  /// List the presets.
  Presets {
    /// Print the list as JSON.
    #[arg(long)]
    json: bool,
  },
  /// Back up a preset now.
  Run {
    /// Preset id or name.
    #[arg(value_name = "PRESET")]
    preset: String,
    /// Read everything and report, but store nothing.
    #[arg(long)]
    dry_run: bool,
    /// Started by the systemd timer: apply the retention when it is on and
    /// notify on failure.
    #[arg(long, hide = true)]
    scheduled: bool,
  },
  /// List the snapshots of a preset, newest first.
  Snapshots {
    #[arg(value_name = "PRESET")]
    preset: String,
    /// Print the list as JSON.
    #[arg(long)]
    json: bool,
  },
  /// Restore a snapshot (or part of it) into a folder.
  Restore {
    /// Snapshot id, short id or `latest`.
    #[arg(value_name = "SNAPSHOT")]
    snapshot: String,
    /// Folder to restore into: a new or empty folder. `/` restores over the
    /// original files and asks first.
    #[arg(long, value_name = "FOLDER")]
    target: PathBuf,
    /// Preset whose repository holds the snapshot (default: search them all).
    #[arg(long, value_name = "PRESET")]
    preset: Option<String>,
    /// Restore only this path of the snapshot; repeat for more.
    #[arg(long, value_name = "PATH")]
    include: Vec<String>,
    /// Do not ask before overwriting the original files.
    #[arg(long)]
    yes: bool,
  },
  /// Show the last backup of each preset.
  Status {
    /// Print the status as JSON.
    #[arg(long)]
    json: bool,
    /// Send a desktop notification for each overdue backup.
    #[arg(long)]
    notify: bool,
  },
}

fn main() -> ExitCode {
  env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
  let cli = Cli::parse();
  match cli.command {
    Some(command) => commands::run(command),
    None if cli.tui => commands::tui(),
    None if cli.gui => commands::gui(),
    None => commands::default_interface(),
  }
}
