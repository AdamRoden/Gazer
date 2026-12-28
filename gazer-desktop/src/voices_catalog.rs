//! ElevenLabs `GET /v2/voices` catalog and `voices-cache.json`.
//!
//! Defaults (`voice_type=default`) first, then the account, unique by `voice_id`.
//! A cache is fresh when `catalog` is `v2` and `fetchedAt` is within 24 hours.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::paths;
use crate::speech_history::{now_iso, unix_from_iso};

pub const CACHE_TTL_HOURS: i64 = 24;
pub const VOICES_URL: &str = "https://api.elevenlabs.io/v2/voices";
const PAGE_SIZE: u32 = 100;
const MAX_PAGES: u32 = 20;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub voices: Vec<Value>,
    pub next_page_token: Option<String>,
}

struct Walk {
    gen: u64,
    loading: bool,
    result: Option<Result<(), String>>,
    key: String,
}

impl Walk {
    const fn new() -> Self {
        Self {
            gen: 0,
            loading: false,
            result: None,
            key: String::new(),
        }
    }
}

static WALK: Mutex<Walk> = Mutex::new(Walk::new());
static WALK_GEN: AtomicU64 = AtomicU64::new(0);

#[must_use]
pub fn cache_path() -> PathBuf {
    paths::speech_dir().join("voices-cache.json")
}

#[must_use]
pub fn read_cache_at(path: &Path) -> Map<String, Value> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Map::new();
    };
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|doc| doc.as_object().cloned())
        .unwrap_or_default()
}

#[must_use]
pub fn cache_fresh(cache: &Map<String, Value>, now_iso: &str) -> bool {
    if cache.is_empty() || !cache.contains_key("voices") {
        return false;
    }
    if cache.get("catalog").and_then(Value::as_str) != Some("v2") {
        return false;
    }
    let Some(fetched) = cache.get("fetchedAt").and_then(Value::as_str) else {
        return false;
    };
    let Some(fetched_unix) = unix_from_iso(fetched) else {
        return false;
    };
    let Some(now_unix) = unix_from_iso(now_iso) else {
        return false;
    };
    if now_unix < fetched_unix {
        return false;
    }
    now_unix - fetched_unix < CACHE_TTL_HOURS as u64 * 3600
}

pub fn write_cache_at(path: &Path, get_body: &str, fetched_at: &str) -> bool {
    if path.as_os_str().is_empty() || get_body.is_empty() {
        return false;
    }
    let Ok(doc) = serde_json::from_str::<Value>(get_body) else {
        return false;
    };
    let Some(voices) = doc.get("voices").cloned() else {
        return false;
    };
    if !voices.is_array() {
        return false;
    }
    let root = json!({
        "fetchedAt": fetched_at,
        "catalog": "v2",
        "voices": voices,
    });
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, root.to_string()).is_err() {
        return false;
    }
    let _ = fs::remove_file(path);
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Voices array from the on-disk cache. Stale and v1 caches still paint names.
#[must_use]
pub fn cached_voices() -> Vec<Value> {
    let cache = read_cache_at(&cache_path());
    cache
        .get("voices")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

pub fn request_if_stale(settings: &Value) {
    let model = settings
        .get("speechModel")
        .and_then(Value::as_str)
        .unwrap_or("sapi");
    if !crate::tts::is_eleven_model(model) {
        return;
    }
    let key = crate::tts::load_api_key();
    let key = key.trim();
    if key.is_empty() {
        return;
    }
    let cache = read_cache_at(&cache_path());
    if cache_fresh(&cache, &now_iso()) {
        return;
    }
    if let Ok(walk) = WALK.lock() {
        if walk.loading && walk.key == key {
            return;
        }
    }
    refresh(key);
}

pub fn refresh(api_key: &str) {
    let key = api_key.trim().to_string();
    if key.is_empty() {
        return;
    }
    let gen = WALK_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut walk) = WALK.lock() {
        walk.gen = gen;
        walk.loading = true;
        walk.result = None;
        walk.key = key.clone();
    }
    let spawn = thread::Builder::new()
        .name("gazer-voices".into())
        .spawn(move || {
            let out = fetch_catalog(&key).map(|voices| {
                let body = json!({ "voices": voices }).to_string();
                if walk_is(gen) {
                    let _ = write_cache_at(&cache_path(), &body, &now_iso());
                }
            });
            finish(gen, out);
        });
    if spawn.is_err() {
        finish(gen, Err("Voice list failed".to_string()));
    }
}

