//! Signals answer one question: is someone at the PC?
//!
//! Each file reads one signal from Windows. What the signals mean for the
//! timer is not decided here.

mod call;
mod input;
mod lock;
mod video;

use std::{fmt, time::Duration};

use windows::{
    Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
    core::Result,
};

/// Everything DeskWell can tell about the PC at one moment.
pub struct Signals {
    /// Time since the PC started, including sleep.
    pub now: Duration,
    /// When the mouse or keyboard was last used, on the same clock as `now`.
    pub last_input: Duration,
    /// Apps using the microphone, such as `Discord.exe`.
    pub microphone_apps: Vec<String>,
    /// Call apps playing sound, which can mean a call with the user muted.
    pub call_sound_apps: Vec<String>,
    pub video_playing: bool,
    pub locked: bool,
}

impl Signals {
    pub fn read() -> Result<Self> {
        let input = input::read()?;
        Ok(Self {
            now: input.now,
            last_input: input.last_input,
            microphone_apps: call::apps_using_microphone()?,
            call_sound_apps: call::call_apps_playing_sound()?,
            video_playing: video::is_playing()?,
            locked: lock::is_locked()?,
        })
    }
}

/// One line for the terminal.
impl fmt::Display for Signals {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let has_input = self.now.saturating_sub(self.last_input) < Duration::from_secs(10);
        write!(
            f,
            "input: {:<6} | video: {:<7} | pc: {:<8} | microphone: {:<11} | call sound: {}",
            if has_input { "recent" } else { "none" },
            if self.video_playing { "playing" } else { "off" },
            if self.locked { "locked" } else { "unlocked" },
            app_list(&self.microphone_apps),
            app_list(&self.call_sound_apps),
        )
    }
}

fn app_list(apps: &[String]) -> String {
    if apps.is_empty() {
        "off".to_string()
    } else {
        apps.join(", ")
    }
}

/// Prepares this thread for [`Signals::read`]. Call it once at startup.
pub fn init() -> Result<()> {
    // SAFETY: COM stays initialized until the process ends.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }
}
