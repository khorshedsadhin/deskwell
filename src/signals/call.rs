//! Which apps look like they are in a call.
//!
//! This only asks Windows which apps are recording or playing sound. It never
//! opens the microphone or reads any sound.

use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            AudioSessionStateActive, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
            eRender,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::{Interface, PWSTR, Result},
};

/// Audio tools that keep the microphone open all day, even with no call.
const ALWAYS_LISTENING: &[&str] = &["SteelSeriesSonar.exe"];

/// Call apps that let go of the microphone while the user is muted.
const CALL_APPS: &[&str] = &["Discord.exe"];

/// Names of the apps using a microphone now, such as `Discord.exe`.
pub fn apps_using_microphone() -> Result<Vec<String>> {
    let mut apps = active_apps(eCapture)?;
    apps.retain(|app| !contains(ALWAYS_LISTENING, app));
    Ok(apps)
}

/// Names of the call apps playing sound now.
pub fn call_apps_playing_sound() -> Result<Vec<String>> {
    let mut apps = active_apps(eRender)?;
    apps.retain(|app| contains(CALL_APPS, app));
    Ok(apps)
}

/// Apps that are recording (`eCapture`) or playing (`eRender`) sound now.
fn active_apps(direction: EDataFlow) -> Result<Vec<String>> {
    let mut apps = Vec::new();
    // SAFETY: plain COM calls. `signals::init` has initialized COM.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = enumerator.EnumAudioEndpoints(direction, DEVICE_STATE_ACTIVE)?;
        for index in 0..devices.GetCount()? {
            // A device unplugged at this moment gives an error. Skip it, so
            // the others are still checked.
            if let Ok(found) = devices.Item(index).and_then(|device| apps_using(&device)) {
                apps.extend(found);
            }
        }
    }
    apps.sort();
    apps.dedup();
    Ok(apps)
}

fn apps_using(device: &IMMDevice) -> Result<Vec<String>> {
    let mut apps = Vec::new();
    // SAFETY: plain COM calls on a valid device.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for index in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
            if session.GetState()? == AudioSessionStateActive {
                apps.push(app_name(session.GetProcessId()?));
            }
        }
    }
    Ok(apps)
}

fn contains(names: &[&str], app: &str) -> bool {
    names.iter().any(|name| name.eq_ignore_ascii_case(app))
}

/// The exe name of a process, or `unknown` if Windows does not allow reading it.
fn app_name(process_id: u32) -> String {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: `length` holds the buffer size, and the handle is closed once.
    let result = unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).and_then(|process| {
            let result = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut length,
            );
            let _ = CloseHandle(process);
            result
        })
    };
    if result.is_err() {
        return "unknown".to_string();
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    path.rsplit('\\').next().unwrap_or(&path).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_app_names_in_any_case() {
        assert!(contains(ALWAYS_LISTENING, "steelseriessonar.exe"));
        assert!(!contains(ALWAYS_LISTENING, "Discord.exe"));
    }
}
