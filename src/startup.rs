//! Starts DeskWell together with Windows.

use std::env;

use windows::{
    Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

/// Windows starts every program listed here when the user signs in.
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("DeskWell");

/// Whether Windows starts this copy of DeskWell.
pub fn is_enabled() -> bool {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    // SAFETY: `size` is the size of `value` in bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    let length = value.iter().position(|&unit| unit == 0).unwrap_or(0);
    result.is_ok()
        && command().is_ok_and(|command| command == String::from_utf16_lossy(&value[..length]))
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    if !enabled {
        // SAFETY: the names are fixed strings that end in a zero.
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, NAME).ok() };
    }
    let command = HSTRING::from(command()?);
    // The size includes the zero at the end.
    let size = (command.len() + 1) * size_of::<u16>();
    // SAFETY: `command` holds `size` bytes, with a zero at the end.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            NAME,
            REG_SZ.0,
            Some(command.as_ptr().cast()),
            size as u32,
        )
        .ok()
    }
}

/// The path of this exe, in quotes because it may contain spaces.
fn command() -> Result<String> {
    let path = env::current_exe().map_err(Error::from)?;
    Ok(format!("\"{}\"", path.display()))
}
