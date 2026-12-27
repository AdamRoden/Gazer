//! Live settings-board values and mutations on a `settings.json` object.
//!
//! Specs match `AppSettings` `kIntSpecs` / `kDoubleSpecs`. Labels, binds, and
//! slider ratios feed the shipped `main_settings_*.xml` boards.

use serde_json::{json, Map, Value};

use crate::{
    apply_desktop_settings, apply_speak_settings, clamp_head_pose_command_at,
    clamp_head_pose_points, decode_cmd, default_dwell_sequence, default_head_pose_points,
    default_rapid_dwell_sequence, material, point_index_for_input, step_head_pose_command_at,
    unique_head_map_id, DesktopSettings, SpeakSettings, MAX_HEAD_POSE_MAPS, MAX_HEAD_POSE_POINTS,
};

/// One integer key the boards nudge or type.
#[derive(Debug, Clone, Copy)]
pub struct IntSpec {
    pub key: &'static str,
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub unit: &'static str,
    pub default: i32,
}

/// One floating key the boards nudge or type.
#[derive(Debug, Clone, Copy)]
pub struct DoubleSpec {
    pub key: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub decimals: usize,
    pub unit: &'static str,
    pub default: f64,
}

pub const INT_SPECS: &[IntSpec] = &[
    IntSpec {
        key: "dwellGraceMs",
        min: 0,
        max: 800,
        step: 20,
        unit: " ms",
        default: 200,
    },
    IntSpec {
        key: "scanGraceMs",
        min: 0,
        max: 2000,
        step: 20,
        unit: " ms",
        default: 100,
    },
    IntSpec {
        key: "keyGravitySize",
        min: 0,
        max: 5,
        step: 1,
        unit: "",
        default: 3,
    },
    IntSpec {
        key: "keyGravityDuration",
        min: 0,
        max: 5,
        step: 1,
        unit: "",
        default: 3,
    },
    IntSpec {
        key: "mouseMoveDwellMs",
        min: 200,
        max: 2500,
        step: 50,
        unit: " ms",
        default: 800,
    },
    IntSpec {
        key: "magPickDwellMs",
        min: 200,
        max: 2500,
        step: 50,
        unit: " ms",
        default: 600,
    },
    IntSpec {
        key: "mouseMoveSelectTimeoutMs",
        min: 0,
        max: 120_000,
        step: 500,
        unit: " ms",
        default: 0,
    },
    IntSpec {
        key: "magLensSize",
        min: 160,
        max: 900,
        step: 20,
        unit: " px",
        default: 280,
    },
    IntSpec {
        key: "pickWindowPx",
        min: 200,
        max: 1600,
        step: 40,
        unit: " px",
        default: 400,
    },
    IntSpec {
        key: "comboInnerRadiusPx",
        min: 24,
        max: 240,
        step: 8,
        unit: " px",
        default: 48,
    },
    IntSpec {
        key: "comboSharedRadiusPx",
        min: 48,
        max: 320,
        step: 8,
        unit: " px",
        default: 96,
    },
    IntSpec {
        key: "comboOuterRadiusPx",
        min: 72,
        max: 400,
        step: 8,
        unit: " px",
        default: 144,
    },
    IntSpec {
        key: "flashMs",
        min: 40,
        max: 1000,
        step: 20,
        unit: " ms",
        default: 60,
    },
    IntSpec {
        key: "hoverBorderWeight",
        min: 0,
        max: 16,
        step: 1,
        unit: " px",
        default: 4,
    },
    IntSpec {
        key: "layoutAutoCloseIdleMs",
        min: 500,
        max: 120_000,
        step: 500,
        unit: " ms",
        default: 10_000,
    },
    IntSpec {
        key: "flashForegroundOpacity",
        min: 0,
        max: 100,
        step: 5,
        unit: "%",
        default: 60,
    },
    IntSpec {
        key: "themeSaturation",
        min: 20,
        max: 100,
        step: 20,
        unit: "",
        default: 60,
    },
    IntSpec {
        key: "themeBrightness",
        min: 0,
        max: 4,
        step: 1,
        unit: "",
        default: 2,
    },
];

pub const DOUBLE_SPECS: &[DoubleSpec] = &[
    DoubleSpec {
        key: "magZoom",
        min: 1.25,
        max: 6.0,
        step: 0.25,
        decimals: 2,
        unit: "",
        default: 2.0,
    },
    DoubleSpec {
        key: "pickZoom",
        min: 1.25,
        max: 8.0,
        step: 0.25,
        decimals: 2,
        unit: "",
        default: 2.0,
    },
    DoubleSpec {
        key: "speechSpeed",
        min: 0.25,
        max: 4.0,
        step: 0.1,
        decimals: 2,
        unit: "",
        default: 1.0,
    },
    DoubleSpec {
        key: "speechPitch",
        min: 0.5,
        max: 2.0,
        step: 0.1,
        decimals: 1,
        unit: "",
        default: 1.0,
    },
    DoubleSpec {
        key: "speechVolume",
        min: 1.0,
        max: 5.0,
        step: 0.5,
        decimals: 1,
        unit: "×",
        default: 1.0,
    },
];

const SLOW_DWELL: &[i32] = &[1200, 1000, 800, 600, 400];
const SLOW_RAPID: &[i32] = &[800, 700, 600, 500, 400, 200];
const NORMAL_DWELL: &[i32] = &[800, 700, 600, 500, 400, 200];
const NORMAL_RAPID: &[i32] = &[400, 600, 400, 300, 200, 100];
const FAST_DWELL: &[i32] = &[400, 600, 400, 250, 150, 50];
const FAST_RAPID: &[i32] = &[100, 600, 400, 250, 150, 50];

/// Side effect the desktop host should run after a JSON mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardSideEffect {
    None,
    OpenNumpad(String),
    OpenColor(String),
    OpenArray(String),
    OpenHex,
    OpenSpeechKey,
    OpenHarper(String),
    OpenLookTo(String),
    OpenLookToPie,
    OpenHeadEditor(String),
    BeginCurveScrub,
    OpenEditor,
    RecenterHead,
    ResetAll,
    Scroll(i32),
    Host(String),
}

/// Result of applying one settings / theme / head command to a document.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplyOutcome {
    pub note: String,
    pub changed: bool,
    pub side: BoardSideEffect,
}

impl ApplyOutcome {
    fn note(note: impl Into<String>) -> Self {
        Self {
            note: note.into(),
            changed: false,
            side: BoardSideEffect::None,
        }
    }

    fn changed(note: impl Into<String>) -> Self {
        Self {
            note: note.into(),
            changed: true,
            side: BoardSideEffect::None,
        }
    }

    fn side(note: impl Into<String>, side: BoardSideEffect) -> Self {
        Self {
            note: note.into(),
            changed: false,
            side,
        }
    }

    fn changed_side(note: impl Into<String>, side: BoardSideEffect) -> Self {
        Self {
            note: note.into(),
            changed: true,
            side,
        }
    }
}

