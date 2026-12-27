//! Pitch resample and WSOLA speed stretch for ElevenLabs PCM.
//!
//! Matches Qt `PcmFx`: pitch is a resample, then WSOLA stretches so duration
//! follows `1 / speed`. Identity speed and pitch leave even-length PCM as-is.

const SPEED_MIN: f64 = 0.25;
const SPEED_MAX: f64 = 4.0;
const PITCH_MIN: f64 = 0.5;
const PITCH_MAX: f64 = 2.0;
const PI: f32 = std::f32::consts::PI;

fn clampd(value: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    let value = if value.is_finite() { value } else { fallback };
    value.clamp(lo, hi)
}

/// True when speed and pitch would leave the ElevenLabs PCM unchanged.
#[must_use]
pub fn is_identity(speed: f64, pitch: f64) -> bool {
    let speed = clampd(speed, SPEED_MIN, SPEED_MAX, 1.0);
    let pitch = clampd(pitch, PITCH_MIN, PITCH_MAX, 1.0);
    (speed - 1.0).abs() < 1e-6 && (pitch - 1.0).abs() < 1e-6
}

/// Pitch is a resample. Speed is a pitch-preserving time-stretch back toward
/// `sample_count / speed` of the original. Identity returns the even-length PCM.
#[must_use]
pub fn apply(pcm: &[u8], sample_rate: i32, speed: f64, pitch: f64) -> Vec<u8> {
    let even = pcm.len() - (pcm.len() & 1);
    if even < 2 {
        return Vec::new();
    }
    let speed = clampd(speed, SPEED_MIN, SPEED_MAX, 1.0);
    let pitch = clampd(pitch, PITCH_MIN, PITCH_MAX, 1.0);
    if (speed - 1.0).abs() < 1e-6 && (pitch - 1.0).abs() < 1e-6 {
        return pcm[..even].to_vec();
    }
    let original = to_float(&pcm[..even]);
    let mut buf = original.clone();
    if (pitch - 1.0).abs() >= 1e-6 {
        let new_len = ((original.len() as f64) / pitch).round().max(1.0) as usize;
        buf = resample(&original, new_len.max(1));
    }
    let target_len = ((original.len() as f64) / speed).round().max(1.0) as usize;
    if buf.len() != target_len.max(1) {
        let stretch = (target_len.max(1) as f32) / (buf.len().max(1) as f32);
        buf = wsola(&buf, stretch, sample_rate);
    }
    to_pcm(&buf)
}

fn sample_at(data: &[f32], pos: f64) -> f32 {
    if data.is_empty() {
        return 0.0;
    }
    if pos <= 0.0 {
        return data[0];
    }
    let last = (data.len() - 1) as f64;
    if pos >= last {
        return data[data.len() - 1];
    }
    let i0 = pos.floor() as usize;
    let frac = (pos - i0 as f64) as f32;
    data[i0] * (1.0 - frac) + data[i0 + 1] * frac
}

fn resample(input: &[f32], new_len: usize) -> Vec<f32> {
    let target = new_len.max(1);
    if input.is_empty() {
        return vec![0.0; target];
    }
    if input.len() == target {
        return input.to_vec();
    }
    if target == 1 {
        return vec![input[0]];
    }
    let ratio = (input.len() - 1) as f64 / (target - 1) as f64;
    (0..target)
        .map(|i| sample_at(input, i as f64 * ratio))
        .collect()
}

fn hann(n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1.0];
    }
    (0..n)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (n - 1) as f32).cos()))
        .collect()
}

