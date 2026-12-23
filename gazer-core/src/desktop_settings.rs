//! Gaze, dwell, head-pose, and speech-extra keys in `settings.json`.
//!
//! Defaults, JSON names, and clamps match `AppSettings`. Missing keys keep the
//! values already in memory. A value of the wrong JSON type does too, matching
//! `QJsonValue` `toBool` / `toInt` / `toString`. A patch leaves every other key
//! in place. A missing file is created, including parent directories.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Map, Value};

use crate::head_pose::HeadConfig;
use crate::speak_settings::{patch_speak_settings, SpeakSettings};

/// Written by the Qt app. Older files migrate up to this.
pub const SETTINGS_SCHEMA_VERSION: i32 = 2;
const MAX_DWELL_STEPS: usize = 12;
const MAX_FAVORITE_VOICES: usize = 24;

/// Factory standard dwell steps, matching `AppSettings::defaultDwellSequence`.
pub fn default_dwell_sequence() -> Vec<i32> {
    vec![800, 700, 600, 500, 400, 200]
}

/// Factory rapid dwell steps, matching `AppSettings::defaultRapidDwellSequence`.
pub fn default_rapid_dwell_sequence() -> Vec<i32> {
    vec![400, 600, 400, 300, 200, 100]
}

/// Desktop keys the egui settings form edits, besides Speak and speech playback.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopSettings {
    pub tracker_pref: i32,
    pub dwell_grace_ms: i32,
    pub scan_grace_ms: i32,
    pub dwell_sequence: Vec<i32>,
    pub rapid_dwell_sequence: Vec<i32>,
    pub mouse_move_dwell_ms: i32,
    pub mag_pick_dwell_ms: i32,
    pub key_gravity_size: i32,
    pub key_gravity_duration: i32,
    pub start_docked: bool,
    pub auto_collapse_main: bool,
    pub layout_auto_close: bool,
    pub layout_auto_close_idle_ms: i32,
    pub layout_auto_close_fade_ms: i32,
    pub speech_output_id: String,
    pub speech_output_name: String,
    pub speech_lang_filter: String,
    pub eleven_favorite_voice_ids: Vec<String>,
    pub head: HeadConfig,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            tracker_pref: 0,
            dwell_grace_ms: 200,
            scan_grace_ms: 100,
            dwell_sequence: default_dwell_sequence(),
            rapid_dwell_sequence: default_rapid_dwell_sequence(),
            mouse_move_dwell_ms: 800,
            mag_pick_dwell_ms: 600,
            key_gravity_size: 3,
            key_gravity_duration: 3,
            start_docked: false,
            auto_collapse_main: true,
            layout_auto_close: true,
            layout_auto_close_idle_ms: 10_000,
            layout_auto_close_fade_ms: 3_000,
            speech_output_id: String::new(),
            speech_output_name: String::new(),
            speech_lang_filter: String::new(),
            eleven_favorite_voice_ids: Vec::new(),
            head: HeadConfig::default(),
        }
    }
}

impl DesktopSettings {
    /// Clamp every field the same way `AppSettings::clamp` does.
    #[must_use]
    pub fn clamped(mut self) -> Self {
        clamp_sequence(&mut self.dwell_sequence, &default_dwell_sequence());
        clamp_sequence(
            &mut self.rapid_dwell_sequence,
            &default_rapid_dwell_sequence(),
        );
        self.dwell_grace_ms = self.dwell_grace_ms.clamp(0, 800);
        self.scan_grace_ms = self.scan_grace_ms.clamp(0, 2000);
        self.key_gravity_size = self.key_gravity_size.clamp(0, 5);
        self.key_gravity_duration = self.key_gravity_duration.clamp(0, 5);
        self.mouse_move_dwell_ms = self.mouse_move_dwell_ms.clamp(200, 2500);
        self.mag_pick_dwell_ms = self.mag_pick_dwell_ms.clamp(200, 2500);
        self.layout_auto_close_idle_ms = self.layout_auto_close_idle_ms.clamp(500, 120_000);
        self.layout_auto_close_fade_ms = self.layout_auto_close_fade_ms.clamp(50, 60_000);
        self.tracker_pref = self.tracker_pref.clamp(0, 1);
        self.speech_lang_filter = self.speech_lang_filter.trim().to_ascii_lowercase();
        if self.speech_lang_filter == "all" {
            self.speech_lang_filter.clear();
        }
        self.speech_output_id = self.speech_output_id.trim().to_owned();
        self.speech_output_name = self.speech_output_name.trim().to_owned();
        if self.speech_output_id.is_empty() || self.speech_output_id.len() > 512 {
            self.speech_output_id.clear();
            self.speech_output_name.clear();
        } else if self.speech_output_name.len() > 160 {
            self.speech_output_name.truncate(160);
        }
        self.eleven_favorite_voice_ids =
            clamp_list(&self.eleven_favorite_voice_ids, MAX_FAVORITE_VOICES);
        if self.head.maps.len() > 12 {
            self.head.maps.truncate(12);
        }
        self
    }
}

