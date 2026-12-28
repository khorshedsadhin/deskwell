//! Decides how long the reminder popup stays on the screen.

use std::time::Duration;

/// The popup hides once the user has been active for this long.
const HIDE_AFTER: Duration = Duration::from_secs(60);
/// With no input for this long, the user may have left.
const STILL_ACTIVE: Duration = Duration::from_secs(30);

/// Waits for the user, so that someone who took a walk while a video kept
/// playing still finds the popup when they are back.
pub struct PopupTime {
    last_input: Duration,
    active_since: Option<Duration>,
}

impl PopupTime {
    pub fn new(now: Duration) -> Self {
        Self {
            last_input: now,
            active_since: None,
        }
    }

    /// Whether the user has had the popup in front of them for long enough.
    pub fn is_over(&mut self, now: Duration, last_input: Duration) -> bool {
        if last_input > self.last_input {
            let was_away = last_input - self.last_input >= STILL_ACTIVE;
            if was_away || self.active_since.is_none() {
                self.active_since = Some(last_input);
            }
            self.last_input = last_input;
        }
        let is_active = now.saturating_sub(self.last_input) < STILL_ACTIVE;
        is_active
            && self
                .active_since
                .is_some_and(|since| now.saturating_sub(since) >= HIDE_AFTER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    /// The second at which the popup hides, when `has_input` tells in which
    /// seconds the mouse or keyboard is used.
    fn hides_at(has_input: impl Fn(u64) -> bool) -> Option<u64> {
        let mut popup = PopupTime::new(seconds(1000));
        let mut last_input = seconds(1000);
        (1..=1000).find(|&second| {
            let now = seconds(1000 + second);
            if has_input(second) {
                last_input = now;
            }
            popup.is_over(now, last_input)
        })
    }

    #[test]
    fn hides_after_a_minute_of_work() {
        assert_eq!(hides_at(|_| true), Some(61));
    }

    #[test]
    fn stays_while_nobody_is_there() {
        assert_eq!(hides_at(|_| false), None);
    }

    #[test]
    fn waits_for_someone_who_worked_on_a_little_and_then_left() {
        assert_eq!(hides_at(|second| second <= 10 || second >= 300), Some(360));
    }
}