/// Live label for a `settingKey`.
#[must_use]
pub fn setting_label(doc: &Value, key: &str) -> String {
    if key == "dwellMs" {
        return sequence_label(doc, "dwellSequence", &default_dwell_sequence());
    }
    if key == "rapidDwellMs" {
        return sequence_label(doc, "rapidDwellSequence", &default_rapid_dwell_sequence());
    }
    if let Some(spec) = int_spec(key) {
        let value = json_i32(doc.get(key)).unwrap_or(spec.default);
        return format!("{value}{}", spec.unit);
    }
    if let Some(spec) = double_spec(key) {
        let value = json_f64(doc.get(key)).unwrap_or(spec.default);
        return format!("{:.*}{}", spec.decimals, value, spec.unit);
    }
    match doc.get(key) {
        Some(Value::Bool(on)) => if *on { "On" } else { "Off" }.to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| {
                item.as_i64()
                    .map(|n| n.to_string())
                    .or_else(|| item.as_str().map(str::to_string))
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => "—".to_string(),
    }
}

/// True when a settings / theme bind should light.
#[must_use]
pub fn setting_prop(doc: &Value, key: &str) -> Option<bool> {
    let speak = apply_speak_settings(&SpeakSettings::default(), &doc.to_string());
    let desktop = apply_desktop_settings(&DesktopSettings::default(), &doc.to_string());
    match key {
        "hover_custom" | "settings.hover.custom.toggle" => {
            Some(json_bool(doc, "hoverCustom", false))
        }
        "flash_custom" | "settings.flash.custom.toggle" => {
            Some(json_bool(doc, "flashCustom", false))
        }
        "settings.dwell.slow" => Some(sequence_eq(doc, "dwellSequence", SLOW_DWELL)),
        "settings.dwell.normal" => Some(sequence_eq(doc, "dwellSequence", NORMAL_DWELL)),
        "settings.dwell.fast" => Some(sequence_eq(doc, "dwellSequence", FAST_DWELL)),
        "settings.dwell.custom" => Some(
            doc.get("dwellSequence").is_some()
                && !sequence_eq(doc, "dwellSequence", SLOW_DWELL)
                && !sequence_eq(doc, "dwellSequence", NORMAL_DWELL)
                && !sequence_eq(doc, "dwellSequence", FAST_DWELL),
        ),
        "settings.speech.predictions.toggle" => Some(speak.compose_predictions),
        "settings.speech.model.sapi" => Some(speech_model(doc) == "sapi"),
        "settings.speech.model.eleven_v4" => Some(speech_model(doc) == "eleven_v4"),
        "settings.speech.model.eleven_v4_turbo" => Some(speech_model(doc) == "eleven_v4_turbo"),
        "settings.harper.enabled.toggle" => Some(speak.harper_enabled),
        "settings.harper.spelling.toggle" => Some(speak.spelling),
        "settings.harper.grammar.toggle" => Some(speak.grammar),
        "settings.harper.capitalization.toggle" => Some(speak.capitalization),
        "settings.harper.punctuation.toggle" => Some(speak.punctuation),
        "settings.harper.style.toggle" => Some(speak.style),
        "settings.harper.dialect.American" => Some(speak.dialect == "American"),
        "settings.harper.dialect.British" => Some(speak.dialect == "British"),
        "settings.harper.dialect.Canadian" => Some(speak.dialect == "Canadian"),
        "settings.harper.dialect.Australian" => Some(speak.dialect == "Australian"),
        "settings.harper.dialect.Indian" => Some(speak.dialect == "Indian"),
        "settings.tracker.auto" => Some(desktop.tracker_pref == 0),
        "settings.tracker.mouse" => Some(desktop.tracker_pref == 1),
        "settings.session.layoutAutoClose.toggle" => Some(desktop.layout_auto_close),
        "settings.session.showSplash.toggle" => Some(json_bool(doc, "showSplash", true)),
        "settings.session.autoCollapse.toggle" => Some(desktop.auto_collapse_main),
        "settings.session.startDocked.toggle" => Some(desktop.start_docked),
        "headPose.enabled" | "headPose.enabled.toggle" => Some(desktop.head.enabled),
        "theme.light" => Some(appearance(doc) == "light" || appearance(doc) == "lightTinted"),
        "theme.dark" => Some(appearance(doc) == "dark" || appearance(doc) == "darkTinted"),
        "theme.lightTinted" => Some(appearance(doc) == "lightTinted"),
        "theme.darkTinted" => Some(appearance(doc) == "darkTinted"),
        name if name.starts_with("theme.brightness.") => {
            let want = name
                .rsplit('.')
                .next()
                .and_then(|n| n.parse::<i32>().ok())?;
            Some(json_i32(doc.get("themeBrightness")).unwrap_or(2) == want)
        }
        name if name.starts_with("theme.tint.") => {
            let want = name.trim_start_matches("theme.tint.");
            Some(tint_family(doc) == want)
        }
        name if name.starts_with("settings.progress.") && name.ends_with(".toggle") => {
            Some(progress_bit(doc, false, name))
        }
        name if name.starts_with("settings.mouseProgress.") && name.ends_with(".toggle") => {
            Some(progress_bit(doc, true, name))
        }
        name if name.starts_with("settings.mousePickStyle.") && name.ends_with(".toggle") => {
            Some(pick_style_bit(doc, name))
        }
        "settings.pickWindow.round" => Some(json_str(doc, "pickWindowShape", "round") == "round"),
        "settings.pickWindow.square" => Some(json_str(doc, "pickWindowShape", "round") == "square"),
        "settings.pickCenter.gaze" => Some(json_str(doc, "pickCenter", "gaze") == "gaze"),
        "settings.pickCenter.screen" => Some(json_str(doc, "pickCenter", "gaze") == "screen"),
        "settings.mag.follow.slow" => Some(json_str(doc, "magFollow", "smooth") == "slow"),
        "settings.mag.follow.sticky" => Some(json_str(doc, "magFollow", "smooth") == "sticky"),
        "settings.mag.follow.smooth" => Some(json_str(doc, "magFollow", "smooth") == "smooth"),
        "settings.mag.follow.snappy" => Some(json_str(doc, "magFollow", "smooth") == "snappy"),
        "settings.capture.all" => Some(json_str(doc, "screenCapture", "all") == "all"),
        "settings.capture.pages" => Some(json_str(doc, "screenCapture", "all") == "pages"),
        "settings.capture.none" => Some(json_str(doc, "screenCapture", "all") == "none"),
        name if name.starts_with("settings.defaults.filter.") => {
            let want = name.trim_start_matches("settings.defaults.filter.");
            Some(json_str(doc, "defaultsFilter", "All") == want)
        }
        "settings.defaults.filterMenu" => Some(json_bool(doc, "defaultsFilterMenu", false)),
        name if name.starts_with("settings.defaults.pick.") => {
            let id = name.trim_start_matches("settings.defaults.pick.");
            Some(
                doc.get("defaultsPicked")
                    .and_then(Value::as_array)
                    .is_some_and(|items| items.iter().any(|item| item.as_str() == Some(id))),
            )
        }
        "headPose.map.enabled" => Some(head_edit_enabled(doc)),
        name if name.starts_with("settings.speech.output.") => {
            let want = decode_output_id(name.trim_start_matches("settings.speech.output."));
            let current = json_str(doc, "speechOutputId", "");
            Some(if want == "default" {
                current.is_empty()
            } else {
                current == want
            })
        }
        _ => None,
    }
}

fn head_edit_enabled(doc: &Value) -> bool {
    let id = json_str(doc, "headPoseEditId", "");
    if id.is_empty() {
        return false;
    }
    doc.get("headPoseMaps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
        .and_then(|map| map.get("enabled").and_then(Value::as_bool))
        .unwrap_or(true)
}

fn decode_output_id(token: &str) -> String {
    if token == "default" {
        return String::new();
    }
    let mut out = String::new();
    let bytes = token.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'_' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&token[i + 1..i + 3], 16) {
                out.push(value as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// 0–1 fill for a slider caption or setting key.
#[must_use]
pub fn slider_ratio(doc: &Value, key: &str) -> f32 {
    if let Some(spec) = int_spec(key) {
        let value = json_i32(doc.get(key)).unwrap_or(spec.default) as f32;
        let span = (spec.max - spec.min).max(1) as f32;
        return ((value - spec.min as f32) / span).clamp(0.0, 1.0);
    }
    if let Some(spec) = double_spec(key) {
        let value = json_f64(doc.get(key)).unwrap_or(spec.default) as f32;
        let span = (spec.max - spec.min).max(1e-6) as f32;
        return ((value - spec.min as f32) / span).clamp(0.0, 1.0);
    }
    key.trim()
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()
        .map(|n| (n / 100.0).clamp(0.0, 1.0))
        .unwrap_or(0.0)
}

/// Live Theme-page paint for `pal_*`, `shade_bg_*`, `tint_*`, and color wells.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ThemeCellStamp {
    pub background: String,
    pub foreground: String,
    pub border: String,
    pub progress: String,
    pub label: String,
    pub caption: String,
    pub thickness: Option<f64>,
    pub clear_caption: bool,
}

/// Hex color for a swatch `settingKey` or theme tint bind.
#[must_use]
pub fn swatch_color(doc: &Value, setting_key: &str, bind: &str) -> String {
    if !setting_key.is_empty() {
        if let Some(text) = doc.get(setting_key).and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return text.trim().to_string();
            }
        }
        return default_color(setting_key).to_string();
    }
    if bind == "theme.tint.none" {
        return String::new();
    }
    if let Some(family) = bind.strip_prefix("theme.tint.") {
        return material::tint_hex(primary_seed(doc), family);
    }
    String::new()
}

/// Stamp live Theme settings colors onto a laid-out cell. `shade_bg_*` is left
/// to the desktop Fluent resolver; this covers Material palette and tint chips.
#[must_use]
pub fn theme_cell_stamp(doc: &Value, id: &str) -> Option<ThemeCellStamp> {
    let id = local_id(id);
    if let Some(stamp) = stamp_palette_swatch(doc, id) {
        return Some(stamp);
    }
    stamp_tint_chip(doc, id)
}

/// Apply a settings, theme, or head-pose command. Unknown names return `None`.
pub fn apply_board_command(doc: &mut Value, command: &str) -> Option<ApplyOutcome> {
    ensure_object(doc);
    let command = command.trim();
    if command == "settings.reset" {
        factory_reset(doc);
        return Some(ApplyOutcome {
            note: "Settings reset".to_string(),
            changed: true,
            side: BoardSideEffect::ResetAll,
        });
    }
    if command == "settings.scroll.up" {
        return Some(ApplyOutcome::side(
            "Scroll up",
            BoardSideEffect::Scroll(-96),
        ));
    }
    if command == "settings.scroll.down" {
        return Some(ApplyOutcome::side(
            "Scroll down",
            BoardSideEffect::Scroll(96),
        ));
    }
    if command == "openPageEditor" {
        return Some(ApplyOutcome::side("Editor", BoardSideEffect::OpenEditor));
    }
    if command == "headPose.recenter" {
        return Some(ApplyOutcome::side(
            "Recenter",
            BoardSideEffect::RecenterHead,
        ));
    }
    if command == "headPose.enabled.toggle" {
        let next = !head_enabled(doc);
        set_head_enabled(doc, next);
        return Some(ApplyOutcome::changed(format!(
            "Head pose {}",
            if next { "on" } else { "off" }
        )));
    }
    if let Some(rest) = command.strip_prefix("headPose.") {
        return Some(apply_head_pose(doc, rest));
    }
    if let Some(dest) = command.strip_prefix("lookTo.edit.") {
        return Some(ApplyOutcome::side(
            format!("Look-to {dest}"),
            BoardSideEffect::OpenLookTo(dest.to_string()),
        ));
    }
    if command.starts_with("lookTo.map.") {
        return Some(ApplyOutcome::side(
            command.to_string(),
            BoardSideEffect::Host(command.to_string()),
        ));
    }
    if let Some(rest) = command.strip_prefix("theme.") {
        return Some(apply_theme(doc, rest));
    }
    if let Some(key) = command.strip_prefix("settings.edit.color.") {
        return Some(ApplyOutcome::side(
            format!("Color {key}"),
            BoardSideEffect::OpenColor(key.to_string()),
        ));
    }
    if let Some(key) = command.strip_prefix("settings.edit.") {
        if is_sequence_key(key) {
            return Some(ApplyOutcome::side(
                format!("Edit {key}"),
                BoardSideEffect::OpenArray(key.to_string()),
            ));
        }
        return Some(ApplyOutcome::side(
            format!("Edit {key}"),
            BoardSideEffect::OpenNumpad(key.to_string()),
        ));
    }
    if let Some(rest) = command.strip_prefix("settings.nudge.") {
        return Some(apply_nudge(doc, rest));
    }
    if let Some(name) = command.strip_prefix("settings.dwell.") {
        return Some(apply_dwell(doc, name));
    }
    if command == "settings.hover.custom.toggle" {
        return Some(flip(doc, "hoverCustom", false));
    }
    if command == "settings.flash.custom.toggle" {
        return Some(flip(doc, "flashCustom", false));
    }
    if command == "settings.speech.predictions.toggle" {
        return Some(flip(doc, "composePredictions", true));
    }
    if let Some(model) = command.strip_prefix("settings.speech.model.") {
        set_str(doc, "speechModel", model);
        return Some(ApplyOutcome::changed(format!("Speech {model}")));
    }
    if command == "settings.harper.enabled.toggle" {
        return Some(flip(doc, "harperEnabled", true));
    }
    if let Some(group) = command
        .strip_prefix("settings.harper.")
        .and_then(|rest| rest.strip_suffix(".toggle"))
    {
        let key = match group {
            "spelling" => "harperSpelling",
            "grammar" => "harperGrammar",
            "capitalization" => "harperCapitalization",
            "punctuation" => "harperPunctuation",
            "style" => "harperStyle",
            _ => return Some(ApplyOutcome::note(command)),
        };
        let default = group != "style";
        return Some(flip(doc, key, default));
    }
    if let Some(dialect) = command.strip_prefix("settings.harper.dialect.") {
        set_str(doc, "harperDialect", dialect);
        return Some(ApplyOutcome::changed(format!("Dialect {dialect}")));
    }
    if command == "settings.harper.dict.add" {
        return Some(ApplyOutcome::side(
            "Dictionary word",
            BoardSideEffect::OpenHarper("word".to_string()),
        ));
    }
    if command == "settings.harper.replace.add" {
        return Some(ApplyOutcome::side(
            "Abbreviation",
            BoardSideEffect::OpenHarper("replace".to_string()),
        ));
    }
    if let Some(index) = command.strip_prefix("settings.harper.dict.remove.") {
        return Some(remove_harper_word(doc, index));
    }
    if let Some(index) = command.strip_prefix("settings.harper.replace.remove.") {
        return Some(remove_harper_replace(doc, index));
    }
    if command == "settings.tracker.auto" {
        set_i32(doc, "trackerPref", 0);
        return Some(ApplyOutcome::changed("Tracker auto"));
    }
    if command == "settings.tracker.mouse" {
        set_i32(doc, "trackerPref", 1);
        return Some(ApplyOutcome::changed("Tracker mouse"));
    }
    if command == "settings.session.layoutAutoClose.toggle" {
        return Some(flip(doc, "layoutAutoClose", true));
    }
    if command == "settings.session.showSplash.toggle" {
        return Some(flip(doc, "showSplash", true));
    }
    if command == "settings.session.autoCollapse.toggle" {
        return Some(flip(doc, "autoCollapseMain", true));
    }
    if command == "settings.session.startDocked.toggle" {
        return Some(flip(doc, "startDocked", false));
    }
    if command == "settings.session.showSplash.play" {
        return Some(ApplyOutcome::side(
            "Splash",
            BoardSideEffect::Host(command.to_string()),
        ));
    }
    if let Some(mode) = command.strip_prefix("settings.mag.follow.") {
        set_str(doc, "magFollow", mode);
        return Some(ApplyOutcome::changed(format!("Follow {mode}")));
    }
    if let Some(mode) = command.strip_prefix("settings.capture.") {
        set_str(doc, "screenCapture", mode);
        return Some(ApplyOutcome::changed(format!("Capture {mode}")));
    }
    if let Some(shape) = command.strip_prefix("settings.pickWindow.") {
        set_str(doc, "pickWindowShape", shape);
        return Some(ApplyOutcome::changed(format!("Zoom {shape}")));
    }
    if let Some(center) = command.strip_prefix("settings.pickCenter.") {
        set_str(doc, "pickCenter", center);
        return Some(ApplyOutcome::changed(format!("Zoom center {center}")));
    }
    if command.starts_with("settings.progress.") && command.ends_with(".toggle") {
        return Some(toggle_progress(doc, false, command));
    }
    if command.starts_with("settings.mouseProgress.") && command.ends_with(".toggle") {
        return Some(toggle_progress(doc, true, command));
    }
    if command.starts_with("settings.mousePickStyle.") && command.ends_with(".toggle") {
        return Some(toggle_pick_style(doc, command));
    }
    if let Some(rest) = command.strip_prefix("settings.theme.shade.") {
        return Some(apply_theme_shade(doc, rest));
    }
    if command.starts_with("settings.theme.assign.") {
        return Some(ApplyOutcome::note(command));
    }
    if let Some(rest) = command.strip_prefix("settings.defaults.") {
        return Some(apply_defaults(doc, rest));
    }
    if command == "settings.speech.editKey" {
        return Some(ApplyOutcome::side(
            "ElevenLabs key",
            BoardSideEffect::OpenSpeechKey,
        ));
    }
    if let Some(token) = command.strip_prefix("settings.speech.output.") {
        if token != "refresh" {
            let id = decode_output_id(token);
            if id.is_empty() {
                set_str(doc, "speechOutputId", "");
                set_str(doc, "speechOutputName", "");
            } else {
                set_str(doc, "speechOutputId", &id);
            }
            return Some(ApplyOutcome::changed("Speech output"));
        }
    }
    if command == "settings.color.editHex" {
        return Some(ApplyOutcome::side("Hex color", BoardSideEffect::OpenHex));
    }
    if command == "settings.color.edit.a" {
        return Some(ApplyOutcome::side(
            "Opacity",
            BoardSideEffect::OpenNumpad("colorAlpha".to_string()),
        ));
    }
    if command.starts_with("settings.speech.")
        || command.starts_with("settings.update.")
        || command.starts_with("settings.vigem.")
        || command == "settings.import"
        || command == "settings.export"
        || command == "openLogFolder"
        || command.starts_with("settings.numpad.")
        || command.starts_with("settings.array.")
        || command.starts_with("settings.color.")
        || command.starts_with("settings.hex.")
        || command.starts_with("settings.harper.key.")
        || command.starts_with("lookTo.map.")
        || command.starts_with("lookTo.edit.")
    {
        return Some(ApplyOutcome::side(
            command.to_string(),
            BoardSideEffect::Host(command.to_string()),
        ));
    }
    if command.starts_with("settings.") {
        return Some(ApplyOutcome::note(command));
    }
    None
}

/// Session-only keys Qt keeps on SettingsUi. They must not land in settings.json.
pub const SETTINGS_UI_KEYS: &[&str] = &[
    "headPoseEditId",
    "headPoseColumn",
    "headPoseChartAxis",
    "headPoseChartMap",
    "headPoseCmdPage",
    "headPosePointIndex",
    "lookToPiePlace",
    "lookToPieSlot",
    "lookToPreview",
    "defaultsFilter",
    "defaultsFilterMenu",
    "defaultsPicked",
    "themeAssign",
    "themeAssignTarget",
];

/// Drop live editor keys from a settings document before writing the file.
pub fn strip_settings_ui_keys(doc: &mut Value) {
    if let Some(object) = doc.as_object_mut() {
        for key in SETTINGS_UI_KEYS {
            object.remove(*key);
        }
    }
}

/// Pretty-print `doc` without SettingsUi-only keys.
#[must_use]
pub fn persist_settings_json(doc: &Value) -> String {
    let mut persist = doc.clone();
    strip_settings_ui_keys(&mut persist);
    serde_json::to_string_pretty(&persist).unwrap_or_else(|_| "{}".to_string())
}

/// Write a typed numeric value, clamped to the spec.
pub fn set_numeric(doc: &mut Value, key: &str, raw: &str) -> Result<String, String> {
    ensure_object(doc);
    let raw = raw.trim();
    if let Some(spec) = int_spec(key) {
        let value = raw
            .parse::<f64>()
            .map_err(|_| format!("{key} is not a number"))?
            .round() as i32;
        let value = value.clamp(spec.min, spec.max);
        set_i32(doc, key, value);
        return Ok(setting_label(doc, key));
    }
    if let Some(spec) = double_spec(key) {
        let value = raw
            .parse::<f64>()
            .map_err(|_| format!("{key} is not a number"))?
            .clamp(spec.min, spec.max);
        set_f64(doc, key, value);
        return Ok(setting_label(doc, key));
    }
    if key == "dwellMs" || key == "dwellSequence" {
        let steps = parse_sequence(raw)?;
        set_sequence(doc, "dwellSequence", &steps);
        return Ok(setting_label(doc, "dwellMs"));
    }
    if key == "rapidDwellMs" || key == "rapidDwellSequence" {
        let steps = parse_sequence(raw)?;
        set_sequence(doc, "rapidDwellSequence", &steps);
        return Ok(setting_label(doc, "rapidDwellMs"));
    }
    Err(format!("No numeric editor for {key}"))
}

/// Write a color key as `#RRGGBB` or `#AARRGGBB`.
pub fn set_color(doc: &mut Value, key: &str, hex: &str) -> Result<String, String> {
    ensure_object(doc);
    let hex = normalize_hex(hex).ok_or_else(|| format!("Bad color {hex}"))?;
    set_str(doc, key, &hex);
    Ok(hex)
}

fn apply_nudge(doc: &mut Value, rest: &str) -> ApplyOutcome {
    let (key, dir) = if let Some(key) = rest.strip_suffix(".inc") {
        (key, 1)
    } else if let Some(key) = rest.strip_suffix(".dec") {
        (key, -1)
    } else {
        return ApplyOutcome::note(rest);
    };
    if let Some(spec) = int_spec(key) {
        let current = json_i32(doc.get(key)).unwrap_or(spec.default);
        let next = (current + dir * spec.step).clamp(spec.min, spec.max);
        set_i32(doc, key, next);
        return ApplyOutcome::changed(format!("{key} {}", setting_label(doc, key)));
    }
    if let Some(spec) = double_spec(key) {
        let current = json_f64(doc.get(key)).unwrap_or(spec.default);
        let next = (current + f64::from(dir) * spec.step).clamp(spec.min, spec.max);
        set_f64(doc, key, next);
        return ApplyOutcome::changed(format!("{key} {}", setting_label(doc, key)));
    }
    ApplyOutcome::note(key)
}

fn apply_dwell(doc: &mut Value, name: &str) -> ApplyOutcome {
    let (dwell, rapid, mouse, mag, blink) = match name {
        "slow" => (SLOW_DWELL, SLOW_RAPID, 1200, 800, 250),
        "normal" => (NORMAL_DWELL, NORMAL_RAPID, 800, 600, 200),
        "fast" => (FAST_DWELL, FAST_RAPID, 400, 300, 150),
        "custom" => {
            return ApplyOutcome::side(
                "Custom dwell",
                BoardSideEffect::OpenArray("dwellSequence".into()),
            );
        }
        "custom.save" => {
            if let Some(seq) = doc.get("dwellSequence").cloned() {
                doc["dwellSequenceCustom"] = seq;
            }
            if let Some(seq) = doc.get("rapidDwellSequence").cloned() {
                doc["rapidDwellSequenceCustom"] = seq;
            }
            return ApplyOutcome::changed("Saved custom dwell");
        }
        "custom.restore" => {
            if let Some(seq) = doc.get("dwellSequenceCustom").cloned() {
                doc["dwellSequence"] = seq;
            }
            if let Some(seq) = doc.get("rapidDwellSequenceCustom").cloned() {
                doc["rapidDwellSequence"] = seq;
            }
            return ApplyOutcome::changed("Restored custom dwell");
        }
        _ => return ApplyOutcome::note(name),
    };
    set_sequence(doc, "dwellSequence", dwell);
    set_sequence(doc, "rapidDwellSequence", rapid);
    set_i32(doc, "mouseMoveDwellMs", mouse);
    set_i32(doc, "magPickDwellMs", mag);
    set_i32(doc, "dwellGraceMs", blink);
    ApplyOutcome::changed(format!("Dwell: {name}"))
}

fn apply_theme(doc: &mut Value, rest: &str) -> ApplyOutcome {
    match rest {
        "light" => {
            set_str(doc, "themeAppearance", "light");
            ApplyOutcome::changed("Theme light")
        }
        "dark" => {
            set_str(doc, "themeAppearance", "dark");
            ApplyOutcome::changed("Theme dark")
        }
        "lightTinted" => {
            set_str(doc, "themeAppearance", "lightTinted");
            set_str(doc, "themeTintFamily", "primary");
            ApplyOutcome::changed("Theme light tinted")
        }
        "darkTinted" => {
            set_str(doc, "themeAppearance", "darkTinted");
            set_str(doc, "themeTintFamily", "primary");
            ApplyOutcome::changed("Theme dark tinted")
        }
        name if name.starts_with("brightness.") => {
            if let Ok(level) = name.trim_start_matches("brightness.").parse::<i32>() {
                set_i32(doc, "themeBrightness", level.clamp(0, 4));
                return ApplyOutcome::changed(format!("Brightness {level}"));
            }
            ApplyOutcome::note(rest)
        }
        name if name.starts_with("tint.") => {
            let family = name.trim_start_matches("tint.");
            set_theme_tint_family(doc, family);
            ApplyOutcome::changed(format!("Tint {family}"))
        }
        _ => ApplyOutcome::note(rest),
    }
}

fn apply_theme_shade(doc: &mut Value, rest: &str) -> ApplyOutcome {
    let mut parts = rest.split('.');
    let family = parts.next().unwrap_or("");
    let step = parts
        .next()
        .and_then(|n| n.parse::<i32>().ok())
        .unwrap_or(5);
    if material::family_index(family).is_none() {
        return ApplyOutcome::note(rest);
    }
    let hex = material::progress_shade_hex(primary_seed(doc), family, step);
    set_str(doc, "customSecondaryColor", &hex);
    ApplyOutcome::changed(format!("Progress {family} {step}"))
}

/// Qt `AppSettings::setThemeTintFamily`: write the family and sync appearance.
fn set_theme_tint_family(doc: &mut Value, family: &str) {
    set_str(doc, "themeTintFamily", family);
    sync_appearance_with_tint(doc);
}

fn sync_appearance_with_tint(doc: &mut Value) {
    let dark = appearance_is_dark(doc);
    let tinted = tint_family(doc) != "none";
    let next = match (dark, tinted) {
        (true, true) => "darkTinted",
        (true, false) => "dark",
        (false, true) => "lightTinted",
        (false, false) => "light",
    };
    set_str(doc, "themeAppearance", next);
}

fn appearance_is_dark(doc: &Value) -> bool {
    matches!(
        appearance(doc).as_str(),
        "dark" | "darktinted" | "dark_tinted" | "dark-tinted"
    )
}

fn primary_seed(doc: &Value) -> &str {
    json_str(doc, "customPrimaryColor", "#1E97F3")
}

fn secondary_seed(doc: &Value) -> &str {
    json_str(doc, "customSecondaryColor", "#99FF473D")
}

fn local_id(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

fn stamp_palette_swatch(doc: &Value, id: &str) -> Option<ThemeCellStamp> {
    let rest = id.strip_prefix("pal_")?;
    let split = rest.rfind('_')?;
    if split == 0 {
        return None;
    }
    let family = &rest[..split];
    material::family_index(family)?;
    let index = rest[split + 1..].parse::<i32>().ok()?;
    let background = material::shade_hex(primary_seed(doc), family, index);
    let selected = material::same_rgb(&background, secondary_seed(doc));
    Some(ThemeCellStamp {
        foreground: contrast_hex(&background),
        background,
        label: if selected {
            "S".to_string()
        } else {
            String::new()
        },
        thickness: Some(if selected { 3.0 } else { 0.0 }),
        clear_caption: true,
        ..ThemeCellStamp::default()
    })
}

fn stamp_tint_chip(doc: &Value, id: &str) -> Option<ThemeCellStamp> {
    let family = id.strip_prefix("tint_")?;
    if family == "none" {
        return None;
    }
    material::family_index(family)?;
    let background = material::tint_hex(primary_seed(doc), family);
    Some(ThemeCellStamp {
        foreground: contrast_hex(&background),
        background,
        ..ThemeCellStamp::default()
    })
}

fn contrast_hex(fill: &str) -> String {
    let Some((r, g, b)) = parse_rgb_bytes(fill) else {
        return "#E3E3E3".to_string();
    };
    let luma = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
    if luma > 140.0 {
        "#1F1F1F".to_string()
    } else {
        "#E3E3E3".to_string()
    }
}

fn parse_rgb_bytes(token: &str) -> Option<(u8, u8, u8)> {
    let hex = token.trim().trim_start_matches('#');
    if hex.len() != 6 && hex.len() != 8 {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

fn apply_head_pose(doc: &mut Value, rest: &str) -> ApplyOutcome {
    if rest == "enabled.toggle" {
        let next = !head_enabled(doc);
        set_head_enabled(doc, next);
        return ApplyOutcome::changed(format!("Head pose {}", if next { "on" } else { "off" }));
    }
    if rest == "recenter" {
        return ApplyOutcome::side("Recenter", BoardSideEffect::RecenterHead);
    }
    if let Some(axis) = rest.strip_prefix("chart.axis.") {
        if axis.is_empty() {
            return ApplyOutcome::note(format!("headPose.{rest}"));
        }
        set_str(doc, "headPoseChartAxis", axis);
        set_str(doc, "headPoseChartMap", "");
        return ApplyOutcome::changed(format!("Chart {axis}"));
    }
    if rest == "addMap" {
        let axis = json_str(doc, "headPoseChartAxis", "yaw").to_string();
        return add_head_map(doc, &axis);
    }
    if let Some(axis) = rest
        .strip_prefix("axis.")
        .and_then(|rest| rest.strip_suffix(".add"))
    {
        if axis.is_empty() {
            return ApplyOutcome::note(format!("headPose.{rest}"));
        }
        return add_head_map(doc, axis);
    }
    if let Some(id) = rest.strip_prefix("chart.map.") {
        if id.is_empty() {
            return ApplyOutcome::note(format!("headPose.{rest}"));
        }
        if let Some(source) = head_map_field(doc, id, "source") {
            set_str(doc, "headPoseChartAxis", &source);
        }
        set_str(doc, "headPoseChartMap", id);
        return ApplyOutcome::changed(format!("Chart map {id}"));
    }
    if let Some(id) = rest.strip_prefix("edit.") {
        if id.is_empty() {
            return ApplyOutcome::note("Unknown map");
        }
        return open_head_editor(doc, id);
    }
    if let Some(id) = rest.strip_prefix("duplicate.") {
        if id.is_empty() {
            return ApplyOutcome::note("Unknown map");
        }
        return duplicate_head_map(doc, id);
    }
    if rest.starts_with("map.") || rest.starts_with("cmd.") || rest.starts_with("cmdList.") {
        return apply_head_map_edit(doc, rest);
    }
    ApplyOutcome::note(format!("headPose.{rest}"))
}

fn apply_defaults(doc: &mut Value, rest: &str) -> ApplyOutcome {
    if rest == "filterMenu" {
        return flip(doc, "defaultsFilterMenu", false);
    }
    if let Some(page) = rest.strip_prefix("filter.") {
        set_str(doc, "defaultsFilter", page);
        doc["defaultsFilterMenu"] = json!(false);
        return ApplyOutcome::changed(format!("Filter {page}"));
    }
    if rest == "selectAll" || rest == "deselectAll" || rest == "search" {
        return ApplyOutcome::side(
            format!("settings.defaults.{rest}"),
            BoardSideEffect::Host(format!("settings.defaults.{rest}")),
        );
    }
    if rest == "resetSelected" {
        let picked = picked_ids(doc);
        if picked.is_empty() {
            return ApplyOutcome::note("Select settings to reset");
        }
        reset_selected_settings(doc, &picked);
        doc["defaultsPicked"] = json!([]);
        return ApplyOutcome::changed(format!("Reset {} settings", picked.len()));
    }
    if let Some(id) = rest.strip_prefix("pick.") {
        toggle_picked(doc, id);
        return ApplyOutcome::changed(format!("Pick {id}"));
    }
    if let Some(id) = rest.strip_prefix("edit.") {
        return ApplyOutcome::side(format!("Edit {id}"), defaults_edit_side(id));
    }
    ApplyOutcome::note(format!("settings.defaults.{rest}"))
}

fn factory_reset(doc: &mut Value) {
    *doc = json!({
        "schemaVersion": 2,
        "dwellSequence": default_dwell_sequence(),
        "rapidDwellSequence": default_rapid_dwell_sequence(),
        "scanGraceMs": 100,
        "dwellGraceMs": 200,
        "themeAppearance": "dark",
        "themeBrightness": 2,
        "themeTintFamily": "none",
        "themeSaturation": 60,
        "composePredictions": true,
        "harperEnabled": true,
        "harperDialect": "American",
        "speechSpeed": 1.0,
        "speechPitch": 1.0,
        "speechVolume": 1.0,
        "speechModel": "sapi",
        "headPoseEnabled": false,
    });
}

fn add_head_map(doc: &mut Value, axis: &str) -> ApplyOutcome {
    ensure_object(doc);
    if head_map_count(doc) >= MAX_HEAD_POSE_MAPS {
        return ApplyOutcome::note(format!("At most {MAX_HEAD_POSE_MAPS} maps"));
    }
    let taken = head_map_ids(doc);
    let id = unique_head_map_id(taken.iter().map(String::as_str));
    let maps = doc
        .as_object_mut()
        .unwrap()
        .entry("headPoseMaps")
        .or_insert_with(|| json!([]));
    let Some(list) = maps.as_array_mut() else {
        return ApplyOutcome::note("headPoseMaps");
    };
    list.push(default_head_map_json(&id, axis));
    open_head_editor(doc, &id)
}

fn duplicate_head_map(doc: &mut Value, id: &str) -> ApplyOutcome {
    if head_map_count(doc) >= MAX_HEAD_POSE_MAPS {
        return ApplyOutcome::note(format!("At most {MAX_HEAD_POSE_MAPS} maps"));
    }
    let Some(found) = doc
        .get("headPoseMaps")
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter()
                .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
                .cloned()
        })
    else {
        return ApplyOutcome::note("Unknown map");
    };
    let taken = head_map_ids(doc);
    let new_id = unique_head_map_id(taken.iter().map(String::as_str));
    let mut copy = found;
    copy["id"] = json!(new_id.clone());
    if let Some(maps) = doc.get_mut("headPoseMaps").and_then(Value::as_array_mut) {
        maps.push(copy);
    }
    open_head_editor(doc, &new_id)
}

fn open_head_editor(doc: &mut Value, id: &str) -> ApplyOutcome {
    let Some(source) = head_map_field(doc, id, "source") else {
        return ApplyOutcome::note("Unknown map");
    };
    set_str(doc, "headPoseEditId", id);
    set_str(doc, "headPoseColumn", "edit");
    set_str(doc, "headPoseChartMap", id);
    set_str(doc, "headPoseChartAxis", &source);
    set_i32(doc, "headPosePointIndex", 0);
    ApplyOutcome::changed_side(
        format!("Edit {id}"),
        BoardSideEffect::OpenHeadEditor(id.to_string()),
    )
}

fn apply_head_map_edit(doc: &mut Value, rest: &str) -> ApplyOutcome {
    if rest == "map.curve.scrub" {
        if json_str(doc, "headPoseEditId", "").is_empty() {
            return ApplyOutcome::note("headPose.map.curve.scrub");
        }
        return ApplyOutcome::side("Curve", BoardSideEffect::BeginCurveScrub);
    }
    if rest == "cmdList.cancel" {
        let column = if json_str(doc, "headPoseEditId", "").is_empty() {
            "axes"
        } else {
            "outputs"
        };
        set_str(doc, "headPoseColumn", column);
        return ApplyOutcome::changed("Back");
    }
    if rest == "cmdList.next" {
        let page = json_i32(doc.get("headPoseCmdPage")).unwrap_or(0) + 1;
        set_i32(doc, "headPoseCmdPage", page.max(0));
        return ApplyOutcome::changed("Next");
    }
    if rest == "cmdList.prev" {
        let page = json_i32(doc.get("headPoseCmdPage")).unwrap_or(0) - 1;
        set_i32(doc, "headPoseCmdPage", page.max(0));
        return ApplyOutcome::changed("Previous");
    }
    let id = json_str(doc, "headPoseEditId", "").to_string();
    if id.is_empty() {
        return ApplyOutcome::note(format!("headPose.{rest}"));
    }
    if rest == "map.done" {
        set_str(doc, "headPoseEditId", "");
        set_str(doc, "headPoseColumn", "axes");
        return ApplyOutcome::changed("Done");
    }
    if rest == "map.pickOutput" {
        set_str(doc, "headPoseColumn", "outputs");
        return ApplyOutcome::changed("Output");
    }
    if rest == "map.outputs.back" {
        set_str(doc, "headPoseColumn", "edit");
        return ApplyOutcome::changed("Back");
    }
    if rest == "map.pickCommand" {
        set_str(doc, "headPoseColumn", "commands");
        return ApplyOutcome::changed("Command");
    }
    if rest == "map.point.prev" || rest == "map.point.next" {
        let last = head_edit_point_count(doc, &id).saturating_sub(1);
        let current = json_i32(doc.get("headPosePointIndex")).unwrap_or(0).max(0) as usize;
        let next = if rest.ends_with("prev") {
            current.saturating_sub(1)
        } else {
            (current + 1).min(last)
        };
        set_i32(doc, "headPosePointIndex", next as i32);
        return ApplyOutcome::changed(if rest.ends_with("prev") {
            "Previous point"
        } else {
            "Next point"
        });
    }
    if rest == "map.delete" {
        let source = head_map_field(doc, &id, "source").unwrap_or_else(|| "yaw".to_string());
        let chart = json_str(doc, "headPoseChartMap", "").to_string();
        if let Some(maps) = doc.get_mut("headPoseMaps").and_then(Value::as_array_mut) {
            maps.retain(|map| map.get("id").and_then(Value::as_str) != Some(id.as_str()));
        }
        set_str(doc, "headPoseEditId", "");
        set_str(doc, "headPoseColumn", "axes");
        set_i32(doc, "headPosePointIndex", 0);
        if chart == id {
            set_str(doc, "headPoseChartMap", "");
        }
        set_str(doc, "headPoseChartAxis", &source);
        return ApplyOutcome::changed("Deleted map");
    }
    if let Some(axis) = rest.strip_prefix("map.source.") {
        if axis.is_empty() {
            return ApplyOutcome::note(format!("headPose.{rest}"));
        }
        {
            let Some(map) = head_map_mut(doc, &id) else {
                return ApplyOutcome::note(rest);
            };
            map["source"] = json!(axis);
        }
        set_str(doc, "headPoseChartAxis", axis);
        set_str(doc, "headPoseChartMap", &id);
        set_str(doc, "headPoseColumn", "edit");
        return ApplyOutcome::changed(format!("Source {axis}"));
    }
    if rest == "map.enabled.toggle" {
        let Some(map) = head_map_mut(doc, &id) else {
            return ApplyOutcome::note(rest);
        };
        let next = !map.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        map["enabled"] = json!(next);
        return ApplyOutcome::changed(if next { "Map on" } else { "Map off" });
    }
    if rest == "map.invert" {
        let Some(map) = head_map_mut(doc, &id) else {
            return ApplyOutcome::note(rest);
        };
        invert_map_points(map);
        clamp_json_head_map(map, None, 0);
        return ApplyOutcome::changed("Inverted");
    }
    if let Some(dest) = rest.strip_prefix("map.dest.") {
        if dest.is_empty() {
            return ApplyOutcome::note(format!("headPose.{rest}"));
        }
        {
            let Some(map) = head_map_mut(doc, &id) else {
                return ApplyOutcome::note(rest);
            };
            map["dest"] = json!(dest);
        }
        set_str(doc, "headPoseColumn", "edit");
        return ApplyOutcome::changed(format!("Dest {dest}"));
    }
    if let Some(enc) = rest.strip_prefix("cmd.") {
        if enc.is_empty() {
            return ApplyOutcome::note(format!("headPose.{rest}"));
        }
        let name = decode_cmd(enc);
        {
            let Some(map) = head_map_mut(doc, &id) else {
                return ApplyOutcome::note(rest);
            };
            map["dest"] = json!("command");
            map["command"] = json!(name.clone());
        }
        set_str(doc, "headPoseColumn", "edit");
        return ApplyOutcome::changed(format!("Command {name}"));
    }
    if rest == "map.commandAt.inc" || rest == "map.commandAt.dec" {
        let dir = if rest.ends_with(".inc") { 1 } else { -1 };
        {
            let Some(map) = head_map_mut(doc, &id) else {
                return ApplyOutcome::note(rest);
            };
            let current = map.get("commandAt").and_then(Value::as_f64).unwrap_or(15.0);
            map["commandAt"] = json!(clamp_head_pose_command_at(step_head_pose_command_at(
                current, dir
            )));
        }
        set_str(doc, "headPoseColumn", "edit");
        return ApplyOutcome::changed("Trigger");
    }
    if rest == "map.point.add" {
        let index = {
            let Some(map) = head_map_mut(doc, &id) else {
                return ApplyOutcome::note(rest);
            };
            let mut points = json_map_points(map);
            if points.len() >= MAX_HEAD_POSE_POINTS {
                return ApplyOutcome::note(format!("At most {MAX_HEAD_POSE_POINTS} points"));
            }
            let last = points.last().copied().unwrap_or((0.0, 0.0));
            let edited_in = (last.0 + 5.0).clamp(-1000.0, 1000.0);
            points.push((last.0 + 5.0, last.1));
            write_json_map_points(map, &points);
            clamp_json_head_map(map, Some(edited_in), points.len().saturating_sub(1))
        };
        set_i32(doc, "headPosePointIndex", index as i32);
        return ApplyOutcome::changed("Added point");
    }
    if let Some(index) = rest
        .strip_prefix("map.point.")
        .and_then(|rest| rest.strip_suffix(".del"))
        .and_then(|n| n.parse::<usize>().ok())
    {
        let next = {
            let Some(map) = head_map_mut(doc, &id) else {
                return ApplyOutcome::note(rest);
            };
            let mut points = json_map_points(map);
            if index >= points.len() {
                return ApplyOutcome::note("No point");
            }
            if points.len() <= 2 {
                return ApplyOutcome::note("Keep at least two points");
            }
            points.remove(index);
            write_json_map_points(map, &points);
            clamp_json_head_map(map, None, index.min(points.len().saturating_sub(1)))
        };
        set_i32(doc, "headPosePointIndex", next as i32);
        return ApplyOutcome::changed("Removed point");
    }
    if let Some(point_rest) = rest.strip_prefix("map.point.") {
        let mut parts = point_rest.split('.');
        let index = parts.next().and_then(|n| n.parse::<usize>().ok());
        let axis = parts.next();
        let dir = parts.next();
        if let (Some(index), Some(axis), Some(dir)) = (index, axis, dir) {
            if dir == "edit" {
                set_i32(doc, "headPosePointIndex", index as i32);
                return ApplyOutcome::side(
                    "Edit point",
                    BoardSideEffect::OpenNumpad(format!("headPoint.{index}.{axis}")),
                );
            }
            let next = {
                let Some(map) = head_map_mut(doc, &id) else {
                    return ApplyOutcome::note(rest);
                };
                let mut points = json_map_points(map);
                if index >= points.len() {
                    return ApplyOutcome::note("No point");
                }
                let delta = if axis == "out" { 10.0 } else { 1.0 };
                let sign = if dir == "inc" { 1.0 } else { -1.0 };
                if axis == "out" {
                    points[index].1 += sign * delta;
                } else if axis == "in" {
                    points[index].0 += sign * delta;
                } else {
                    return ApplyOutcome::note(format!("headPose.{rest}"));
                }
                let edited_in = points[index].0.clamp(-1000.0, 1000.0);
                write_json_map_points(map, &points);
                clamp_json_head_map(map, Some(edited_in), index)
            };
            set_i32(doc, "headPosePointIndex", next as i32);
            return ApplyOutcome::changed("Point");
        }
    }
    ApplyOutcome::note(format!("headPose.{rest}"))
}

fn default_head_map_json(id: &str, axis: &str) -> Value {
    json!({
        "id": id,
        "enabled": true,
        "source": axis,
        "dest": "mouseX",
        "command": "",
        "commandAt": 15.0,
        "hysteresis": 2.0,
        "points": default_head_pose_points()
            .into_iter()
            .map(|(input, output)| json!([input, output]))
            .collect::<Vec<_>>(),
    })
}

fn head_map_count(doc: &Value) -> usize {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
}

fn head_map_ids(doc: &Value) -> Vec<String> {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|map| map.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn head_map_field(doc: &Value, id: &str, key: &str) -> Option<String> {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)?
        .iter()
        .find(|map| map.get("id").and_then(Value::as_str) == Some(id))?
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn head_map_mut<'a>(doc: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    doc.get_mut("headPoseMaps")
        .and_then(Value::as_array_mut)?
        .iter_mut()
        .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
}

fn head_edit_point_count(doc: &Value, id: &str) -> usize {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter()
                .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
        })
        .and_then(|map| map.get("points").and_then(Value::as_array).map(Vec::len))
        .unwrap_or(0)
}

