//! Sizes, durations and dates as people read them.

use crate::texts::Texts;
use chrono::{DateTime, Local, Utc};

/// `1.2 GiB`, `840 MiB`, `12 B`: binary units, like restic prints.
pub fn bytes(count: u64) -> String {
  const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
  let mut value = count as f64;
  let mut unit = 0;
  while value >= 1024.0 && unit + 1 < UNITS.len() {
    value /= 1024.0;
    unit += 1;
  }
  if unit == 0 {
    format!("{count} B")
  } else if value >= 100.0 {
    format!("{value:.0} {}", UNITS[unit])
  } else {
    format!("{value:.1} {}", UNITS[unit])
  }
}

/// `2 h 5 min`, `3 min 20 s`, `45 s`.
pub fn duration_ms(milliseconds: u64) -> String {
  let seconds = milliseconds / 1000;
  let (hours, minutes, seconds) = (seconds / 3600, (seconds % 3600) / 60, seconds % 60);
  if hours > 0 {
    format!("{hours} h {minutes} min")
  } else if minutes > 0 {
    format!("{minutes} min {seconds} s")
  } else {
    format!("{seconds} s")
  }
}

/// `Today, 16:40`, `Yesterday, 03:00`, `Tomorrow, 03:00` or `2026-12-01 03:00`,
/// in local time.
pub fn moment(texts: &Texts, time: DateTime<Utc>) -> String {
  moment_at(texts, time, Local::now())
}

fn moment_at(texts: &Texts, time: DateTime<Utc>, now: DateTime<Local>) -> String {
  let local = time.with_timezone(&Local);
  let clock = local.format("%H:%M").to_string();
  let days = (local.date_naive() - now.date_naive()).num_days();
  let key = match days {
    0 => "time.today",
    -1 => "time.yesterday",
    1 => "time.tomorrow",
    _ => return local.format("%Y-%m-%d %H:%M").to_string(),
  };
  texts.tr_args(key, [("time", clock)])
}

/// Choices offered for a schedule, with their calendar expressions.
pub const SCHEDULE_CHOICES: [(&str, &str); 3] = [
  ("schedule.daily", crate::preset::Schedule::DAILY),
  ("schedule.weekly", crate::preset::Schedule::WEEKLY),
  ("schedule.hourly", "hourly"),
];

/// `Daily at 03:00` for the built-in choices, the expression otherwise.
pub fn schedule(texts: &Texts, schedule: &crate::preset::Schedule) -> String {
  SCHEDULE_CHOICES
    .iter()
    .find(|(_, expression)| *expression == schedule.on_calendar.trim())
    .map_or_else(|| schedule.on_calendar.clone(), |(key, _)| texts.tr(key))
}

/// A source of a preset as people read it.
pub fn source(texts: &Texts, source: &crate::preset::Source) -> String {
  use crate::preset::Source;
  match source {
    Source::Home => texts.tr("source.home"),
    Source::UserDir(kind) => texts.tr(&format!("source.{}", kind.name())),
    Source::Dotfiles => texts.tr("source.dotfiles"),
    Source::Path(path) => path.clone(),
  }
}

/// The sources of a preset on one line.
pub fn sources(texts: &Texts, sources: &[crate::preset::Source]) -> String {
  sources
    .iter()
    .map(|item| source(texts, item))
    .collect::<Vec<_>>()
    .join(", ")
}

/// A snapshot for lists: `Today, 03:00 · 1.2 GiB · a1b2c3d4`.
pub fn snapshot(texts: &Texts, snapshot: &crate::restic::Snapshot) -> String {
  let mut parts = vec![moment(texts, snapshot.time)];
  if let Some(summary) = &snapshot.summary {
    parts.push(bytes(summary.total_bytes_processed));
  }
  parts.push(snapshot.short_id.clone());
  parts.join(" · ")
}

#[cfg(test)]
mod tests {
  use super::*;
  use chrono::TimeZone;

  #[test]
  fn sizes_use_binary_units() {
    assert_eq!(bytes(12), "12 B");
    assert_eq!(bytes(1536), "1.5 KiB");
    assert_eq!(bytes(840 * 1024 * 1024), "840 MiB");
    assert_eq!(bytes(1_288_490_189), "1.2 GiB");
  }

  #[test]
  fn durations_are_short() {
    assert_eq!(duration_ms(45_000), "45 s");
    assert_eq!(duration_ms(200_000), "3 min 20 s");
    assert_eq!(duration_ms(7_500_000), "2 h 5 min");
  }

  #[test]
  fn distant_days_show_the_date() {
    let texts = Texts::for_locale("en-US");
    let now = Local
      .with_ymd_and_hms(2026, 12, 17, 12, 0, 0)
      .single()
      .expect("now");
    let old = Local
      .with_ymd_and_hms(2026, 12, 1, 3, 0, 0)
      .single()
      .expect("old")
      .with_timezone(&Utc);
    assert_eq!(moment_at(&texts, old, now), "2026-12-01 03:00");
    let today = Local
      .with_ymd_and_hms(2026, 12, 17, 9, 30, 0)
      .single()
      .expect("today")
      .with_timezone(&Utc);
    assert!(moment_at(&texts, today, now).contains("09:30"));
  }
}
