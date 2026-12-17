//! Starting external programs (restic, systemctl) behind a trait.
//!
//! [`SystemRunner`] starts the real program with an argument list, never
//! through a shell. [`FakeRunner`] replays scripted output, so the core, the
//! TUI and the window are tested without restic.
//!
//! Standard input is always `/dev/null`: restic must never wait for a password
//! typed on a terminal nobody sees.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, BufRead, BufReader, Cursor, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Environment variables that would override the repository or the password
/// ARGVUS Backup passes; they are removed from every restic process.
pub const RESTIC_OVERRIDES: [&str; 6] = [
  "RESTIC_REPOSITORY",
  "RESTIC_REPOSITORY_FILE",
  "RESTIC_PASSWORD",
  "RESTIC_PASSWORD_FILE",
  "RESTIC_PASSWORD_COMMAND",
  "RESTIC_KEY_HINT",
];

/// A value placed in a child's environment. Its `Debug` is masked: the
/// repository password travels this way and must never reach a log.
#[derive(Clone)]
pub struct EnvValue(OsString);

impl EnvValue {
  pub fn new(value: impl Into<OsString>) -> Self {
    Self(value.into())
  }

  pub fn as_os_str(&self) -> &OsStr {
    &self.0
  }
}

impl fmt::Debug for EnvValue {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str("\"***\"")
  }
}

/// What to start.
#[derive(Debug, Clone, Default)]
pub struct CommandSpec {
  pub program: OsString,
  pub args: Vec<OsString>,
  pub env: Vec<(OsString, EnvValue)>,
  pub env_remove: Vec<OsString>,
  pub current_dir: Option<PathBuf>,
}

impl CommandSpec {
  pub fn new(program: impl Into<OsString>) -> Self {
    Self {
      program: program.into(),
      ..Self::default()
    }
  }

  pub fn arg(mut self, argument: impl Into<OsString>) -> Self {
    self.args.push(argument.into());
    self
  }

  pub fn args<I, S>(mut self, arguments: I) -> Self
  where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
  {
    self.args.extend(arguments.into_iter().map(Into::into));
    self
  }

  /// The arguments as text, for tests and debug logs.
  pub fn args_lossy(&self) -> Vec<String> {
    self
      .args
      .iter()
      .map(|argument| argument.to_string_lossy().into_owned())
      .collect()
  }
}

/// How a process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
  Code(i32),
  Signal(i32),
}

impl Exit {
  pub fn success(self) -> bool {
    self == Self::Code(0)
  }

  /// The exit code, with signals reported as 128 + signal like a shell does.
  pub fn code(self) -> i32 {
    match self {
      Self::Code(code) => code,
      Self::Signal(signal) => 128 + signal,
    }
  }
}

/// Sends SIGINT to a running process from another thread.
#[derive(Clone)]
pub struct Interrupter(Arc<dyn Fn() + Send + Sync>);

impl Interrupter {
  pub fn new(interrupt: impl Fn() + Send + Sync + 'static) -> Self {
    Self(Arc::new(interrupt))
  }

  pub fn interrupt(&self) {
    (self.0)();
  }
}

impl fmt::Debug for Interrupter {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str("Interrupter")
  }
}

/// A started process.
pub trait RunningProcess: Send {
  /// Standard output, once.
  fn take_stdout(&mut self) -> Option<Box<dyn BufRead + Send>>;
  /// Standard error, once.
  fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>>;
  fn interrupter(&self) -> Interrupter;
  fn kill(&mut self) -> io::Result<()>;
  fn wait(&mut self) -> io::Result<Exit>;
}

/// Starts processes.
pub trait Runner: Send + Sync {
  fn start(&self, spec: &CommandSpec) -> io::Result<Box<dyn RunningProcess>>;
}

/// Output of a process run to the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
  pub exit: Exit,
  pub stdout: String,
  pub stderr: String,
}

/// Runs `spec` to the end and collects both outputs. Standard error is read on
/// its own thread so a chatty program never blocks on a full pipe.
pub fn run_to_end(runner: &dyn Runner, spec: &CommandSpec) -> io::Result<Output> {
  let mut process = runner.start(spec)?;
  let stderr_reader = process.take_stderr().map(|mut stderr| {
    std::thread::spawn(move || {
      let mut text = String::new();
      let _ = stderr.read_to_string(&mut text);
      text
    })
  });
  let mut stdout = String::new();
  if let Some(mut reader) = process.take_stdout() {
    reader.read_to_string(&mut stdout)?;
  }
  let exit = process.wait()?;
  let stderr = stderr_reader
    .and_then(|reader| reader.join().ok())
    .unwrap_or_default();
  Ok(Output {
    exit,
    stdout,
    stderr,
  })
}

