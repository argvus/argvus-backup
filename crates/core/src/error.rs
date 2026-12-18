//! Errors of the core, each with the i18n key of the message users see.

use crate::destination::DestinationProblem;
use crate::paths::PathsError;
use std::io;
use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
  #[error("cannot {operation} {}: {source}", path.display())]
  Io {
    operation: &'static str,
    path: PathBuf,
    source: io::Error,
  },
  #[error(transparent)]
  Paths(#[from] PathsError),
  #[error("{} is not a valid configuration file: {detail}", path.display())]
  Config { path: PathBuf, detail: String },
  #[error("argvus config refused the interface preference: {detail}")]
  Desktop { detail: String },
  #[error("{}{detail}", path.as_ref().map(|path| format!("{}: ", path.display())).unwrap_or_default())]
  Preset {
    path: Option<PathBuf>,
    detail: String,
  },
  #[error("no preset named {0:?}")]
  PresetNotFound(String),
  #[error("the preset {0:?} has no destination yet")]
  NoDestination(String),
  #[error(transparent)]
  Destination(#[from] DestinationProblem),
  #[error("the destination {} is a backed-up folder or holds one", .0.display())]
  DestinationInSource(PathBuf),
  #[error("the preset {0:?} has no existing folder or file to back up")]
  NothingToBackUp(String),
  #[error("another operation is using the repository {0}")]
  RepositoryBusy(String),
  #[error("the repository {0} does not exist yet")]
  RepositoryMissing(String),
  #[error("the repository password is wrong")]
  WrongPassword,
  #[error("no password is stored for the repository {0}")]
  NoPassword(String),
  #[error("Secret Service: {0}")]
  SecretService(String),
  #[error("restic is not installed or cannot be started: {0}")]
  ResticMissing(String),
  #[error("restic failed (exit code {code}): {detail}")]
  Restic { code: i32, detail: String },
  #[error("restic printed output that cannot be read: {0}")]
  ResticOutput(String),
  #[error("the operation was cancelled")]
  Cancelled,
  #[error("the restore folder {} is not empty", .0.display())]
  TargetNotEmpty(PathBuf),
  #[error("systemd: {0}")]
  Systemd(String),
}

impl Error {
  pub(crate) fn io(operation: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
    Self::Io {
      operation,
      path: path.into(),
      source,
    }
  }

  /// Key in the `backup` catalog of the message shown to users. The details
  /// (`Display`) go below it.
  pub fn message_key(&self) -> &'static str {
    match self {
      Self::Io { .. } => "error.io",
      Self::Paths(_) => "error.home",
      Self::Config { .. } => "error.config",
      Self::Desktop { .. } => "error.desktop_preference",
      Self::Preset { .. } => "error.preset",
      Self::PresetNotFound(_) => "error.preset_not_found",
      Self::NoDestination(_) => "error.no_destination",
      Self::Destination(DestinationProblem::Offline { .. }) => "error.destination_offline",
      Self::Destination(_) => "error.destination_invalid",
      Self::DestinationInSource(_) => "error.destination_in_source",
      Self::NothingToBackUp(_) => "error.nothing_to_back_up",
      Self::RepositoryBusy(_) => "error.repository_busy",
      Self::RepositoryMissing(_) => "error.repository_missing",
      Self::WrongPassword => "error.wrong_password",
      Self::NoPassword(_) => "error.no_password",
      Self::SecretService(_) => "error.secret_service",
      Self::ResticMissing(_) => "error.restic_missing",
      Self::Restic { .. } | Self::ResticOutput(_) => "error.restic",
      Self::Cancelled => "error.cancelled",
      Self::TargetNotEmpty(_) => "error.target_not_empty",
      Self::Systemd(_) => "error.systemd",
    }
  }
}
