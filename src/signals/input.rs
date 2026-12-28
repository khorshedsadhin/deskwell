//! Mouse and keyboard activity.

use std::time::Duration;

use windows::{
    Win32::{
        System::SystemInformation::GetTickCount64,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    },
    core::Result,
};

/// Both times are measured from the moment the PC started, including sleep.
pub struct Input {
    pub now: Duration,
    pub last_input: Duration,
}

pub fn read() -> Result<Input> {
    let mut last_input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `last_input` is valid and its size is set.
    let now = unsafe {
        GetLastInputInfo(&mut last_input).ok()?;
        // Read the clock second, so it is never behind the last input.
        GetTickCount64()
    };
    Ok(Input {
        now: Duration::from_millis(now),
        last_input: Duration::from_millis(full_tick(last_input.dwTime, now)),
    })
}

/// Windows gives the last input as a 32-bit tick, which starts again from 0
/// about every 49.7 days. This turns it into a tick that never restarts.
fn full_tick(tick: u32, now: u64) -> u64 {
    let elapsed = (now as u32).wrapping_sub(tick);
    now.saturating_sub(elapsed.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESTART: u64 = 1 << 32;

    #[test]
    fn keeps_a_tick_from_before_the_first_restart() {
        assert_eq!(full_tick(1_000, 3_500), 1_000);
    }

    #[test]
    fn handles_a_restart_since_the_last_input() {
        assert_eq!(full_tick(u32::MAX - 99, RESTART + 400), RESTART - 100);
    }
}
