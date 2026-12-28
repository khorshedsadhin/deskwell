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
/// With no input for this long, the user may have been up for a walk.
const MAYBE_GOT_UP: Duration = minutes(3);
/// After this many reminders in a row, the next ones come less often.
const QUICK_REMINDERS: u32 = 3;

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
    paused_until: Option<Duration>,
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
    next_reminder: Duration,
    reminders: u32,
    first_reminder: Duration,
    last_reminder: Duration,
    /// The latest time with no input that was long enough for a walk.
    last_gap: Option<Gap>,
}

#[derive(Clone, Copy)]
struct Gap {
    start: Duration,
    end: Duration,
}

impl Timer {
    /// Starts counting at `now`, because someone just started the app.
    pub fn new(now: Duration, remind_after: Duration) -> Self {
        Self {
            remind_after,
            paused_until: None,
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

    /// Start and last known moment of the current sitting.
    pub fn current_sitting(&self) -> Option<(Duration, Duration)> {
        match &self.state {
            State::Sitting(sitting) => Some((sitting.start, sitting.last_signal)),
            State::Away { .. } => None,
        }
    }

    pub fn set_remind_after(&mut self, remind_after: Duration) {
        self.remind_after = remind_after;
        if let State::Sitting(sitting) = &mut self.state {
            if sitting.reminders == 0 {
                sitting.next_reminder = sitting.start + remind_after;
            } else if sitting.reminders >= QUICK_REMINDERS {
                sitting.next_reminder = sitting.last_reminder + remind_after;
            }
        }
    }

    /// Holds back reminders until the given time. Sitting still counts, so a
    /// reminder that became due comes right after the pause.
    pub fn pause(&mut self, until: Duration) {
        self.paused_until = Some(until);
    }

    pub fn resume(&mut self) {
        self.paused_until = None;
    }

    /// How much longer reminders are paused.
    pub fn pause_left(&self, now: Duration) -> Option<Duration> {
        self.paused_until?
            .checked_sub(now)
            .filter(|left| !left.is_zero())
    }

    /// The user says they got up. Counts again from their return, or from now
    /// if the walk was too short to notice.
    pub fn got_up(&mut self, now: Duration) -> Option<Event> {
        let State::Sitting(sitting) = &mut self.state else {
            return None;
        };
        // A gap from before the reminder is not the walk they mean.
        let gap = sitting
            .gap(now)
            .filter(|gap| gap.end > sitting.last_reminder)
            .unwrap_or(Gap {
                start: now,
                end: now,
            });
        let start = sitting.start;
        *sitting = Sitting::new(gap.end, self.remind_after);
        Some(Event::SittingEnded {
            start,
            end: gap.start,
        })
    }

    /// The user asks for the reminder again in 10 minutes.
    pub fn snooze(&mut self, now: Duration) {
        if let State::Sitting(sitting) = &mut self.state {
            sitting.next_reminder = now + REPEAT_AFTER;
        }
    }

    /// Call this about once a second with the current activity.
    pub fn tick(&mut self, activity: Activity) -> Option<Event> {
        let is_paused = self.pause_left(activity.now).is_some();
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
                (!is_paused && sitting.remind(activity.now, self.remind_after))
                    .then_some(Event::Remind)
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
            next_reminder: now + remind_after,
            reminders: 0,
            first_reminder: Duration::ZERO,
            last_reminder: Duration::ZERO,
            last_gap: None,
        }
    }

    /// The latest gap, including one that is still going on.
    fn gap(&self, now: Duration) -> Option<Gap> {
        Gap::between(self.last_input, now).or(self.last_gap)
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
        self.last_gap = Gap::between(self.last_input, activity.last_input).or(self.last_gap);
        self.last_input = self.last_input.max(activity.last_input);
        self.last_signal = self.last_signal.max(self.last_input);
        if activity.media {
            self.last_signal = activity.now;
        }
    }

    /// The first reminders all passed with no input, so the media is playing
    /// to an empty chair.
    fn walked_away(&self, now: Duration) -> bool {
        self.reminders >= QUICK_REMINDERS
            && self.last_input < self.first_reminder
            && now.saturating_sub(self.last_reminder) >= BREAK_AFTER_REMINDER
    }

    /// Whether a reminder is due now. If so, plans the next one.
    fn remind(&mut self, now: Duration, remind_after: Duration) -> bool {
        if now < self.next_reminder {
            return false;
        }
        if self.reminders == 0 {
            self.first_reminder = now;
        }
        self.last_reminder = now;
        self.reminders += 1;
        self.next_reminder = now
            + if self.reminders < QUICK_REMINDERS {
                REPEAT_AFTER
            } else {
                remind_after
            };
        true
    }
}

impl Gap {
    fn between(start: Duration, end: Duration) -> Option<Self> {
        (end.saturating_sub(start) >= MAYBE_GOT_UP).then_some(Self { start, end })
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
    fn keeps_reminding_less_often_after_three_reminders() {
        let mut pc = Pc::new();
        pc.work(130);
        assert_eq!(
            pc.events,
            [
                (35, Event::Remind),
                (45, Event::Remind),
                (55, Event::Remind),
                (90, Event::Remind),
                (125, Event::Remind)
            ]
        );
        assert_eq!(pc.sitting_minutes(), Some(130));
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
    fn a_walk_during_a_video_can_be_corrected() {
        let mut pc = Pc::new();
        pc.work(36);
        pc.activity.media = true;
        pc.idle(5);

        // The click comes before the next tick sees any input.
        let event = pc.timer.got_up(pc.activity.now);
        assert_eq!(event, Some(ended(0, 36)));
        assert_eq!(pc.sitting_minutes(), Some(0));
        pc.work(35);
        assert_eq!(pc.events, [(35, Event::Remind), (76, Event::Remind)]);
    }

    #[test]
    fn a_walk_can_be_corrected_later() {
        let mut pc = Pc::new();
        pc.work(36);
        pc.activity.media = true;
        pc.idle(5);
        pc.work(2);
        let event = pc.timer.got_up(pc.activity.now);
        assert_eq!(event, Some(ended(0, 36)));
        assert_eq!(pc.sitting_minutes(), Some(1));
    }

    #[test]
    fn a_walk_too_short_to_notice_counts_from_the_click() {
        let mut pc = Pc::new();
        pc.work(36);
        pc.idle(2);
        let event = pc.timer.got_up(pc.activity.now);
        assert_eq!(event, Some(ended(0, 38)));
        assert_eq!(pc.sitting_minutes(), Some(0));
        pc.work(35);
        assert_eq!(pc.events, [(35, Event::Remind), (73, Event::Remind)]);
    }

    #[test]
    fn a_gap_from_before_the_reminder_is_not_the_walk() {
        let mut pc = Pc::new();
        pc.work(1);
        pc.idle(5);
        pc.work(30);
        let event = pc.timer.got_up(pc.activity.now);
        assert_eq!(event, Some(ended(0, 36)));
        assert_eq!(pc.sitting_minutes(), Some(0));
    }

    #[test]
    fn snooze_reminds_in_10_minutes_even_after_three_reminders() {
        let mut pc = Pc::new();
        pc.work(57);
        pc.timer.snooze(pc.activity.now);
        pc.work(60);
        assert_eq!(pc.events[3..], [(67, Event::Remind), (102, Event::Remind)]);
    }

    #[test]
    fn a_pause_holds_back_reminders() {
        let mut pc = Pc::new();
        pc.work(30);
        pc.timer.pause(pc.activity.now + minutes(60));
        pc.work(59);
        assert_eq!(pc.events, []);
        pc.work(1);
        assert_eq!(pc.events, [(90, Event::Remind)]);
    }

    #[test]
    fn resuming_ends_a_pause_early() {
        let mut pc = Pc::new();
        pc.timer.pause(pc.activity.now + minutes(60));
        pc.work(10);
        pc.timer.resume();
        pc.work(25);
        assert_eq!(pc.events, [(35, Event::Remind)]);
    }

    #[test]
    fn a_new_reminder_time_counts_from_the_start() {
        let mut pc = Pc::new();
        pc.work(20);
        pc.timer.set_remind_after(minutes(45));
        pc.work(25);
        assert_eq!(pc.events, [(45, Event::Remind)]);
    }

    #[test]
    fn a_new_reminder_time_also_changes_the_later_reminders() {
        let mut pc = Pc::new();
        pc.work(60);
        pc.timer.set_remind_after(minutes(45));
        pc.work(45);
        assert_eq!(pc.events[3..], [(100, Event::Remind)]);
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
