//! The service's log files (SERVICE-BATCH.md 1.6): one file a day for the
//! service (`daemon-YYYY-MM-DD.log`) and one for rclone
//! (`rclone-YYYY-MM-DD.log`), in the state folder's `logs`, kept for 14
//! days. Older ones are removed at the start and once a day, so Advanced's
//! "Kept for 14 days" is true. They never leave the computer.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use chrono::NaiveDate;

/// Days of files kept: today's and the 13 before it.
pub const KEEP_DAYS: i64 = 14;
/// The files the service writes, by the start of their names.
pub const STEMS: [&str; 3] = ["daemon", "rclone", "update"];

type Today = Box<dyn Fn() -> NaiveDate + Send + Sync>;

/// Appends to the day's file, starting a new one when the day changes.
pub struct DailyLog {
    dir: PathBuf,
    stem: String,
    today: Today,
    open: Mutex<Option<(NaiveDate, File)>>,
}

impl DailyLog {
    /// The day by this computer's clock and time zone.
    pub fn new(dir: impl Into<PathBuf>, stem: &str) -> Self {
        Self::with_today(dir, stem, || chrono::Local::now().date_naive())
    }

    /// With a clock of the caller's (tests).
    pub fn with_today(
        dir: impl Into<PathBuf>,
        stem: &str,
        today: impl Fn() -> NaiveDate + Send + Sync + 'static,
    ) -> Self {
        Self {
            dir: dir.into(),
            stem: stem.to_string(),
            today: Box::new(today),
            open: Mutex::new(None),
        }
    }

    pub fn path_for(&self, day: NaiveDate) -> PathBuf {
        day_file(&self.dir, &self.stem, day)
    }

    /// Append `buf`; an error to write is dropped (a log line is never
    /// worth stopping the service for).
    pub fn write_bytes(&self, buf: &[u8]) {
        let day = (self.today)();
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if open.as_ref().map(|(d, _)| *d) != Some(day) {
            let _ = std::fs::create_dir_all(&self.dir);
            *open = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.path_for(day))
                .ok()
                .map(|f| (day, f));
        }
        if let Some((_, f)) = open.as_mut() {
            let _ = f.write_all(buf);
        }
    }

    /// One line (rclone's, which come without their line end).
    pub fn line(&self, l: &str) {
        let mut s = String::with_capacity(l.len() + 2);
        s.push_str(l);
        s.push_str(if cfg!(windows) { "\r\n" } else { "\n" });
        self.write_bytes(s.as_bytes());
    }
}

pub fn day_file(dir: &Path, stem: &str, day: NaiveDate) -> PathBuf {
    dir.join(format!("{stem}-{}.log", day.format("%Y-%m-%d")))
}

/// The day in a daily file's name, if `name` is one of the service's.
fn day_of(name: &str) -> Option<NaiveDate> {
    let base = name.strip_suffix(".log")?;
    STEMS.iter().find_map(|stem| {
        let date = base.strip_prefix(stem)?.strip_prefix('-')?;
        NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
    })
}

/// Remove the daily files older than [`KEEP_DAYS`] days, and the single
/// files of earlier versions (`daemon.log`, `rclone.log`) once nothing has
/// been written to them for as long. Nothing else in `dir` is touched.
/// Returns what was removed.
pub fn prune(dir: &Path, today: NaiveDate, now: SystemTime) -> Vec<PathBuf> {
    let oldest_kept = today - chrono::Duration::days(KEEP_DAYS - 1);
    let keep_for = Duration::from_secs(KEEP_DAYS as u64 * 24 * 60 * 60);
    let mut gone = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return gone;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let old = match day_of(&name) {
            Some(day) => day < oldest_kept,
            None if STEMS.iter().any(|s| name == format!("{s}.log")) => e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age > keep_for),
            None => false,
        };
        if old && e.file_type().is_ok_and(|t| t.is_file()) && std::fs::remove_file(e.path()).is_ok() {
            gone.push(e.path());
        }
    }
    gone.sort();
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_new_file_each_day_appending_within_the_day() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let start = day("2026-12-21");
        let offset = Arc::new(AtomicI64::new(0));
        let o = offset.clone();
        let log = DailyLog::with_today(dir.path(), "daemon", move || {
            start + chrono::Duration::days(o.load(Ordering::SeqCst))
        });
        log.line("one");
        log.line("two");
        offset.store(1, Ordering::SeqCst);
        log.line("three");
        let read = |d: &str| std::fs::read_to_string(dir.path().join(format!("daemon-{d}.log"))).unwrap();
        let nl = if cfg!(windows) { "\r\n" } else { "\n" };
        assert_eq!(read("2026-12-21"), format!("one{nl}two{nl}"));
        assert_eq!(read("2026-12-22"), format!("three{nl}"));
        // Started again on the same day: appended, not replaced.
        let again = DailyLog::with_today(dir.path(), "daemon", move || day("2026-12-22"));
        again.line("four");
        assert_eq!(read("2026-12-22"), format!("three{nl}four{nl}"));
    }

    #[test]
    fn prune_keeps_fourteen_days_and_nothing_else_is_touched() {
        let dir = arborclone_testdir::tempdir().unwrap();
        let today = day("2026-12-21");
        for d in ["2026-12-07", "2026-12-08", "2026-12-21", "2025-01-01"] {
            for stem in STEMS {
                std::fs::write(day_file(dir.path(), stem, day(d)), b"x").unwrap();
            }
        }
        let others = [
            "notes.txt",
            "daemon-bad.log",
            "other-2020-01-01.log",
            "daemon-2020-01-01.txt",
        ];
        for o in others {
            std::fs::write(dir.path().join(o), b"keep").unwrap();
        }
        // Earlier versions' single files: kept while recent.
        std::fs::write(dir.path().join("daemon.log"), b"old version").unwrap();
        std::fs::write(dir.path().join("rclone.log"), b"old version").unwrap();
        let now = SystemTime::now();
        let gone = prune(dir.path(), today, now);
        let names: Vec<String> = gone
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "daemon-2025-01-01.log",
                "daemon-2026-12-07.log",
                "rclone-2025-01-01.log",
                "rclone-2026-12-07.log",
                "update-2025-01-01.log",
                "update-2026-12-07.log"
            ],
            "the 14 days are 8 to 21 December"
        );
        for kept in [
            "daemon-2026-12-08.log",
            "rclone-2026-12-21.log",
            "daemon.log",
            "rclone.log",
        ] {
            assert!(dir.path().join(kept).exists(), "{kept}");
        }
        for o in others {
            assert!(dir.path().join(o).exists(), "{o}");
        }
        // 15 days on, the single files have had nothing written for longer
        // than 14 days.
        let later = now + Duration::from_secs(15 * 24 * 60 * 60);
        let gone = prune(dir.path(), today + chrono::Duration::days(15), later);
        assert!(gone.iter().any(|p| p.ends_with("daemon.log")), "{gone:?}");
        assert!(gone.iter().any(|p| p.ends_with("rclone.log")), "{gone:?}");
        for o in others {
            assert!(dir.path().join(o).exists(), "{o}");
        }
    }
}
