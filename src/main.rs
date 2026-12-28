//! DeskWell reminds you to walk when you have been sitting at your PC too long.
//!
//! For now it only prints the signals it detects, one line per change.

mod signals;

use std::{thread, time::Duration};

use signals::Signals;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Input older than this is shown as "none".
const RECENT_INPUT: Duration = Duration::from_secs(10);

fn main() -> windows::core::Result<()> {
    signals::init()?;
    println!("Watching signals. Press Ctrl+C to stop.");

    let mut last_line = String::new();
    loop {
        let line = describe(&Signals::read()?);
        if line != last_line {
            println!("{}  {line}", clock());
            last_line = line;
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn describe(signals: &Signals) -> String {
    let input = if signals.idle < RECENT_INPUT {
        "recent"
    } else {
        "none"
    };
    let microphone = if signals.microphone_apps.is_empty() {
        "off".to_string()
    } else {
        signals.microphone_apps.join(", ")
    };
    let video = if signals.video_playing {
        "playing"
    } else {
        "off"
    };
    let pc = if signals.locked { "locked" } else { "unlocked" };
    format!("input: {input:<6} | video: {video:<7} | pc: {pc:<8} | microphone: {microphone}")
}

fn clock() -> String {
    // SAFETY: GetLocalTime has no preconditions.
    let now = unsafe { GetLocalTime() };
    format!("{:02}:{:02}:{:02}", now.wHour, now.wMinute, now.wSecond)
}