/// Read the desktop keys from a settings document onto `current`.
#[must_use]
pub fn apply_desktop_settings(current: &DesktopSettings, document: &str) -> DesktopSettings {
    match serde_json::from_str::<Value>(document) {
        Ok(Value::Object(object)) => read_desktop_keys(current, &object).clamped(),
        _ => current.clone().clamped(),
    }
}

/// Desktop keys from a document, starting from the factory defaults.
pub fn desktop_settings_from_json(document: &str) -> Result<DesktopSettings, String> {
    let value: Value = serde_json::from_str(document).map_err(|err| err.to_string())?;
    let Value::Object(object) = value else {
        return Err("Settings JSON root must be an object".to_owned());
    };
    Ok(read_desktop_keys(&DesktopSettings::default(), &object).clamped())
}

fn read_desktop_keys(current: &DesktopSettings, object: &Map<String, Value>) -> DesktopSettings {
    let mut next = current.clone();
    if object.contains_key("dwellSequence") {
        next.dwell_sequence = load_seq(object.get("dwellSequence"));
    }
    if object.contains_key("rapidDwellSequence") {
        next.rapid_dwell_sequence = load_seq(object.get("rapidDwellSequence"));
    }
    next.scan_grace_ms = json_int(object.get("scanGraceMs"), next.scan_grace_ms);
    let has_key_size = object.contains_key("keyGravitySize");
    let has_key_duration = object.contains_key("keyGravityDuration");
    if has_key_size {
        next.key_gravity_size = json_int(object.get("keyGravitySize"), next.key_gravity_size);
    }
    if has_key_duration {
        next.key_gravity_duration =
            json_int(object.get("keyGravityDuration"), next.key_gravity_duration);
    }
    if (!has_key_size || !has_key_duration) && object.contains_key("keyGravity") {
        if let Some(Value::Number(_)) = object.get("keyGravity") {
            let level = key_gravity_level_from_legacy(json_int(object.get("keyGravity"), 0));
            if !has_key_size {
                next.key_gravity_size = level;
            }
            if !has_key_duration {
                next.key_gravity_duration = level;
            }
        }
    }
    next.dwell_grace_ms = json_int(object.get("dwellGraceMs"), next.dwell_grace_ms);
    next.mouse_move_dwell_ms = json_int(object.get("mouseMoveDwellMs"), next.mouse_move_dwell_ms);
    next.mag_pick_dwell_ms = json_int(object.get("magPickDwellMs"), next.mag_pick_dwell_ms);
    next.auto_collapse_main = json_bool(object.get("autoCollapseMain"), next.auto_collapse_main);
    next.start_docked = json_bool(object.get("startDocked"), next.start_docked);
    next.layout_auto_close = json_bool(object.get("layoutAutoClose"), next.layout_auto_close);
    next.layout_auto_close_idle_ms = json_int(
        object.get("layoutAutoCloseIdleMs"),
        next.layout_auto_close_idle_ms,
    );
    next.layout_auto_close_fade_ms = json_int(
        object.get("layoutAutoCloseFadeMs"),
        next.layout_auto_close_fade_ms,
    );
    next.tracker_pref = json_int(object.get("trackerPref"), next.tracker_pref);
    next.speech_output_id = json_string(object.get("speechOutputId"), &next.speech_output_id);
    next.speech_output_name = json_string(object.get("speechOutputName"), &next.speech_output_name);
    next.speech_lang_filter = json_string(object.get("speechLangFilter"), &next.speech_lang_filter);
    if object.contains_key("elevenFavoriteVoiceIds") {
        next.eleven_favorite_voice_ids = json_strings(object.get("elevenFavoriteVoiceIds"));
    }
    next.head = next.head.apply_object(object);
    next
}