fn wsola(input: &[f32], stretch: f32, sample_rate: i32) -> Vec<f32> {
    if input.len() < 2 {
        return input.to_vec();
    }
    let ratio = (stretch as f64).clamp(0.25, 4.0) as f32;
    if (ratio - 1.0).abs() < 1e-4 {
        return input.to_vec();
    }
    let sr = if sample_rate > 0 { sample_rate } else { 44_100 };
    let mut win_size = (f64::from(sr) * 0.028).round() as i32;
    if win_size < 64 {
        win_size = 64;
    }
    if win_size % 2 != 0 {
        win_size += 1;
    }
    let win_size = win_size as usize;
    let analysis_hop = ((win_size as f64) * 0.25).round().max(1.0) as usize;
    let synthesis_hop = ((analysis_hop as f64) * f64::from(ratio)).round().max(1.0) as usize;
    let search_radius = ((win_size as f64) * 0.35).round().max(0.0) as i32;
    let window = hann(win_size);
    let out_len = ((input.len() as f64) * f64::from(ratio)).round().max(1.0) as usize;
    let mut output = vec![0.0f32; out_len];
    let mut norm = vec![0.0f32; out_len];

    let write_frame = |src_start: i32, dst_start: i32, output: &mut [f32], norm: &mut [f32]| {
        for (i, w) in window.iter().enumerate() {
            let di = dst_start + i as i32;
            if di < 0 || di as usize >= out_len {
                continue;
            }
            let si = src_start + i as i32;
            let sample = if si >= 0 && (si as usize) < input.len() {
                input[si as usize]
            } else {
                0.0
            };
            output[di as usize] += sample * w;
            norm[di as usize] += w;
        }
    };

    write_frame(0, 0, &mut output, &mut norm);
    let mut in_pos = analysis_hop as i32;
    let mut out_pos = synthesis_hop as i32;
    while (out_pos as usize) < out_len + win_size
        && (in_pos as usize) < input.len() + search_radius as usize
    {
        let mut best_delta = 0i32;
        let mut best_score = f32::NEG_INFINITY;
        let overlap = win_size.min(synthesis_hop.saturating_mul(2));
        for delta in -search_radius..=search_radius {
            let candidate = in_pos + delta;
            if candidate < 0 || (candidate as usize) > input.len() {
                continue;
            }
            let mut score = 0.0f32;
            let n = overlap.min(win_size);
            for i in 0..n {
                let di = out_pos + i as i32;
                let si = candidate + i as i32;
                if di < 0 || di as usize >= out_len {
                    continue;
                }
                let existing = if norm[di as usize] > 1e-8 {
                    output[di as usize] / norm[di as usize]
                } else {
                    0.0
                };
                let incoming = if si >= 0 && (si as usize) < input.len() {
                    input[si as usize]
                } else {
                    0.0
                };
                score += existing * incoming;
            }
            if score > best_score {
                best_score = score;
                best_delta = delta;
            }
        }
        write_frame(in_pos + best_delta, out_pos, &mut output, &mut norm);
        in_pos += analysis_hop as i32;
        out_pos += synthesis_hop as i32;
        if (in_pos as usize) > input.len() + search_radius as usize && (out_pos as usize) > out_len
        {
            break;
        }
    }
    for (sample, weight) in output.iter_mut().zip(norm.iter()) {
        if *weight > 1e-8 {
            *sample /= *weight;
        }
    }
    output
}

fn to_float(pcm: &[u8]) -> Vec<f32> {
    pcm.as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| i16::from_le_bytes(*chunk) as f32 / 32768.0)
        .collect()
}

fn to_pcm(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let v = (f64::from(*sample) * 32767.0).round() as i32;
        let v = v.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(samples: usize) -> Vec<u8> {
        let mut pcm = Vec::with_capacity(samples * 2);
        for i in 0..samples {
            let v = ((i as f64 * 0.07).sin() * 8000.0) as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
        }
        pcm
    }

    #[test]
    fn identity_leaves_pcm() {
        assert!(is_identity(1.0, 1.0));
        assert!(!is_identity(1.2, 1.0));
        assert!(!is_identity(1.0, 1.5));
        let pcm = tone(4000);
        assert_eq!(apply(&pcm, 24_000, 1.0, 1.0), pcm);
        let mut odd = pcm.clone();
        odd.push(0);
        assert_eq!(apply(&odd, 24_000, 1.0, 1.0), pcm);
        assert!(apply(&[0], 24_000, 1.0, 1.0).is_empty());
    }

    #[test]
    fn speed_halves_length() {
        let pcm = tone(4000);
        let out = apply(&pcm, 24_000, 2.0, 1.0);
        assert_eq!(out.len(), 4000);
    }

    #[test]
    fn pitch_restores_length() {
        let pcm = tone(4000);
        let out = apply(&pcm, 24_000, 1.0, 2.0);
        assert_eq!(out.len(), pcm.len());
    }
}
