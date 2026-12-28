//! DeskWell reminds you to walk when you have been sitting at your PC too long.
//!
//! For now it runs in the terminal. It prints the signals it detects, one line
//! per change, and the reminders.

mod rules;
mod signals;

use std::{env, thread, time::Duration};

use rules::{
    call::CallSound,
    timer::{Activity, Event, Timer},
};
use signals::Signals;
use windows::Win32::System::SystemInformation::GetLocalTime;

const DEFAULT_REMIND_MINUTES: u64 = 35;
/// Input older than this is shown as "none".
const RECENT_INPUT: Duration = Duration::from_secs(10);

fn main() -> windows::core::Result<()> {
    // `cargo run -- 1` reminds after 1 minute, to try it out quickly.
    let remind_minutes = env::args()
        .nth(1)
        .and_then(|minutes| minutes.parse().ok())
        .unwrap_or(DEFAULT_REMIND_MINUTES);

    signals::init()?;
    println!("Reminding after {remind_minutes} min of sitting. Press Ctrl+C to stop.");

    let mut timer = Timer::new(
        Signals::read()?.now,
        Duration::from_secs(remind_minutes * 60),
    );
    let mut call_sound = CallSound::default();
    let mut last_line = String::new();
    loop {
        let signals = Signals::read()?;
        let line = describe(&signals);
        if line != last_line {
            println!("{}  {line}", clock());
            last_line = line;
        }

        let was_away = timer.sitting_time(signals.now).is_none();
        match timer.tick(activity(&signals, &mut call_sound)) {
            Some(Event::Remind) => {
                let minutes = timer.sitting_time(signals.now).map_or(0, whole_minutes);
                println!(
                    "{}  REMINDER: sitting for {minutes} min. Time to get up and take a short walk.",
                    clock()
                );
            }
            Some(Event::SittingEnded { start, end }) => {
                println!(
                    "{}  Break. You sat for {} min.",
                    clock(),
                    whole_minutes(end.saturating_sub(start))
                );
            }
            None if was_away && timer.sitting_time(signals.now).is_some() => {
                println!("{}  Welcome back. Counting from 0.", clock());
            }
            None => {}
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn activity(signals: &Signals, call_sound: &mut CallSound) -> Activity {
    let muted_call = call_sound.is_call(signals.now, !signals.call_sound_apps.is_empty());
    Activity {
        now: signals.now,
        last_input: signals.last_input,
        media: signals.video_playing || !signals.microphone_apps.is_empty() || muted_call,
        locked: signals.locked,
    }
}

fn describe(signals: &Signals) -> String {
    let input = if signals.now.saturating_sub(signals.last_input) < RECENT_INPUT {
        "recent"
    } else {
        "none"
    };
    let video = if signals.video_playing {
        "playing"
    } else {
        "off"
    };
    let pc = if signals.locked { "locked" } else { "unlocked" };
    let microphone = app_list(&signals.microphone_apps);
    let call_sound = app_list(&signals.call_sound_apps);
    format!(
        "input: {input:<6} | video: {video:<7} | pc: {pc:<8} | microphone: {microphone:<11} | call sound: {call_sound}"
    )
}

fn app_list(apps: &[String]) -> String {
    if apps.is_empty() {
        "off".to_string()
    } else {
        apps.join(", ")
    }
}

fn whole_minutes(time: Duration) -> u64 {
    time.as_secs() / 60
}

fn clock() -> String {
    // SAFETY: GetLocalTime has no preconditions.
    let now = unsafe { GetLocalTime() };
    format!("{:02}:{:02}:{:02}", now.wHour, now.wMinute, now.wSecond)
}
