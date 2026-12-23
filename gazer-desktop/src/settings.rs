//! Settings keys in the Qt settings file.
//!
//! The path matches `AppSettings::defaultFilePath`: `%AppData%\Gazer\settings.json`.
//! Save patches known keys and creates the file, including parent directories,
//! when it is missing. Unknown keys stay in place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use eframe::egui;
use gazer_core::{
    canonical_harper_dialect, default_dwell_sequence, default_rapid_dwell_sequence,
    desktop_settings_from_json, normalize_harper_dictionary, normalize_harper_replacements,
    patch_core_settings, read_settings_file, speak_settings_from_json, write_settings_file,
    DesktopSettings, HarperReplacement, HeadConfig, SpeakSettings, HARPER_DIALECTS,
};
use serde_json::Value;

use crate::tts::{self, SpeechConfig};

/// Where the settings came from. The settings are always usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeakFile {
    Loaded,
    Missing,
    Unreadable,
}

pub(crate) struct SpeakLoad {
    pub settings: SpeakSettings,
    pub desktop: DesktopSettings,
    pub file: SpeakFile,
}

/// `%AppData%\Gazer\settings.json` when `appdata` is the roaming AppData folder.
pub(crate) fn settings_path_in(appdata: &Path) -> PathBuf {
    appdata.join("Gazer").join("settings.json")
}

/// Speak and desktop keys from the roaming settings file, or the Qt defaults.
pub(crate) fn load_speak_settings() -> SpeakLoad {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return fallback(SpeakFile::Missing);
    };
    load_from_path(&settings_path_in(Path::new(&appdata)))
}

pub(crate) fn load_from_path(path: &Path) -> SpeakLoad {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return fallback(SpeakFile::Missing),
        Err(_) => return fallback(SpeakFile::Unreadable),
    };
    match (
        speak_settings_from_json(&text),
        desktop_settings_from_json(&text),
    ) {
        (Ok(settings), Ok(desktop)) => SpeakLoad {
            settings,
            desktop,
            file: SpeakFile::Loaded,
        },
        _ => fallback(SpeakFile::Unreadable),
    }
}

/// Roaming `settings.json`, when AppData is set.
pub(crate) fn settings_file() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(settings_path_in(Path::new(&appdata)))
}

/// Text buffers for the dictionary and the abbreviation list.
pub(crate) struct SpeakDraft {
    pub dictionary: String,
    pub replacements: String,
}

