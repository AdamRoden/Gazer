//! Playback devices for the Speak output list.

use gazer_core::PlaybackDevice;

/// Available render devices. Linux and tests use a short fallback list.
#[must_use]
pub fn playback_devices() -> Vec<PlaybackDevice> {
    #[cfg(windows)]
    {
        let listed = windows_devices();
        if !listed.is_empty() {
            return listed;
        }
    }
    fallback_devices()
}

fn fallback_devices() -> Vec<PlaybackDevice> {
    vec![
        PlaybackDevice {
            key: String::new(),
            name: "System default".to_string(),
            is_default: true,
        },
        PlaybackDevice {
            key: "speakers".to_string(),
            name: "Speakers".to_string(),
            is_default: false,
        },
    ]
}

#[cfg(windows)]
fn windows_devices() -> Vec<PlaybackDevice> {
    windows_enum::list().unwrap_or_default()
}

#[cfg(windows)]
mod windows_enum {
    use gazer_core::PlaybackDevice;
    use windows::core::Interface;
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

    pub fn list() -> windows::core::Result<Vec<PlaybackDevice>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()
                .and_then(|device| device.GetId().ok())
                .map(|id| id.to_string().unwrap_or_default())
                .unwrap_or_default();
            let collection = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let count = collection.GetCount()?;
            let mut out = Vec::new();
            for index in 0..count {
                let device = collection.Item(index)?;
                let id = device
                    .GetId()
                    .ok()
                    .and_then(|value| value.to_string().ok())
                    .unwrap_or_default();
                if id.is_empty() {
                    continue;
                }
                let name = friendly_name(&device).unwrap_or_else(|| id.clone());
                out.push(PlaybackDevice {
                    is_default: id == default_id,
                    key: id,
                    name,
                });
            }
            Ok(out)
        }
    }

    unsafe fn friendly_name(device: &windows::Win32::Media::Audio::IMMDevice) -> Option<String> {
        let store: IPropertyStore = device.OpenPropertyStore(STGM_READ).ok()?;
        let value = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
        let text = value.to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_lists_system_default_and_speakers() {
        let devices = fallback_devices();
        assert!(devices.iter().any(|device| device.is_default));
        assert!(devices.iter().any(|device| device.name == "Speakers"));
        assert!(!playback_devices().is_empty());
    }
}
