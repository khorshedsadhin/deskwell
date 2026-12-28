//! Mouse and keyboard activity.

use std::time::Duration;

use windows::{
    Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    },
    core::Result,
};

/// Time since the last mouse or keyboard input.
pub fn idle_time() -> Result<Duration> {
    let mut last_input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `last_input` is valid and its size is set.
    let now = unsafe {
        GetLastInputInfo(&mut last_input).ok()?;
        GetTickCount()
    };
    Ok(elapsed(last_input.dwTime, now))
}

/// Time between two tick counts. Windows restarts the count from 0 about
/// every 49.7 days, so a later tick can be the smaller number.
fn elapsed(from: u32, to: u32) -> Duration {
    Duration::from_millis(to.wrapping_sub(from).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_time_between_ticks() {
        assert_eq!(elapsed(1_000, 3_500), Duration::from_millis(2_500));
    }

    #[test]
    fn survives_the_tick_count_restart() {
        assert_eq!(elapsed(u32::MAX - 99, 400), Duration::from_millis(500));
    }
}
