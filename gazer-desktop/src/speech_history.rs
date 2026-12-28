//! Last 50 composed utterances. Metadata in `history.json`; optional WAV/MP3 in `history/`.
//!
//! Matches Qt `SpeechHistory`: newest first, 200 MB cap, hex ids.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

pub const MAX_ITEMS: usize = 50;
pub const MAX_TOTAL_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_CLIP_BYTES: usize = 5 * 1024 * 1024;
const PCM_RATE: u32 = 24_000;

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub phrase: String,
    pub model_id: String,
    pub voice_id: String,
    pub backend: String,
    pub at_iso: String,
}

#[derive(Debug, Clone)]
pub struct SpeechHistory {
    root: PathBuf,
    persist: bool,
    items: Vec<Item>,
    max_bytes: u64,
}

impl SpeechHistory {
    pub fn open(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            persist: true,
            items: Vec::new(),
            max_bytes: MAX_TOTAL_BYTES,
        }
    }

    /// In-memory store for tests. Never reads or writes disk.
    #[must_use]
    pub fn memory() -> Self {
        Self {
            root: PathBuf::new(),
            persist: false,
            items: Vec::new(),
            max_bytes: MAX_TOTAL_BYTES,
        }
    }

    pub fn json_path(&self) -> PathBuf {
        self.root.join("history.json")
    }

    pub fn files_dir(&self) -> PathBuf {
        self.root.join("history")
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    #[cfg(test)]
    pub fn set_max_total_bytes(&mut self, n: u64) {
        self.max_bytes = if n > 0 { n } else { MAX_TOTAL_BYTES };
    }

    #[cfg(test)]
    pub fn find(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn clip_path(&self, id: &str) -> PathBuf {
        if !self.persist {
            return PathBuf::new();
        }
        clip_path_in(&self.files_dir(), id)
    }

    pub fn load(&mut self) -> Result<(), String> {
        if !self.persist {
            return Ok(());
        }
        let _ = fs::create_dir_all(&self.root);
        let _ = fs::create_dir_all(self.files_dir());
        let path = self.json_path();
        if !path.is_file() {
            self.items.clear();
            return Ok(());
        }
        let raw =
            fs::read_to_string(&path).map_err(|_| "Could not read history.json".to_string())?;
        let items = parse_items(&raw)?;
        self.items = items;
        Ok(())
    }

    pub fn save(&self) -> Result<(), String> {
        if !self.persist {
            return Ok(());
        }
        let _ = fs::create_dir_all(&self.root);
        let items: Vec<Value> = self.items.iter().map(item_to_json).collect();
        let doc = json!({
            "format": "gazer-speech-history",
            "version": 1,
            "items": items,
        });
        write_atomic(&self.json_path(), &doc.to_string())
    }

    /// Newest first. Writes `{id}.wav` from heard PCM when this store persists.
    pub fn record(
        &mut self,
        phrase: &str,
        backend: &str,
        model_id: &str,
        voice_id: &str,
        pcm: &[u8],
    ) -> Result<Option<PathBuf>, String> {
        let text = phrase.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let item = Item {
            id: make_id(),
            phrase: phrase.to_string(),
            backend: backend.to_string(),
            model_id: model_id.to_string(),
            voice_id: voice_id.to_string(),
            at_iso: now_iso(),
        };
        let mut copied = None;
        if self.persist && (2..=MAX_CLIP_BYTES).contains(&pcm.len()) {
            let _ = fs::create_dir_all(self.files_dir());
            let dest = self.files_dir().join(format!("{}.wav", item.id));
            let wav = crate::audio_out::wrap_pcm16_mono(pcm, PCM_RATE);
            if fs::write(&dest, wav).is_ok() {
                copied = Some(dest);
            }
        }
        self.items.insert(0, item);
        self.trim_to_cap();
        self.save()?;
        Ok(copied)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if !valid_id(id) {
            return Err("Unknown history item".to_string());
        }
        let Some(index) = self.items.iter().position(|item| item.id == id) else {
            return Err("Unknown history item".to_string());
        };
        let gone = self.items.remove(index);
        delete_clip(&self.files_dir(), &gone.id);
        self.save()
    }

    pub fn clear(&mut self) -> Result<(), String> {
        let gone = std::mem::take(&mut self.items);
        for item in gone {
            delete_clip(&self.files_dir(), &item.id);
        }
        self.save()
    }

    #[cfg(test)]
    pub fn make_room(&mut self, extra_bytes: u64) {
        let extra = extra_bytes;
        while !self.items.is_empty() && self.used_bytes().saturating_add(extra) > self.max_bytes {
            if let Some(last) = self.items.pop() {
                delete_clip(&self.files_dir(), &last.id);
            }
        }
        let _ = self.save();
    }

    pub fn used_bytes(&self) -> u64 {
        if !self.persist {
            return 0;
        }
        let mut n = 0u64;
        for dir in [self.files_dir(), self.root.join("clips")] {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        n = n.saturating_add(meta.len());
                    }
                }
            }
        }
        n
    }

    fn trim_to_cap(&mut self) {
        while self.items.len() > MAX_ITEMS {
            if let Some(last) = self.items.pop() {
                delete_clip(&self.files_dir(), &last.id);
            }
        }
        while self.used_bytes() > self.max_bytes && !self.items.is_empty() {
            if let Some(last) = self.items.pop() {
                delete_clip(&self.files_dir(), &last.id);
            }
        }
    }
}