impl SpeakDraft {
    pub(crate) fn from_settings(settings: &SpeakSettings) -> Self {
        Self {
            dictionary: settings.dictionary.join("\n"),
            replacements: settings
                .replacements
                .iter()
                .map(|rule| format!("{} -> {}", rule.from, rule.to))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}

/// Text buffers for dwell sequences and favorite voice ids.
pub(crate) struct DesktopDraft {
    pub dwell: String,
    pub rapid: String,
    pub favorites: String,
}

impl DesktopDraft {
    pub(crate) fn from_settings(settings: &DesktopSettings) -> Self {
        Self {
            dwell: join_ints(&settings.dwell_sequence),
            rapid: join_ints(&settings.rapid_dwell_sequence),
            favorites: settings.eleven_favorite_voice_ids.join("\n"),
        }
    }
}

/// Draw the Speak keys. Returns true when the dialect or dictionary changed.
pub(crate) fn speak_form(
    ui: &mut egui::Ui,
    settings: &mut SpeakSettings,
    draft: &mut SpeakDraft,
) -> bool {
    let mut worker = false;
    ui.heading("Speak settings");
    ui.checkbox(&mut settings.compose_predictions, "Word predictions");
    ui.checkbox(&mut settings.harper_enabled, "Grammar checker");
    let mut dialect = settings.dialect.clone();
    let picked = egui::ComboBox::from_id_salt("speak-dialect")
        .selected_text(&dialect)
        .show_ui(ui, |ui| {
            let mut changed = false;
            for name in HARPER_DIALECTS {
                if ui
                    .selectable_value(&mut dialect, (*name).to_string(), name)
                    .changed()
                {
                    changed = true;
                }
            }
            changed
        })
        .inner
        .unwrap_or(false);
    if picked {
        settings.dialect = canonical_harper_dialect(&dialect).to_string();
        worker = true;
    }
    ui.checkbox(&mut settings.spelling, "Spelling");
    ui.checkbox(&mut settings.grammar, "Grammar");
    ui.checkbox(&mut settings.capitalization, "Capitalization");
    ui.checkbox(&mut settings.punctuation, "Punctuation");
    ui.checkbox(&mut settings.style, "Style");
    ui.label("Dictionary, one word per line");
    if ui
        .add(
            egui::TextEdit::multiline(&mut draft.dictionary)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        )
        .changed()
    {
        let words = draft
            .dictionary
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>();
        settings.dictionary = normalize_harper_dictionary(&words);
        worker = true;
    }
    ui.label("Abbreviations, one per line: brb -> be right back");
    if ui
        .add(
            egui::TextEdit::multiline(&mut draft.replacements)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        )
        .changed()
    {
        settings.replacements =
            normalize_harper_replacements(&parse_replacements(&draft.replacements));
    }
    worker
}

fn parse_replacements(text: &str) -> Vec<HarperReplacement> {
    text.lines()
        .filter_map(|line| {
            let (from, to) = line.split_once("->")?;
            let from = from.trim();
            if from.is_empty() {
                return None;
            }
            Some(HarperReplacement {
                from: from.to_string(),
                to: to.trim().to_string(),
            })
        })
        .collect()
}

/// Speech keys from the roaming settings file, or the Qt defaults.
pub(crate) fn load_speech_config() -> SpeechConfig {
    let Some(path) = settings_file() else {
        return speech_from_json("", tts::load_api_key());
    };
    let text = fs::read_to_string(path).unwrap_or_default();
    speech_from_json(&text, tts::load_api_key())
}

pub(crate) fn speech_from_json(document: &str, api_key: String) -> SpeechConfig {
    let mut config = SpeechConfig {
        api_key,
        ..SpeechConfig::default()
    };
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(document) else {
        config.model = tts::normalize_model_id(&config.model).to_string();
        return config;
    };
    if let Some(Value::String(model)) = object.get("speechModel") {
        config.model = model.clone();
    }
    if let Some(Value::String(voice)) = object.get("elevenVoiceId") {
        config.eleven_voice_id = voice.clone();
    }
    if let Some(Value::String(token)) = object.get("sapiVoiceToken") {
        config.sapi_voice_token = token.clone();
    }
    if let Some(speed) = object.get("speechSpeed").and_then(Value::as_f64) {
        config.speed = speed;
    }
    if let Some(pitch) = object.get("speechPitch").and_then(Value::as_f64) {
        config.pitch = pitch;
    }
    if let Some(volume) = object.get("speechVolume").and_then(Value::as_f64) {
        config.volume = volume;
    }
    if let Some(Value::String(style)) = object.get("speechStyle") {
        config.style = style.clone();
    }
    config.model = tts::normalize_model_id(&config.model).to_string();
    if !config.speed.is_finite() || config.speed == 0.0 {
        config.speed = 0.25;
    }
    config.speed = config.speed.clamp(0.25, 4.0);
    if !config.pitch.is_finite() || config.pitch == 0.0 {
        config.pitch = 1.0;
    }
    config.pitch = config.pitch.clamp(0.5, 2.0);
    if !config.volume.is_finite() {
        config.volume = 1.0;
    }
    config.volume = config.volume.clamp(1.0, 5.0);
    config.style = tts::normalize_standing_tag(&config.style);
    if config.style.eq_ignore_ascii_case("none") {
        config.style.clear();
    }
    config
}

/// Draw the speech keys. Returns true when playback should be reconfigured.
pub(crate) fn speech_form(
    ui: &mut egui::Ui,
    speech: &mut SpeechConfig,
    desktop: &mut DesktopSettings,
    draft: &mut DesktopDraft,
) -> bool {
    let mut changed = false;
    ui.add_space(8.0);
    ui.heading("Speech");
    ui.label("SAPI, Eleven v4, or Eleven v4 Turbo. The API key stays in the Qt secrets file.");
    let mut model = speech.model.clone();
    let picked = egui::ComboBox::from_id_salt("speech-model")
        .selected_text(&model)
        .show_ui(ui, |ui| {
            let mut dirty = false;
            for name in ["sapi", "eleven_v4", "eleven_v4_turbo"] {
                if ui
                    .selectable_value(&mut model, name.to_string(), name)
                    .changed()
                {
                    dirty = true;
                }
            }
            dirty
        })
        .inner
        .unwrap_or(false);
    if picked {
        speech.model = tts::normalize_model_id(&model).to_string();
        changed = true;
    }
    ui.label("ElevenLabs voice id");
    if ui
        .text_edit_singleline(&mut speech.eleven_voice_id)
        .changed()
    {
        changed = true;
    }
    ui.label("Windows voice token");
    if ui
        .text_edit_singleline(&mut speech.sapi_voice_token)
        .changed()
    {
        changed = true;
    }
    ui.label("Standing style");
    if ui.text_edit_singleline(&mut speech.style).changed() {
        changed = true;
    }
    if ui
        .add(egui::Slider::new(&mut speech.speed, 0.25..=4.0).text("Speed"))
        .changed()
    {
        changed = true;
    }
    if ui
        .add(egui::Slider::new(&mut speech.pitch, 0.5..=2.0).text("Pitch"))
        .changed()
    {
        changed = true;
    }
    if ui
        .add(egui::Slider::new(&mut speech.volume, 1.0..=5.0).text("Volume"))
        .changed()
    {
        changed = true;
    }
    ui.label("Playback device id");
    ui.text_edit_singleline(&mut desktop.speech_output_id);
    ui.label("Playback device name");
    ui.text_edit_singleline(&mut desktop.speech_output_name);
    ui.label("Language filter");
    ui.text_edit_singleline(&mut desktop.speech_lang_filter);
    ui.label("Favorite ElevenLabs voice ids, one per line");
    if ui
        .add(
            egui::TextEdit::multiline(&mut draft.favorites)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        )
        .changed()
    {
        desktop.eleven_favorite_voice_ids = draft
            .favorites
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
    }
    changed
}

/// Gaze, dwell, dock, and auto-close keys.
pub(crate) fn gaze_form(
    ui: &mut egui::Ui,
    desktop: &mut DesktopSettings,
    draft: &mut DesktopDraft,
) {
    ui.add_space(8.0);
    ui.heading("Gaze & dwell");
    let mut mouse_only = desktop.tracker_pref == 1;
    if ui.checkbox(&mut mouse_only, "Mouse only").changed() {
        desktop.tracker_pref = i32::from(mouse_only);
    }
    ui.add(egui::Slider::new(&mut desktop.scan_grace_ms, 0..=2000).text("Scan grace ms"));
    ui.add(egui::Slider::new(&mut desktop.dwell_grace_ms, 0..=800).text("Blink grace ms"));
    ui.add(
        egui::Slider::new(&mut desktop.mouse_move_dwell_ms, 200..=2500).text("Pointer dwell ms"),
    );
    ui.add(egui::Slider::new(&mut desktop.mag_pick_dwell_ms, 200..=2500).text("Zoom dwell ms"));
    ui.add(egui::Slider::new(&mut desktop.key_gravity_size, 0..=5).text("Dynamic size"));
    ui.add(egui::Slider::new(&mut desktop.key_gravity_duration, 0..=5).text("Dynamic duration"));
    ui.checkbox(&mut desktop.start_docked, "Start docked");
    ui.checkbox(&mut desktop.auto_collapse_main, "Auto-collapse main");
    ui.checkbox(&mut desktop.layout_auto_close, "Auto-close idle boards");
    ui.add(
        egui::Slider::new(&mut desktop.layout_auto_close_idle_ms, 500..=120_000)
            .text("Auto-close idle ms"),
    );
    ui.add(
        egui::Slider::new(&mut desktop.layout_auto_close_fade_ms, 50..=60_000)
            .text("Auto-close fade ms"),
    );
    ui.label("Standard dwell steps, ms");
    if ui.text_edit_singleline(&mut draft.dwell).changed() {
        desktop.dwell_sequence = parse_ms_list(&draft.dwell, default_dwell_sequence());
    }
    ui.label("Rapid dwell steps, ms");
    if ui.text_edit_singleline(&mut draft.rapid).changed() {
        desktop.rapid_dwell_sequence = parse_ms_list(&draft.rapid, default_rapid_dwell_sequence());
    }
}

/// Head-pose enable, origin, and per-map speed / deadzone.
pub(crate) fn head_form(ui: &mut egui::Ui, head: &mut HeadConfig) -> HeadFormAction {
    let mut action = HeadFormAction::None;
    ui.add_space(8.0);
    ui.heading("Head pose");
    ui.checkbox(&mut head.enabled, "Enable head pose");
    ui.horizontal(|ui| {
        if ui.button("Recenter origin").clicked() {
            action = HeadFormAction::Recenter;
        }
        if ui.button("Clear origin").clicked() {
            head.clear_origin();
            action = HeadFormAction::Cleared;
        }
    });
    ui.label(if head.origin_set {
        "Origin is set"
    } else {
        "Origin is not set"
    });
    if head.maps.is_empty() {
        ui.label("No head-pose maps in settings.json");
    }
    for map in &mut head.maps {
        ui.separator();
        ui.checkbox(&mut map.enabled, format!("{} → {}", map.id, map.dest));
        let mut speed = map.speed() as f32;
        if ui
            .add(egui::Slider::new(&mut speed, 0.0..=2000.0).text("Speed"))
            .changed()
        {
            map.set_speed(f64::from(speed));
        }
        let mut deadzone = map.deadzone() as f32;
        if ui
            .add(egui::Slider::new(&mut deadzone, 0.0..=45.0).text("Deadzone"))
            .changed()
        {
            map.set_deadzone(f64::from(deadzone));
        }
    }
    action
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeadFormAction {
    None,
    Recenter,
    Cleared,
}

/// Patch Speak, speech, and desktop keys. Creates `settings.json` when missing.
pub(crate) fn save_all_settings(
    path: &Path,
    settings: &SpeakSettings,
    speech: &SpeechConfig,
    desktop: &DesktopSettings,
) -> Result<(), String> {
    let existing = read_settings_file(path)?.unwrap_or_default();
    let patched = patch_core_settings(&existing, settings, desktop)?;
    let patched = patch_speech_settings(&patched, speech)?;
    write_settings_file(path, &patched)
}

fn patch_speech_settings(document: &str, speech: &SpeechConfig) -> Result<String, String> {
    let mut value: Value = serde_json::from_str(document).map_err(|err| err.to_string())?;
    let Some(object) = value.as_object_mut() else {
        return Err("Settings JSON root must be an object".to_owned());
    };
    object.insert(
        "speechModel".to_owned(),
        Value::String(tts::normalize_model_id(&speech.model).to_string()),
    );
    object.insert(
        "elevenVoiceId".to_owned(),
        Value::String(speech.eleven_voice_id.clone()),
    );
    object.insert(
        "sapiVoiceToken".to_owned(),
        Value::String(speech.sapi_voice_token.clone()),
    );
    object.insert("speechSpeed".to_owned(), json_number(speech.speed));
    object.insert("speechPitch".to_owned(), json_number(speech.pitch));
    object.insert("speechVolume".to_owned(), json_number(speech.volume));
    object.insert(
        "speechStyle".to_owned(),
        Value::String(speech.style.clone()),
    );
    serde_json::to_string_pretty(&value).map_err(|err| err.to_string())
}

fn json_number(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::from(1))
}

fn join_ints(values: &[i32]) -> String {
    values
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn parse_ms_list(text: &str, fallback: Vec<i32>) -> Vec<i32> {
    let mut out = Vec::new();
    for part in text.split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace()) {
        if part.is_empty() {
            continue;
        }
        let Ok(ms) = part.parse::<i32>() else {
            return fallback;
        };
        out.push(ms);
    }
    if out.is_empty() {
        fallback
    } else {
        out
    }
}

fn patch_speech_settings(document: &str, speech: &SpeechConfig) -> Result<String, String> {
    let mut value: Value = serde_json::from_str(document).map_err(|err| err.to_string())?;
    let Some(object) = value.as_object_mut() else {
        return Err("Settings JSON root must be an object".to_owned());
    };
    object.insert(
        "speechModel".to_owned(),
        Value::String(tts::normalize_model_id(&speech.model).to_string()),
    );
    object.insert(
        "elevenVoiceId".to_owned(),
        Value::String(speech.eleven_voice_id.clone()),
    );
    object.insert(
        "sapiVoiceToken".to_owned(),
        Value::String(speech.sapi_voice_token.clone()),
    );
    object.insert("speechSpeed".to_owned(), json_number(speech.speed));
    object.insert("speechPitch".to_owned(), json_number(speech.pitch));
    object.insert("speechVolume".to_owned(), json_number(speech.volume));
    object.insert(
        "speechStyle".to_owned(),
        Value::String(speech.style.clone()),
    );
    serde_json::to_string_pretty(&value).map_err(|err| err.to_string())
}

fn json_number(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::from(1))
}

/// `%AppData%\Gazer\spoken-lines.txt`. One utterance per line.
pub(crate) fn spoken_lines_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(Path::new(&appdata).join("Gazer").join("spoken-lines.txt"))
}

