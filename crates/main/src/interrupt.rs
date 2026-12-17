//! Ctrl+C during a command-line backup or restore.
//!
//! The terminal sends SIGINT to the whole process group, so restic receives
//! it too and stops cleanly. This handler only keeps `argvus-backup` alive long
//! enough to record the run as cancelled.

use std::sync::atomic::{AtomicBool, Ordering};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_interrupt(_signal: libc::c_int) {
  // Only an atomic store: the one kind of work allowed in a signal handler.
  INTERRUPTED.store(true, Ordering::SeqCst);
}

/// Installs the handler for SIGINT and SIGTERM.
pub fn install() {
  let handler = on_interrupt as extern "C" fn(libc::c_int) as libc::sighandler_t;
  // SAFETY: the handler is async-signal-safe (one atomic store) and stays
  // valid for the whole program.
  unsafe {
    libc::signal(libc::SIGINT, handler);
    libc::signal(libc::SIGTERM, handler);
  }
}

pub fn requested() -> bool {
  INTERRUPTED.load(Ordering::SeqCst)
}
