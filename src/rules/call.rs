//! Tells a muted call apart from a short notification sound.

use std::time::Duration;

/// Notification sounds are over well before this.
const CALL_AFTER: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct CallSound {
    playing_since: Option<Duration>,
}

impl CallSound {
    /// Whether a call app has played sound long enough to be in a call.
    pub fn is_call(&mut self, now: Duration, playing: bool) -> bool {
        if !playing {
            self.playing_since = None;
            return false;
        }
        let since = *self.playing_since.get_or_insert(now);
        now.saturating_sub(since) >= CALL_AFTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[test]
    fn a_long_sound_is_a_call() {
        let mut sound = CallSound::default();
        assert!(!sound.is_call(seconds(100), true));
        assert!(!sound.is_call(seconds(109), true));
        assert!(sound.is_call(seconds(110), true));
    }

    #[test]
    fn two_notifications_are_not_a_call() {
        let mut sound = CallSound::default();
        assert!(!sound.is_call(seconds(100), true));
        assert!(!sound.is_call(seconds(103), false));
        assert!(!sound.is_call(seconds(112), true));
    }
}