fn parse_items(raw: &str) -> Result<Vec<Item>, String> {
    let doc: Value = serde_json::from_str(raw).map_err(|_| "Invalid history.json".to_string())?;
    if !doc.is_object() {
        return Err("Invalid history.json".to_string());
    }
    let Some(arr) = doc.get("items").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut items = Vec::new();
    for row in arr {
        let Some(obj) = row.as_object() else {
            continue;
        };
        let item = item_from_json(obj);
        if item.id.is_empty() || !valid_id(&item.id) || item.phrase.trim().is_empty() {
            continue;
        }
        items.push(item);
        if items.len() >= MAX_ITEMS {
            break;
        }
    }
    Ok(items)
}

/// Hex id, 8–32 characters, matching Qt `SpeechHistory::validId`.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    let n = id.len();
    (8..=32).contains(&n) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[must_use]
pub fn make_id() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = ID_SEQ.fetch_add(1, Ordering::Relaxed) as u128;
    let pid = u128::from(std::process::id());
    let mixed = t ^ (n << 64) ^ pid;
    format!("{mixed:032x}")
}

#[must_use]
pub fn clip_path_in(files_dir: &Path, id: &str) -> PathBuf {
    if !valid_id(id) {
        return PathBuf::new();
    }
    let wav = files_dir.join(format!("{id}.wav"));
    if wav.is_file() {
        return wav;
    }
    files_dir.join(format!("{id}.mp3"))
}

/// Display time: local `h:mm AM/PM` on the same local date, otherwise `MMM d`.
#[must_use]
pub fn format_when(at_iso: &str) -> String {
    format_when_at(at_iso, unix_now())
}

fn format_when_at(at_iso: &str, now_unix: u64) -> String {
    let Some(at_unix) = unix_from_iso(at_iso) else {
        return at_iso.to_string();
    };
    let (y, m, d, h, min, _) = local_civil_from_unix(at_unix);
    let (ny, nm, nd, _, _, _) = local_civil_from_unix(now_unix);
    if y == ny && m == nm && d == nd {
        return format_clock(h, min);
    }
    format!("{} {d}", MONTHS[(m.clamp(1, 12) - 1) as usize])
}

#[must_use]
pub fn now_iso() -> String {
    iso_from_unix(unix_now())
}

