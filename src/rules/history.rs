//! Adds up the sitting time of each day.

use std::{collections::BTreeMap, time::Duration};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// How many days the user sees, including today.
const SHOWN_DAYS: u64 = 7;

/// The same moment on both clocks: the one since the PC started, which the
/// timer uses, and the calendar.
#[derive(Clone, Copy)]
pub struct Moment {
    pub now: Duration,
    /// Counts days, so the day before is `day - 1`.
    pub day: u64,
    /// Time since midnight.
    pub time_of_day: Duration,
}

#[derive(Clone, Default)]
pub struct History {
    days: BTreeMap<u64, Duration>,
}

impl History {
    pub fn new(days: impl IntoIterator<Item = (u64, Duration)>) -> Self {
        Self {
            days: days.into_iter().collect(),
        }
    }

    /// Adds the time from `start` to `end`, split at midnight.
    pub fn add(&mut self, start: Duration, end: Duration, moment: Moment) {
        let mut end = end;
        let mut day = moment.day;
        let mut midnight = moment.now.saturating_sub(moment.time_of_day);
        loop {
            let time = end.saturating_sub(start.max(midnight));
            if !time.is_zero() {
                *self.days.entry(day).or_default() += time;
            }
            if start >= midnight {
                return;
            }
            end = end.min(midnight);
            midnight = midnight.saturating_sub(DAY);
            day -= 1;
        }
    }

    pub fn days(&self) -> impl Iterator<Item = (u64, Duration)> {
        self.days.iter().map(|(&day, &time)| (day, time))
    }

    /// The last 7 days, starting with today.
    pub fn last_days(&self, today: u64) -> impl Iterator<Item = (u64, Duration)> {
        (0..SHOWN_DAYS).map(move |ago| {
            let day = today - ago;
            (day, self.days.get(&day).copied().unwrap_or_default())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn hours(count: u64) -> Duration {
        Duration::from_secs(count * 60 * 60)
    }

    /// The PC started 100 hours ago, and it is 2 at night on day 50.
    const MOMENT: Moment = Moment {
        now: hours(100),
        day: 50,
        time_of_day: hours(2),
    };

    fn days(history: &History) -> Vec<(u64, Duration)> {
        history.days().collect()
    }

    #[test]
    fn adds_up_one_day() {
        let mut history = History::new([(50, hours(3))]);
        history.add(hours(98), hours(99), MOMENT);
        assert_eq!(days(&history), [(50, hours(4))]);
    }

    #[test]
    fn splits_at_midnight() {
        let mut history = History::default();
        history.add(hours(95), hours(100), MOMENT);
        assert_eq!(days(&history), [(49, hours(3)), (50, hours(2))]);
    }

    #[test]
    fn a_sitting_that_ended_yesterday_does_not_count_for_today() {
        let mut history = History::default();
        history.add(hours(90), hours(97), MOMENT);
        assert_eq!(days(&history), [(49, hours(7))]);
    }

    #[test]
    fn works_when_the_pc_started_today() {
        let mut history = History::default();
        let moment = Moment {
            now: hours(1),
            ..MOMENT
        };
        history.add(hours(0), hours(1), moment);
        assert_eq!(days(&history), [(50, hours(1))]);
    }

    #[test]
    fn shows_7_days_with_empty_ones() {
        let history = History::new([(50, hours(1)), (45, hours(2)), (40, hours(9))]);
        let shown: Vec<_> = history.last_days(50).collect();
        assert_eq!(shown.len(), 7);
        assert_eq!(shown[0], (50, hours(1)));
        assert_eq!(shown[1], (49, hours(0)));
        assert_eq!(shown[5], (45, hours(2)));
    }
}