/// Load the saved lines into the shared phrase bank. Once per process.
pub(crate) fn load_spoken_lines() {
    use std::sync::OnceLock;
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let Some(path) = spoken_lines_path() else {
            return;
        };
        let Ok(text) = fs::read_to_string(path) else {
            return;
        };
        gazer_predict::load_user_lines(&text);
    });
}

/// Append one utterance. The bank teaches itself only the newest lines on load.
pub(crate) fn append_spoken_line(text: &str) {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return;
    }
    let Some(path) = spoken_lines_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    use std::io::Write;
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = writeln!(file, "{line}");
}

fn fallback(file: SpeakFile) -> SpeakLoad {
    SpeakLoad {
        settings: SpeakSettings::default(),
        desktop: DesktopSettings::default(),
        file,
    }
}

#[cfg(test)]
mod tests {
    use super::{load_from_path, save_all_settings, settings_path_in, speech_from_json, SpeakFile};
    use crate::tts::SpeechConfig;
    use gazer_core::{DesktopSettings, SpeakSettings};
    use std::fs;
    use std::path::Path;

    #[test]
    fn the_settings_file_sits_under_gazer_in_appdata() {
        let appdata = Path::new("appdata");
        assert_eq!(
            settings_path_in(appdata),
            appdata.join("Gazer").join("settings.json")
        );
    }

