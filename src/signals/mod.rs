//! Signals answer one question: is someone at the PC?
//!
//! Each file reads one signal from Windows. What the signals mean for the
//! timer is not decided here.

mod input;
mod lock;
mod microphone;
mod video;

use std::time::Duration;

use windows::{
    Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
    core::Result,
};

/// Everything DeskWell can tell about the PC at one moment.
pub struct Signals {
    /// Time since the last mouse or keyboard input.
    pub idle: Duration,
    /// Apps using the microphone, such as `Discord.exe`.
    pub microphone_apps: Vec<String>,
    pub video_playing: bool,
    pub locked: bool,
}

impl Signals {
    pub fn read() -> Result<Self> {
        Ok(Self {
            idle: input::idle_time()?,
            microphone_apps: microphone::apps_in_use()?,
            video_playing: video::is_playing()?,
            locked: lock::is_locked()?,
        })
    }
}

/// Prepares this thread for [`Signals::read`]. Call it once at startup.
pub fn init() -> Result<()> {
    // SAFETY: COM stays initialized until the process ends.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }
}
