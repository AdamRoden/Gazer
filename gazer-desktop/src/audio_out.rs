//! Playback devices for the Speak output list, and WAV playback on a chosen device.

use std::sync::atomic::{AtomicBool, Ordering};

use gazer_core::PlaybackDevice;

static STOP: AtomicBool = AtomicBool::new(false);

/// Saved id when it still names a listed device. Empty follows the default.
#[must_use]
pub fn resolve_output_id(wanted: &str) -> String {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return String::new();
    }
    if playback_devices().iter().any(|device| device.key == wanted) {
        wanted.to_string()
    } else {
        String::new()
    }
}

/// Stop the current WASAPI render, if any.
pub fn stop_playback() {
    STOP.store(true, Ordering::SeqCst);
}

/// Play a PCM WAV on `device_id`. Empty id uses the default render device.
pub fn play_wav(wav: &[u8], device_id: &str, cancelled: impl Fn() -> bool) -> Result<(), String> {
    STOP.store(false, Ordering::SeqCst);
    let device = resolve_output_id(device_id);
    let _ = wav_pcm(wav);
    #[cfg(windows)]
    {
        windows_play::play(wav, &device, cancelled)
    }
    #[cfg(not(windows))]
    {
        let _ = (device, cancelled);
        Ok(())
    }
}

/// Play packed 16-bit LE PCM on `device_id`. Empty id uses the default render device.
pub fn play_pcm16(
    pcm: &[u8],
    sample_rate: u32,
    device_id: &str,
    cancelled: impl Fn() -> bool,
) -> Result<(), String> {
    STOP.store(false, Ordering::SeqCst);
    let device = resolve_output_id(device_id);
    #[cfg(windows)]
    {
        windows_play::play_pcm16(pcm, sample_rate, &device, cancelled)
    }
    #[cfg(not(windows))]
    {
        let _ = (pcm, sample_rate, device, cancelled);
        Ok(())
    }
}

/// One pull from a PCM source. `Wait` means try again without ending the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PcmPull {
    Data(Vec<u8>),
    Wait,
    Done,
}

/// Play 16-bit LE PCM chunks as they arrive. `PcmPull::Done` ends the stream.
pub fn play_pcm16_stream<F, E>(
    mut next: F,
    sample_rate: u32,
    device_id: &str,
    cancelled: impl Fn() -> bool,
) -> Result<(), E>
where
    F: FnMut() -> Result<PcmPull, E>,
    E: From<String>,
{
    STOP.store(false, Ordering::SeqCst);
    let device = resolve_output_id(device_id);
    #[cfg(windows)]
    {
        windows_play::play_pcm16_stream(&mut next, sample_rate, &device, cancelled)
    }
    #[cfg(not(windows))]
    {
        loop {
            match next()? {
                PcmPull::Done => break,
                PcmPull::Data(_) | PcmPull::Wait => {
                    if cancelled() {
                        break;
                    }
                }
            }
        }
        let _ = (sample_rate, device);
        Ok(())
    }
}

/// PCM payload of a RIFF WAVE file: channels, sample rate, bits, data.
#[must_use]
pub fn wav_pcm(wav: &[u8]) -> Option<(u16, u32, u16, &[u8])> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12usize;
    let mut channels = 1u16;
    let mut rate = 24_000u32;
    let mut bits = 16u16;
    let mut data = None;
    while offset + 8 <= wav.len() {
        let id = &wav[offset..offset + 4];
        let size = u32::from_le_bytes(wav[offset + 4..offset + 8].try_into().ok()?) as usize;
        let start = offset + 8;
        let end = start.saturating_add(size).min(wav.len());
        if id == b"fmt " && size >= 16 {
            channels = u16::from_le_bytes(wav[start + 2..start + 4].try_into().ok()?);
            rate = u32::from_le_bytes(wav[start + 4..start + 8].try_into().ok()?);
            bits = u16::from_le_bytes(wav[start + 14..start + 16].try_into().ok()?);
        } else if id == b"data" {
            data = Some(&wav[start..end]);
        }
        offset = end + (size % 2);
    }
    Some((channels, rate, bits, data?))
}

/// Wrap packed 16-bit LE mono PCM in a RIFF WAVE header. Matches `PcmWav`.
#[must_use]
pub fn wrap_pcm16_mono(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let even = pcm.len() - (pcm.len() & 1);
    let data_bytes = even as u32;
    let rate = sample_rate.max(1);
    let mut out = Vec::with_capacity(44 + even);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.extend_from_slice(&pcm[..even]);
    out
}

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

#[cfg(windows)]
mod windows_play {
    use super::{wav_pcm, PcmPull, STOP};
    use std::sync::atomic::Ordering;
    use windows::core::HSTRING;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    const WAVE_FORMAT_PCM: u16 = 1;

    pub fn play(wav: &[u8], device_id: &str, cancelled: impl Fn() -> bool) -> Result<(), String> {
        let (channels, rate, bits, pcm) =
            wav_pcm(wav).ok_or_else(|| "Not a WAV file".to_string())?;
        if bits != 16 || pcm.is_empty() {
            return Err("Unsupported WAV".to_string());
        }
        unsafe {
            play_pcm_stream(
                &mut once_pcm(pcm),
                channels,
                rate,
                bits,
                device_id,
                cancelled,
            )
        }
    }