    #[test]
    fn a_missing_file_uses_defaults_and_a_file_supplies_the_dialect() {
        let dir = std::env::temp_dir().join(format!(
            "gazer-desktop-settings-{}-missing",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp");
        let missing = load_from_path(&settings_path_in(&dir));
        assert_eq!(missing.file, SpeakFile::Missing);
        assert_eq!(missing.settings.dialect, "American");
        assert_eq!(missing.desktop.scan_grace_ms, 100);

        let file = dir.join("settings.json");
        fs::write(
            &file,
            r#"{"harperDialect":"British","dwellSequence":[1200],"scanGraceMs":180}"#,
        )
        .expect("write");
        let loaded = load_from_path(&file);
        assert_eq!(loaded.file, SpeakFile::Loaded);
        assert_eq!(loaded.settings.dialect, "British");
        assert!(loaded.settings.compose_predictions);
        assert_eq!(loaded.desktop.dwell_sequence, [1200]);
        assert_eq!(loaded.desktop.scan_grace_ms, 180);

        fs::write(&file, "not json").expect("write");
        let bad = load_from_path(&file);
        assert_eq!(bad.file, SpeakFile::Unreadable);
        assert_eq!(bad.settings.dialect, "American");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_creates_a_missing_file_and_patches_without_dropping_keys() {
        let dir = std::env::temp_dir().join(format!(
            "gazer-desktop-settings-{}-save",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let missing = dir.join("Gazer").join("settings.json");
        save_all_settings(
            &missing,
            &SpeakSettings::default(),
            &SpeechConfig::default(),
            &DesktopSettings::default(),
        )
        .expect("create");
        assert!(missing.is_file());

        let file = dir.join("settings.json");
        fs::write(
            &file,
            r#"{"dwellSequence":[1200],"harperDialect":"British","hoverCustom":true}"#,
        )
        .expect("write");
        let settings = SpeakSettings {
            dialect: "Canadian".to_string(),
            compose_predictions: false,
            ..SpeakSettings::default()
        };
        let desktop = DesktopSettings {
            dwell_sequence: vec![1200],
            scan_grace_ms: 220,
            tracker_pref: 1,
            ..DesktopSettings::default()
        };
        save_all_settings(&file, &settings, &SpeechConfig::default(), &desktop).expect("save");
        let text = fs::read_to_string(&file).expect("read");
        let loaded = load_from_path(&file);
        assert_eq!(loaded.settings.dialect, "Canadian");
        assert!(!loaded.settings.compose_predictions);
        assert_eq!(loaded.desktop.scan_grace_ms, 220);
        assert_eq!(loaded.desktop.tracker_pref, 1);
        assert!(text.contains("1200"));
        assert!(text.contains("hoverCustom"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn speech_keys_load_from_settings_json() {
        let speech = speech_from_json(
            r#"{"speechModel":"eleven_v3","elevenVoiceId":"v1","sapiVoiceToken":"tok","speechSpeed":0,"speechPitch":0,"speechVolume":9,"speechStyle":"[Happy]"}"#,
            "secret".to_string(),
        );
        assert_eq!(speech.model, "eleven_v4_turbo");
        assert_eq!(speech.eleven_voice_id, "v1");
        assert_eq!(speech.sapi_voice_token, "tok");
        assert!((speech.speed - 0.25).abs() < 1e-9);
        assert!((speech.pitch - 1.0).abs() < 1e-9);
        assert!((speech.volume - 5.0).abs() < 1e-9);
        assert_eq!(speech.style, "Happy");
        assert_eq!(speech.api_key, "secret");
    }

    #[test]
    fn speech_extras_round_trip_through_desktop_settings() {
        let desktop = DesktopSettings {
            speech_output_id: "out-1".to_string(),
            speech_output_name: "Headset".to_string(),
            speech_lang_filter: "EN".to_string(),
            eleven_favorite_voice_ids: vec!["fav".to_string()],
            ..DesktopSettings::default()
        }
        .clamped();
        assert_eq!(desktop.speech_lang_filter, "en");
        let dir = std::env::temp_dir().join(format!(
            "gazer-desktop-settings-{}-speech",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp");
        let file = dir.join("settings.json");
        save_all_settings(
            &file,
            &SpeakSettings::default(),
            &SpeechConfig::default(),
            &desktop,
        )
        .expect("save");
        let loaded = load_from_path(&file);
        assert_eq!(loaded.desktop.speech_output_id, "out-1");
        assert_eq!(loaded.desktop.speech_output_name, "Headset");
        assert_eq!(loaded.desktop.eleven_favorite_voice_ids, ["fav"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn speech_keys_load_from_settings_json() {
        let speech = speech_from_json(
            r#"{"speechModel":"eleven_v3","elevenVoiceId":"v1","sapiVoiceToken":"tok","speechSpeed":0,"speechPitch":0,"speechVolume":9,"speechStyle":"[Happy]"}"#,
            "secret".to_string(),
        );
        assert_eq!(speech.model, "eleven_v4_turbo");
        assert_eq!(speech.eleven_voice_id, "v1");
        assert_eq!(speech.sapi_voice_token, "tok");
        assert!((speech.speed - 0.25).abs() < 1e-9);
        assert!((speech.pitch - 1.0).abs() < 1e-9);
        assert!((speech.volume - 5.0).abs() < 1e-9);
        assert_eq!(speech.style, "Happy");
        assert_eq!(speech.api_key, "secret");
    }
}
