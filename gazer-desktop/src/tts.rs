//! Sentence split, ElevenLabs HTTP, and a background speaker.
//!
//! Model ids, standing tags, and sentence boundaries match `ElevenRequest`.
//! The HTTP body matches `ElevenHttp`: `text`, `model_id`, and optional
//! `previous_text` / `next_text`. Playback runs on a worker so the egui frame
//! does not wait. A new speak or a clear cancels the utterance in flight.

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::{json, Map, Value};

const MODEL_SAPI: &str = "sapi";
const MODEL_V4: &str = "eleven_v4";
const MODEL_TURBO: &str = "eleven_v4_turbo";
const SPEED_MIN: f64 = 0.25;
const SPEED_MAX: f64 = 4.0;
const SPEAK_TIMEOUT: Duration = Duration::from_millis(25_000);

/// Playback keys from `settings.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechConfig {
    pub model: String,
    pub eleven_voice_id: String,
    pub sapi_voice_token: String,
    pub speed: f64,
    pub pitch: f64,
    pub volume: f64,
    pub style: String,
    pub api_key: String,
    pub output_device_id: String,
}

impl Default for SpeechConfig {
    fn default() -> Self {
        Self {
            model: MODEL_SAPI.to_string(),
            eleven_voice_id: String::new(),
            sapi_voice_token: String::new(),
            speed: 1.0,
            pitch: 1.0,
            volume: 1.0,
            style: String::new(),
            api_key: String::new(),
            output_device_id: String::new(),
        }
    }
}

/// One ElevenLabs request. Continuity text is empty on a single sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Send {
    pub text: String,
    pub previous_text: String,
    pub next_text: String,
}

/// Canonical model id. `eleven_v4` and `eleven_v4_turbo` stay themselves.
/// Older Eleven ids become v4 Turbo. Anything else is SAPI on the desktop.
pub fn normalize_model_id(id: &str) -> &'static str {
    match id {
        MODEL_SAPI => MODEL_SAPI,
        MODEL_V4 => MODEL_V4,
        MODEL_TURBO => MODEL_TURBO,
        "eleven_v3"
        | "eleven_flash_v2_5"
        | "eleven_flash_v2"
        | "eleven_multilingual_v2"
        | "eleven_turbo_v2"
        | "eleven_turbo_v2_5" => MODEL_TURBO,
        _ => MODEL_SAPI,
    }
}

pub fn is_eleven_model(id: &str) -> bool {
    matches!(normalize_model_id(id), MODEL_V4 | MODEL_TURBO)
}