fn walk_is(gen: u64) -> bool {
    WALK.lock().map(|walk| walk.gen == gen).unwrap_or(false)
}

pub fn take_result() -> Option<Result<(), String>> {
    let Ok(mut walk) = WALK.lock() else {
        return None;
    };
    walk.result.take()
}

#[must_use]
#[cfg(test)]
pub fn loading() -> bool {
    WALK.lock().map(|walk| walk.loading).unwrap_or(false)
}

fn finish(gen: u64, result: Result<(), String>) {
    if let Ok(mut walk) = WALK.lock() {
        if walk.gen != gen {
            return;
        }
        walk.loading = false;
        walk.result = Some(result);
    }
}

/// Walk defaults, then the account. Unique by `voice_id`. Cap 20 pages per pass.
pub fn walk_voices<F>(mut fetch: F) -> Result<Vec<Value>, String>
where
    F: FnMut(bool, Option<&str>) -> Result<Page, String>,
{
    let mut voices = Vec::new();
    let mut ids = HashSet::new();
    walk_pass(&mut fetch, true, &mut voices, &mut ids)?;
    walk_pass(&mut fetch, false, &mut voices, &mut ids)?;
    Ok(voices)
}

fn walk_pass<F>(
    fetch: &mut F,
    defaults: bool,
    voices: &mut Vec<Value>,
    ids: &mut HashSet<String>,
) -> Result<(), String>
where
    F: FnMut(bool, Option<&str>) -> Result<Page, String>,
{
    let mut token: Option<String> = None;
    let mut prev: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let page = fetch(defaults, token.as_deref())?;
        for voice in page.voices {
            let id = voice
                .get("voice_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() || ids.contains(&id) {
                continue;
            }
            ids.insert(id);
            voices.push(voice);
        }
        let next = page
            .next_page_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let repeated = next
            .as_ref()
            .is_some_and(|n| token.as_ref() == Some(n) || prev.as_ref() == Some(n));
        if next.is_none() || repeated {
            return Ok(());
        }
        prev = token;
        token = next;
    }
    Ok(())
}

fn fetch_catalog(api_key: &str) -> Result<Vec<Value>, String> {
    walk_voices(|defaults, token| http_page(api_key, defaults, token))
}

fn http_page(api_key: &str, defaults: bool, token: Option<&str>) -> Result<Page, String> {
    let mut url = format!("{VOICES_URL}?page_size={PAGE_SIZE}&include_total_count=false");
    if defaults {
        url.push_str("&voice_type=default");
    }
    if let Some(token) = token.filter(|t| !t.is_empty()) {
        url.push_str("&next_page_token=");
        url.push_str(&percent_encode(token));
    }
    let agent = ureq::builder()
        .timeout_connect(TIMEOUT)
        .timeout_read(TIMEOUT)
        .build();
    let response = match agent
        .get(&url)
        .set("Accept", "application/json")
        .set("xi-api-key", api_key)
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::Status(status, _)) => return Err(http_status_err(status)),
        Err(err) => {
            let msg = err.to_string();
            if msg.to_ascii_lowercase().contains("timed out")
                || msg.to_ascii_lowercase().contains("timeout")
            {
                return Err("Voice list timed out".to_string());
            }
            return Err("Voice list failed".to_string());
        }
    };
    let status = response.status();
    if !(200..300).contains(&status) {
        return Err(http_status_err(status));
    }
    let body = response
        .into_string()
        .map_err(|_| "Voice list failed".to_string())?;
    parse_page(&body)
}

fn parse_page(body: &str) -> Result<Page, String> {
    let doc: Value = serde_json::from_str(body).unwrap_or(json!({}));
    let voices = doc
        .get("voices")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let next = doc
        .get("next_page_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok(Page {
        voices,
        next_page_token: next,
    })
}

