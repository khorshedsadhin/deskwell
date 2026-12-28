//! Whether the PC is locked.

use windows::{
    Win32::System::RemoteDesktop::{
        WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW,
        WTSQuerySessionInformationW, WTSSessionInfoEx,
    },
    core::{PWSTR, Result},
};

pub fn is_locked() -> Result<bool> {
    let mut buffer = PWSTR::null();
    let mut size = 0;
    // SAFETY: on success Windows returns a buffer holding a WTSINFOEXW, which
    // is read once and then freed.
    unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut size,
        )?;
        let info = buffer.0.cast::<WTSINFOEXW>();
        let flags = (*info).Data.WTSInfoExLevel1.SessionFlags;
        WTSFreeMemory(buffer.0.cast());
        Ok(flags as u32 == WTS_SESSIONSTATE_LOCK)
    }
}
