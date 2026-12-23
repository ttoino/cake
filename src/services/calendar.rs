//! Calendar: stream events from a vdirsyncer vdir.
//!
//! Discovery: `$XDG_CONFIG_HOME/vdirsyncer/$PROFILE/<calendar.collection>/`.
//! Each collection is a directory of `.ics` files (one per event). We scan for
//! `VEVENT`s whose `DTSTART` falls within the current/previous/next month window
//! and surface a minimal `CalendarEvent`.
//!
//! The ICS parsing is intentionally a tiny line-oriented scanner — enough for a
//! PoC; `ical` can replace it later without touching this module's shape.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{Datelike, Local, NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

const POLL_INTERVAL: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarEvent {
    pub summary: String,
    pub date: NaiveDate,
    pub all_day: bool,
    pub start_time: Option<NaiveTime>,
}

/// Live calendar state emitted to the UI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalendarState {
    pub events: Vec<CalendarEvent>,
}

/// Resolve the vdir path for the given profile name under vdirsyncer's config.
pub fn vdir_root(profile: &str) -> anyhow::Result<PathBuf> {
    let xdg = xdg::BaseDirectories::with_prefix("vdirsyncer")?;
    let p = xdg.get_config_home().join(profile).join("calendar");
    Ok(p)
}

/// All `.ics` files across every collection directory under `root`.
fn vdir_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Ok(files) = fs::read_dir(&path)
        {
            for f in files.flatten() {
                let p = f.path();
                if p.extension().is_some_and(|e| e == "ics") {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Value of an ical property line `KEY;PARAM=VAL:value` (params stripped).
fn value_of(line: &str) -> Option<&str> {
    line.split_once(':').map(|(_, v)| v).map(str::trim)
}

/// Parse a minimal set of `DTSTART`/`SUMMARY`/`STATUS` lines out of `ics`.
fn parse_events(ics: &str, window: (NaiveDate, NaiveDate)) -> Vec<CalendarEvent> {
    // unfold continuation lines
    let mut raw: Vec<String> = Vec::new();
    for line in ics.lines() {
        if let Some(stripped) = line.strip_prefix([' ', '\t'])
            && let Some(last) = raw.last_mut()
        {
            last.push_str(stripped);
            continue;
        }
        raw.push(line.to_string());
    }
    let lines: Vec<&str> = raw.iter().map(|s| s.as_str()).collect();

    let mut events = Vec::new();
    let mut in_event = false;
    let mut summary: Option<String> = None;
    let mut dtstart: Option<String> = None;
    let mut status: Option<String> = None;
    for l in &lines {
        match l {
            s if s.starts_with("BEGIN:VEVENT") => {
                in_event = true;
                summary = None;
                dtstart = None;
                status = None;
            }
            s if in_event && s.starts_with("SUMMARY") => {
                summary = value_of(s).map(String::from);
            }
            s if in_event && s.starts_with("DTSTART") => {
                dtstart = value_of(s).map(String::from);
            }
            s if in_event && s.starts_with("STATUS") => {
                status = value_of(s).map(String::from);
            }
            s if in_event && s.starts_with("END:VEVENT") => {
                in_event = false;
                if status.as_deref() == Some("CANCELLED") {
                    continue;
                }
                let Some(summary) = summary.clone() else {
                    continue;
                };
                let Some(dt) = dtstart.clone() else { continue };
                if let Some(event) =
                    parse_dtstart(&dt).map(|(date, all_day, start_time)| CalendarEvent {
                        summary,
                        date,
                        all_day,
                        start_time,
                    })
                    && event.date >= window.0
                    && event.date <= window.1
                {
                    events.push(event);
                }
            }
            _ => {}
        }
    }
    events
}

/// Parse a `DTSTART` value (`YYYYMMDD` for all-day, `YYYYMMDDTHHMMSSZ` etc).
fn parse_dtstart(value: &str) -> Option<(NaiveDate, bool, Option<NaiveTime>)> {
    if let Some(date_part) = value.split('T').next() {
        let date = NaiveDate::parse_from_str(date_part, "%Y%m%d").ok()?;
        if value.contains('T') {
            // Strip a trailing Z and parse the fixed portion.
            let time_value = value.replacen("Z", "", 1);
            let time = NaiveTime::parse_from_str(time_value.split_once('T')?.1, "%H%M%S").ok();
            Some((date, false, time))
        } else {
            Some((date, true, None))
        }
    } else {
        None
    }
}

fn month_window(reference: NaiveDate) -> (NaiveDate, NaiveDate) {
    let year = reference.year();
    let month = reference.month();

    let prev = if month == 1 {
        NaiveDate::from_ymd_opt(year - 1, 12, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month - 1, 1)
    }
    .unwrap_or(reference);

    let after_next = match month {
        11 => NaiveDate::from_ymd_opt(year + 1, 1, 1),
        12 => NaiveDate::from_ymd_opt(year + 1, 2, 1),
        _ => NaiveDate::from_ymd_opt(year, month + 2, 1),
    }
    .unwrap_or(reference);
    let next_end = after_next.pred_opt().unwrap_or(reference);

    (prev, next_end)
}

fn load_window(profile: &str, window: (NaiveDate, NaiveDate)) -> Vec<CalendarEvent> {
    let root = match vdir_root(profile) {
        Ok(p) => p,
        Err(e) => {
            tracing::debug!("vdir root unavailable: {e}");
            return Vec::new();
        }
    };
    let mut all = Vec::new();
    for f in vdir_files(&root) {
        if let Ok(ics) = fs::read_to_string(&f) {
            all.extend(parse_events(&ics, window));
        }
    }
    all.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.start_time.cmp(&b.start_time))
            .then_with(|| a.summary.cmp(&b.summary))
    });
    all
}

