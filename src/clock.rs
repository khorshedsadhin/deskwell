//! The local date and time.

use std::time::Duration;

use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{
        SystemInformation::GetLocalTime,
        Time::{FileTimeToSystemTime, SystemTimeToFileTime},
    },
};

/// Windows counts time in steps of 100 nanoseconds.
const STEPS_PER_DAY: u64 = 24 * 60 * 60 * 10_000_000;

#[derive(Clone, Copy)]
pub struct LocalTime {
    /// Days since 1 January 1601, where Windows starts to count.
    pub day: u64,
    pub time_of_day: Duration,
}

impl LocalTime {
    pub fn now() -> Self {
        // SAFETY: no preconditions.
        let steps = to_steps(&unsafe { GetLocalTime() }).unwrap_or_default();
        Self {
            day: steps / STEPS_PER_DAY,
            time_of_day: Duration::from_nanos(steps % STEPS_PER_DAY * 100),
        }
    }

    /// Such as `13:05:09`.
    pub fn time_text(&self) -> String {
        let seconds = self.time_of_day.as_secs();
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}

/// Such as `2026-12-28`.
pub fn date_text(day: u64) -> String {
    let steps = day * STEPS_PER_DAY;
    let file_time = FILETIME {
        dwLowDateTime: steps as u32,
        dwHighDateTime: (steps >> 32) as u32,
    };
    let mut date = SYSTEMTIME::default();
    // SAFETY: both pointers are valid.
    unsafe {
        let _ = FileTimeToSystemTime(&file_time, &mut date);
    }
    format!("{:04}-{:02}-{:02}", date.wYear, date.wMonth, date.wDay)
}

/// Reads a date such as `2026-12-28`.
pub fn parse_date(text: &str) -> Option<u64> {
    let mut parts = text.split('-').map(|part| part.parse().ok());
    let date = SYSTEMTIME {
        wYear: parts.next()??,
        wMonth: parts.next()??,
        wDay: parts.next()??,
        ..Default::default()
    };
    Some(to_steps(&date)? / STEPS_PER_DAY)
}

/// Such as `Mon`.
pub fn weekday(day: u64) -> &'static str {
    // 1 January 1601 was a Monday.
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][(day % 7) as usize]
}

fn to_steps(time: &SYSTEMTIME) -> Option<u64> {
    let mut file_time = FILETIME::default();
    // SAFETY: both pointers are valid.
    unsafe { SystemTimeToFileTime(time, &mut file_time).ok()? };
    Some(u64::from(file_time.dwHighDateTime) << 32 | u64::from(file_time.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_survives_the_round_trip() {
        let day = parse_date("2026-12-28").unwrap();
        assert_eq!(date_text(day), "2026-12-28");
        assert_eq!(date_text(day + 4), "2027-01-01");
        assert_eq!(weekday(day), "Mon");
    }

    #[test]
    fn rejects_bad_dates() {
        assert_eq!(parse_date("2026-13-01"), None);
        assert_eq!(parse_date("hello"), None);
    }
}