fn json_map_points(map: &Value) -> Vec<(f64, f64)> {
    map.get("points")
        .and_then(Value::as_array)
        .map(|points| {
            points
                .iter()
                .filter_map(|point| {
                    let pair = point.as_array()?;
                    Some((pair.first()?.as_f64()?, pair.get(1)?.as_f64()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn write_json_map_points(map: &mut Value, points: &[(f64, f64)]) {
    map["points"] = json!(points
        .iter()
        .map(|(input, output)| json!([input, output]))
        .collect::<Vec<_>>());
}

fn invert_map_points(map: &mut Value) {
    let mut points = json_map_points(map);
    for point in &mut points {
        point.1 = -point.1;
    }
    write_json_map_points(map, &points);
}

/// Set one or both coordinates of a curve handle, clamp, and return the new index.
///
/// Numpad save writes one axis. Gaze scrub writes both.
pub fn set_head_curve_point(
    doc: &mut Value,
    index: usize,
    input: Option<f64>,
    output: Option<f64>,
) -> Option<usize> {
    let id = json_str(doc, "headPoseEditId", "").to_string();
    if id.is_empty() {
        return None;
    }
    let next = {
        let map = head_map_mut(doc, &id)?;
        let mut points = json_map_points(map);
        if index >= points.len() {
            return None;
        }
        if let Some(input) = input {
            points[index].0 = input;
        }
        if let Some(output) = output {
            points[index].1 = output;
        }
        let edited_in = points[index].0;
        write_json_map_points(map, &points);
        clamp_json_head_map(map, Some(edited_in.clamp(-1000.0, 1000.0)), index)
    };
    set_i32(doc, "headPosePointIndex", next as i32);
    Some(next)
}

/// Move the selected curve handle to `(input, output)` and clamp. Returns the
/// handle index after sort, matching Qt `feedCurveGaze`.
pub fn scrub_head_curve_point(
    doc: &mut Value,
    index: usize,
    input: f64,
    output: f64,
) -> Option<usize> {
    let id = json_str(doc, "headPoseEditId", "").to_string();
    if id.is_empty() {
        return None;
    }
    let n = head_edit_point_count(doc, &id);
    if n == 0 {
        return None;
    }
    set_head_curve_point(doc, index.min(n - 1), Some(input), Some(output))
}

fn clamp_json_head_map(map: &mut Value, edited_in: Option<f64>, fallback: usize) -> usize {
    let mut points = json_map_points(map);
    clamp_head_pose_points(&mut points);
    write_json_map_points(map, &points);
    let command_at = map.get("commandAt").and_then(Value::as_f64).unwrap_or(15.0);
    map["commandAt"] = json!(clamp_head_pose_command_at(command_at));
    if let Some(hysteresis) = map.get("hysteresis").and_then(Value::as_f64) {
        map["hysteresis"] = json!(hysteresis.clamp(0.1, 45.0));
    }
    match edited_in {
        Some(input) => point_index_for_input(&points, input, fallback),
        None => fallback.min(points.len().saturating_sub(1)),
    }
}

fn is_sequence_key(key: &str) -> bool {
    matches!(
        key,
        "dwellMs" | "rapidDwellMs" | "dwellSequence" | "rapidDwellSequence"
    )
}

fn remove_harper_word(doc: &mut Value, index: &str) -> ApplyOutcome {
    let Ok(index) = index.parse::<usize>() else {
        return ApplyOutcome::note(index);
    };
    let Some(list) = doc
        .get_mut("harperDictionary")
        .and_then(Value::as_array_mut)
    else {
        return ApplyOutcome::note("No dictionary");
    };
    if index >= list.len() {
        return ApplyOutcome::note("No word");
    }
    let word = list.remove(index);
    ApplyOutcome::changed(format!("Removed {word}"))
}

fn remove_harper_replace(doc: &mut Value, index: &str) -> ApplyOutcome {
    let Ok(index) = index.parse::<usize>() else {
        return ApplyOutcome::note(index);
    };
    let Some(list) = doc
        .get_mut("harperReplacements")
        .and_then(Value::as_array_mut)
    else {
        return ApplyOutcome::note("No replacements");
    };
    if index >= list.len() {
        return ApplyOutcome::note("No replacement");
    }
    list.remove(index);
    ApplyOutcome::changed("Removed abbreviation")
}

fn picked_ids(doc: &Value) -> Vec<String> {
    doc.get("defaultsPicked")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn toggle_picked(doc: &mut Value, id: &str) {
    let mut picked = picked_ids(doc);
    if let Some(index) = picked.iter().position(|item| item == id) {
        picked.remove(index);
    } else {
        picked.push(id.to_string());
    }
    doc["defaultsPicked"] = json!(picked);
}

fn defaults_edit_side(id: &str) -> BoardSideEffect {
    if is_sequence_key(id) {
        return BoardSideEffect::OpenArray(id.to_string());
    }
    if id.ends_with("Color") || id.contains("Color") {
        return BoardSideEffect::OpenColor(id.to_string());
    }
    match id {
        "lookToScroll" => BoardSideEffect::OpenLookTo("scroll".to_string()),
        "lookToMouse" => BoardSideEffect::OpenLookTo("mouse".to_string()),
        "lookToLeftStick" => BoardSideEffect::OpenLookTo("leftStick".to_string()),
        "lookToRightStick" => BoardSideEffect::OpenLookTo("rightStick".to_string()),
        "headPoseMaps" => BoardSideEffect::Host("main_settings_head_pose".to_string()),
        _ => BoardSideEffect::OpenNumpad(id.to_string()),
    }
}

/// Restore only the catalog rows in `picked`. Other keys stay.
pub fn reset_selected_settings(doc: &mut Value, picked: &[String]) {
    ensure_object(doc);
    for id in picked {
        let Some(entry) = crate::settings_catalog::find_catalog_entry(id) else {
            continue;
        };
        for key in crate::settings_catalog::catalog_json_keys(entry) {
            reset_json_key(doc, key);
        }
    }
}

fn reset_json_key(doc: &mut Value, key: &str) {
    if let Some((parent, child)) = key.split_once('.') {
        if let Some(object) = doc.get_mut(parent).and_then(Value::as_object_mut) {
            object.remove(child);
        }
        return;
    }
    if let Some(object) = doc.as_object_mut() {
        object.remove(key);
    }
}

/// Normalize a hex draft of 6–8 digits. 8-digit values are `#AARRGGBB`.
#[must_use]
pub fn parse_hex_draft(raw: &str) -> Option<String> {
    let digits: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_hexdigit())
        .map(|ch| ch.to_ascii_uppercase())
        .collect();
    match digits.len() {
        6 => Some(format!("#{digits}")),
        8 => Some(format!("#{digits}")),
        7 => {
            let n = u8::from_str_radix(&digits[6..7], 16).ok()?;
            Some(format!("#{:02X}{}", n * 16 + n, &digits[..6]))
        }
        _ => None,
    }
}

/// Apply one dwell-array editor command to a draft sequence.
pub fn apply_array_command(steps: &mut Vec<i32>, command: &str) -> Result<String, String> {
    const MAX: usize = 12;
    if let Some(rest) = command.strip_prefix("settings.array.nudge.") {
        let (index, dir) = if let Some(index) = rest.strip_suffix(".inc") {
            (index, 1)
        } else if let Some(index) = rest.strip_suffix(".dec") {
            (index, -1)
        } else {
            return Err(command.to_string());
        };
        let index = index.parse::<usize>().map_err(|_| command.to_string())?;
        let Some(step) = steps.get_mut(index) else {
            return Err("No step".to_string());
        };
        *step = (*step + dir * 50).clamp(0, 10_000);
        return Ok(format!("{} ms", steps[index]));
    }
    match command {
        "settings.array.incAll" => {
            for step in steps.iter_mut() {
                *step = (*step + 50).clamp(0, 10_000);
            }
            Ok("+ all".to_string())
        }
        "settings.array.decAll" => {
            for step in steps.iter_mut() {
                *step = (*step - 50).clamp(0, 10_000);
            }
            Ok("− all".to_string())
        }
        "settings.array.add" => {
            if steps.len() >= MAX {
                return Err("Maximum 12 steps".to_string());
            }
            steps.push(steps.last().copied().unwrap_or(700));
            Ok("Added".to_string())
        }
        other if other.starts_with("settings.array.del.") => {
            let index = other
                .trim_start_matches("settings.array.del.")
                .parse::<usize>()
                .map_err(|_| other.to_string())?;
            if steps.len() <= 1 {
                return Err("Need at least one step".to_string());
            }
            if index < steps.len() {
                steps.remove(index);
            }
            Ok("Removed".to_string())
        }
        _ => Err(command.to_string()),
    }
}

fn flip(doc: &mut Value, key: &str, default: bool) -> ApplyOutcome {
    let next = !json_bool(doc, key, default);
    set_bool(doc, key, next);
    ApplyOutcome::changed(format!("{key} {}", if next { "on" } else { "off" }))
}

fn progress_json_key(mouse: bool, bit: &str) -> &'static str {
    match (mouse, bit) {
        (false, "pie") => "progressPie",
        (false, "fill") => "progressFill",
        (false, _) => "progressRadial",
        (true, "pie") => "mouseProgressPie",
        (true, "fill") => "mouseProgressFill",
        (true, _) => "mouseProgressRadial",
    }
}

fn nested_progress_key(mouse: bool) -> &'static str {
    if mouse {
        "mouseProgressStyle"
    } else {
        "progressStyle"
    }
}

fn progress_command_bit(command: &str) -> &'static str {
    if command.contains(".radial.") {
        "radial"
    } else if command.contains(".pie.") {
        "pie"
    } else {
        "fill"
    }
}

/// Board dwell progress bits from Qt keys, with the nested object as a fallback.
#[must_use]
pub fn progress_style_flags(doc: &Value, mouse: bool) -> (bool, bool, bool) {
    let radial = progress_flag(doc, mouse, "radial");
    let pie = progress_flag(doc, mouse, "pie");
    let fill = progress_flag(doc, mouse, "fill");
    (radial, pie, fill)
}

fn progress_flag(doc: &Value, mouse: bool, bit: &str) -> bool {
    let key = progress_json_key(mouse, bit);
    if let Some(value) = doc.get(key).and_then(Value::as_bool) {
        return value;
    }
    doc.get(nested_progress_key(mouse))
        .and_then(|style| style.get(bit))
        .and_then(Value::as_bool)
        .unwrap_or(bit == "radial")
}

fn toggle_progress(doc: &mut Value, mouse: bool, command: &str) -> ApplyOutcome {
    let bit = progress_command_bit(command);
    let key = progress_json_key(mouse, bit);
    let next = !progress_flag(doc, mouse, bit);
    set_bool(doc, key, next);
    ApplyOutcome::changed(format!("{key} {}", if next { "on" } else { "off" }))
}

/// Qt `mousePickStyle` flags: cursor=1, dot=2, crosshair=4. Nested objects still read.
#[must_use]
pub fn mouse_pick_flags(doc: &Value) -> i32 {
    if let Some(flags) = doc.get("mousePickStyle").and_then(Value::as_i64) {
        return (flags as i32) & 0b111;
    }
    let object = doc.get("mousePickStyle");
    let bit = |name: &str, default: bool| {
        object
            .and_then(|style| style.get(name))
            .and_then(Value::as_bool)
            .unwrap_or(default)
    };
    let mut flags = 0;
    if bit("cursor", true) {
        flags |= 1;
    }
    if bit("dot", false) {
        flags |= 2;
    }
    if bit("crosshair", false) {
        flags |= 4;
    }
    flags
}

fn toggle_pick_style(doc: &mut Value, command: &str) -> ApplyOutcome {
    let mask = if command.contains(".cursor.") {
        1
    } else if command.contains(".dot.") {
        2
    } else {
        4
    };
    let bit = if mask == 1 {
        "cursor"
    } else if mask == 2 {
        "dot"
    } else {
        "crosshair"
    };
    let next = mouse_pick_flags(doc) ^ mask;
    doc["mousePickStyle"] = json!(next);
    ApplyOutcome::changed(format!(
        "pick {bit} {}",
        if next & mask != 0 { "on" } else { "off" }
    ))
}

fn progress_bit(doc: &Value, mouse: bool, command: &str) -> bool {
    progress_flag(doc, mouse, progress_command_bit(command))
}

fn pick_style_bit(doc: &Value, command: &str) -> bool {
    let mask = if command.contains(".cursor.") {
        1
    } else if command.contains(".dot.") {
        2
    } else {
        4
    };
    mouse_pick_flags(doc) & mask != 0
}

fn int_spec(key: &str) -> Option<&'static IntSpec> {
    INT_SPECS.iter().find(|spec| spec.key == key)
}

fn double_spec(key: &str) -> Option<&'static DoubleSpec> {
    DOUBLE_SPECS.iter().find(|spec| spec.key == key)
}

fn sequence_label(doc: &Value, key: &str, fallback: &[i32]) -> String {
    let steps = json_i32_list(doc.get(key)).unwrap_or_else(|| fallback.to_vec());
    steps
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn sequence_eq(doc: &Value, key: &str, want: &[i32]) -> bool {
    json_i32_list(doc.get(key))
        .map(|got| got == want)
        .unwrap_or(want == NORMAL_DWELL && key == "dwellSequence")
}

fn parse_sequence(raw: &str) -> Result<Vec<i32>, String> {
    let steps: Vec<i32> = raw
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.parse::<i32>()
                .map_err(|_| format!("Bad dwell step {part}"))
        })
        .collect::<Result<_, _>>()?;
    if steps.is_empty() {
        return Err("Dwell sequence is empty".to_string());
    }
    Ok(steps)
}

fn speech_model(doc: &Value) -> String {
    json_str(doc, "speechModel", "sapi").to_string()
}

fn appearance(doc: &Value) -> String {
    json_str(doc, "themeAppearance", "dark").to_ascii_lowercase()
}

fn tint_family(doc: &Value) -> String {
    json_str(doc, "themeTintFamily", "none").to_ascii_lowercase()
}

fn head_enabled(doc: &Value) -> bool {
    json_bool(doc, "headPoseEnabled", false)
}

fn set_head_enabled(doc: &mut Value, enabled: bool) {
    set_bool(doc, "headPoseEnabled", enabled);
}

fn default_color(key: &str) -> &'static str {
    match key {
        "hoverColor" | "progressColor" | "customSecondaryColor" => "#99FF473D",
        "flashColor" => "#FFFFFFFF",
        "customPrimaryColor" => "#1E97F3",
        "comboInnerColor" => "#6633AAFF",
        "comboOuterColor" => "#66FFAA33",
        _ => "#1E97F3",
    }
}