/// Write the desktop keys into `document` and leave every other key in place.
pub fn patch_desktop_settings(
    document: &str,
    settings: &DesktopSettings,
) -> Result<String, String> {
    let mut value: Value = serde_json::from_str(document).map_err(|err| err.to_string())?;
    let Some(object) = value.as_object_mut() else {
        return Err("Settings JSON root must be an object".to_owned());
    };
    write_desktop_keys(object, &settings.clone().clamped());
    serde_json::to_string_pretty(&value).map_err(|err| err.to_string())
}

fn write_desktop_keys(object: &mut Map<String, Value>, settings: &DesktopSettings) {
    let schema = json_int(object.get("schemaVersion"), 0);
    if schema <= SETTINGS_SCHEMA_VERSION {
        object.insert(
            "schemaVersion".to_owned(),
            Value::from(SETTINGS_SCHEMA_VERSION),
        );
    }
    object.insert(
        "dwellSequence".to_owned(),
        int_array(&settings.dwell_sequence),
    );
    object.insert(
        "rapidDwellSequence".to_owned(),
        int_array(&settings.rapid_dwell_sequence),
    );
    object.insert(
        "scanGraceMs".to_owned(),
        Value::from(settings.scan_grace_ms),
    );
    object.insert(
        "keyGravitySize".to_owned(),
        Value::from(settings.key_gravity_size),
    );
    object.insert(
        "keyGravityDuration".to_owned(),
        Value::from(settings.key_gravity_duration),
    );
    object.insert(
        "dwellGraceMs".to_owned(),
        Value::from(settings.dwell_grace_ms),
    );
    object.insert(
        "mouseMoveDwellMs".to_owned(),
        Value::from(settings.mouse_move_dwell_ms),
    );
    object.insert(
        "magPickDwellMs".to_owned(),
        Value::from(settings.mag_pick_dwell_ms),
    );
    object.insert(
        "autoCollapseMain".to_owned(),
        Value::Bool(settings.auto_collapse_main),
    );
    object.insert("startDocked".to_owned(), Value::Bool(settings.start_docked));
    object.insert(
        "layoutAutoClose".to_owned(),
        Value::Bool(settings.layout_auto_close),
    );
    object.insert(
        "layoutAutoCloseIdleMs".to_owned(),
        Value::from(settings.layout_auto_close_idle_ms),
    );
    object.insert(
        "layoutAutoCloseFadeMs".to_owned(),
        Value::from(settings.layout_auto_close_fade_ms),
    );
    object.insert("trackerPref".to_owned(), Value::from(settings.tracker_pref));
    object.insert(
        "speechOutputId".to_owned(),
        Value::String(settings.speech_output_id.clone()),
    );
    object.insert(
        "speechOutputName".to_owned(),
        Value::String(settings.speech_output_name.clone()),
    );
    object.insert(
        "speechLangFilter".to_owned(),
        Value::String(settings.speech_lang_filter.clone()),
    );
    object.insert(
        "elevenFavoriteVoiceIds".to_owned(),
        Value::Array(
            settings
                .eleven_favorite_voice_ids
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    settings.head.write_into(object);
}

/// Speak keys plus the desktop keys, starting from `{}` when `document` is empty.
pub fn patch_core_settings(
    document: &str,
    speak: &SpeakSettings,
    desktop: &DesktopSettings,
) -> Result<String, String> {
    let document = if document.trim().is_empty() {
        "{}"
    } else {
        document
    };
    let patched = patch_speak_settings(document, speak)?;
    patch_desktop_settings(&patched, desktop)
}

/// Read `path`, or `None` when the file is missing.
pub fn read_settings_file(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

/// Write `document` to `path`, creating parent directories when needed.
pub fn write_settings_file(path: &Path, document: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
    }
    fs::write(path, document).map_err(|err| err.to_string())
}

/// Patch Speak and desktop keys into `path`, creating the file when it is missing.
pub fn save_core_settings_file(
    path: &Path,
    speak: &SpeakSettings,
    desktop: &DesktopSettings,
) -> Result<(), String> {
    let existing = read_settings_file(path)?.unwrap_or_default();
    let patched = patch_core_settings(&existing, speak, desktop)?;
    write_settings_file(path, &patched)
}

fn load_seq(value: Option<&Value>) -> Vec<i32> {
    let mut out = Vec::new();
    match value {
        Some(Value::Array(items)) => {
            for item in items {
                let Some(ms) = json_seq_item(item) else {
                    continue;
                };
                if (0..=10_000).contains(&ms) {
                    out.push(ms);
                }
            }
        }
        Some(Value::String(text)) => out = parse_dwell_sequence(text),
        Some(Value::Number(_)) => {
            let ms = json_int(value, -1);
            if (0..=10_000).contains(&ms) {
                out.push(ms);
            }
        }
        _ => {}
    }
    if out.len() > MAX_DWELL_STEPS {
        out.truncate(MAX_DWELL_STEPS);
    }
    out
}

fn json_seq_item(value: &Value) -> Option<i32> {
    match value {
        Value::Number(_) => Some(json_int(Some(value), -1)),
        // `QJsonValue::toInt` on a string returns the default, so a string step is skipped.
        Value::String(_) => None,
        _ => None,
    }
}

fn parse_dwell_sequence(text: &str) -> Vec<i32> {
    let mut out = Vec::new();
    for part in text.split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace()) {
        if part.is_empty() {
            continue;
        }
        let Ok(ms) = part.parse::<i32>() else {
            return Vec::new();
        };
        if !(0..=10_000).contains(&ms) {
            return Vec::new();
        }
        out.push(ms);
    }
    out
}

fn clamp_sequence(seq: &mut Vec<i32>, fallback: &[i32]) {
    if seq.is_empty() {
        *seq = fallback.to_vec();
    }
    if seq.len() > MAX_DWELL_STEPS {
        seq.truncate(MAX_DWELL_STEPS);
    }
    for ms in seq {
        *ms = (*ms).clamp(0, 10_000);
    }
}

fn key_gravity_level_from_legacy(strength: i32) -> i32 {
    if strength <= 0 {
        0
    } else if strength >= 100 {
        5
    } else {
        (strength + 10) / 20
    }
}

fn clamp_list(list: &[String], max: usize) -> Vec<String> {
    let mut out = Vec::new();
    for item in list {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push(trimmed.to_owned());
        if out.len() >= max {
            break;
        }
    }
    out
}

fn int_array(values: &[i32]) -> Value {
    Value::Array(values.iter().copied().map(Value::from).collect())
}

fn json_bool(value: Option<&Value>, current: bool) -> bool {
    match value {
        Some(Value::Bool(bit)) => *bit,
        _ => current,
    }
}

fn json_int(value: Option<&Value>, current: i32) -> i32 {
    let Some(Value::Number(number)) = value else {
        return current;
    };
    let Some(parsed) = number.as_f64() else {
        return current;
    };
    if !parsed.is_finite() || parsed < f64::from(i32::MIN) || parsed > f64::from(i32::MAX) {
        return current;
    }
    parsed as i32
}

fn json_string(value: Option<&Value>, current: &str) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        _ => current.to_owned(),
    }
}