/// Unix seconds from an ISO-8601 UTC timestamp (`…Z` or offset stripped).
#[must_use]
pub fn unix_from_iso(raw: &str) -> Option<u64> {
    let (y, m, d, h, min, sec) = parse_iso(raw)?;
    let days = days_from_civil(y, m, d)?;
    let days = u64::try_from(days).ok()?;
    Some(days * 86_400 + u64::from(h) * 3_600 + u64::from(min) * 60 + u64::from(sec))
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn iso_from_unix(secs: u64) -> String {
    let (y, m, d, h, min, s) = civil_from_unix(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
}

fn parse_iso(raw: &str) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let s = raw.trim();
    let core = s.strip_suffix('Z').unwrap_or(s);
    let (date, time) = core.split_once('T')?;
    let mut dparts = date.split('-');
    let y: i32 = dparts.next()?.parse().ok()?;
    let m: u32 = dparts.next()?.parse().ok()?;
    let d: u32 = dparts.next()?.parse().ok()?;
    let time = time.split(['+', '-']).next().unwrap_or(time);
    let mut tparts = time.split(':');
    let h: u32 = tparts.next()?.parse().ok()?;
    let min: u32 = tparts.next()?.parse().ok()?;
    let sec_raw = tparts.next().unwrap_or("0");
    let sec: u32 = sec_raw
        .split(['.', ','])
        .next()
        .unwrap_or("0")
        .parse()
        .ok()?;
    Some((y, m, d, h, min, sec))
}

fn format_clock(hour: u32, min: u32) -> String {
    let (h12, ap) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!("{h12}:{min:02} {ap}")
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn civil_from_unix(secs: u64) -> (i32, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i32;
    let rem = (secs % 86_400) as u32;
    let (y, m, d) = civil_from_days(days);
    let h = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let s = rem % 60;
    (y, m, d, h, min, s)
}

fn local_civil_from_unix(secs: u64) -> (i32, u32, u32, u32, u32, u32) {
    #[cfg(windows)]
    {
        if let Some(local) = windows_local_civil(secs) {
            return local;
        }
    }
    civil_from_unix(secs)
}

#[cfg(windows)]
fn windows_local_civil(secs: u64) -> Option<(i32, u32, u32, u32, u32, u32)> {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

    let (y, m, d, h, min, s) = civil_from_unix(secs);
    let utc = SYSTEMTIME {
        wYear: y as u16,
        wMonth: m as u16,
        wDayOfWeek: 0,
        wDay: d as u16,
        wHour: h as u16,
        wMinute: min as u16,
        wSecond: s as u16,
        wMilliseconds: 0,
    };
    let mut local = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut local) }.ok()?;
    Some((
        i32::from(local.wYear),
        u32::from(local.wMonth),
        u32::from(local.wDay),
        u32::from(local.wHour),
        u32::from(local.wMinute),
        u32::from(local.wSecond),
    ))
}

/// Howard Hinnant's civil-from-days, Unix epoch day 0 = 1970-01-01.
fn civil_from_days(z: i32) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i32 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

fn days_from_civil(y: i32, m: u32, d: u32) -> Option<i32> {
    if !(1..=12).contains(&m) || d == 0 || d > 31 {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe as i32 - 719_468)
}

fn item_from_json(o: &serde_json::Map<String, Value>) -> Item {
    let get = |key: &str| o.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    Item {
        id: get("id").trim().to_string(),
        phrase: get("phrase"),
        model_id: get("modelId"),
        voice_id: get("voiceId"),
        backend: get("backend"),
        at_iso: get("at"),
    }
}

fn item_to_json(item: &Item) -> Value {
    json!({
        "id": item.id,
        "phrase": item.phrase,
        "modelId": item.model_id,
        "voiceId": item.voice_id,
        "backend": item.backend,
        "at": item.at_iso,
    })
}