fn normalize_hex(hex: &str) -> Option<String> {
    let text = hex.trim().trim_start_matches('#');
    if text.len() == 6 && text.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Some(format!("#{}", text.to_ascii_uppercase()));
    }
    if text.len() == 8 && text.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Some(format!("#{}", text.to_ascii_uppercase()));
    }
    None
}

fn ensure_object(doc: &mut Value) {
    if !doc.is_object() {
        *doc = Value::Object(Map::new());
    }
}

fn json_bool(doc: &Value, key: &str, default: bool) -> bool {
    doc.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn json_str<'a>(doc: &'a Value, key: &str, default: &'a str) -> &'a str {
    doc.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(default)
}

fn json_i32(value: Option<&Value>) -> Option<i32> {
    value.and_then(Value::as_i64).map(|n| n as i32)
}

fn json_f64(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64)
}

fn json_i32_list(value: Option<&Value>) -> Option<Vec<i32>> {
    let items = value?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| item.as_i64().map(|n| n as i32))
            .collect(),
    )
}

fn set_bool(doc: &mut Value, key: &str, value: bool) {
    ensure_object(doc);
    doc[key] = json!(value);
}

fn set_i32(doc: &mut Value, key: &str, value: i32) {
    ensure_object(doc);
    doc[key] = json!(value);
}

