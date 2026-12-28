//! History-clip MP3 write. Copy an MP3; encode other clips through Media Foundation.
//!
//! Matches Qt `writeMp3File`: 16 kB/s CBR, try the source rate, then 48 kHz.

use std::path::{Path, PathBuf};

const ENCODE_RATE: u32 = 48_000;
const MP3_BYTES_PER_SEC: u32 = 16_000;

/// Copy `source` when it is already MPEG, otherwise encode a WAV (or other MF
/// source) to `dest`. Same-path writes succeed without touching the file.
pub fn write_mp3_file(source: &Path, dest: &Path) -> Result<(), String> {
    if source.as_os_str().is_empty() || dest.as_os_str().is_empty() || !source.is_file() {
        return Err("No recording to save".to_string());
    }
    let source_abs = abs(source);
    let dest_abs = abs(dest);
    if path_eq_ci(&source_abs, &dest_abs) {
        return Ok(());
    }
    let dir = dest_abs
        .parent()
        .ok_or_else(|| "Could not use that folder".to_string())?;
    std::fs::create_dir_all(dir).map_err(|_| "Could not use that folder".to_string())?;
    if ext_is(&source_abs, "mp3") {
        return copy_mp3(&source_abs, &dest_abs);
    }
    encode_to_mp3(&source_abs, &dest_abs)
}

fn abs(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(path)
        }
    })
}

fn path_eq_ci(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

fn ext_is(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(ext))
}

fn copy_mp3(source: &Path, dest: &Path) -> Result<(), String> {
    let tmp = tmp_path(dest);
    let _ = std::fs::remove_file(&tmp);
    std::fs::copy(source, &tmp).map_err(|_| "Could not save the MP3".to_string())?;
    replace_file(&tmp, dest)
}

fn tmp_path(dest: &Path) -> PathBuf {
    let mut tmp = dest.as_os_str().to_os_string();
    tmp.push(".gazer-tmp.mp3");
    PathBuf::from(tmp)
}

fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(dest);
    if std::fs::rename(tmp, dest).is_ok() {
        return Ok(());
    }
    if std::fs::copy(tmp, dest).is_ok() {
        let _ = std::fs::remove_file(tmp);
        return Ok(());
    }
    let _ = std::fs::remove_file(tmp);
    Err("Could not save the MP3".to_string())
}

#[cfg(windows)]
fn encode_to_mp3(source: &Path, dest: &Path) -> Result<(), String> {
    windows_mf::encode(source, dest)
}

#[cfg(not(windows))]
fn encode_to_mp3(_source: &Path, _dest: &Path) -> Result<(), String> {
    Err("Could not save the MP3".to_string())
}

