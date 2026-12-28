//! Saves the settings, the history, and a short log on this PC.
//!
//! Everything is plain text in `%LOCALAPPDATA%\DeskWell`.

use std::{
    env, fs,
    io::{Result, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use crate::clock::{LocalTime, date_text, parse_date};

/// The log helps to tune the time limits. It stops after the first week.
const LOG_DAYS: u64 = 7;

pub struct Storage {
    folder: PathBuf,
    /// The first day that is no longer logged.
    log_end: u64,
}

impl Storage {
    pub fn open() -> Result<Self> {
        let folder = env::var_os("LOCALAPPDATA").map_or_else(env::temp_dir, PathBuf::from);
        Self::open_in(folder.join("DeskWell"))
    }

    fn open_in(folder: PathBuf) -> Result<Self> {
        fs::create_dir_all(&folder)?;
        let first_day = fs::read_to_string(folder.join("log.txt"))
            .ok()
            .and_then(|log| parse_date(log.split(' ').next()?))
            .unwrap_or_else(|| LocalTime::now().day);
        Ok(Self {
            folder,
            log_end: first_day + LOG_DAYS,
        })
    }

    pub fn load_remind_minutes(&self) -> Option<u64> {
        let settings = fs::read_to_string(self.folder.join("settings.txt")).ok()?;
        settings
            .lines()
            .find_map(|line| line.strip_prefix("remind_minutes="))?
            .trim()
            .parse()
            .ok()
            .filter(|&minutes| minutes > 0)
    }

    pub fn save_remind_minutes(&self, minutes: u64) -> Result<()> {
        replace(
            &self.folder.join("settings.txt"),
            &format!("remind_minutes={minutes}\n"),
        )
    }

    /// Sitting time per day. Lines that cannot be read are skipped.
    pub fn load_history(&self) -> Vec<(u64, Duration)> {
        fs::read_to_string(self.folder.join("history.csv"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let (date, seconds) = line.split_once(',')?;
                let time = Duration::from_secs(seconds.trim().parse().ok()?);
                Some((parse_date(date)?, time))
            })
            .collect()
    }

    pub fn save_history(&self, days: impl Iterator<Item = (u64, Duration)>) -> Result<()> {
        let mut text = String::from("date,sitting_seconds\n");
        for (day, time) in days {
            text += &format!("{},{}\n", date_text(day), time.as_secs());
        }
        replace(&self.folder.join("history.csv"), &text)
    }

    pub fn log(&self, time: LocalTime, text: &str) -> Result<()> {
        if time.day >= self.log_end {
            return Ok(());
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join("log.txt"))?;
        writeln!(file, "{} {}  {text}", date_text(time.day), time.time_text())
    }
}

/// Writes a new file first and then swaps it in, so a crash cannot leave a
/// half written file.
fn replace(path: &Path, text: &str) -> Result<()> {
    let new = path.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens an empty folder for one test.
    fn open(name: &str) -> Storage {
        let folder = env::temp_dir().join(format!("deskwell-test-{name}"));
        let _ = fs::remove_dir_all(&folder);
        Storage::open_in(folder).unwrap()
    }

    #[test]
    fn settings_survive_a_restart() {
        let storage = open("settings");
        assert_eq!(storage.load_remind_minutes(), None);
        storage.save_remind_minutes(45).unwrap();
        storage.save_remind_minutes(60).unwrap();
        assert_eq!(storage.load_remind_minutes(), Some(60));
    }

    #[test]
    fn history_survives_a_restart_and_bad_lines() {
        let storage = open("history");
        let days = [
            (155_000, Duration::from_secs(90)),
            (155_001, Duration::from_secs(5)),
        ];
        storage.save_history(days.into_iter()).unwrap();
        let path = storage.folder.join("history.csv");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, text + "oops\n2026-12-28,many\n").unwrap();
        assert_eq!(storage.load_history(), days);
    }

    #[test]
    fn the_log_stops_after_a_week() {
        let storage = open("log");
        let mut time = LocalTime::now();
        storage.log(time, "first").unwrap();
        time.day += LOG_DAYS;
        storage.log(time, "too late").unwrap();

        let log = fs::read_to_string(storage.folder.join("log.txt")).unwrap();
        assert_eq!(log.lines().count(), 1);
        let reopened = Storage::open_in(storage.folder.clone()).unwrap();
        assert_eq!(reopened.log_end, storage.log_end);
    }
}
