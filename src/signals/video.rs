//! Whether a video is playing.
//!
//! Video players and browsers ask Windows to keep the screen on while a video
//! plays, and drop the request when it is paused. Music apps do not ask for
//! this, so music alone does not count.

use windows::{
    Win32::System::Power::{
        CallNtPowerInformation, ES_DISPLAY_REQUIRED, EXECUTION_STATE, SystemExecutionState,
    },
    core::Result,
};

pub fn is_playing() -> Result<bool> {
    let mut state = EXECUTION_STATE(0);
    // SAFETY: the output buffer is `state`, and its exact size is passed.
    unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some((&raw mut state).cast()),
            size_of::<EXECUTION_STATE>() as u32,
        )
        .ok()?;
    }
    Ok(state.contains(ES_DISPLAY_REQUIRED))
}