fn json_strings(value: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        apply_desktop_settings, default_dwell_sequence, desktop_settings_from_json,
        patch_core_settings, patch_desktop_settings, save_core_settings_file, DesktopSettings,
        SETTINGS_SCHEMA_VERSION,
    };
    use crate::SpeakSettings;
    use serde_json::Value;
    use std::fs;

    #[test]
    fn defaults_match_the_qt_factory() {
        let settings = DesktopSettings::default();
        assert_eq!(settings.dwell_sequence, default_dwell_sequence());
        assert_eq!(settings.scan_grace_ms, 100);
        assert_eq!(settings.dwell_grace_ms, 200);
        assert_eq!(settings.mouse_move_dwell_ms, 800);
        assert_eq!(settings.mag_pick_dwell_ms, 600);
        assert_eq!(settings.key_gravity_size, 3);
        assert!(settings.auto_collapse_main);
        assert!(!settings.start_docked);
        assert!(settings.layout_auto_close);
        assert_eq!(settings.layout_auto_close_idle_ms, 10_000);
        assert_eq!(settings.tracker_pref, 0);
        assert!(!settings.head.enabled);
    }

    #[test]
    fn missing_keys_keep_current_and_wrong_types_do_too() {
        let current = DesktopSettings {
            scan_grace_ms: 240,
            tracker_pref: 1,
            start_docked: true,
            ..DesktopSettings::default()
        };
        let next = apply_desktop_settings(&current, r#"{"scanGraceMs":"nope","trackerPref":true}"#);
        assert_eq!(next.scan_grace_ms, 240);
        assert_eq!(next.tracker_pref, 1);
        assert!(next.start_docked);
    }

    #[test]
    fn out_of_range_values_clamp_and_empty_sequences_reset() {
        let next = desktop_settings_from_json(
            r#"{"dwellSequence":[],"scanGraceMs":9000,"dwellGraceMs":-4,"mouseMoveDwellMs":10,"magPickDwellMs":9000,"keyGravitySize":9,"trackerPref":4,"layoutAutoCloseIdleMs":10,"layoutAutoCloseFadeMs":1,"speechLangFilter":" ALL ","speechOutputId":"","elevenFavoriteVoiceIds":[" a ","","b"]}"#,
        )
        .expect("object");
        assert_eq!(next.dwell_sequence, default_dwell_sequence());
        assert_eq!(next.scan_grace_ms, 2000);
        assert_eq!(next.dwell_grace_ms, 0);
        assert_eq!(next.mouse_move_dwell_ms, 200);
        assert_eq!(next.mag_pick_dwell_ms, 2500);
        assert_eq!(next.key_gravity_size, 5);
        assert_eq!(next.tracker_pref, 1);
        assert_eq!(next.layout_auto_close_idle_ms, 500);
        assert_eq!(next.layout_auto_close_fade_ms, 50);
        assert!(next.speech_lang_filter.is_empty());
        assert_eq!(next.eleven_favorite_voice_ids, ["a", "b"]);
    }

    #[test]
    fn a_legacy_key_gravity_fills_missing_size_and_duration() {
        let next = desktop_settings_from_json(r#"{"keyGravity":55}"#).expect("object");
        assert_eq!(next.key_gravity_size, 3);
        assert_eq!(next.key_gravity_duration, 3);
    }

    #[test]
    fn a_patch_updates_desktop_keys_and_leaves_the_rest() {
        let mut settings = DesktopSettings {
            scan_grace_ms: 180,
            tracker_pref: 1,
            speech_output_id: "dev".to_owned(),
            speech_output_name: "Speakers".to_owned(),
            eleven_favorite_voice_ids: vec!["voice-1".to_owned()],
            ..DesktopSettings::default()
        };
        settings.head.enabled = true;
        let patched =
            patch_desktop_settings(r#"{"hoverCustom":true,"scanGraceMs":100}"#, &settings)
                .expect("patch");
        let value: Value = serde_json::from_str(&patched).expect("json");
        assert_eq!(value["hoverCustom"], true);
        assert_eq!(value["scanGraceMs"], 180);
        assert_eq!(value["trackerPref"], 1);
        assert_eq!(value["schemaVersion"], SETTINGS_SCHEMA_VERSION);
        assert_eq!(value["speechOutputId"], "dev");
        assert_eq!(value["elevenFavoriteVoiceIds"][0], "voice-1");
        assert_eq!(value["headPoseEnabled"], true);
        let round = desktop_settings_from_json(&patched).expect("round");
        assert_eq!(round.scan_grace_ms, 180);
        assert_eq!(round.tracker_pref, 1);
        assert!(round.head.enabled);
    }

    #[test]
    fn a_missing_file_is_created_with_parent_directories() {
        let dir =
            std::env::temp_dir().join(format!("gazer-core-settings-{}-create", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("Gazer").join("settings.json");
        save_core_settings_file(
            &path,
            &SpeakSettings::default(),
            &DesktopSettings::default(),
        )
        .expect("create");
        let text = fs::read_to_string(&path).expect("read");
        let loaded = desktop_settings_from_json(&text).expect("parse");
        assert_eq!(loaded.scan_grace_ms, 100);
        let value: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(value["schemaVersion"], SETTINGS_SCHEMA_VERSION);
        assert_eq!(value["harperDialect"], "American");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_an_existing_file_keeps_unknown_keys() {
        let dir =
            std::env::temp_dir().join(format!("gazer-core-settings-{}-patch", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp");
        let path = dir.join("settings.json");
        fs::write(&path, r#"{"hoverCustom":true,"scanGraceMs":100}"#).expect("write");
        let desktop = DesktopSettings {
            scan_grace_ms: 160,
            ..DesktopSettings::default()
        };
        save_core_settings_file(&path, &SpeakSettings::default(), &desktop).expect("save");
        let text = fs::read_to_string(&path).expect("read");
        let value: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(value["hoverCustom"], true);
        assert_eq!(value["scanGraceMs"], 160);
        let again = patch_core_settings(&text, &SpeakSettings::default(), &desktop).expect("again");
        assert!(again.contains("hoverCustom"));
        let _ = fs::remove_dir_all(&dir);
    }
}