/// Start the calendar service and return a stream of state updates.
pub fn start(profile: String, handle: tokio::runtime::Handle) -> ReceiverStream<CalendarState> {
    let (tx, rx) = mpsc::channel::<CalendarState>(1);

    handle.spawn(async move {
        loop {
            let window = month_window(Local::now().date_naive());
            let profile = profile.clone();
            let events =
                match tokio::task::spawn_blocking(move || load_window(&profile, window)).await {
                    Ok(events) => events,
                    Err(e) => {
                        tracing::warn!("calendar load task failed: {e}");
                        Vec::new()
                    }
                };
            if tx.send(CalendarState { events }).await.is_err() {
                return;
            }
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    });

    ReceiverStream::new(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_all_day_dtstart() {
        let (date, all_day, time) = parse_dtstart("20241010").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2024, 10, 10).unwrap());
        assert!(all_day);
        assert!(time.is_none());
    }

    #[test]
    fn parse_timed_dtstart() {
        let (date, all_day, time) = parse_dtstart("20241010T143000").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2024, 10, 10).unwrap());
        assert!(!all_day);
        assert_eq!(time, NaiveTime::from_hms_opt(14, 30, 0));
    }

    #[test]
    fn parse_timed_dtstart_with_z() {
        let (date, all_day, time) = parse_dtstart("20241010T143000Z").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2024, 10, 10).unwrap());
        assert!(!all_day);
        assert_eq!(time, NaiveTime::from_hms_opt(14, 30, 0));
    }

    #[test]
    fn parse_ics_filters_by_window_and_status() {
        let ics = r#"BEGIN:VCALENDAR
BEGIN:VEVENT
SUMMARY:Today event
DTSTART:20241010
STATUS:CONFIRMED
END:VEVENT
BEGIN:VEVENT
SUMMARY:Cancelled event
DTSTART:20241010
STATUS:CANCELLED
END:VEVENT
BEGIN:VEVENT
SUMMARY:Next month event
DTSTART:20241105
END:VEVENT
END:VCALENDAR"#;
        let today = NaiveDate::from_ymd_opt(2024, 10, 10).unwrap();
        let window_end = NaiveDate::from_ymd_opt(2024, 10, 31).unwrap();
        let events = parse_events(ics, (today, window_end));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].summary, "Today event");
        assert!(events[0].all_day);
    }

    #[test]
    fn month_window_covers_adjacent_months() {
        let oct_15 = NaiveDate::from_ymd_opt(2024, 10, 15).unwrap();
        let (start, end) = month_window(oct_15);
        assert_eq!(start, NaiveDate::from_ymd_opt(2024, 9, 1).unwrap());
        assert_eq!(end, NaiveDate::from_ymd_opt(2024, 11, 30).unwrap());

        let jan_15 = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
        let (start, end) = month_window(jan_15);
        assert_eq!(start, NaiveDate::from_ymd_opt(2023, 12, 1).unwrap());
        assert_eq!(end, NaiveDate::from_ymd_opt(2024, 2, 29).unwrap());
    }
}
