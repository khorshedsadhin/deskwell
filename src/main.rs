//! DeskWell reminds you to walk when you have been sitting at your PC too long.

mod app;
mod rules;
mod signals;
mod ui;

use std::{env, time::Duration};

use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

const DEFAULT_REMIND_MINUTES: u64 = 35;

fn main() -> windows::core::Result<()> {
    // `cargo run -- 1` reminds after 1 minute, to try it out quickly.
    let remind_minutes = env::args()
        .nth(1)
        .and_then(|minutes| minutes.parse().ok())
        .unwrap_or(DEFAULT_REMIND_MINUTES);

    // Keeps the popup sharp on scaled screens.
    // SAFETY: called before any window exists.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    signals::init()?;

    println!("Reminding after {remind_minutes} min of sitting. Press Ctrl+C to stop.");
    app::run(Duration::from_secs(remind_minutes * 60))
}