    pub fn play_pcm16(
        pcm: &[u8],
        sample_rate: u32,
        device_id: &str,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        if pcm.len() < 2 {
            return Err("empty audio".to_string());
        }
        unsafe {
            play_pcm_stream(
                &mut once_pcm(pcm),
                1,
                sample_rate.max(8_000),
                16,
                device_id,
                cancelled,
            )
        }
    }

    pub fn play_pcm16_stream<F, E>(
        next: &mut F,
        sample_rate: u32,
        device_id: &str,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), E>
    where
        F: FnMut() -> Result<PcmPull, E>,
        E: From<String>,
    {
        unsafe { play_pcm_stream(next, 1, sample_rate.max(8_000), 16, device_id, cancelled) }
    }

    fn once_pcm<'a>(pcm: &'a [u8]) -> impl FnMut() -> Result<PcmPull, String> + 'a {
        let mut sent = false;
        move || {
            if sent {
                Ok(PcmPull::Done)
            } else {
                sent = true;
                Ok(PcmPull::Data(pcm.to_vec()))
            }
        }
    }

    unsafe fn play_pcm_stream<F, E>(
        next: &mut F,
        channels: u16,
        rate: u32,
        bits: u16,
        device_id: &str,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), E>
    where
        F: FnMut() -> Result<PcmPull, E>,
        E: From<String>,
    {
        let win_err = |err: windows::core::Error| E::from(err.to_string());
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(win_err)?;
        let device = if device_id.trim().is_empty() {
            enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(win_err)?
        } else {
            match enumerator.GetDevice(&HSTRING::from(device_id)) {
                Ok(found) => found,
                Err(_) => enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .map_err(win_err)?,
            }
        };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(win_err)?;
        let block = channels.saturating_mul(bits / 8).max(1);
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM,
            nChannels: channels,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate.saturating_mul(u32::from(block)),
            nBlockAlign: block,
            wBitsPerSample: bits,
            cbSize: 0,
        };
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                10_000_000,
                0,
                &format as *const WAVEFORMATEX,
                None,
            )
            .map_err(win_err)?;
        let frames = client.GetBufferSize().map_err(win_err)?;
        let render: IAudioRenderClient = client.GetService().map_err(win_err)?;
        client.Start().map_err(win_err)?;
        let mut pending = Vec::new();
        let mut src_done = false;
        let mut heard = false;
        loop {
            if cancelled() || STOP.load(Ordering::SeqCst) {
                let _ = client.Stop();
                return Ok(());
            }
            let low_water = (rate as usize)
                .saturating_mul(block as usize)
                .saturating_div(10)
                .max(block as usize * 2);
            if !src_done && pending.len() < low_water {
                match next() {
                    Ok(PcmPull::Data(chunk)) => pending.extend_from_slice(&chunk),
                    Ok(PcmPull::Wait) => {}
                    Ok(PcmPull::Done) => src_done = true,
                    Err(err) => {
                        let _ = client.Stop();
                        if heard {
                            return Ok(());
                        }
                        return Err(err);
                    }
                }
            }
            let even = pending.len() - (pending.len() % block as usize);
            if even == 0 {
                if src_done {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
                continue;
            }
            let padding = client.GetCurrentPadding().unwrap_or(0);
            let avail = frames.saturating_sub(padding);
            if avail == 0 {
                std::thread::sleep(std::time::Duration::from_millis(8));
                continue;
            }
            let want_bytes = (avail as usize).saturating_mul(block as usize);
            let take = want_bytes.min(even);
            let write_frames = (take / block as usize) as u32;
            if write_frames == 0 {
                if src_done {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
                continue;
            }
            let dest = render.GetBuffer(write_frames).map_err(win_err)?;
            std::ptr::copy_nonoverlapping(pending.as_ptr(), dest, take);
            render.ReleaseBuffer(write_frames, 0).map_err(win_err)?;
            pending.drain(..take);
            heard = true;
        }
        loop {
            if cancelled() || STOP.load(Ordering::SeqCst) {
                break;
            }
            let padding = client.GetCurrentPadding().unwrap_or(0);
            if padding == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        let _ = client.Stop();
        if heard {
            Ok(())
        } else {
            Err(E::from("empty audio".to_string()))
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

    #[test]
    fn unknown_output_id_falls_back_to_default() {
        assert!(resolve_output_id("").is_empty());
        assert!(resolve_output_id("missing-device").is_empty());
        assert_eq!(resolve_output_id("speakers"), "speakers");
    }

    #[test]
    fn wav_pcm_reads_a_generated_header() {
        let pcm = [0u8, 0, 1, 0];
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&(48_000u32).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        let (channels, rate, bits, data) = wav_pcm(&wav).unwrap();
        assert_eq!(channels, 1);
        assert_eq!(rate, 24_000);
        assert_eq!(bits, 16);
        assert_eq!(data, pcm);
        let wrapped = wrap_pcm16_mono(&pcm, 24_000);
        let (c2, r2, b2, d2) = wav_pcm(&wrapped).unwrap();
        assert_eq!((c2, r2, b2, d2), (1, 24_000, 16, pcm.as_slice()));
    }
}
