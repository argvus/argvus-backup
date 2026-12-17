//! Long operations on a background thread, with progress and cancellation.
//!
//! The interfaces start a [`Job`] and poll it from their event loop (a GTK
//! timeout, the TUI tick), so they never block while restic runs. Cancelling
//! sends SIGINT to restic, which removes its repository lock and exits; a
//! second SIGINT follows if it is still running after [`SECOND_INTERRUPT`].

use crate::process::Interrupter;
use crate::restic::Progress;
use crate::{Error, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Wait before interrupting a cancelled restic again, which makes it quit
/// without finishing the current pack.
pub const SECOND_INTERRUPT: Duration = Duration::from_secs(10);

#[derive(Debug, Default)]
struct CancelState {
  cancelled: AtomicBool,
  /// The process currently running for the operation, if any.
  current: Mutex<Option<Interrupter>>,
}

/// Shared by an operation and whoever may cancel it.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
  state: Arc<CancelState>,
}

/// Keeps a process registered with a [`CancelToken`] until it is dropped.
pub struct Registration {
  state: Arc<CancelState>,
}

impl Drop for Registration {
  fn drop(&mut self) {
    *self
      .state
      .current
      .lock()
      .unwrap_or_else(PoisonError::into_inner) = None;
  }
}

impl CancelToken {
  pub fn is_cancelled(&self) -> bool {
    self.state.cancelled.load(Ordering::SeqCst)
  }

  /// Fails with [`Error::Cancelled`] once cancelled, for loops between steps.
  pub fn check(&self) -> Result<()> {
    if self.is_cancelled() {
      Err(Error::Cancelled)
    } else {
      Ok(())
    }
  }

  /// Registers the running process. A token cancelled before the process
  /// started interrupts it at once.
  pub fn register(&self, interrupter: Interrupter) -> Registration {
    if self.is_cancelled() {
      interrupter.interrupt();
    }
    *self
      .state
      .current
      .lock()
      .unwrap_or_else(PoisonError::into_inner) = Some(interrupter);
    Registration {
      state: Arc::clone(&self.state),
    }
  }

  /// Cancels the operation and interrupts its process.
  pub fn cancel(&self) {
    self.state.cancelled.store(true, Ordering::SeqCst);
    if !self.interrupt_current() {
      return;
    }
    let state = Arc::clone(&self.state);
    std::thread::spawn(move || {
      std::thread::sleep(SECOND_INTERRUPT);
      CancelToken { state }.interrupt_current();
    });
  }

  /// Interrupts the registered process; `false` when none is running.
  fn interrupt_current(&self) -> bool {
    let current = self
      .state
      .current
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .clone();
    match current {
      Some(interrupter) => {
        interrupter.interrupt();
        true
      }
      None => false,
    }
  }
}

enum Message<T> {
  Progress(Progress),
  Finished(Result<T>),
}

/// The state of a job when polled.
#[derive(Debug)]
pub enum Poll<T> {
  /// Still running; the latest progress, if any arrived since the last poll.
  Running(Option<Progress>),
  /// Done. Returned once; later polls return [`Poll::Gone`].
  Finished(Result<T>),
  Gone,
}

/// An operation running on its own thread.
pub struct Job<T> {
  receiver: Receiver<Message<T>>,
  cancel: CancelToken,
  done: bool,
}

impl<T: Send + 'static> Job<T> {
  /// Runs `work` on a new thread. `work` reports progress through the
  /// callback and should check the token between steps.
  pub fn spawn<F>(work: F) -> Self
  where
    F: FnOnce(&CancelToken, &mut dyn FnMut(Progress)) -> Result<T> + Send + 'static,
  {
    let (sender, receiver) = mpsc::channel();
    let cancel = CancelToken::default();
    let worker_cancel = cancel.clone();
    std::thread::spawn(move || {
      let progress_sender = sender.clone();
      let mut report = move |progress: Progress| {
        // A closed receiver means nobody watches any more; the work goes on.
        let _ = progress_sender.send(Message::Progress(progress));
      };
      let result = work(&worker_cancel, &mut report);
      let _ = sender.send(Message::Finished(result));
    });
    Self {
      receiver,
      cancel,
      done: false,
    }
  }

  pub fn cancel(&self) {
    self.cancel.cancel();
  }

  pub fn is_cancelled(&self) -> bool {
    self.cancel.is_cancelled()
  }

  /// Drains the messages received so far without blocking.
  pub fn poll(&mut self) -> Poll<T> {
    if self.done {
      return Poll::Gone;
    }
    let mut latest = None;
    loop {
      match self.receiver.try_recv() {
        Ok(Message::Progress(progress)) => latest = Some(progress),
        Ok(Message::Finished(result)) => {
          self.done = true;
          return Poll::Finished(result);
        }
        Err(TryRecvError::Empty) => return Poll::Running(latest),
        Err(TryRecvError::Disconnected) => {
          // The thread ended without a result: it panicked.
          self.done = true;
          return Poll::Finished(Err(Error::Restic {
            code: -1,
            detail: "the background operation stopped unexpectedly".to_owned(),
          }));
        }
      }
    }
  }

  /// Blocks until the job ends, handing each progress to `on_progress`.
  pub fn wait(mut self, on_progress: &mut dyn FnMut(Progress)) -> Result<T> {
    loop {
      match self.receiver.recv() {
        Ok(Message::Progress(progress)) => on_progress(progress),
        Ok(Message::Finished(result)) => return result,
        Err(_) => {
          self.done = true;
          return Err(Error::Restic {
            code: -1,
            detail: "the background operation stopped unexpectedly".to_owned(),
          });
        }
      }
    }
  }

  /// A token that cancels this job, for a Ctrl+C handler.
  pub fn cancel_token(&self) -> CancelToken {
    self.cancel.clone()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn reports_progress_then_the_result_once() {
    let mut job = Job::spawn(|_, report| {
      report(Progress {
        fraction: 0.5,
        ..Progress::default()
      });
      Ok(42)
    });
    let mut seen = Vec::new();
    let result = loop {
      match job.poll() {
        Poll::Running(progress) => seen.extend(progress),
        Poll::Finished(result) => break result,
        Poll::Gone => panic!("finished must come first"),
      }
      std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(result.expect("value"), 42);
    assert!(matches!(job.poll(), Poll::Gone));
    assert!(seen.len() <= 1);
  }

  #[test]
  fn cancelling_reaches_the_work() {
    let job = Job::spawn(|cancel, _| {
      while !cancel.is_cancelled() {
        std::thread::sleep(Duration::from_millis(2));
      }
      cancel.check()
    });
    job.cancel();
    assert!(matches!(job.wait(&mut |_| {}), Err(Error::Cancelled)));
  }

  #[test]
  fn a_token_cancelled_early_interrupts_the_next_process() {
    let token = CancelToken::default();
    token.cancel();
    let hit = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&hit);
    let _registration =
      token.register(Interrupter::new(move || flag.store(true, Ordering::SeqCst)));
    assert!(hit.load(Ordering::SeqCst));
  }
}
