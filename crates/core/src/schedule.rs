//! Scheduled backups with systemd **user** timers: no root, one timer per
//! scheduled preset.
//!
//! The package installs two templates in `/usr/lib/systemd/user`:
//! `argvus-backup@.service` runs `argvus-backup run <preset> --scheduled` and
//! `argvus-backup@.timer` has `Persistent=true`, so a run missed while the
//! computer was off happens at the next start. ARGVUS Backup only writes a
//! drop-in with the preset's `OnCalendar=` and enables
//! `argvus-backup@<preset>.timer`; the package writes nothing in HOME.
//!
//! A second timer, `argvus-backup-check.timer`, runs `argvus-backup status
//! --notify` to warn about overdue backups; it is enabled while at least one
//! preset is scheduled.

use crate::atomic;
use crate::history::History;
use crate::paths::Paths;
use crate::preset::{Preset, PresetId};
use crate::process::{CommandSpec, Runner, run_to_end};
use crate::{Error, Result};
use chrono::{DateTime, Duration, Utc};
use std::io;
use std::path::PathBuf;

/// The check timer shipped with the package.
pub const CHECK_TIMER: &str = "argvus-backup-check.timer";
/// Margin after a missed run before a backup counts as overdue.
const OVERDUE_GRACE: Duration = Duration::hours(2);

/// The timer unit of a preset.
pub fn timer_unit(id: &PresetId) -> String {
  format!("argvus-backup@{id}.timer")
}

/// systemd and its calendar parser, through a [`Runner`].
pub struct Scheduler<'a> {
  runner: &'a dyn Runner,
  paths: &'a Paths,
}

impl<'a> Scheduler<'a> {
  pub fn new(runner: &'a dyn Runner, paths: &'a Paths) -> Self {
    Self { runner, paths }
  }

  fn drop_in_dir(&self, id: &PresetId) -> PathBuf {
    self
      .paths
      .systemd_user_dir()
      .join(format!("{}.d", timer_unit(id)))
  }

  fn drop_in(&self, id: &PresetId) -> PathBuf {
    self.drop_in_dir(id).join("schedule.conf")
  }

  /// Checks a calendar expression with `systemd-analyze calendar`.
  pub fn validate(&self, expression: &str) -> Result<()> {
    let spec = CommandSpec::new("systemd-analyze").args(["calendar", "--", expression]);
    let output =
      run_to_end(self.runner, &spec).map_err(|error| Error::Systemd(error.to_string()))?;
    if output.exit.success() {
      Ok(())
    } else {
      Err(Error::Systemd(output.stderr.trim().to_owned()))
    }
  }

  /// The next two times an expression elapses, for the next run and the
  /// interval between runs.
  pub fn next_elapses(&self, expression: &str) -> Result<Vec<DateTime<Utc>>> {
    let spec =
      CommandSpec::new("systemd-analyze").args(["calendar", "--iterations=2", "--", expression]);
    let mut spec = spec;
    // UTC output is easy to parse in any locale.
    spec
      .env
      .push(("TZ".into(), crate::process::EnvValue::new("UTC")));
    let output =
      run_to_end(self.runner, &spec).map_err(|error| Error::Systemd(error.to_string()))?;
    if !output.exit.success() {
      return Err(Error::Systemd(output.stderr.trim().to_owned()));
    }
    Ok(parse_elapses(&output.stdout))
  }

  /// Makes systemd match the preset: writes the drop-in and enables the timer
  /// when the preset is scheduled, removes both otherwise.
  pub fn apply(&self, preset: &Preset, any_scheduled: bool) -> Result<()> {
    let unit = timer_unit(&preset.id);
    match preset.schedule.as_ref().filter(|schedule| schedule.enabled) {
      Some(schedule) => {
        schedule
          .validate()
          .map_err(|problem| Error::Systemd(problem.to_string()))?;
        self.validate(&schedule.on_calendar)?;
        let text = format!(
          "# Written by ARGVUS Backup for the preset {:?}; change the schedule in the application.\n[Timer]\nOnCalendar=\nOnCalendar={}\n",
          preset.name,
          schedule.on_calendar.trim()
        );
        let path = self.drop_in(&preset.id);
        atomic::write(&path, text.as_bytes()).map_err(|error| Error::io("write", &path, error))?;
        self.systemctl(&["daemon-reload"])?;
        self.systemctl(&["enable", "--now", &unit])?;
        // Restarting picks up a changed expression in an enabled timer.
        self.systemctl(&["restart", &unit])?;
      }
      None => self.remove(&preset.id)?,
    }
    self.sync_check_timer(any_scheduled)
  }