/// Starts real programs.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRunner;

impl Runner for SystemRunner {
  fn start(&self, spec: &CommandSpec) -> io::Result<Box<dyn RunningProcess>> {
    let mut command = Command::new(&spec.program);
    command
      .args(&spec.args)
      .stdin(Stdio::null())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped());
    for name in &spec.env_remove {
      command.env_remove(name);
    }
    for (name, value) in &spec.env {
      command.env(name, value.as_os_str());
    }
    if let Some(directory) = &spec.current_dir {
      command.current_dir(directory);
    }
    let child = command.spawn()?;
    let pid = Arc::new(Mutex::new(Some(child.id())));
    Ok(Box::new(SystemProcess { child, pid }))
  }
}

struct SystemProcess {
  child: std::process::Child,
  /// The pid while the process may still run; cleared once it was reaped, so
  /// a late interrupt never signals a recycled pid.
  pid: Arc<Mutex<Option<u32>>>,
}

impl RunningProcess for SystemProcess {
  fn take_stdout(&mut self) -> Option<Box<dyn BufRead + Send>> {
    self
      .child
      .stdout
      .take()
      .map(|stdout| Box::new(BufReader::new(stdout)) as Box<dyn BufRead + Send>)
  }

  fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
    self
      .child
      .stderr
      .take()
      .map(|stderr| Box::new(stderr) as Box<dyn Read + Send>)
  }

  fn interrupter(&self) -> Interrupter {
    let pid = Arc::clone(&self.pid);
    Interrupter::new(move || {
      let guard = pid.lock().unwrap_or_else(PoisonError::into_inner);
      if let Some(pid) = *guard
        && let Ok(pid) = libc::pid_t::try_from(pid)
      {
        // SAFETY: kill(2) with a pid of our own unreaped child and a valid
        // signal number; it has no memory-safety preconditions.
        unsafe {
          libc::kill(pid, libc::SIGINT);
        }
      }
    })
  }

  fn kill(&mut self) -> io::Result<()> {
    self.child.kill()
  }

  fn wait(&mut self) -> io::Result<Exit> {
    let status = self.child.wait()?;
    *self.pid.lock().unwrap_or_else(PoisonError::into_inner) = None;
    Ok(match (status.code(), status.signal()) {
      (Some(code), _) => Exit::Code(code),
      (None, Some(signal)) => Exit::Signal(signal),
      (None, None) => Exit::Code(-1),
    })
  }
}

/// One scripted run of [`FakeRunner`].
#[derive(Debug, Clone, Default)]
pub struct FakeScript {
  pub stdout: String,
  pub stderr: String,
  pub code: i32,
  /// After printing `stdout`, wait until interrupted, then exit with 130 like
  /// restic does after SIGINT.
  pub wait_for_interrupt: bool,
}

impl FakeScript {
  pub fn ok(stdout: &str) -> Self {
    Self {
      stdout: stdout.to_owned(),
      ..Self::default()
    }
  }

  pub fn failing(code: i32, stderr: &str) -> Self {
    Self {
      stderr: stderr.to_owned(),
      code,
      ..Self::default()
    }
  }
}

/// Replays [`FakeScript`]s in order and records every command it was given.
#[derive(Debug, Default)]
pub struct FakeRunner {
  scripts: Mutex<VecDeque<FakeScript>>,
  calls: Mutex<Vec<CommandSpec>>,
}

impl FakeRunner {
  pub fn new(scripts: impl IntoIterator<Item = FakeScript>) -> Self {
    Self {
      scripts: Mutex::new(scripts.into_iter().collect()),
      calls: Mutex::new(Vec::new()),
    }
  }

  pub fn push(&self, script: FakeScript) {
    self
      .scripts
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .push_back(script);
  }

  /// The commands started so far.
  pub fn calls(&self) -> Vec<CommandSpec> {
    self
      .calls
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .clone()
  }
}

impl Runner for FakeRunner {
  fn start(&self, spec: &CommandSpec) -> io::Result<Box<dyn RunningProcess>> {
    self
      .calls
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .push(spec.clone());
    let script = self
      .scripts
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .pop_front()
      .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no scripted run left"))?;
    let interrupted = Arc::new((Mutex::new(false), Condvar::new()));
    Ok(Box::new(FakeProcess {
      stdout: Some(script.stdout.clone()),
      stderr: Some(script.stderr.clone()),
      script,
      interrupted,
    }))
  }
}

