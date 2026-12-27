//! ElevenLabs HTTP fetch, prefetch, and PCM play.
//!
//! Live plus one-ahead, matching `ElevenHttpStream`. Identity speed/pitch
//! streams chunks into WASAPI. Non-identity waits for the body, then PcmFx.

use std::collections::VecDeque;
use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::audio_out::{play_pcm16, play_pcm16_stream, PcmPull};
use crate::speech_history::MAX_CLIP_BYTES;
use crate::tts::{
    eleven_http_body, eleven_url, generation_cancelled, prepare_speak, resolve_output_device,
    tagged_sends, Send, SpeechConfig,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const STALL_TIMEOUT: Duration = Duration::from_millis(20_000);
const PCM_RATE: i32 = 24_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ElevenOut {
    Played(Vec<u8>),
    Cancelled,
    Failed(FetchErr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FetchErr {
    pub status: u16,
    pub message: String,
    pub retry_ms: u64,
}

impl FetchErr {
    fn cancelled() -> Self {
        Self {
            status: 0,
            message: "cancelled".to_string(),
            retry_ms: 0,
        }
    }

    fn is_cancelled(&self) -> bool {
        self.message == "cancelled"
    }
}

impl From<String> for FetchErr {
    fn from(message: String) -> Self {
        Self {
            status: 0,
            message,
            retry_ms: 0,
        }
    }
}

struct PhraseFetch {
    rx: Receiver<Result<Vec<u8>, FetchErr>>,
}

struct PrefetchQueue {
    fetches: VecDeque<PhraseFetch>,
    next_index: usize,
    sends: Vec<Send>,
    model_id: String,
    config: SpeechConfig,
    gen: u64,
}

impl PrefetchQueue {
    fn new(sends: Vec<Send>, model_id: String, config: SpeechConfig, gen: u64) -> Self {
        let mut queue = Self {
            fetches: VecDeque::new(),
            next_index: 0,
            sends,
            model_id,
            config,
            gen,
        };
        queue.start_next();
        queue.start_next();
        queue
    }

    fn start_next(&mut self) {
        if self.next_index >= self.sends.len() {
            return;
        }
        let send = self.sends[self.next_index].clone();
        self.next_index += 1;
        self.fetches.push_back(start_fetch(
            send,
            self.model_id.clone(),
            self.config.clone(),
            self.gen,
        ));
    }

    fn pull(&mut self) -> Result<PcmPull, FetchErr> {
        loop {
            if generation_cancelled(self.gen) {
                return Err(FetchErr::cancelled());
            }
            let Some(front) = self.fetches.front() else {
                return Ok(PcmPull::Done);
            };
            match front.rx.try_recv() {
                Ok(Ok(chunk)) => return Ok(PcmPull::Data(chunk)),
                Ok(Err(err)) => return Err(err),
                Err(TryRecvError::Empty) => return Ok(PcmPull::Wait),
                Err(TryRecvError::Disconnected) => {
                    self.fetches.pop_front();
                    self.start_next();
                }
            }
        }
    }

    fn collect_all(&mut self) -> Result<Vec<u8>, FetchErr> {
        let mut pcm = Vec::new();
        loop {
            match self.pull()? {
                PcmPull::Data(chunk) => take_clip_bytes(&mut pcm, &chunk),
                PcmPull::Wait => thread::sleep(Duration::from_millis(8)),
                PcmPull::Done => break,
            }
        }
        if pcm.is_empty() {
            return Err(FetchErr {
                status: 0,
                message: "empty ElevenLabs audio".to_string(),
                retry_ms: 0,
            });
        }
        Ok(pcm)
    }
}

pub(crate) fn speak_eleven(phrase: &str, config: &SpeechConfig, gen: u64) -> ElevenOut {
    let prepared = prepare_speak(phrase, &config.model, config.speed, config.pitch);
    let sends = tagged_sends(phrase, &config.style);
    if sends.is_empty() {
        return ElevenOut::Failed(FetchErr {
            status: 0,
            message: "empty ElevenLabs audio".to_string(),
            retry_ms: 0,
        });
    }
    let pitch = prepared.pitch.unwrap_or(1.0);
    let bake = !gazer_core::pcm_fx::is_identity(prepared.speed, pitch);
    let mut retried_429 = false;
    loop {
        let out = speak_eleven_once(
            &sends,
            &prepared.model_id,
            config,
            gen,
            bake,
            prepared.speed,
            pitch,
        );
        if should_retry_429(&out, retried_429, generation_cancelled(gen)) {
            retried_429 = true;
            let ElevenOut::Failed(err) = out else {
                return out;
            };
            let wait = err.retry_ms.max(1_000);
            thread::sleep(Duration::from_millis(wait));
            if generation_cancelled(gen) {
                return ElevenOut::Cancelled;
            }
            continue;
        }
        return out;
    }
}

fn should_retry_429(out: &ElevenOut, retried: bool, cancelled: bool) -> bool {
    matches!(out, ElevenOut::Failed(err) if !retried && err.status == 429 && !cancelled)
}

fn speak_eleven_once(
    sends: &[Send],
    model_id: &str,
    config: &SpeechConfig,
    gen: u64,
    bake: bool,
    speed: f64,
    pitch: f64,
) -> ElevenOut {
    if generation_cancelled(gen) {
        return ElevenOut::Cancelled;
    }
    let mut queue = PrefetchQueue::new(sends.to_vec(), model_id.to_string(), config.clone(), gen);
    if bake {
        let pcm = match queue.collect_all() {
            Ok(pcm) => pcm,
            Err(err) if err.is_cancelled() || generation_cancelled(gen) => {
                return ElevenOut::Cancelled;
            }
            Err(err) => return ElevenOut::Failed(err),
        };
        if generation_cancelled(gen) {
            return ElevenOut::Cancelled;
        }
        let baked = gazer_core::pcm_fx::apply(&pcm, PCM_RATE, speed, pitch);
        let shaped = scale_volume(&baked, config.volume);
        return play_shaped(&baked, &shaped, gen, &config.output_device_id);
    }
    let volume = config.volume;
    let device = resolve_output_device(&config.output_device_id);
    let mut collected = Vec::new();
    let played = play_pcm16_stream(
        || match queue.pull() {
            Ok(PcmPull::Data(chunk)) => {
                take_clip_bytes(&mut collected, &chunk);
                Ok(PcmPull::Data(scale_volume(&chunk, volume)))
            }
            Ok(other) => Ok(other),
            Err(err) if err.is_cancelled() => Ok(PcmPull::Done),
            Err(err) => Err(err),
        },
        PCM_RATE as u32,
        &device,
        || generation_cancelled(gen),
    );
    eleven_from_play(played, generation_cancelled(gen), collected)
}

fn take_clip_bytes(dst: &mut Vec<u8>, chunk: &[u8]) {
    let room = MAX_CLIP_BYTES.saturating_sub(dst.len());
    if room == 0 {
        return;
    }
    dst.extend_from_slice(&chunk[..chunk.len().min(room)]);
}

fn eleven_from_play(played: Result<(), FetchErr>, cancelled: bool, pcm: Vec<u8>) -> ElevenOut {
    if cancelled {
        return ElevenOut::Cancelled;
    }
    match played {
        Ok(()) => ElevenOut::Played(pcm),
        Err(err) if err.is_cancelled() => ElevenOut::Cancelled,
        Err(err) => ElevenOut::Failed(err),
    }
}

fn play_shaped(clip: &[u8], shaped: &[u8], gen: u64, output_device_id: &str) -> ElevenOut {
    if shaped.len() < 2 {
        return ElevenOut::Failed(FetchErr {
            status: 0,
            message: "empty ElevenLabs audio".to_string(),
            retry_ms: 0,
        });
    }
    let device = resolve_output_device(output_device_id);
    match play_pcm16(shaped, PCM_RATE as u32, &device, || {
        generation_cancelled(gen)
    }) {
        Ok(()) => ElevenOut::Played(clip.to_vec()),
        Err(_) if generation_cancelled(gen) => ElevenOut::Cancelled,
        Err(message) => ElevenOut::Failed(FetchErr::from(message)),
    }
}

fn start_fetch(send: Send, model_id: String, config: SpeechConfig, gen: u64) -> PhraseFetch {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("gazer-eleven".into())
        .spawn(move || fetch_eleven_chunks(&send, &model_id, &config, gen, tx));
    PhraseFetch { rx }
}

fn fetch_eleven_chunks(
    send: &Send,
    model_id: &str,
    config: &SpeechConfig,
    gen: u64,
    tx: Sender<Result<Vec<u8>, FetchErr>>,
) {
    if generation_cancelled(gen) {
        return;
    }
    let url = eleven_url(config.eleven_voice_id.trim());
    let body = eleven_http_body(send, model_id);
    let agent = ureq::builder()
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(STALL_TIMEOUT)
        .build();
    let response = match agent
        .post(&url)
        .set("xi-api-key", config.api_key.trim())
        .set("Accept", "application/octet-stream")
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
    {
        Ok(response) => response,
        Err(ureq::Error::Status(status, response)) => {
            let _ = tx.send(Err(http_status_err(status, response)));
            return;
        }
        Err(err) => {
            let _ = tx.send(Err(FetchErr::from(err.to_string())));
            return;
        }
    };
    let content_type = response.content_type().to_ascii_lowercase();
    if content_type.contains("json")
        || content_type.contains("mpeg")
        || content_type.contains("mp3")
    {
        let _ = tx.send(Err(FetchErr {
            status: response.status(),
            message: "ElevenLabs stream failed".to_string(),
            retry_ms: 0,
        }));
        return;
    }
    let mut reader = response.into_reader();
    let mut buf = [0u8; 8192];
    loop {
        if generation_cancelled(gen) {
            return;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if tx.send(Ok(buf[..n].to_vec())).is_err() {
                    return;
                }
            }
            Err(err) => {
                let _ = tx.send(Err(FetchErr::from(err.to_string())));
                return;
            }
        }
    }
}

fn http_status_err(status: u16, response: ureq::Response) -> FetchErr {
    let retry_ms = if status == 429 {
        response
            .header("Retry-After")
            .and_then(|value| value.parse::<u64>().ok())
            .map(|sec| (sec * 1000).min(5_000))
            .unwrap_or(1_000)
    } else {
        0
    };
    let detail = response.into_string().ok().and_then(|body| {
        serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| value.get("detail")?.as_str().map(str::to_string))
    });
    let message = match status {
        401 | 403 => "Invalid API key".to_string(),
        429 => "ElevenLabs busy — try again".to_string(),
        code if code > 0 => {
            if let Some(detail) = detail {
                if status != 401 && status != 403 && status != 429 {
                    detail
                } else {
                    format!("ElevenLabs error {code}")
                }
            } else {
                format!("ElevenLabs error {code}")
            }
        }
        _ => "ElevenLabs stream failed".to_string(),
    };
    FetchErr {
        status,
        message,
        retry_ms,
    }
}

fn scale_volume(pcm: &[u8], volume: f64) -> Vec<u8> {
    let even = pcm.len() - (pcm.len() & 1);
    let gain = if volume.is_finite() {
        volume.clamp(1.0, 5.0)
    } else {
        1.0
    };
    if even < 2 {
        return Vec::new();
    }
    if (gain - 1.0).abs() <= 1e-6 {
        return pcm[..even].to_vec();
    }
    let mut out = Vec::with_capacity(even);
    for chunk in pcm[..even].as_chunks::<2>().0 {
        let sample = i16::from_le_bytes(*chunk);
        let boosted = (f64::from(sample) * gain).round() as i32;
        let v = boosted.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_stream_keeps_429_status() {
        let err = FetchErr {
            status: 429,
            message: "ElevenLabs busy — try again".to_string(),
            retry_ms: 1_000,
        };
        match eleven_from_play(Err(err), false, Vec::new()) {
            ElevenOut::Failed(err) => {
                assert_eq!(err.status, 429);
                assert_eq!(err.retry_ms, 1_000);
            }
            other => panic!("{other:?}"),
        }
        let failed = ElevenOut::Failed(FetchErr {
            status: 429,
            message: "busy".to_string(),
            retry_ms: 2_000,
        });
        assert!(should_retry_429(&failed, false, false));
        assert!(!should_retry_429(&failed, true, false));
        assert!(!should_retry_429(
            &ElevenOut::Played(Vec::new()),
            false,
            false
        ));
        let stripped = FetchErr::from("ElevenLabs busy — try again".to_string());
        assert_eq!(stripped.status, 0);
        assert!(!should_retry_429(
            &ElevenOut::Failed(stripped),
            false,
            false
        ));
    }

    #[test]
    fn clip_bytes_cap_at_five_mb() {
        let mut collected = vec![0u8; MAX_CLIP_BYTES - 2];
        take_clip_bytes(&mut collected, &[1, 2, 3, 4]);
        assert_eq!(collected.len(), MAX_CLIP_BYTES);
        assert_eq!(&collected[MAX_CLIP_BYTES - 2..], &[1, 2]);
        take_clip_bytes(&mut collected, &[9, 9]);
        assert_eq!(collected.len(), MAX_CLIP_BYTES);
    }
}