  /// Disables the preset's timer and deletes its drop-in. Missing pieces are
  /// fine: the preset may never have been scheduled.
  pub fn remove(&self, id: &PresetId) -> Result<()> {
    let path = self.drop_in(id);
    let had_drop_in = path.exists();
    if had_drop_in {
      match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(Error::io("delete", &path, error)),
      }
      let _ = std::fs::remove_dir(self.drop_in_dir(id));
      self.systemctl(&["disable", "--now", &timer_unit(id)])?;
      self.systemctl(&["daemon-reload"])?;
    }
    Ok(())
  }

  fn sync_check_timer(&self, any_scheduled: bool) -> Result<()> {
    if any_scheduled {
      self.systemctl(&["enable", "--now", CHECK_TIMER])
    } else {
      // Disabling a timer that is not enabled succeeds.
      self.systemctl(&["disable", "--now", CHECK_TIMER])
    }
  }

  /// When the preset's timer elapses next, from systemd.
  pub fn next_run(&self, id: &PresetId) -> Option<DateTime<Utc>> {
    let spec = CommandSpec::new("systemctl").args([
      "--user",
      "show",
      "--property=NextElapseUSecRealtime",
      "--timestamp=unix",
      "--value",
      &timer_unit(id),
    ]);
    let output = run_to_end(self.runner, &spec).ok()?;
    if !output.exit.success() {
      return None;
    }
    let value = output.stdout.trim().strip_prefix('@')?;
    let seconds: i64 = value.parse().ok()?;
    DateTime::from_timestamp(seconds, 0)
  }

  fn systemctl(&self, arguments: &[&str]) -> Result<()> {
    let spec = CommandSpec::new("systemctl").arg("--user").args(arguments);
    let output =
      run_to_end(self.runner, &spec).map_err(|error| Error::Systemd(error.to_string()))?;
    if output.exit.success() {
      Ok(())
    } else {
      Err(Error::Systemd(output.stderr.trim().to_owned()))
    }
  }

  /// Whether a scheduled preset missed its runs: its last success is older
  /// than one interval of its schedule, plus a margin.
  pub fn is_overdue(&self, preset: &Preset, history: &History, now: DateTime<Utc>) -> bool {
    let Some(schedule) = preset.schedule.as_ref().filter(|schedule| schedule.enabled) else {
      return false;
    };
    let Ok(elapses) = self.next_elapses(&schedule.on_calendar) else {
      return false;
    };
    let [next, after, ..] = elapses.as_slice() else {
      return false;
    };
    let interval = *after - *next;
    let previous_elapse = *next - interval;
    let reference = history
      .last_success(&preset.id)
      .map(|record| record.started)
      // Never backed up: the schedule started counting at the first run
      // the user made, or at the oldest record.
      .or_else(|| history.of(&preset.id).last().map(|record| record.started));
    match reference {
      Some(last) => last + OVERDUE_GRACE < previous_elapse && previous_elapse + OVERDUE_GRACE < now,
      None => false,
    }
  }
}

/// Reads the `Next elapse:` and `(in UTC):` lines of `systemd-analyze
/// calendar`, such as `Next elapse: Thu 2026-12-18 03:00:00 UTC`.
fn parse_elapses(text: &str) -> Vec<DateTime<Utc>> {
  text
    .lines()
    .filter_map(|line| {
      let line = line.trim();
      let value = match line.strip_prefix("Next elapse:") {
        Some(value) => value,
        // `Iteration #2: Sat 2026-12-19 00:00:00 UTC`
        None if line.starts_with("Iteration #") => line.split_once(':')?.1,
        None => return None,
      };
      parse_systemd_time(value.trim())
    })
    .collect()
}

