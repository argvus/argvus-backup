//! Shared core of ARGVUS Backup.
//!
//! Owns everything both interfaces and the command line need: presets and
//! their selection of files, destinations and their safety checks, the
//! repository passwords in the Secret Service, the execution of `restic` and
//! the parsing of its JSON output, the repository lock, the history of runs,
//! the user's configuration and the translated texts. The GTK window and the
//! terminal interface only call this crate; neither keeps a rule of its own.
//!
//! ARGVUS Backup implements no backup format, encryption or deduplication:
//! `restic` does all of that.

pub mod atomic;
pub mod config;
pub mod desktop;
pub mod destination;
pub mod engine;
pub mod error;
pub mod estimate;
pub mod exclude;
pub mod format;
pub mod history;
pub mod job;
pub mod lock;
pub mod mounts;
pub mod notify;
pub mod paths;
pub mod preset;
pub mod process;
pub mod restic;
pub mod review;
pub mod schedule;
pub mod secret;
pub mod tasks;
pub mod texts;
pub mod xdg_dirs;

pub use engine::Engine;
pub use error::{Error, Result};

/// Application ID of the GTK window and the desktop entry.
pub const APPLICATION_ID: &str = "org.argvus.Backup";

/// i18n domain: the catalogs are `<locale>/backup.json`.
pub const I18N_DOMAIN: &str = "backup";

/// Version of this build, shown by `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
