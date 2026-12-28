//! Counts sitting time, notices breaks, and decides when to remind.
//!
//! All times are measured from the moment the PC started.

use std::time::Duration;

/// A quiet spell this long is a break. Shorter ones may be reading.
const BREAK_AFTER: Duration = minutes(15);
/// After a reminder a shorter quiet spell is enough, because the suggested
/// walk is only 5 minutes.
const BREAK_AFTER_REMINDER: Duration = minutes(3);
/// An ignored reminder comes back after this long.
const REPEAT_AFTER: Duration = minutes(10);
/// Stay quiet after this many reminders.
const MAX_REMINDERS: u32 = 3;

/// What the PC looks like at one moment.
#[derive(Clone, Copy)]
pub struct Activity {
    pub now: Duration,
    /// When the mouse or keyboard was last used.
    pub last_input: Duration,
    /// A call or a video is running.
    pub media: bool,
    pub locked: bool,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Time to show the reminder.
    Remind,
    /// The user left. `end` is when they left, not when it was noticed.
    SittingEnded { start: Duration, end: Duration },
}

pub struct Timer {
    remind_after: Duration,
    state: State,
}

enum State {
    Sitting(Sitting),
    Away {
        since: Duration,
        /// Media was left running, so only input shows that the user is back.
        needs_input: bool,
    },
}

struct Sitting {
    start: Duration,
    last_signal: Duration,
    last_input: Duration,
    next_reminder: Option<Duration>,
    reminders: u32,
    first_reminder: Duration,
    last_reminder: Duration,
}

impl Timer {
    /// Starts counting at `now`, because someone just started the app.
    pub fn new(now: Duration, remind_after: Duration) -> Self {
        Self {
            remind_after,
            state: State::Sitting(Sitting::new(now, remind_after)),
        }
    }

    /// How long the user has been sitting, or `None` while they are away.
    pub fn sitting_time(&self, now: Duration) -> Option<Duration> {
        match &self.state {
            State::Sitting(sitting) => Some(now.saturating_sub(sitting.start)),
            State::Away { .. } => None,
        }
    }

    /// Call this about once a second with the current activity.
    pub fn tick(&mut self, activity: Activity) -> Option<Event> {
        match &mut self.state {
            State::Away { since, needs_input } => {
                let is_back = activity.last_input > *since || (activity.media && !*needs_input);
                if is_back && !activity.locked {
                    self.state = State::Sitting(Sitting::new(activity.now, self.remind_after));
                }
                None
            }
            State::Sitting(sitting) => {
                let start = sitting.start;
                if let Some(end) = sitting.break_start(activity) {
                    // Input during the lock screen comes later than `now`.
                    let since = if activity.locked { activity.now } else { end };
                    self.state = State::Away {
                        since,
                        needs_input: false,
                    };
                    return Some(Event::SittingEnded { start, end });
                }
                sitting.record(activity);
                if sitting.walked_away(activity.now) {
                    let end = sitting.last_input;
                    self.state = State::Away {
                        since: activity.now,
                        needs_input: true,
                    };
                    return Some(Event::SittingEnded { start, end });
                }
                sitting.remind(activity.now).then_some(Event::Remind)
            }
        }
    }
}

impl Sitting {
    fn new(now: Duration, remind_after: Duration) -> Self {
        Self {
            start: now,
            last_signal: now,
            last_input: now,
            next_reminder: Some(now + remind_after),
            reminders: 0,
            first_reminder: Duration::ZERO,
            last_reminder: Duration::ZERO,
        }
    }

    /// When the user left, if this moment shows that they are on a break.
    fn break_start(&self, activity: Activity) -> Option<Duration> {
        let limit = if self.reminders > 0 {
            BREAK_AFTER_REMINDER
        } else {
            BREAK_AFTER
        };
        let quiet_since = self.last_signal.max(self.last_reminder);
        // The first signal after a long gap, such as sleep, ends the quiet
        // spell but does not undo it.
        let quiet_until = if !activity.media && activity.last_input > quiet_since {
            activity.last_input
        } else {
            activity.now
        };
        let is_break = activity.locked || quiet_until.saturating_sub(quiet_since) >= limit;
        is_break.then_some(quiet_since)
    }

    fn record(&mut self, activity: Activity) {
        self.last_input = self.last_input.max(activity.last_input);
        self.last_signal = self.last_signal.max(self.last_input);
        if activity.media {
            self.last_signal = activity.now;
        }
    }

    /// Every reminder passed with no input, so the media is playing to an
    /// empty chair.
    fn walked_away(&self, now: Duration) -> bool {
        self.reminders >= MAX_REMINDERS
            && self.last_input < self.first_reminder
            && now.saturating_sub(self.last_reminder) >= BREAK_AFTER_REMINDER
    }

    /// Whether a reminder is due now. If so, plans the next one.
    fn remind(&mut self, now: Duration) -> bool {
        if self.next_reminder.is_none_or(|time| now < time) {
            return false;
        }
        if self.reminders == 0 {
            self.first_reminder = now;
        }
        self.last_reminder = now;
        self.reminders += 1;
        self.next_reminder = (self.reminders < MAX_REMINDERS).then_some(now + REPEAT_AFTER);
        true
    }
}

const fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend PC. Its clock starts at 1000 minutes.
    struct Pc {
        timer: Timer,
        activity: Activity,
        /// Every event, with the minute it happened.
        events: Vec<(u64, Event)>,
    }

    const START: Duration = minutes(1000);

    impl Pc {
        fn new() -> Self {
            Self {
                timer: Timer::new(START, minutes(35)),
                activity: Activity {
                    now: START,
                    last_input: START,
                    media: false,
                    locked: false,
                },
                events: Vec::new(),
            }
        }

        fn tick(&mut self) {
            if let Some(event) = self.timer.tick(self.activity) {
                let minute = (self.activity.now - START).as_secs() / 60;
                self.events.push((minute, event));
            }
        }

        /// Time passes with nobody touching the mouse or keyboard.
        fn idle(&mut self, count: u64) {
            for _ in 0..count * 60 {
                self.activity.now += Duration::from_secs(1);
                self.tick();
            }
        }

        fn work(&mut self, count: u64) {
            for _ in 0..count * 60 {
                self.activity.now += Duration::from_secs(1);
                self.activity.last_input = self.activity.now;
                self.tick();
            }
        }

        fn sitting_minutes(&self) -> Option<u64> {
            let time = self.timer.sitting_time(self.activity.now)?;
            Some(time.as_secs() / 60)
        }
    }

    fn ended(start: u64, end: u64) -> Event {
        Event::SittingEnded {
            start: START + minutes(start),
            end: START + minutes(end),
        }
    }

    #[test]
    fn reminds_three_times_then_stays_quiet() {
        let mut pc = Pc::new();
        pc.work(120);
        assert_eq!(
            pc.events,
            [
                (35, Event::Remind),
                (45, Event::Remind),
                (55, Event::Remind)
            ]
        );
        assert_eq!(pc.sitting_minutes(), Some(120));
    }

    #[test]
    fn reading_for_14_minutes_is_not_a_break() {
        let mut pc = Pc::new();
        pc.work(10);
        pc.idle(14);
        pc.work(1);
        assert_eq!(pc.events, []);
        assert_eq!(pc.sitting_minutes(), Some(25));
    }

    #[test]
    fn a_break_does_not_count_the_time_away() {
        let mut pc = Pc::new();
        pc.work(10);
        pc.idle(20);
        assert_eq!(pc.events, [(25, ended(0, 10))]);
        assert_eq!(pc.sitting_minutes(), None);
    }

    #[test]
    fn counting_starts_again_after_a_break() {
        let mut pc = Pc::new();
        pc.work(10);
        pc.idle(20);
        pc.work(35);
        assert_eq!(pc.events.len(), 1);
        pc.work(1);
        assert_eq!(pc.events[1], (65, Event::Remind));
    }

    #[test]
    fn a_short_walk_after_a_reminder_is_a_break() {
        let mut pc = Pc::new();
        pc.work(36);
        pc.idle(5);
        assert_eq!(pc.events, [(35, Event::Remind), (39, ended(0, 36))]);
    }

    #[test]
    fn quiet_time_before_a_reminder_does_not_cut_the_3_minutes_short() {
        let mut pc = Pc::new();
        pc.work(25);
        pc.idle(12);
        assert_eq!(pc.events, [(35, Event::Remind)]);
        pc.idle(1);
        assert_eq!(pc.events[1], (38, ended(0, 35)));
    }

    #[test]
    fn a_video_or_call_counts_as_sitting() {
        let mut pc = Pc::new();
        pc.activity.media = true;
        pc.idle(35);
        assert_eq!(pc.events, [(35, Event::Remind)]);
    }

    #[test]
    fn media_left_running_ends_after_all_reminders() {
        let mut pc = Pc::new();
        pc.work(20);
        pc.activity.media = true;
        pc.idle(60);
        assert_eq!(pc.events[3..], [(58, ended(0, 20))]);
        assert_eq!(pc.sitting_minutes(), None);
        pc.work(1);
        assert_eq!(pc.sitting_minutes(), Some(0));
    }

    #[test]
    fn input_during_a_video_shows_the_user_is_there() {
        let mut pc = Pc::new();
        pc.activity.media = true;
        pc.idle(40);
        pc.work(1);
        pc.idle(40);
        assert_eq!(pc.events.len(), 3);
        assert_eq!(pc.sitting_minutes(), Some(81));
    }

    #[test]
    fn locking_is_a_break_even_during_a_call() {
        let mut pc = Pc::new();
        pc.activity.media = true;
        pc.work(10);
        pc.activity.locked = true;
        pc.idle(2);
        assert_eq!(pc.events, [(10, ended(0, 10))]);
        assert_eq!(pc.sitting_minutes(), None);
        pc.activity.locked = false;
        pc.work(1);
        assert_eq!(pc.sitting_minutes(), Some(0));
    }

    #[test]
    fn sleep_is_a_break_even_if_input_wakes_the_pc() {
        let mut pc = Pc::new();
        pc.work(10);
        pc.activity.now += minutes(60);
        pc.activity.last_input = pc.activity.now;
        pc.tick();
        assert_eq!(pc.events, [(70, ended(0, 10))]);
        pc.work(1);
        assert_eq!(pc.sitting_minutes(), Some(0));
    }
}