fn http_status_err(status: u16) -> String {
    match status {
        401 | 403 => "Invalid API key".to_string(),
        code if code > 0 => format!("ElevenLabs error {code}"),
        _ => "Voice list failed".to_string(),
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_path() -> PathBuf {
        std::env::temp_dir().join(format!(
            "gazer-voices-{}-{}.json",
            std::process::id(),
            TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn voice(id: &str, name: &str) -> Value {
        json!({ "voice_id": id, "name": name })
    }

    #[test]
    fn voices_cache_round_trip() {
        let path = temp_path();
        let body = r#"{"voices":[{"voice_id":"abc","name":"Ada"}]}"#;
        let now = "2026-09-03T12:00:00Z";
        assert!(write_cache_at(&path, body, now));
        assert!(!write_cache_at(&path, r#"{"ok":true}"#, now));
        let cache = read_cache_at(&path);
        assert_eq!(cache.get("fetchedAt").and_then(Value::as_str), Some(now));
        assert_eq!(cache.get("catalog").and_then(Value::as_str), Some("v2"));
        let voices = cache.get("voices").and_then(Value::as_array).unwrap();
        assert_eq!(voices.len(), 1);
        assert_eq!(
            voices[0].get("voice_id").and_then(Value::as_str),
            Some("abc")
        );
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn catalog_walk_starts_idle() {
        assert!(!loading());
        refresh("");
        assert!(!loading());
        request_if_stale(&json!({ "speechModel": "sapi" }));
        assert!(!loading());
    }

    #[test]
    fn voices_cache_ttl() {
        let now = "2026-09-03T12:00:00Z";
        let mut cache = Map::new();
        cache.insert("fetchedAt".into(), json!(now));
        cache.insert("catalog".into(), json!("v2"));
        cache.insert("voices".into(), json!([]));
        assert!(cache_fresh(&cache, "2026-09-03T13:00:00Z"));
        assert!(!cache_fresh(&cache, "2026-09-04T13:00:00Z"));
        cache.remove("catalog");
        assert!(!cache_fresh(&cache, "2026-09-03T13:00:00Z"));
        assert!(!cache_fresh(&Map::new(), now));
    }

    #[test]
    fn walk_defaults_then_account_unique() {
        let mut calls = Vec::new();
        let voices = walk_voices(|defaults, token| {
            calls.push((defaults, token.map(str::to_string)));
            if defaults {
                Ok(Page {
                    voices: vec![voice("a", "Ada"), voice("b", "Bea")],
                    next_page_token: None,
                })
            } else {
                Ok(Page {
                    voices: vec![voice("b", "Bea2"), voice("c", "Cyd")],
                    next_page_token: None,
                })
            }
        })
        .unwrap();
        assert_eq!(calls, vec![(true, None), (false, None)]);
        let ids: Vec<_> = voices
            .iter()
            .filter_map(|v| v.get("voice_id")?.as_str())
            .collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(voices[1].get("name").and_then(Value::as_str), Some("Bea"));
    }

    #[test]
    fn walk_pages_and_stops_on_repeated_token() {
        let mut n = 0u32;
        let voices = walk_voices(|defaults, token| {
            n += 1;
            if defaults && token.is_none() {
                Ok(Page {
                    voices: vec![voice("a", "Ada")],
                    next_page_token: Some("t1".into()),
                })
            } else if defaults && token == Some("t1") {
                Ok(Page {
                    voices: vec![voice("b", "Bea")],
                    next_page_token: Some("t1".into()),
                })
            } else {
                Ok(Page {
                    voices: vec![voice("c", "Cyd")],
                    next_page_token: None,
                })
            }
        })
        .unwrap();
        let ids: Vec<_> = voices
            .iter()
            .filter_map(|v| v.get("voice_id")?.as_str())
            .collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(n, 3);
    }

    #[test]
    fn parse_page_reads_voices_and_token() {
        let page = parse_page(r#"{"voices":[{"voice_id":"x"}],"next_page_token":"abc"}"#).unwrap();
        assert_eq!(page.voices.len(), 1);
        assert_eq!(page.next_page_token.as_deref(), Some("abc"));
        let empty = parse_page("not-json").unwrap();
        assert!(empty.voices.is_empty());
        assert!(empty.next_page_token.is_none());
    }
}
