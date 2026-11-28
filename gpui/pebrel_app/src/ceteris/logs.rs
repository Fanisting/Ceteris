//! Persistent daily logs: `<data dir>/logs/<channel>-YYYY-MM-DD.log`, one
//! file per day, files older than seven days removed at start (Electron
//! `src/main/logger.ts`). `crate::logging` owns the logger; this module only
//! names, rolls and prunes the files.
//!
//! Do not delete anything here except files that match this naming scheme
//! for the running channel.

use std::fs::{File, OpenOptions};
use std::io::{self, LineWriter, Write};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

/// Days of logs kept, including today.
pub(crate) const KEEP_DAYS: i64 = 7;

/// `<data dir>/logs`.
pub(crate) fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

pub(crate) fn file_name(channel: &str, date: NaiveDate) -> String {
    format!("{channel}-{}.log", date.format("%Y-%m-%d"))
}

/// Date of a log file of `channel`, `None` for any other file.
fn file_date(channel: &str, name: &str) -> Option<NaiveDate> {
    let date = name.strip_prefix(channel)?.strip_prefix('-')?.strip_suffix(".log")?;
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

/// Remove this channel's log files older than [`KEEP_DAYS`] before `today`.
/// Returns how many files were removed.
///
/// # Errors
/// When the directory cannot be listed or a stale file cannot be removed.
pub(crate) fn prune(dir: &Path, channel: &str, today: NaiveDate) -> io::Result<usize> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut removed = 0;
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let Some(date) = file_date(channel, &name) else { continue };
        if (today - date).num_days() >= KEEP_DAYS && entry.file_type()?.is_file() {
            std::fs::remove_file(entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Append-only writer that switches to a new file when the local date
/// changes. The file is created on the first write, not at start.
pub(crate) struct DailyLog {
    dir: PathBuf,
    channel: &'static str,
    date: NaiveDate,
    file: Option<LineWriter<File>>,
}

impl DailyLog {
    pub(crate) fn new(dir: PathBuf, channel: &'static str) -> Self {
        Self { dir, channel, date: today(), file: None }
    }

    /// Path of today's file (whether or not it exists yet).
    pub(crate) fn path(&self) -> PathBuf {
        self.dir.join(file_name(self.channel, self.date))
    }

    fn current(&mut self) -> io::Result<&mut LineWriter<File>> {
        let now = today();
        if now != self.date || self.file.is_none() || !self.path().exists() {
            self.date = now;
            std::fs::create_dir_all(&self.dir)?;
            let file = OpenOptions::new().create(true).append(true).open(self.path())?;
            self.file = Some(LineWriter::new(file));
        }
        Ok(self.file.as_mut().expect("opened above"))
    }
}

impl Write for DailyLog {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.current()?.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.file.as_mut() {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn names_round_trip_and_other_files_are_ignored() {
        let day = date("2026-11-27");
        assert_eq!(file_name("stable", day), "stable-2026-11-27.log");
        assert_eq!(file_date("stable", "stable-2026-11-27.log"), Some(day));
        assert_eq!(file_date("stable", "beta-2026-11-27.log"), None);
        assert_eq!(file_date("stable", "stable-notes.log"), None);
        assert_eq!(file_date("stable", "stable-2026-11-27.txt"), None);
    }

    #[test]
    fn prune_removes_only_this_channels_files_older_than_seven_days() {
        let temp = tempfile::tempdir().unwrap();
        for name in [
            "stable-2026-11-20.log",
            "stable-2026-11-21.log",
            "stable-2026-11-27.log",
            "beta-2026-11-01.log",
            "notes.txt",
        ] {
            std::fs::write(temp.path().join(name), "x").unwrap();
        }
        assert_eq!(prune(temp.path(), "stable", date("2026-11-27")).unwrap(), 1);
        let mut left: Vec<_> = std::fs::read_dir(temp.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            ["beta-2026-11-01.log", "notes.txt", "stable-2026-11-21.log", "stable-2026-11-27.log"]
        );
        assert_eq!(prune(&temp.path().join("missing"), "stable", date("2026-11-27")).unwrap(), 0);
    }

    #[test]
    fn daily_log_creates_the_file_on_first_write_and_appends() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("logs");
        let mut log = DailyLog::new(dir.clone(), "dev");
        assert!(!dir.exists(), "nothing is created before the first line");
        writeln!(log, "first").unwrap();
        writeln!(log, "second").unwrap();
        log.flush().unwrap();
        assert_eq!(std::fs::read_to_string(log.path()).unwrap(), "first\nsecond\n");
        let mut again = DailyLog::new(dir, "dev");
        writeln!(again, "third").unwrap();
        again.flush().unwrap();
        assert_eq!(std::fs::read_to_string(again.path()).unwrap(), "first\nsecond\nthird\n");
    }
}
