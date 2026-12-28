//! DeskWell reminds you to walk when you have been sitting at your PC too long.

// The released app has no terminal window. `cargo run` keeps it for the log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clock;
mod rules;
mod signals;
mod startup;
mod storage;
mod ui;

use std::env;

use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
    },
    core::{Result, w},
};

fn main() -> Result<()> {
    if is_already_running()? {
        println!("DeskWell is already running. Look for its icon next to the clock.");
        return Ok(());
    }
    // `cargo run -- 1` reminds after 1 minute, to try it out quickly.
    let remind_minutes = env::args()
        .nth(1)
        .and_then(|minutes| minutes.parse().ok())
        .filter(|&minutes| minutes > 0);

    signals::init()?;
    app::run(remind_minutes)
}

/// Two copies would remind twice and overwrite each other's history.
fn is_already_running() -> Result<bool> {
    // SAFETY: the name is a fixed string. The mutex stays open on purpose, and
    // Windows closes it when the app ends.
    unsafe {
        CreateMutexW(None, false, w!("DeskWell"))?;
        Ok(GetLastError() == ERROR_ALREADY_EXISTS)
    }
}
