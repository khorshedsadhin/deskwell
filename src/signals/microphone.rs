//! Which apps are using the microphone.
//!
//! This only asks Windows which apps have a recording stream running. It never
//! opens the microphone or reads any sound.

use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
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

/// Names of the apps using a microphone now, such as `Discord.exe`.
pub fn apps_in_use() -> Result<Vec<String>> {
    let mut apps = Vec::new();
    // SAFETY: plain COM calls. `signals::init` has initialized COM.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let microphones = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for index in 0..microphones.GetCount()? {
            // A microphone unplugged at this moment gives an error. Skip it, so
            // the others are still checked.
            if let Ok(found) = microphones.Item(index).and_then(|mic| apps_using(&mic)) {
                apps.extend(found);
            }
        }
    }
    apps.retain(|app| !is_always_listening(app));
    apps.sort();
    apps.dedup();
    Ok(apps)
}

fn apps_using(microphone: &IMMDevice) -> Result<Vec<String>> {
    let mut apps = Vec::new();
    // SAFETY: plain COM calls on a valid device.
    unsafe {
        let manager: IAudioSessionManager2 = microphone.Activate(CLSCTX_ALL, None)?;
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

fn is_always_listening(app: &str) -> bool {
    ALWAYS_LISTENING
        .iter()
        .any(|name| name.eq_ignore_ascii_case(app))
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
    fn ignores_audio_tools_that_always_listen() {
        assert!(is_always_listening("steelseriessonar.exe"));
    }

    #[test]
    fn keeps_call_apps() {
        assert!(!is_always_listening("Discord.exe"));
    }
}