fn set_f64(doc: &mut Value, key: &str, value: f64) {
    ensure_object(doc);
    doc[key] = json!(value);
}

fn set_str(doc: &mut Value, key: &str, value: &str) {
    ensure_object(doc);
    doc[key] = json!(value);
}

fn set_sequence(doc: &mut Value, key: &str, steps: &[i32]) {
    ensure_object(doc);
    doc[key] = json!(steps);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_step_theme_and_reset_mutate_the_document() {
        let mut doc = json!({});
        let hover = apply_board_command(&mut doc, "settings.hover.custom.toggle").unwrap();
        assert!(hover.changed);
        assert_eq!(
            setting_prop(&doc, "settings.hover.custom.toggle"),
            Some(true)
        );

        apply_board_command(&mut doc, "settings.nudge.scanGraceMs.inc").unwrap();
        assert_eq!(doc["scanGraceMs"], json!(120));
        apply_board_command(&mut doc, "settings.nudge.speechSpeed.inc").unwrap();
        assert!((doc["speechSpeed"].as_f64().unwrap() - 1.1).abs() < 1e-9);

        apply_board_command(&mut doc, "theme.light").unwrap();
        assert_eq!(setting_prop(&doc, "theme.light"), Some(true));
        apply_board_command(&mut doc, "theme.brightness.4").unwrap();
        assert_eq!(setting_prop(&doc, "theme.brightness.4"), Some(true));
        apply_board_command(&mut doc, "theme.tint.primary").unwrap();
        assert_eq!(setting_prop(&doc, "theme.tint.primary"), Some(true));
        assert_eq!(doc["themeAppearance"], json!("lightTinted"));

        apply_board_command(&mut doc, "settings.reset").unwrap();
        assert_eq!(doc["themeAppearance"], json!("dark"));
        assert_eq!(setting_label(&doc, "scanGraceMs"), "100 ms");

        apply_board_command(&mut doc, "settings.session.autoCollapse.toggle").unwrap();
        assert_eq!(doc["autoCollapseMain"], json!(false));
        apply_board_command(&mut doc, "settings.session.startDocked.toggle").unwrap();
        assert_eq!(doc["startDocked"], json!(true));
        assert_eq!(
            setting_prop(&doc, "settings.session.autoCollapse.toggle"),
            Some(false)
        );
        assert_eq!(
            setting_prop(&doc, "settings.session.startDocked.toggle"),
            Some(true)
        );
    }

    #[test]
    fn persist_settings_json_drops_live_editor_keys() {
        let doc = json!({
            "scanGraceMs": 180,
            "headPoseEditId": "abc123",
            "headPoseColumn": "edit",
            "lookToPiePlace": "full",
            "defaultsFilter": "Dwell",
            "themeAssign": "primary"
        });
        let raw = persist_settings_json(&doc);
        assert!(raw.contains("scanGraceMs"));
        for key in SETTINGS_UI_KEYS {
            assert!(!raw.contains(key), "persisted {key}");
        }
    }

    #[test]
    fn defaults_reset_selected_leaves_unpicked_keys() {
        let mut doc = json!({
            "scanGraceMs": 400,
            "dwellGraceMs": 50,
            "defaultsPicked": ["scanGraceMs"]
        });
        apply_board_command(&mut doc, "settings.defaults.resetSelected").unwrap();
        assert!(doc.get("scanGraceMs").is_none());
        assert_eq!(doc["dwellGraceMs"], json!(50));
        assert_eq!(setting_label(&doc, "scanGraceMs"), "100 ms");
    }

    #[test]
    fn dwell_edit_opens_the_array_editor() {
        let mut doc = json!({});
        let outcome = apply_board_command(&mut doc, "settings.edit.dwellMs").unwrap();
        assert_eq!(
            outcome.side,
            BoardSideEffect::OpenArray("dwellMs".to_string())
        );
        let custom = apply_board_command(&mut doc, "settings.dwell.custom").unwrap();
        assert_eq!(
            custom.side,
            BoardSideEffect::OpenArray("dwellSequence".to_string())
        );
    }

    #[test]
    fn array_and_hex_helpers_edit_drafts() {
        let mut steps = vec![800, 700];
        apply_array_command(&mut steps, "settings.array.nudge.0.inc").unwrap();
        assert_eq!(steps[0], 850);
        apply_array_command(&mut steps, "settings.array.add").unwrap();
        assert_eq!(steps.len(), 3);
        apply_array_command(&mut steps, "settings.array.del.1").unwrap();
        assert_eq!(steps, vec![850, 700]);
        assert_eq!(parse_hex_draft("#1e97f3").as_deref(), Some("#1E97F3"));
        assert_eq!(parse_hex_draft("801E97F3").as_deref(), Some("#801E97F3"));
        assert!(parse_hex_draft("xyz").is_none());
    }

    #[test]
    fn dwell_preset_and_numeric_edit_clamp() {
        let mut doc = json!({});
        apply_board_command(&mut doc, "settings.dwell.fast").unwrap();
        assert_eq!(setting_prop(&doc, "settings.dwell.fast"), Some(true));
        set_numeric(&mut doc, "scanGraceMs", "9999").unwrap();
        assert_eq!(doc["scanGraceMs"], json!(2000));
        set_color(&mut doc, "hoverColor", "aabbcc").unwrap();
        assert_eq!(swatch_color(&doc, "hoverColor", ""), "#AABBCC");
    }

    #[test]
    fn progress_toggles_write_qt_boolean_keys() {
        let mut doc = json!({});
        assert_eq!(
            setting_prop(&doc, "settings.progress.radial.toggle"),
            Some(true)
        );
        assert_eq!(
            setting_prop(&doc, "settings.progress.pie.toggle"),
            Some(false)
        );
        apply_board_command(&mut doc, "settings.progress.radial.toggle").unwrap();
        apply_board_command(&mut doc, "settings.progress.pie.toggle").unwrap();
        apply_board_command(&mut doc, "settings.mouseProgress.fill.toggle").unwrap();
        assert_eq!(doc["progressRadial"], json!(false));
        assert_eq!(doc["progressPie"], json!(true));
        assert_eq!(doc["mouseProgressFill"], json!(true));
        assert!(doc.get("progressStyle").is_none());
        assert_eq!(
            setting_prop(&doc, "settings.progress.radial.toggle"),
            Some(false)
        );
        assert_eq!(progress_style_flags(&doc, false), (false, true, false));
        let legacy = json!({"progressStyle": {"radial": false, "pie": true, "fill": true}});
        assert_eq!(progress_style_flags(&legacy, false), (false, true, true));
    }

    #[test]
    fn mouse_pick_style_writes_qt_int_flags() {
        let mut doc = json!({});
        assert_eq!(mouse_pick_flags(&doc), 1);
        assert_eq!(
            setting_prop(&doc, "settings.mousePickStyle.cursor.toggle"),
            Some(true)
        );
        apply_board_command(&mut doc, "settings.mousePickStyle.dot.toggle").unwrap();
        assert_eq!(doc["mousePickStyle"], json!(3));
        apply_board_command(&mut doc, "settings.mousePickStyle.cursor.toggle").unwrap();
        assert_eq!(doc["mousePickStyle"], json!(2));
        let nested = json!({"mousePickStyle": {"cursor": false, "dot": true, "crosshair": true}});
        assert_eq!(mouse_pick_flags(&nested), 6);
    }

    #[test]
    fn theme_shade_uses_material_order_custom_primary_and_progress_alpha() {
        let mut doc = json!({
            "customPrimaryColor": "#1E97F3",
            "themeAppearance": "dark",
        });
        apply_board_command(&mut doc, "settings.theme.shade.primary.9").unwrap();
        let dark = doc["customSecondaryColor"].as_str().unwrap().to_string();
        apply_board_command(&mut doc, "settings.theme.shade.primary.1").unwrap();
        let light = doc["customSecondaryColor"].as_str().unwrap().to_string();
        assert!(dark.starts_with("#99"));
        assert!(light.starts_with("#99"));
        let luma = |hex: &str| {
            let rgb = u32::from_str_radix(&hex[3..], 16).unwrap();
            ((rgb >> 16) & 0xff) + ((rgb >> 8) & 0xff) + (rgb & 0xff)
        };
        assert!(
            luma(&dark) < luma(&light),
            "{dark} should be darker than {light}"
        );

        apply_board_command(&mut doc, "settings.theme.shade.primary.5").unwrap();
        let factory = doc["customSecondaryColor"].as_str().unwrap().to_string();
        doc["customPrimaryColor"] = json!("#FF0000");
        apply_board_command(&mut doc, "settings.theme.shade.primary.5").unwrap();
        let custom = doc["customSecondaryColor"].as_str().unwrap().to_string();
        assert_ne!(factory, custom);
        assert!(custom.starts_with("#99"));
        apply_board_command(&mut doc, "settings.theme.shade.complementary.5").unwrap();
        assert_ne!(
            doc["customSecondaryColor"].as_str().unwrap(),
            custom.as_str()
        );
    }

    #[test]
    fn set_theme_tint_family_syncs_appearance() {
        let mut doc = json!({ "themeAppearance": "dark" });
        apply_board_command(&mut doc, "theme.tint.complementary").unwrap();
        assert_eq!(doc["themeTintFamily"], json!("complementary"));
        assert_eq!(doc["themeAppearance"], json!("darkTinted"));
        apply_board_command(&mut doc, "theme.light").unwrap();
        apply_board_command(&mut doc, "theme.tint.analogous1").unwrap();
        assert_eq!(doc["themeAppearance"], json!("lightTinted"));
        apply_board_command(&mut doc, "theme.tint.none").unwrap();
        assert_eq!(doc["themeAppearance"], json!("light"));
        apply_board_command(&mut doc, "theme.dark").unwrap();
        apply_board_command(&mut doc, "theme.tint.none").unwrap();
        assert_eq!(doc["themeAppearance"], json!("dark"));
    }

    #[test]
    fn head_pose_add_opens_editor_with_factory_curve() {
        let mut doc = json!({});
        let outcome = apply_board_command(&mut doc, "headPose.axis.pitch.add").unwrap();
        assert!(matches!(outcome.side, BoardSideEffect::OpenHeadEditor(_)));
        let id = doc["headPoseMaps"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(id.len(), 8);
        assert!(id.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_eq!(doc["headPoseMaps"][0]["source"], json!("pitch"));
        assert_eq!(doc["headPoseMaps"][0]["dest"], json!("mouseX"));
        assert_eq!(doc["headPoseMaps"][0]["commandAt"], json!(15.0));
        assert_eq!(doc["headPoseMaps"][0]["hysteresis"], json!(2.0));
        assert_eq!(
            doc["headPoseMaps"][0]["points"],
            json!([[-25.0, -600.0], [-5.0, 0.0], [5.0, 0.0], [25.0, 600.0]])
        );
        assert_eq!(doc["headPoseEditId"], json!(id));
        assert_eq!(doc["headPoseColumn"], json!("edit"));
        assert_eq!(doc["headPoseChartAxis"], json!("pitch"));

        apply_board_command(&mut doc, "headPose.chart.axis.yaw").unwrap();
        assert_eq!(doc["headPoseChartMap"], json!(""));
        assert_eq!(doc["headPoseChartAxis"], json!("yaw"));

        apply_board_command(&mut doc, "headPose.map.dest.command").unwrap();
        assert_eq!(map_after(&doc, &id)["dest"], json!("command"));
        assert_eq!(doc["headPoseColumn"], json!("edit"));

        apply_board_command(&mut doc, "headPose.map.pickCommand").unwrap();
        apply_board_command(&mut doc, "headPose.cmdList.cancel").unwrap();
        assert_eq!(doc["headPoseColumn"], json!("outputs"));

        apply_board_command(&mut doc, "headPose.map.commandAt.dec").unwrap();
        assert_eq!(map_after(&doc, &id)["commandAt"], json!(14.0));
        doc["headPoseMaps"][0]["commandAt"] = json!(1.0);
        apply_board_command(&mut doc, "headPose.map.commandAt.dec").unwrap();
        assert_eq!(map_after(&doc, &id)["commandAt"], json!(-1.0));

        apply_board_command(&mut doc, "headPose.map.point.0.out.inc").unwrap();
        let out = map_after(&doc, &id)["points"][0][1].as_f64().unwrap();
        assert!((out + 590.0).abs() < 1e-9);

        let scrub = apply_board_command(&mut doc, "headPose.map.curve.scrub").unwrap();
        assert_eq!(scrub.side, BoardSideEffect::BeginCurveScrub);

        for _ in 0..12 {
            apply_board_command(&mut doc, "headPose.addMap").unwrap();
        }
        let capped = apply_board_command(&mut doc, "headPose.addMap").unwrap();
        assert!(!capped.changed);
        assert!(capped.note.contains("12"));
        assert!(doc["headPoseMaps"].as_array().unwrap().len() <= 12);
    }

    #[test]
    fn set_head_curve_point_writes_one_axis_and_clamps() {
        let mut doc = json!({
            "headPoseEditId": "yaw1",
            "headPoseMaps": [{
                "id": "yaw1",
                "points": [[-25.0, -600.0], [-5.0, 0.0], [5.0, 0.0], [25.0, 600.0]]
            }]
        });
        let index = set_head_curve_point(&mut doc, 0, None, Some(-500.0)).unwrap();
        assert_eq!(index, 0);
        assert_eq!(doc["headPoseMaps"][0]["points"][0][1], json!(-500.0));
        let scrub = scrub_head_curve_point(&mut doc, 3, 30.0, 700.0).unwrap();
        assert_eq!(scrub, 3);
        assert_eq!(doc["headPoseMaps"][0]["points"][3][0], json!(30.0));
        assert_eq!(doc["headPosePointIndex"], json!(3));
    }

    fn map_after<'a>(doc: &'a Value, id: &str) -> &'a Value {
        doc["headPoseMaps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|map| map["id"].as_str() == Some(id))
            .unwrap()
    }

    #[test]
    fn theme_page_stamps_palette_and_tint_from_material() {
        let doc = json!({
            "customPrimaryColor": "#1E97F3",
            "customSecondaryColor": material::progress_shade_hex("#1E97F3", "primary", 5),
        });
        let dark = theme_cell_stamp(&doc, "pal_primary_9").unwrap();
        let light = theme_cell_stamp(&doc, "pal_primary_1").unwrap();
        assert_eq!(
            dark.background,
            material::shade_hex("#1E97F3", "primary", 9)
        );
        assert_eq!(
            light.background,
            material::shade_hex("#1E97F3", "primary", 1)
        );
        let mid = theme_cell_stamp(&doc, "pal_primary_5").unwrap();
        assert_eq!(mid.label, "S");
        assert_eq!(mid.thickness, Some(3.0));
        let tint = theme_cell_stamp(&doc, "tint_complementary").unwrap();
        assert_eq!(
            tint.background,
            material::tint_hex("#1E97F3", "complementary")
        );
        assert_eq!(
            swatch_color(&doc, "", "theme.tint.analogous1"),
            material::tint_hex("#1E97F3", "analogous1")
        );
        assert!(theme_cell_stamp(&doc, "tint_none").is_none());
    }
}