struct FakeProcess {
  script: FakeScript,
  stdout: Option<String>,
  stderr: Option<String>,
  interrupted: Arc<(Mutex<bool>, Condvar)>,
}

/// Standard output of a fake process that waits for an interrupt at the end.
struct BlockingReader {
  inner: Cursor<Vec<u8>>,
  interrupted: Arc<(Mutex<bool>, Condvar)>,
}

impl Read for BlockingReader {
  fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
    let count = self.inner.read(buffer)?;
    if count > 0 {
      return Ok(count);
    }
    let (flag, signal) = &*self.interrupted;
    let mut interrupted = flag.lock().unwrap_or_else(PoisonError::into_inner);
    while !*interrupted {
      interrupted = signal
        .wait(interrupted)
        .unwrap_or_else(PoisonError::into_inner);
    }
    Ok(0)
  }
}

impl RunningProcess for FakeProcess {
  fn take_stdout(&mut self) -> Option<Box<dyn BufRead + Send>> {
    let text = self.stdout.take()?;
    let cursor = Cursor::new(text.into_bytes());
    if self.script.wait_for_interrupt {
      Some(Box::new(BufReader::new(BlockingReader {
        inner: cursor,
        interrupted: Arc::clone(&self.interrupted),
      })))
    } else {
      Some(Box::new(cursor))
    }
  }

  fn take_stderr(&mut self) -> Option<Box<dyn Read + Send>> {
    let text = self.stderr.take()?;
    Some(Box::new(Cursor::new(text.into_bytes())))
  }

  fn interrupter(&self) -> Interrupter {
    let interrupted = Arc::clone(&self.interrupted);
    Interrupter::new(move || {
      let (flag, signal) = &*interrupted;
      *flag.lock().unwrap_or_else(PoisonError::into_inner) = true;
      signal.notify_all();
    })
  }

  fn kill(&mut self) -> io::Result<()> {
    self.interrupter().interrupt();
    Ok(())
  }

  fn wait(&mut self) -> io::Result<Exit> {
    let interrupted = *self
      .interrupted
      .0
      .lock()
      .unwrap_or_else(PoisonError::into_inner);
    if self.script.wait_for_interrupt && interrupted {
      return Ok(Exit::Code(130));
    }
    Ok(Exit::Code(self.script.code))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_system_runner_passes_arguments_without_a_shell() {
    let spec = CommandSpec::new("printf").args(["%s|", "a b", "$HOME", "; true"]);
    let output = run_to_end(&SystemRunner, &spec).expect("printf runs");
    assert!(output.exit.success());
    assert_eq!(output.stdout, "a b|$HOME|; true|");
  }

  #[test]
  fn the_system_runner_sets_and_removes_environment_variables() {
    let mut spec =
      CommandSpec::new("sh").args(["-c", "printf '%s/%s' \"$SECRET\" \"${HOME:-none}\""]);
    spec.env.push(("SECRET".into(), EnvValue::new("s3cr3t")));
    spec.env_remove.push("HOME".into());
    let output = run_to_end(&SystemRunner, &spec).expect("sh runs");
    assert_eq!(output.stdout, "s3cr3t/none");
    assert!(!format!("{spec:?}").contains("s3cr3t"), "Debug is masked");
  }

  #[test]
  fn exit_codes_and_signals() {
    let output = run_to_end(
      &SystemRunner,
      &CommandSpec::new("sh").args(["-c", "exit 3"]),
    )
    .expect("sh runs");
    assert_eq!(output.exit, Exit::Code(3));
    assert_eq!(Exit::Signal(2).code(), 130);
  }

  #[test]
  fn the_fake_runner_replays_scripts_in_order() {
    let runner = FakeRunner::new([FakeScript::ok("first"), FakeScript::failing(1, "boom")]);
    let first = run_to_end(&runner, &CommandSpec::new("restic").arg("a")).expect("first");
    let second = run_to_end(&runner, &CommandSpec::new("restic").arg("b")).expect("second");
    assert_eq!(first.stdout, "first");
    assert_eq!(second.exit, Exit::Code(1));
    assert_eq!(second.stderr, "boom");
    assert_eq!(runner.calls().len(), 2);
    assert!(run_to_end(&runner, &CommandSpec::new("restic")).is_err());
  }
}