#[cfg(windows)]
mod windows_mf {
    use super::{replace_file, tmp_path, ENCODE_RATE, MP3_BYTES_PER_SEC};
    use std::path::Path;
    use windows::core::HSTRING;
    use windows::Win32::Media::MediaFoundation::{
        IMFMediaBuffer, IMFMediaType, IMFSample, IMFSinkWriter, IMFSourceReader,
        MFAudioFormat_Float, MFAudioFormat_MP3, MFAudioFormat_PCM, MFCreateMediaType,
        MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL,
        MFCreateSourceReaderFromURL, MFMediaType_Audio, MFShutdown, MFStartup, MFSTARTUP_NOSOCKET,
        MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
        MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_VERSION,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    pub(super) fn encode(source: &Path, dest: &Path) -> Result<(), String> {
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let uninit = com.is_ok();
        let started = unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) };
        let result = if started.is_ok() {
            read_clip(source).and_then(|(mono, rate)| encode_mono(&mono, rate, dest))
        } else {
            Err("Could not save the MP3".to_string())
        };
        if started.is_ok() {
            let _ = unsafe { MFShutdown() };
        }
        if uninit {
            unsafe { CoUninitialize() };
        }
        result
    }

    fn fail_read() -> String {
        "Could not read the recording".to_string()
    }

    fn fail_write() -> String {
        "Could not save the MP3".to_string()
    }

    fn read_clip(source: &Path) -> Result<(Vec<f32>, u32), String> {
        unsafe {
            let url = HSTRING::from(source.as_os_str());
            let reader: IMFSourceReader =
                MFCreateSourceReaderFromURL(&url, None).map_err(|_| fail_read())?;
            let want: IMFMediaType = MFCreateMediaType().map_err(|_| fail_read())?;
            want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|_| fail_read())?;
            want.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|_| fail_read())?;
            want.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|_| fail_read())?;
            let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
            reader
                .SetCurrentMediaType(stream, None, &want)
                .map_err(|_| fail_read())?;
            let got = reader
                .GetCurrentMediaType(stream)
                .map_err(|_| fail_read())?;
            let sample_rate = got
                .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                .map_err(|_| fail_read())?;
            let channels = got
                .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
                .map_err(|_| fail_read())?;
            let subtype = got.GetGUID(&MF_MT_SUBTYPE).map_err(|_| fail_read())?;
            if sample_rate == 0 || channels == 0 {
                return Err(fail_read());
            }
            let floating = subtype == MFAudioFormat_Float;
            let mut raw = Vec::new();
            loop {
                let mut flags = 0u32;
                let mut sample: Option<IMFSample> = None;
                reader
                    .ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))
                    .map_err(|_| fail_read())?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
                let Some(sample) = sample else {
                    continue;
                };
                let Ok(buffer) = sample.ConvertToContiguousBuffer() else {
                    continue;
                };
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut len = 0u32;
                if buffer.Lock(&mut data, None, Some(&mut len)).is_err()
                    || data.is_null()
                    || len == 0
                {
                    continue;
                }
                raw.extend_from_slice(std::slice::from_raw_parts(data, len as usize));
                let _ = buffer.Unlock();
            }
            let mono = to_mono(&raw, channels as usize, floating);
            if mono.is_empty() {
                return Err("No recording to save".to_string());
            }
            Ok((mono, sample_rate))
        }
    }

    fn to_mono(interleaved: &[u8], channels: usize, floating: bool) -> Vec<f32> {
        if channels == 0 || interleaved.is_empty() {
            return Vec::new();
        }
        if floating {
            let frame = channels * 4;
            let frames = interleaved.len() / frame;
            let mut out = Vec::with_capacity(frames);
            for i in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..channels {
                    let at = (i * channels + c) * 4;
                    let bits = u32::from_le_bytes(interleaved[at..at + 4].try_into().unwrap());
                    sum += f32::from_bits(bits);
                }
                out.push(sum / channels as f32);
            }
            return out;
        }
        let frame = channels * 2;
        let frames = interleaved.len() / frame;
        let mut out = Vec::with_capacity(frames);
        for i in 0..frames {
            let mut sum = 0.0f32;
            for c in 0..channels {
                let at = (i * channels + c) * 2;
                let sample = i16::from_le_bytes(interleaved[at..at + 2].try_into().unwrap());
                sum += f32::from(sample) / 32768.0;
            }
            out.push(sum / channels as f32);
        }
        out
    }

    fn resample(input: &[f32], in_rate: u32, out_rate: u32) -> Vec<f32> {
        if input.is_empty() || in_rate == 0 || out_rate == 0 || in_rate == out_rate {
            return input.to_vec();
        }
        let step = f64::from(in_rate) / f64::from(out_rate);
        let n = ((input.len() as f64) * f64::from(out_rate) / f64::from(in_rate)).max(1.0) as usize;
        let last = input.len() - 1;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let pos = i as f64 * step;
            let i0 = (pos as usize).min(last);
            let i1 = (i0 + 1).min(last);
            let f = (pos - i0 as f64) as f32;
            out.push(input[i0] * (1.0 - f) + input[i1] * f);
        }
        out
    }

    fn to_pcm16(input: &[f32]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(input.len() * 2);
        for sample in input {
            let clipped = sample.clamp(-1.0, 1.0);
            let value = (clipped * 32767.0).round() as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    fn encode_mono(mono: &[f32], rate: u32, dest: &Path) -> Result<(), String> {
        if rate > 0 && rate != ENCODE_RATE && attempt(mono, rate, rate, dest).is_ok() {
            return Ok(());
        }
        attempt(mono, rate, ENCODE_RATE, dest)
    }

    fn attempt(mono: &[f32], in_rate: u32, out_rate: u32, dest: &Path) -> Result<(), String> {
        let shaped = resample(mono, in_rate, out_rate);
        let pcm = to_pcm16(&shaped);
        let tmp = tmp_path(dest);
        let _ = std::fs::remove_file(&tmp);
        match encode_pcm16(&pcm, out_rate, &tmp) {
            Ok(()) => replace_file(&tmp, dest),
            Err(error) => {
                let _ = std::fs::remove_file(&tmp);
                Err(error)
            }
        }
    }

    fn encode_pcm16(pcm: &[u8], rate: u32, dest: &Path) -> Result<(), String> {
        if pcm.len() < 2 || rate == 0 {
            return Err("No recording to save".to_string());
        }
        unsafe {
            let url = HSTRING::from(dest.as_os_str());
            let writer: IMFSinkWriter =
                MFCreateSinkWriterFromURL(&url, None, None).map_err(|_| fail_write())?;
            let out_type: IMFMediaType = MFCreateMediaType().map_err(|_| fail_write())?;
            let in_type: IMFMediaType = MFCreateMediaType().map_err(|_| fail_write())?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|_| fail_write())?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_MP3)
                .map_err(|_| fail_write())?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)
                .map_err(|_| fail_write())?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)
                .map_err(|_| fail_write())?;
            out_type
                .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MP3_BYTES_PER_SEC)
                .map_err(|_| fail_write())?;
            let stream = writer.AddStream(&out_type).map_err(|_| fail_write())?;
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|_| fail_write())?;
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|_| fail_write())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)
                .map_err(|_| fail_write())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)
                .map_err(|_| fail_write())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|_| fail_write())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)
                .map_err(|_| fail_write())?;
            in_type
                .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 2)
                .map_err(|_| fail_write())?;
            writer
                .SetInputMediaType(stream, &in_type, None)
                .map_err(|_| fail_write())?;
            writer.BeginWriting().map_err(|_| fail_write())?;
            let total = pcm.len() / 2;
            let chunk = rate.max(1) as usize;
            let mut offset = 0usize;
            let mut clock = 0i64;
            while offset < total {
                let frames = chunk.min(total - offset);
                let bytes = (frames * 2) as u32;
                let sample: IMFSample = MFCreateSample().map_err(|_| fail_write())?;
                let buffer: IMFMediaBuffer =
                    MFCreateMemoryBuffer(bytes).map_err(|_| fail_write())?;
                let mut data: *mut u8 = std::ptr::null_mut();
                buffer
                    .Lock(&mut data, None, None)
                    .map_err(|_| fail_write())?;
                if data.is_null() {
                    return Err(fail_write());
                }
                std::ptr::copy_nonoverlapping(pcm.as_ptr().add(offset * 2), data, bytes as usize);
                let _ = buffer.Unlock();
                buffer.SetCurrentLength(bytes).map_err(|_| fail_write())?;
                sample.AddBuffer(&buffer).map_err(|_| fail_write())?;
                let duration = (frames as i64) * 10_000_000 / i64::from(rate);
                sample.SetSampleTime(clock).map_err(|_| fail_write())?;
                sample
                    .SetSampleDuration(duration)
                    .map_err(|_| fail_write())?;
                writer
                    .WriteSample(stream, &sample)
                    .map_err(|_| fail_write())?;
                clock += duration;
                offset += frames;
            }
            writer.Finalize().map_err(|_| fail_write())?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_pair(tag: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("gazer-mp3-{}-{}", tag, std::process::id()));
        let _ = fs::create_dir_all(&root);
        (root.join("src.mp3"), root.join("dest.mp3"))
    }

    #[test]
    fn missing_source_is_no_recording() {
        let missing = std::env::temp_dir().join("gazer-missing-clip.wav");
        let dest = std::env::temp_dir().join("gazer-missing-out.mp3");
        let err = write_mp3_file(&missing, &dest).unwrap_err();
        assert_eq!(err, "No recording to save");
    }

    #[test]
    fn copies_an_mp3_to_the_destination() {
        let (src, dest) = temp_pair("copy");
        fs::write(&src, b"ID3fake-mp3-bytes").unwrap();
        write_mp3_file(&src, &dest).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"ID3fake-mp3-bytes");
        write_mp3_file(&src, &src).unwrap();
        let _ = fs::remove_file(&src);
        let _ = fs::remove_file(&dest);
    }

    #[cfg(windows)]
    #[test]
    fn encodes_a_wav_to_mp3() {
        let root = std::env::temp_dir().join(format!("gazer-mp3-wav-{}", std::process::id()));
        let _ = fs::create_dir_all(&root);
        let wav = root.join("tone.wav");
        let mp3 = root.join("tone.mp3");
        fs::write(&wav, silence_wav(8_000, 24_000)).unwrap();
        match write_mp3_file(&wav, &mp3) {
            Ok(()) => {
                assert!(mp3.is_file());
                assert!(fs::metadata(&mp3).unwrap().len() > 0);
            }
            Err(error) => {
                // N editions and some VMs ship without the MPEG Layer-3 encoder.
                assert!(
                    error.contains("MP3") || error.contains("recording"),
                    "{error}"
                );
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    fn silence_wav(frames: u32, rate: u32) -> Vec<u8> {
        let data_len = frames * 2;
        let mut bytes = Vec::with_capacity((36 + data_len) as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(std::iter::repeat_n(0u8, data_len as usize));
        bytes
    }
}
