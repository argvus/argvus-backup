//! The background operations both interfaces start, so the window, the TUI
//! and the quick overlay run exactly the same work on the same data.

use crate::Engine;
use crate::engine::{BackupOptions, RestoreTarget};
use crate::estimate::Estimate;
use crate::history::RunRecord;
use crate::job::Job;
use crate::preset::Preset;
use crate::restic::{ForgetPlan, Node, Snapshot};
use crate::review::DestinationReview;
use crate::secret::Password;

/// An operation to run in the background.
#[derive(Debug, Clone)]
pub enum Task {
  Backup {
    preset: Preset,
    dry_run: bool,
  },
  Snapshots {
    preset: Preset,
  },
  List {
    preset: Preset,
    snapshot: String,
    folder: String,
  },
  Restore {
    preset: Preset,
    snapshot: String,
    include: Vec<String>,
    target: RestoreTarget,
  },
  Verify {
    preset: Preset,
  },
  Estimate {
    preset: Preset,
  },
  /// Measures `preset` against the destination it carries, which the user
  /// just chose and which is not saved yet.
  ReviewDestination {
    preset: Preset,
  },
  ForgetPreview {
    preset: Preset,
  },
  Forget {
    preset: Preset,
  },
  /// Only after the user confirmed that a lost password means lost backups.
  CreateRepository {
    preset: Preset,
    password: Password,
  },
  ConnectRepository {
    preset: Preset,
    password: Password,
  },
}

/// What a finished task returns.
#[derive(Debug, Clone)]
pub enum TaskOutput {
  /// A backup, restore, check or cleanup, as recorded in the history.
  Record(RunRecord),
  Snapshots(Vec<Snapshot>),
  Nodes {
    folder: String,
    nodes: Vec<Node>,
  },
  Estimate(Estimate),
  DestinationReview(DestinationReview),
  ForgetPlan(ForgetPlan),
  RepositoryReady,
}

/// Which kind of task a job runs, for the interfaces' labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
  Backup,
  DryRun,
  Snapshots,
  List,
  Restore,
  Verify,
  Estimate,
  ReviewDestination,
  ForgetPreview,
  Forget,
  CreateRepository,
  ConnectRepository,
}

impl TaskKind {
  /// i18n key of the running label, such as "Backing up…".
  pub fn running_key(self) -> &'static str {
    match self {
      Self::Backup => "task.backup",
      Self::DryRun => "task.dry_run",
      Self::Snapshots | Self::List => "task.reading",
      Self::Restore => "task.restore",
      Self::Verify => "task.verify",
      Self::Estimate | Self::ReviewDestination => "task.estimate",
      Self::ForgetPreview => "task.forget_preview",
      Self::Forget => "task.forget",
      Self::CreateRepository => "task.create_repository",
      Self::ConnectRepository => "task.connect_repository",
    }
  }

  /// Whether the task changes the repository or files, so cancelling it
  /// deserves a confirmation.
  pub fn is_long(self) -> bool {
    matches!(
      self,
      Self::Backup | Self::DryRun | Self::Restore | Self::Verify | Self::Forget
    )
  }
}

impl Task {
  pub fn kind(&self) -> TaskKind {
    match self {
      Self::Backup { dry_run: true, .. } => TaskKind::DryRun,
      Self::Backup { .. } => TaskKind::Backup,
      Self::Snapshots { .. } => TaskKind::Snapshots,
      Self::List { .. } => TaskKind::List,
      Self::Restore { .. } => TaskKind::Restore,
      Self::Verify { .. } => TaskKind::Verify,
      Self::Estimate { .. } => TaskKind::Estimate,
      Self::ReviewDestination { .. } => TaskKind::ReviewDestination,
      Self::ForgetPreview { .. } => TaskKind::ForgetPreview,
      Self::Forget { .. } => TaskKind::Forget,
      Self::CreateRepository { .. } => TaskKind::CreateRepository,
      Self::ConnectRepository { .. } => TaskKind::ConnectRepository,
    }
  }

  /// Starts the task on its own thread.
  pub fn start(self, engine: &Engine) -> Job<TaskOutput> {
    let engine = engine.clone();
    Job::spawn(move |cancel, report| match self {
      Self::Backup { preset, dry_run } => {
        let options = BackupOptions {
          dry_run,
          scheduled: false,
        };
        let record = engine.run_backup(&preset, options, cancel, report)?;
        engine.notify_run(&preset, &record);
        Ok(TaskOutput::Record(record))
      }
      Self::Snapshots { preset } => engine.snapshots(&preset).map(TaskOutput::Snapshots),
      Self::List {
        preset,
        snapshot,
        folder,
      } => engine
        .list_snapshot(&preset, &snapshot, &folder)
        .map(|nodes| TaskOutput::Nodes { folder, nodes }),
      Self::Restore {
        preset,
        snapshot,
        include,
        target,
      } => engine
        .restore(&preset, &snapshot, &include, &target, cancel, report)
        .map(TaskOutput::Record),
      Self::Verify { preset } => engine.verify(&preset, cancel).map(TaskOutput::Record),
      Self::Estimate { preset } => engine.estimate(&preset, cancel).map(TaskOutput::Estimate),
      Self::ReviewDestination { preset } => engine
        .review_destination(&preset, cancel)
        .map(TaskOutput::DestinationReview),
      Self::ForgetPreview { preset } => engine.forget_preview(&preset).map(TaskOutput::ForgetPlan),
      Self::Forget { preset } => engine.forget(&preset, cancel).map(TaskOutput::Record),
      Self::CreateRepository { preset, password } => engine
        .create_repository(&preset, &password, true)
        .map(|()| TaskOutput::RepositoryReady),
      Self::ConnectRepository { preset, password } => engine
        .connect_repository(&preset, &password)
        .map(|()| TaskOutput::RepositoryReady),
    })
  }
}