pub fn strip_inline_tags(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0i32;
    for ch in text.chars() {
        if ch == '[' {
            depth += 1;
            if !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        if depth > 0 {
            if ch == ']' {
                depth -= 1;
            }
            continue;
        }
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn has_non_tag_speech_content(text: &str) -> bool {
    !strip_inline_tags(text).is_empty()
}

pub fn normalize_standing_tag(raw: &str) -> String {
    let mut tag = raw.trim().to_string();
    if tag.len() >= 2 && tag.starts_with('[') && tag.ends_with(']') {
        tag = tag[1..tag.len() - 1].trim().to_string();
    }
    tag.retain(|ch| ch != '[' && ch != ']');
    tag.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn apply_standing_tag(phrase: &str, tag: &str) -> String {
    let clean = normalize_standing_tag(tag);
    if clean.is_empty() {
        return phrase.to_string();
    }
    let wrapped = format!("[{clean}]");
    let lead = phrase.len() - phrase.trim_start().len();
    let head = &phrase[lead..];
    if head.len() >= wrapped.len() && head[..wrapped.len()].eq_ignore_ascii_case(&wrapped) {
        return phrase.to_string();
    }
    format!("{wrapped} {phrase}")
}

/// Clamp speed to 0.25–4. Pitch 0 or non-finite becomes 1, then 0.5–2.
pub fn prepare_speak(phrase: &str, model: &str, speed: f64, pitch: f64) -> Prepared {
    let model_id = normalize_model_id(model);
    let eleven = is_eleven_model(model_id);
    let mut speed = if speed.is_finite() { speed } else { 1.0 };
    if speed == 0.0 {
        speed = SPEED_MIN;
    }
    speed = speed.clamp(SPEED_MIN, SPEED_MAX);
    let mut pitch_value = pitch;
    if !pitch_value.is_finite() || pitch_value == 0.0 {
        pitch_value = 1.0;
    }
    pitch_value = pitch_value.clamp(0.5, 2.0);
    Prepared {
        model_id: model_id.to_string(),
        text: if eleven {
            phrase.to_string()
        } else {
            strip_inline_tags(phrase)
        },
        speed,
        pitch: if eleven { Some(pitch_value) } else { None },
        body: if eleven {
            Some(json!({ "text": phrase, "modelId": model_id }))
        } else {
            None
        },
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub model_id: String,
    pub text: String,
    pub speed: f64,
    pub pitch: Option<f64>,
    pub body: Option<Value>,
}

/// One request per sentence. Split only on `.` `!` `?`.
pub fn tagged_sends(phrase: &str, tag: &str) -> Vec<Send> {
    let clean = normalize_standing_tag(tag);
    let parts = sentence_parts(phrase);
    if parts.len() <= 1 {
        return with_continuity(&[apply_standing_tag(phrase, &clean)]);
    }
    let mut sends = Vec::new();
    for part in parts {
        let body = part.trim();
        if !has_non_tag_speech_content(body) {
            continue;
        }
        sends.push(apply_standing_tag(body, &clean));
    }
    if sends.is_empty() {
        return with_continuity(&[apply_standing_tag(phrase, &clean)]);
    }
    with_continuity(&sends)
}

pub fn eleven_url(voice_id: &str) -> String {
    format!(
        "https://api.elevenlabs.io/v1/text-to-speech/{}/stream?output_format=pcm_24000",
        percent_encode(voice_id)
    )
}

/// Live HTTP body. Fixture `prepareSpeak` uses `modelId`; the API wants `model_id`.
pub fn eleven_http_body(send: &Send, model_id: &str) -> Value {
    let mut body = Map::new();
    body.insert("text".to_string(), Value::String(send.text.clone()));
    body.insert("model_id".to_string(), Value::String(model_id.to_string()));
    if !send.previous_text.is_empty() {
        body.insert(
            "previous_text".to_string(),
            Value::String(send.previous_text.clone()),
        );
    }
    if !send.next_text.is_empty() {
        body.insert(
            "next_text".to_string(),
            Value::String(send.next_text.clone()),
        );
    }
    Value::Object(body)
}

pub fn speak_plan(phrase: &str, model: &str, speed: f64, voice_id: &str, tag: &str) -> SpeakPlan {
    let prepared = prepare_speak(phrase, model, speed, 1.0);
    let eleven = is_eleven_model(&prepared.model_id);
    if !has_non_tag_speech_content(phrase) {
        return SpeakPlan {
            route: if eleven { "eleven" } else { "sapi" }.to_string(),
            model_id: prepared.model_id,
            voice_id: voice_id.to_string(),
            speed: prepared.speed,
            spoken_text: Some(String::new()),
            requests: Vec::new(),
        };
    }
    if eleven {
        let sends = tagged_sends(phrase, tag);
        let requests = sends
            .iter()
            .map(|send| {
                let mut one = Map::new();
                one.insert("text".to_string(), Value::String(send.text.clone()));
                one.insert(
                    "modelId".to_string(),
                    Value::String(prepared.model_id.clone()),
                );
                one.insert("voiceId".to_string(), Value::String(voice_id.to_string()));
                if !send.next_text.is_empty() {
                    one.insert(
                        "nextText".to_string(),
                        Value::String(send.next_text.clone()),
                    );
                }
                if !send.previous_text.is_empty() {
                    one.insert(
                        "previousText".to_string(),
                        Value::String(send.previous_text.clone()),
                    );
                }
                Value::Object(one)
            })
            .collect();
        SpeakPlan {
            route: "eleven".to_string(),
            model_id: prepared.model_id,
            voice_id: voice_id.to_string(),
            speed: prepared.speed,
            spoken_text: None,
            requests,
        }
    } else {
        SpeakPlan {
            route: "sapi".to_string(),
            model_id: prepared.model_id,
            voice_id: voice_id.to_string(),
            speed: prepared.speed,
            spoken_text: Some(strip_inline_tags(phrase)),
            requests: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpeakPlan {
    pub route: String,
    pub model_id: String,
    pub voice_id: String,
    pub speed: f64,
    pub spoken_text: Option<String>,
    pub requests: Vec<Value>,
}

fn sentence_parts(text: &str) -> Vec<String> {
    let raw = split_sentences(text);
    let mut parts = Vec::new();
    let mut held = String::new();
    for piece in raw {
        let combined = glue(&held, &piece);
        held.clear();
        if !has_non_tag_speech_content(&combined) {
            held = combined;
            continue;
        }
        parts.push(combined);
    }
    if !held.is_empty() {
        if let Some(last) = parts.last_mut() {
            *last = glue(last, &held);
        } else {
            parts.push(held);
        }
    }
    parts
}

fn split_sentences(src: &str) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '[' {
            depth += 1;
        }
        if depth > 0 {
            buf.push(ch);
            if ch == ']' {
                depth -= 1;
            }
            i += 1;
            continue;
        }
        buf.push(ch);
        if !is_sentence_end(&chars, i) {
            i += 1;
            continue;
        }
        while i + 1 < chars.len() && matches!(chars[i + 1], '!' | '?') {
            i += 1;
            buf.push(chars[i]);
        }
        while i + 1 < chars.len() && is_closing_mark(chars[i + 1]) {
            i += 1;
            buf.push(chars[i]);
        }
        let piece = buf.trim().to_string();
        buf.clear();
        if !piece.is_empty() {
            parts.push(piece);
        }
        i += 1;
    }
    let piece = buf.trim().to_string();
    if !piece.is_empty() {
        parts.push(piece);
    }
    parts
}

fn is_sentence_end(chars: &[char], index: usize) -> bool {
    let ch = chars[index];
    if ch != '.' && ch != '!' && ch != '?' {
        return false;
    }
    let prev = if index > 0 { chars[index - 1] } else { '\0' };
    let next = if index + 1 < chars.len() {
        chars[index + 1]
    } else {
        '\0'
    };
    if ch == '.' {
        if prev.is_ascii_digit() && next.is_ascii_digit() {
            return false;
        }
        if prev.is_ascii_alphabetic() && next.is_ascii_alphabetic() {
            return false;
        }
        if prev == '.' || next == '.' {
            return false;
        }
    }
    true
}

fn is_closing_mark(ch: char) -> bool {
    matches!(ch, '"' | '\'' | ')' | ']' | '\u{201D}' | '\u{2019}')
}

fn glue(left: &str, right: &str) -> String {
    if !left.is_empty() && !right.is_empty() {
        format!("{left} {right}").trim().to_string()
    } else if left.is_empty() {
        right.trim().to_string()
    } else {
        left.trim().to_string()
    }
}

fn with_continuity(texts: &[String]) -> Vec<Send> {
    texts
        .iter()
        .enumerate()
        .map(|(index, text)| Send {
            text: text.clone(),
            previous_text: texts[..index].join(" "),
            next_text: texts[index + 1..].join(" "),
        })
        .collect()
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

enum Command {
    Speak { gen: u64, text: String },
    Cancel { gen: u64 },
    Configure(SpeechConfig),
}

struct Host {
    tx: Sender<Command>,
    gen: AtomicU64,
}

fn host() -> &'static Host {
    static HOST: OnceLock<Host> = OnceLock::new();
    HOST.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("gazer-tts".into())
            .spawn(move || worker(rx))
            .expect("tts worker");
        Host {
            tx,
            gen: AtomicU64::new(0),
        }
    })
}

static CONFIG: Mutex<SpeechConfig> = Mutex::new(SpeechConfig {
    model: String::new(),
    eleven_voice_id: String::new(),
    sapi_voice_token: String::new(),
    speed: 1.0,
    pitch: 1.0,
    volume: 1.0,
    style: String::new(),
    api_key: String::new(),
    output_device_id: String::new(),
});

pub fn configure(config: SpeechConfig) {
    if let Ok(mut slot) = CONFIG.lock() {
        *slot = config.clone();
    }
    let _ = host().tx.send(Command::Configure(config));
}

static SPEAKING: AtomicU64 = AtomicU64::new(0);
static ELEVEN_LATCHED: AtomicBool = AtomicBool::new(false);

pub fn speak(text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let gen = host().gen.fetch_add(1, Ordering::SeqCst) + 1;
    SPEAKING.store(gen, Ordering::SeqCst);
    stop_playback();
    let _ = host().tx.send(Command::Speak {
        gen,
        text: text.to_string(),
    });
}

pub fn cancel() {
    let gen = host().gen.fetch_add(1, Ordering::SeqCst) + 1;
    SPEAKING.store(0, Ordering::SeqCst);
    stop_playback();
    let _ = host().tx.send(Command::Cancel { gen });
}

/// Play an assigned soundboard clip. WAV uses the Speak output device.
pub fn play_clip(path: &str) {
    let path = path.trim();
    if path.is_empty() {
        return;
    }
    LAST_CLIP
        .lock()
        .map(|mut slot| *slot = path.to_string())
        .ok();
    cancel();
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" {
        let gen = host().gen.fetch_add(1, Ordering::SeqCst) + 1;
        SPEAKING.store(gen, Ordering::SeqCst);
        let _ = std::thread::Builder::new()
            .name("gazer-clip".to_string())
            .spawn(move || {
                let _ = play_wav(&bytes, gen);
                let _ = SPEAKING.compare_exchange(gen, 0, Ordering::SeqCst, Ordering::SeqCst);
            });
    }
}

/// Last clip path requested by [`play_clip`]. Tests read this.
#[cfg(test)]
pub fn last_clip() -> String {
    LAST_CLIP
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_default()
}

static LAST_CLIP: Mutex<String> = Mutex::new(String::new());

pub fn busy() -> bool {
    SPEAKING.load(Ordering::SeqCst) != 0
}

/// True after ElevenLabs failed and playback fell back to SAPI.
pub fn eleven_latched() -> bool {
    ELEVEN_LATCHED.load(Ordering::SeqCst)
}

fn current_config() -> SpeechConfig {
    CONFIG.lock().map(|guard| guard.clone()).unwrap_or_default()
}

fn worker(rx: Receiver<Command>) {
    let mut config = SpeechConfig::default();
    while let Ok(command) = rx.recv() {
        match command {
            Command::Configure(next) => config = next,
            Command::Cancel { gen } => {
                if gen == host().gen.load(Ordering::SeqCst) {
                    stop_playback();
                }
            }
            Command::Speak { gen, text } => {
                if gen != host().gen.load(Ordering::SeqCst) {
                    continue;
                }
                speak_now(&text, &config, gen);
                if gen == host().gen.load(Ordering::SeqCst) {
                    SPEAKING.store(0, Ordering::SeqCst);
                }
            }
        }
    }
}

fn speak_now(phrase: &str, config: &SpeechConfig, gen: u64) {
    if !has_non_tag_speech_content(phrase) {
        return;
    }
    let live = current_config();
    let config = if live.model.is_empty() { config } else { &live };
    let prepared = prepare_speak(phrase, &config.model, config.speed, config.pitch);
    let plan = speak_plan(
        phrase,
        &config.model,
        config.speed,
        &config.eleven_voice_id,
        &config.style,
    );
    let want_eleven = plan.route == "eleven"
        && !config.api_key.trim().is_empty()
        && !config.eleven_voice_id.trim().is_empty();
    if want_eleven {
        match speak_eleven(phrase, config, gen) {
            Ok(()) => {
                ELEVEN_LATCHED.store(false, Ordering::SeqCst);
                return;
            }
            Err(_) if gen != host().gen.load(Ordering::SeqCst) => return,
            Err(_) => ELEVEN_LATCHED.store(true, Ordering::SeqCst),
        }
    } else {
        ELEVEN_LATCHED.store(false, Ordering::SeqCst);
    }
    if gen != host().gen.load(Ordering::SeqCst) {
        return;
    }
    let mut local = config.clone();
    local.speed = prepared.speed;
    speak_local(&prepared.text, &local, gen);
}

/// Resolve a saved output id. Empty or unknown ids follow the default device.
#[must_use]
pub fn resolve_output_device(wanted: &str) -> String {
    crate::audio_out::resolve_output_id(wanted)
}

fn speak_eleven(phrase: &str, config: &SpeechConfig, gen: u64) -> Result<(), String> {
    let prepared = prepare_speak(phrase, &config.model, config.speed, config.pitch);
    let sends = tagged_sends(phrase, &config.style);
    for send in sends {
        if gen != host().gen.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        let pcm = fetch_eleven_pcm(&send, &prepared.model_id, config)?;
        if gen != host().gen.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        let mut playback = config.clone();
        playback.speed = prepared.speed;
        if let Some(pitch) = prepared.pitch {
            playback.pitch = pitch;
        }
        play_pcm(&pcm, &playback, gen)?;
    }
    Ok(())
}

fn fetch_eleven_pcm(send: &Send, model_id: &str, config: &SpeechConfig) -> Result<Vec<u8>, String> {
    let url = eleven_url(config.eleven_voice_id.trim());
    let body = eleven_http_body(send, model_id);
    let response = ureq::post(&url)
        .set("xi-api-key", config.api_key.trim())
        .set("Accept", "application/octet-stream")
        .set("Content-Type", "application/json")
        .timeout(SPEAK_TIMEOUT)
        .send_string(&body.to_string())
        .map_err(|err| err.to_string())?;
    let mut pcm = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut pcm)
        .map_err(|err| err.to_string())?;
    if pcm.is_empty() {
        return Err("empty ElevenLabs audio".to_string());
    }
    Ok(pcm)
}

fn play_pcm(pcm: &[u8], config: &SpeechConfig, gen: u64) -> Result<(), String> {
    let shaped = shape_pcm(pcm, config.speed, config.pitch, config.volume);
    let wav = pcm_wav(&shaped, 24_000);
    play_wav(&wav, gen)
}

fn shape_pcm(pcm: &[u8], speed: f64, pitch: f64, volume: f64) -> Vec<u8> {
    let mut samples = Vec::with_capacity(pcm.len() / 2);
    for chunk in pcm.as_chunks::<2>().0 {
        samples.push(i16::from_le_bytes(*chunk));
    }
    let gain = if volume.is_finite() {
        volume.clamp(1.0, 5.0)
    } else {
        1.0
    };
    if (gain - 1.0).abs() > 1e-6 {
        for sample in &mut samples {
            let boosted = (*sample as f64 * gain).round() as i32;
            *sample = boosted.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        }
    }
    let speed = if speed.is_finite() {
        speed.clamp(SPEED_MIN, SPEED_MAX)
    } else {
        1.0
    };
    let pitch = if pitch.is_finite() && pitch != 0.0 {
        pitch.clamp(0.5, 2.0)
    } else {
        1.0
    };
    let rate = (speed / pitch).clamp(0.25, 4.0);
    if (rate - 1.0).abs() > 1e-3 && !samples.is_empty() {
        samples = resample(&samples, rate);
    }
    let mut out = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn resample(samples: &[i16], rate: f64) -> Vec<i16> {
    let out_len = ((samples.len() as f64) / rate).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src = i as f64 * rate;
        let left = (src.floor() as usize).min(samples.len() - 1);
        let right = (left + 1).min(samples.len() - 1);
        let frac = src - left as f64;
        let mixed = samples[left] as f64 * (1.0 - frac) + samples[right] as f64 * frac;
        out.push(mixed.round() as i16);
    }
    out
}

fn pcm_wav(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

fn speak_local(text: &str, config: &SpeechConfig, gen: u64) {
    if text.is_empty() || gen != host().gen.load(Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    {
        windows_tts::speak(text, config, gen);
    }
    #[cfg(not(windows))]
    {
        let _ = (text, config, gen);
    }
}

fn play_wav(wav: &[u8], gen: u64) -> Result<(), String> {
    let device = resolve_output_device(&current_config().output_device_id);
    let played =
        crate::audio_out::play_wav(wav, &device, || gen != host().gen.load(Ordering::SeqCst));
    #[cfg(windows)]
    {
        if played.is_ok() {
            return Ok(());
        }
        windows_tts::play_wav(wav, gen, &device)
    }
    #[cfg(not(windows))]
    {
        played
    }
}

fn stop_playback() {
    crate::audio_out::stop_playback();
    #[cfg(windows)]
    {
        windows_tts::stop();
    }
}

/// `%AppData%\Gazer\secrets\eleven.dpapi`, matching `SpeechSecrets`.
pub fn load_api_key() -> String {
    #[cfg(windows)]
    {
        windows_tts::load_api_key()
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string(crate::paths::eleven_secret()).unwrap_or_default()
    }
}

/// Persist the ElevenLabs key. Windows uses DPAPI; other hosts write the secret file.
pub fn save_api_key(key: &str) -> Result<(), String> {
    let path = crate::paths::eleven_secret();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    #[cfg(windows)]
    {
        windows_tts::save_api_key(key)
    }
    #[cfg(not(windows))]
    {
        if key.trim().is_empty() {
            let _ = std::fs::remove_file(&path);
            return Ok(());
        }
        std::fs::write(&path, key.trim()).map_err(|err| err.to_string())
    }
}

#[cfg(windows)]
mod windows_tts {
    use super::SpeechConfig;
    use std::sync::Mutex;

    const SND_ASYNC: u32 = 0x0001;
    const SND_MEMORY: u32 = 0x0004;
    const SND_PURGE: u32 = 0x0040;

    static WAV_HOLD: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    static SYSTEM_CHILD: Mutex<Option<std::process::Child>> = Mutex::new(None);

    pub fn speak(text: &str, config: &SpeechConfig, gen: u64) {
        let rate = sapi_rate(config.speed);
        let volume = (config.volume.clamp(0.0, 1.0) * 100.0).round() as i32;
        let voice = sapi_voice_name(&config.sapi_voice_token).replace('\'', "''");
        let wav_path =
            std::env::temp_dir().join(format!("gazer-sapi-{}-{}.wav", std::process::id(), gen));
        let path_ps = wav_path.display().to_string().replace('\'', "''");
        let mut script = format!(
            "Add-Type -AssemblyName System.Speech; [Console]::InputEncoding = [Text.UTF8Encoding]::new(); $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = {rate}; $s.Volume = {volume};"
        );
        if !voice.is_empty() {
            script.push_str(&format!(" try {{ $s.SelectVoice('{voice}') }} catch {{}};"));
        }
        script.push_str(&format!(
            " $s.SetOutputToWaveFile('{path_ps}'); $s.Speak([Console]::In.ReadToEnd()); $s.Dispose()"
        ));
        let spawned = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .stdin(std::process::Stdio::piped())
            .spawn();
        let Ok(mut child) = spawned else {
            return;
        };
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
        if let Ok(mut slot) = SYSTEM_CHILD.lock() {
            *slot = Some(child);
        }
        loop {
            if gen != super::host().gen.load(super::Ordering::SeqCst) {
                if let Ok(mut slot) = SYSTEM_CHILD.lock() {
                    if let Some(child) = slot.as_mut() {
                        let _ = child.kill();
                    }
                }
                break;
            }
            let done = SYSTEM_CHILD
                .lock()
                .ok()
                .and_then(|mut slot| {
                    slot.as_mut()
                        .map(|child| child.try_wait().ok().flatten().is_some())
                })
                .unwrap_or(true);
            if done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        if let Ok(mut slot) = SYSTEM_CHILD.lock() {
            *slot = None;
        }
        if gen != super::host().gen.load(super::Ordering::SeqCst) {
            let _ = std::fs::remove_file(&wav_path);
            return;
        }
        if let Ok(wav) = std::fs::read(&wav_path) {
            let _ = play_wav(&wav, gen, &config.output_device_id);
        }
        let _ = std::fs::remove_file(&wav_path);
    }

    pub fn play_wav(wav: &[u8], gen: u64, device_id: &str) -> Result<(), String> {
        if let Ok(mut hold) = WAV_HOLD.lock() {
            *hold = wav.to_vec();
        }
        let device = crate::audio_out::resolve_output_id(device_id);
        let played = crate::audio_out::play_wav(wav, &device, || {
            gen != super::host().gen.load(super::Ordering::SeqCst)
        });
        if played.is_ok() {
            return Ok(());
        }
        play_wav_default(wav, gen)
    }

    fn play_wav_default(wav: &[u8], gen: u64) -> Result<(), String> {
        let mut hold = WAV_HOLD.lock().map_err(|err| err.to_string())?;
        unsafe {
            PlaySoundW(std::ptr::null(), std::ptr::null_mut(), SND_PURGE);
        }
        *hold = wav.to_vec();
        let ok = unsafe {
            PlaySoundW(
                hold.as_ptr() as *const u16,
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC,
            )
        };
        drop(hold);
        if ok == 0 {
            return Err("PlaySound failed".to_string());
        }
        wait_wav(gen);
        Ok(())
    }

    pub fn stop() {
        crate::audio_out::stop_playback();
        if let Ok(mut hold) = WAV_HOLD.lock() {
            unsafe {
                PlaySoundW(std::ptr::null(), std::ptr::null_mut(), SND_PURGE);
            }
            hold.clear();
        }
        if let Ok(mut slot) = SYSTEM_CHILD.lock() {
            if let Some(child) = slot.as_mut() {
                let _ = child.kill();
            }
        }
    }

    pub fn load_api_key() -> String {
        let path = crate::paths::eleven_secret();
        let Ok(blob) = std::fs::read(&path) else {
            return String::new();
        };
        unprotect(&blob).unwrap_or_default()
    }

    pub fn save_api_key(key: &str) -> Result<(), String> {
        let path = crate::paths::eleven_secret();
        if key.trim().is_empty() {
            let _ = std::fs::remove_file(&path);
            return Ok(());
        }
        let blob =
            protect(key.trim().as_bytes()).ok_or_else(|| "Could not protect key".to_string())?;
        std::fs::write(&path, blob).map_err(|err| err.to_string())
    }

    fn sapi_rate(speed: f64) -> i32 {
        let speed = speed.clamp(0.5, 2.0);
        let rate = if speed >= 1.0 {
            ((speed - 1.0) * 10.0).round() as i32
        } else {
            ((speed - 1.0) * 20.0).round() as i32
        };
        rate.clamp(-10, 10)
    }

    fn sapi_voice_name(token: &str) -> String {
        let token = token.trim();
        token
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(token)
            .to_string()
    }

    fn wait_wav(gen: u64) {
        let ms = WAV_HOLD
            .lock()
            .map(|hold| (hold.len().saturating_sub(44) as u64 * 1000) / 48_000)
            .unwrap_or(0);
        let steps = (ms / 30).saturating_add(2);
        for _ in 0..steps {
            if gen != super::host().gen.load(super::Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }

    fn protect(bytes: &[u8]) -> Option<Vec<u8>> {
        unsafe {
            let mut input = DataBlob {
                cb: bytes.len() as u32,
                pb: bytes.as_ptr() as *mut u8,
            };
            let mut output = DataBlob {
                cb: 0,
                pb: std::ptr::null_mut(),
            };
            if CryptProtectData(
                &mut input,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                &mut output,
            ) == 0
            {
                return None;
            }
            let blob = std::slice::from_raw_parts(output.pb, output.cb as usize).to_vec();
            LocalFree(output.pb as *mut std::ffi::c_void);
            Some(blob)
        }
    }

    fn unprotect(blob: &[u8]) -> Option<String> {
        unsafe {
            let mut input = DataBlob {
                cb: blob.len() as u32,
                pb: blob.as_ptr() as *mut u8,
            };
            let mut output = DataBlob {
                cb: 0,
                pb: std::ptr::null_mut(),
            };
            if CryptUnprotectData(
                &mut input,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                &mut output,
            ) == 0
            {
                return None;
            }
            let bytes = std::slice::from_raw_parts(output.pb, output.cb as usize);
            let text = String::from_utf8_lossy(bytes).into_owned();
            LocalFree(output.pb as *mut std::ffi::c_void);
            Some(text)
        }
    }

    #[repr(C)]
    struct DataBlob {
        cb: u32,
        pb: *mut u8,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            data_in: *mut DataBlob,
            descr: *const u16,
            entropy: *mut DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt: *mut std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *mut DataBlob,
            descr: *mut u16,
            entropy: *mut DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt: *mut std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::fs;
    use std::path::PathBuf;

    fn fixture() -> Value {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../shared-tests/eleven-request.json");
        let text =
            fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        serde_json::from_str(&text).expect("eleven-request.json")
    }

    fn desktop_expect(case: &Value) -> &Value {
        let expect = case.get("expect").expect("expect");
        if expect.get("desktop").is_some() {
            &expect["desktop"]
        } else {
            expect
        }
    }

    #[test]
    fn eleven_request_fixture_matches_desktop() {
        let doc = fixture();
        let cases = doc["cases"].as_array().expect("cases");
        for case in cases {
            let id = case["id"].as_str().unwrap_or("");
            let op = case["op"].as_str().unwrap_or("");
            let input = &case["input"];
            match op {
                "normalizeModel" => {
                    let model = input["model"].as_str().unwrap_or("");
                    let got = normalize_model_id(model);
                    let expect = desktop_expect(case)["modelId"].as_str().unwrap();
                    assert_eq!(got, expect, "{id}");
                }
                "speakPlan" => {
                    let plan = speak_plan(
                        input["phrase"].as_str().unwrap_or(""),
                        input["model"].as_str().unwrap_or(""),
                        input["speed"].as_f64().unwrap_or(1.0),
                        input["voiceId"].as_str().unwrap_or(""),
                        input["tag"].as_str().unwrap_or(""),
                    );
                    let expect = desktop_expect(case);
                    assert_eq!(plan.route, expect["route"].as_str().unwrap(), "{id} route");
                    assert_eq!(
                        plan.model_id,
                        expect["modelId"].as_str().unwrap(),
                        "{id} model"
                    );
                    assert_eq!(
                        plan.voice_id,
                        expect["voiceId"].as_str().unwrap(),
                        "{id} voice"
                    );
                    assert!(
                        (plan.speed - expect["speed"].as_f64().unwrap()).abs() < 1e-9,
                        "{id} speed"
                    );
                    match &expect["spokenText"] {
                        Value::Null => assert!(plan.spoken_text.is_none(), "{id} spoken"),
                        Value::String(text) => {
                            assert_eq!(plan.spoken_text.as_deref(), Some(text.as_str()), "{id}")
                        }
                        other => panic!("{id} spokenText {other}"),
                    }
                    assert_eq!(
                        Value::Array(plan.requests.clone()),
                        expect["requests"],
                        "{id} requests"
                    );
                }
                "prepareSpeak" => {
                    let prepared = prepare_speak(
                        input["phrase"].as_str().unwrap_or(""),
                        input["model"].as_str().unwrap_or(""),
                        input["speed"].as_f64().unwrap_or(1.0),
                        input["pitch"].as_f64().unwrap_or(1.0),
                    );
                    let expect = desktop_expect(case);
                    assert_eq!(
                        prepared.model_id,
                        expect["modelId"].as_str().unwrap(),
                        "{id} model"
                    );
                    assert_eq!(prepared.text, expect["text"].as_str().unwrap(), "{id} text");
                    assert!(
                        (prepared.speed - expect["speed"].as_f64().unwrap()).abs() < 1e-9,
                        "{id} speed"
                    );
                    match &expect["pitch"] {
                        Value::Null => assert!(prepared.pitch.is_none(), "{id} pitch"),
                        Value::Number(number) => {
                            let pitch = prepared.pitch.expect("pitch");
                            assert!((pitch - number.as_f64().unwrap()).abs() < 1e-9, "{id}");
                        }
                        other => panic!("{id} pitch {other}"),
                    }
                    match (&prepared.body, &expect["body"]) {
                        (None, Value::Null) => {}
                        (Some(body), expect_body) => assert_eq!(body, expect_body, "{id} body"),
                        (None, other) => panic!("{id} body {other}"),
                    }
                    if let Some(body) = &prepared.body {
                        let send = Send {
                            text: prepared.text.clone(),
                            previous_text: String::new(),
                            next_text: String::new(),
                        };
                        let http = eleven_http_body(&send, &prepared.model_id);
                        assert_eq!(http["text"], body["text"], "{id} http text");
                        assert_eq!(http["model_id"], body["modelId"], "{id} http model");
                    }
                }
                "normalizeTag" => {
                    let raw = input["raw"].as_str().unwrap_or("");
                    assert_eq!(
                        normalize_standing_tag(raw),
                        case["expect"]["name"].as_str().unwrap(),
                        "{id}"
                    );
                }
                _ => {}
            }
        }
    }

    #[test]
    fn decimals_and_ellipsis_stay_in_one_sentence() {
        let sends = tagged_sends("Pi is 3.14. Wait...", "");
        assert_eq!(sends.len(), 2);
        assert_eq!(sends[0].text, "Pi is 3.14.");
        assert_eq!(sends[1].text, "Wait...");
    }

    #[test]
    fn http_url_asks_for_pcm_24k() {
        assert_eq!(
            eleven_url("voice id"),
            "https://api.elevenlabs.io/v1/text-to-speech/voice%20id/stream?output_format=pcm_24000"
        );
    }

    #[test]
    fn unknown_speech_output_falls_back_to_default() {
        assert!(resolve_output_device("").is_empty());
        assert!(resolve_output_device("no-such-device").is_empty());
    }

    #[test]
    fn play_clip_records_the_requested_path() {
        let path = std::env::temp_dir().join("gazer-clip-test.wav");
        fs::write(&path, b"RIFF............WAVE").unwrap();
        play_clip(path.to_str().unwrap());
        assert_eq!(last_clip(), path.to_str().unwrap());
        let _ = fs::remove_file(&path);
    }
}