fn delete_clip(files_dir: &Path, id: &str) {
    if !valid_id(id) {
        return;
    }
    let _ = fs::remove_file(files_dir.join(format!("{id}.wav")));
    let _ = fs::remove_file(files_dir.join(format!("{id}.mp3")));
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    fs::write(&tmp, text).map_err(|err| err.to_string())?;
    let _ = fs::remove_file(path);
    fs::rename(&tmp, path).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        err.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_root() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gazer-hist-{}-{}",
            std::process::id(),
            TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_is_empty() {
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        assert!(h.items().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn record_prepends_and_caps() {
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        h.record("one", "sapi", "", "", &[]).unwrap();
        h.record("two", "sapi", "", "", &[]).unwrap();
        assert_eq!(h.items().len(), 2);
        assert_eq!(h.items()[0].phrase, "two");
        for i in 0..MAX_ITEMS + 5 {
            h.record(&format!("p{i}"), "sapi", "", "", &[]).unwrap();
        }
        assert_eq!(h.items().len(), MAX_ITEMS);
        assert_eq!(h.items()[0].phrase, format!("p{}", MAX_ITEMS + 4));
        let mut b = SpeechHistory::open(&root);
        b.load().unwrap();
        assert_eq!(b.items().len(), MAX_ITEMS);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn writes_wav_from_pcm_and_rejects_bad_id() {
        assert!(!valid_id("../x"));
        assert!(valid_id("deadbeef"));
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        let copied = h
            .record("hi", "eleven", "eleven_v4", "abc", &[b'W'; 32])
            .unwrap();
        assert_eq!(h.items().len(), 1);
        let dest = h.clip_path(&h.items()[0].id);
        assert!(dest.is_file());
        assert_eq!(copied.as_ref(), Some(&dest));
        assert_eq!(dest.extension().and_then(|e| e.to_str()), Some("wav"));
        let header = fs::read(&dest).unwrap();
        assert_eq!(&header[..4], b"RIFF");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn record_two_clips_keep_both() {
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        h.record("one", "eleven", "", "", &[b'A'; 32]).unwrap();
        h.record("two", "eleven", "", "", &[b'B'; 32]).unwrap();
        assert_eq!(h.items().len(), 2);
        assert!(h.clip_path(&h.items()[0].id).is_file());
        assert!(h.clip_path(&h.items()[1].id).is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn make_room_evicts_oldest() {
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        h.set_max_total_bytes(300);
        let pcm = vec![b'M'; 80];
        h.record("old", "eleven", "", "", &pcm).unwrap();
        h.record("new", "eleven", "", "", &pcm).unwrap();
        assert_eq!(h.items().len(), 2);
        let old_id = h.items().last().unwrap().id.clone();
        h.make_room(80);
        assert_eq!(h.items().len(), 1);
        assert_eq!(h.items()[0].phrase, "new");
        assert!(!h.clip_path(&old_id).is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_drops_row_and_clip() {
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        h.record("keep", "eleven", "", "", &[b'M'; 32]).unwrap();
        h.record("drop", "eleven", "", "", &[b'M'; 32]).unwrap();
        assert_eq!(h.items().len(), 2);
        let drop_id = h.items()[0].id.clone();
        let keep_id = h.items()[1].id.clone();
        let drop_path = h.clip_path(&drop_id);
        assert!(drop_path.is_file());
        assert!(h.remove("../x").is_err());
        assert!(h.find(&drop_id).is_some());
        h.remove(&drop_id).unwrap();
        assert!(h.find(&drop_id).is_none());
        assert_eq!(h.items().len(), 1);
        assert_eq!(h.items()[0].id, keep_id);
        assert!(!drop_path.is_file());
        assert!(h.clip_path(&keep_id).is_file());
        let mut b = SpeechHistory::open(&root);
        b.load().unwrap();
        assert_eq!(b.items().len(), 1);
        assert_eq!(b.items()[0].id, keep_id);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_json_keeps_items() {
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        h.record("keep", "sapi", "", "", &[]).unwrap();
        fs::write(h.json_path(), "{not-json").unwrap();
        assert!(h.load().is_err());
        assert_eq!(h.items()[0].phrase, "keep");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unix_epoch_formats() {
        assert_eq!(iso_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_unix(1_788_436_800), "2026-09-03T12:00:00Z");
        assert_eq!(unix_from_iso("2026-09-03T12:00:00Z"), Some(1_788_436_800));
        let (_y, m, d, h, min, _) = local_civil_from_unix(1_788_436_800);
        assert_eq!(
            format_when_at("2026-09-03T12:00:00Z", 1_788_436_800),
            format_clock(h, min)
        );
        let later = 1_788_523_200;
        assert_eq!(
            format_when_at("2026-09-03T12:00:00Z", later),
            format!("{} {d}", MONTHS[(m.clamp(1, 12) - 1) as usize])
        );
        assert!(format_when(&now_iso()).contains(':'));
    }

    #[test]
    fn empty_phrase_is_noop() {
        let root = temp_root();
        let mut h = SpeechHistory::open(&root);
        h.load().unwrap();
        assert!(h.record("  ", "sapi", "", "", &[]).unwrap().is_none());
        assert!(h.items().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn memory_store_skips_disk() {
        let mut h = SpeechHistory::memory();
        h.record("one", "sapi", "", "", &[b'X'; 32]).unwrap();
        assert_eq!(h.items()[0].phrase, "one");
        assert!(!h.clip_path(&h.items()[0].id).is_file());
        assert!(!h.json_path().is_file());
    }
}
