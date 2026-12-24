//! Live settings-board values and mutations on a `settings.json` object.
//!
//! Specs match `AppSettings` `kIntSpecs` / `kDoubleSpecs`. Labels, binds, and
//! slider ratios feed the shipped `main_settings_*.xml` boards.

use serde_json::{json, Map, Value};

use crate::{
    apply_desktop_settings, apply_speak_settings, default_dwell_sequence,
    default_rapid_dwell_sequence, material, DesktopSettings, SpeakSettings,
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
    OpenEditor,
    RecenterHead,
    ResetAll,
    Scroll(i32),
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
        _ => None,
    }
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
    if command == "settings.harper.dict.add" || command == "settings.harper.replace.add" {
        return Some(ApplyOutcome::note(
            "Use the Language settings form to add a row",
        ));
    }
    if command.starts_with("settings.harper.dict.remove.")
        || command.starts_with("settings.harper.replace.remove.")
    {
        return Some(ApplyOutcome::note(command));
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
    if command == "settings.session.showSplash.play" {
        return Some(ApplyOutcome::note("Splash"));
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
    if command.starts_with("settings.speech.")
        || command.starts_with("settings.update.")
        || command.starts_with("settings.vigem.")
        || command == "settings.import"
        || command == "settings.export"
        || command.starts_with("settings.numpad.")
        || command.starts_with("settings.array.")
        || command.starts_with("settings.color.")
        || command.starts_with("settings.hex.")
    {
        return Some(ApplyOutcome::note(command));
    }
    if command.starts_with("settings.") {
        return Some(ApplyOutcome::note(command));
    }
    None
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
                BoardSideEffect::OpenNumpad("dwellSequence".into()),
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
        set_str(doc, "headPoseChartAxis", axis);
        return ApplyOutcome::changed(format!("Chart {axis}"));
    }
    if rest == "addMap" || rest.starts_with("axis.") && rest.ends_with(".add") {
        add_head_map(doc);
        return ApplyOutcome::changed("Added head map");
    }
    if let Some(id) = rest.strip_prefix("chart.map.") {
        set_str(doc, "headPoseChartMap", id);
        return ApplyOutcome::changed(format!("Chart map {id}"));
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
    if rest == "selectAll" || rest == "deselectAll" || rest == "resetSelected" || rest == "search" {
        if rest == "resetSelected" {
            factory_reset(doc);
            return ApplyOutcome::changed("Reset selected");
        }
        return ApplyOutcome::note(format!("settings.defaults.{rest}"));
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

fn add_head_map(doc: &mut Value) {
    ensure_object(doc);
    let axis = json_str(doc, "headPoseChartAxis", "yaw").to_string();
    let maps = doc
        .as_object_mut()
        .unwrap()
        .entry("headPoseMaps")
        .or_insert_with(|| json!([]));
    let Some(list) = maps.as_array_mut() else {
        return;
    };
    let id = format!("map{}", list.len() + 1);
    list.push(json!({
        "id": id,
        "enabled": true,
        "source": axis,
        "dest": "mouseX",
        "points": [[-30.0, -600.0], [-5.0, 0.0], [5.0, 0.0], [30.0, 600.0]],
    }));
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