/// `Thu 2026-12-18 03:00:00 UTC` → a UTC time.
fn parse_systemd_time(text: &str) -> Option<DateTime<Utc>> {
  let mut words = text.split_whitespace();
  let first = words.next()?;
  // The weekday is optional in the output of some versions.
  let date = if first.contains('-') {
    first
  } else {
    words.next()?
  };
  let time = words.next()?;
  let naive =
    chrono::NaiveDateTime::parse_from_str(&format!("{date} {time}"), "%Y-%m-%d %H:%M:%S").ok()?;
  Some(naive.and_utc())
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::history::{Outcome, RunKind, RunRecord};
  use crate::preset::Schedule;
  use crate::process::{FakeRunner, FakeScript};
  use chrono::TimeZone;

  const CALENDAR: &str = "  Original form: daily
Normalized form: *-*-* 00:00:00
    Next elapse: Fri 2026-12-18 00:00:00 UTC
       From now: 10h left
   Iteration #2: Sat 2026-12-19 00:00:00 UTC
       From now: 1 day 10h left
";

  fn preset() -> Preset {
    let mut preset = Preset::new("Docs");
    preset.include = vec![crate::preset::Source::Home];
    preset.schedule = Some(Schedule {
      enabled: true,
      on_calendar: "daily".into(),
    });
    preset
  }

  #[test]
  fn parses_systemd_analyze_output() {
    let times = parse_elapses(CALENDAR);
    assert_eq!(
      times,
      vec![
        Utc
          .with_ymd_and_hms(2026, 12, 18, 0, 0, 0)
          .single()
          .expect("time"),
        Utc
          .with_ymd_and_hms(2026, 12, 19, 0, 0, 0)
          .single()
          .expect("time"),
      ]
    );
  }

  #[test]
  fn applying_a_schedule_writes_only_the_drop_in_and_enables_the_timer() {
    let root = tempfile::tempdir().expect("temporary directory");
    let paths = Paths::sandbox(root.path());
    let runner = FakeRunner::new(std::iter::repeat_with(|| FakeScript::ok("")).take(5));
    let scheduler = Scheduler::new(&runner, &paths);
    scheduler.apply(&preset(), true).expect("apply");

    let drop_in = paths
      .systemd_user_dir()
      .join("argvus-backup@docs.timer.d/schedule.conf");
    let text = std::fs::read_to_string(&drop_in).expect("drop-in");
    assert!(text.contains("OnCalendar=\nOnCalendar=daily\n"));
    let commands: Vec<String> = runner
      .calls()
      .iter()
      .map(|call| {
        format!(
          "{} {}",
          call.program.to_string_lossy(),
          call.args_lossy().join(" ")
        )
      })
      .collect();
    assert_eq!(
      commands,
      [
        "systemd-analyze calendar -- daily",
        "systemctl --user daemon-reload",
        "systemctl --user enable --now argvus-backup@docs.timer",
        "systemctl --user restart argvus-backup@docs.timer",
        "systemctl --user enable --now argvus-backup-check.timer",
      ]
    );
  }

  #[test]
  fn an_unscheduled_preset_loses_its_timer() {
    let root = tempfile::tempdir().expect("temporary directory");
    let paths = Paths::sandbox(root.path());
    let runner = FakeRunner::new(std::iter::repeat_with(|| FakeScript::ok("")).take(8));
    let scheduler = Scheduler::new(&runner, &paths);
    let mut preset = preset();
    scheduler.apply(&preset, true).expect("apply");
    preset.schedule = None;
    scheduler.apply(&preset, false).expect("remove");
    assert!(
      !paths
        .systemd_user_dir()
        .join("argvus-backup@docs.timer.d")
        .exists()
    );
    let last: Vec<String> = runner
      .calls()
      .iter()
      .skip(5)
      .map(|call| call.args_lossy().join(" "))
      .collect();
    assert_eq!(
      last,
      [
        "--user disable --now argvus-backup@docs.timer",
        "--user daemon-reload",
        "--user disable --now argvus-backup-check.timer",
      ]
    );
  }

  #[test]
  fn an_invalid_expression_is_refused_before_anything_is_written() {
    let root = tempfile::tempdir().expect("temporary directory");
    let paths = Paths::sandbox(root.path());
    let runner = FakeRunner::new([FakeScript::failing(
      1,
      "Failed to parse calendar specification",
    )]);
    let mut preset = preset();
    if let Some(schedule) = &mut preset.schedule {
      schedule.on_calendar = "every blue moon".into();
    }
    let result = Scheduler::new(&runner, &paths).apply(&preset, true);
    assert!(matches!(result, Err(Error::Systemd(_))));
    assert!(!paths.systemd_user_dir().exists());
  }

  #[test]
  fn a_backup_is_overdue_after_a_missed_interval() {
    let root = tempfile::tempdir().expect("temporary directory");
    let paths = Paths::sandbox(root.path());
    let history = History::at(paths.history_dir());
    let preset = preset();
    let runner = FakeRunner::new(std::iter::repeat_with(|| FakeScript::ok(CALENDAR)).take(3));
    let scheduler = Scheduler::new(&runner, &paths);
    let now = Utc
      .with_ymd_and_hms(2026, 12, 17, 14, 0, 0)
      .single()
      .expect("now");

    let mut record = RunRecord::new(
      preset.id.clone(),
      RunKind::Backup,
      Utc
        .with_ymd_and_hms(2026, 12, 17, 0, 5, 0)
        .single()
        .expect("time"),
    );
    record.outcome = Outcome::Success;
    history.append(&record).expect("append");
    assert!(
      !scheduler.is_overdue(&preset, &history, now),
      "ran last night"
    );

    let old = RunRecord {
      started: Utc
        .with_ymd_and_hms(2026, 12, 10, 0, 5, 0)
        .single()
        .expect("time"),
      ..record
    };
    let history = History::at(root.path().join("other"));
    history.append(&old).expect("append");
    assert!(
      scheduler.is_overdue(&preset, &history, now),
      "a week without success"
    );
  }
}
