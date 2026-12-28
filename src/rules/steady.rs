//! Tells a signal that lasts, such as a call or a video, from a short blip.
//!
//! Notification sounds and apps that keep the screen on for a second look like
//! a call or a video at first, but nobody has to be at the PC for them.

use std::time::Duration;

/// Blips are over well before this.
const STEADY_AFTER: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Steady {
    on_since: Option<Duration>,
}

impl Steady {
    /// Whether the signal has been on without a pause for long enough.
    pub fn is_steady(&mut self, now: Duration, is_on: bool) -> bool {
        if !is_on {
            self.on_since = None;
            return false;
        }
        let since = *self.on_since.get_or_insert(now);
        now.saturating_sub(since) >= STEADY_AFTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[test]
    fn a_long_signal_is_steady() {
        let mut signal = Steady::default();
        assert!(!signal.is_steady(seconds(100), true));
        assert!(!signal.is_steady(seconds(109), true));
        assert!(signal.is_steady(seconds(110), true));
    }

    #[test]
    fn two_blips_are_not_steady() {
        let mut signal = Steady::default();
        assert!(!signal.is_steady(seconds(100), true));
        assert!(!signal.is_steady(seconds(103), false));
        assert!(!signal.is_steady(seconds(112), true));
    }
}
