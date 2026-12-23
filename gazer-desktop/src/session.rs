//! Live assist flags and the settings keys the boards edit.
//!
//! A change splices that key into the existing file. Other lines stay as they were.
//! A missing file is created on the first write.

use gazer_core::{apply_desktop_settings, write_settings_file, DesktopSettings};
use serde_json::{json, Value};

use crate::settings;

struct Assist {
    look_to_scroll: bool,
    magnifier: bool,
    mag_pick: bool,
    reticle: bool,
    combo_mouse: bool,
    gaze_follow: bool,
    dwell_suspend: bool,
}

struct Frame {
    shift: bool,
    shift_locked: bool,
    ctrl: bool,
    ctrl_locked: bool,
    alt: bool,
    alt_locked: bool,
    win: bool,
    win_locked: bool,
    left: bool,
    middle: bool,
    right: bool,
    any_mod: bool,
}

#[derive(PartialEq)]
struct Pack {
    sequence: &'static [i32],
    rapid: &'static [i32],
    mouse: i32,
    mag: i32,
    blink: i32,
}

const SLOW: Pack = Pack {
    sequence: &[1200, 1000, 800, 600, 400],
    rapid: &[800, 700, 600, 500, 400, 200],
    mouse: 1200,
    mag: 800,
    blink: 250,
};
const NORMAL: Pack = Pack {
    sequence: &[800, 700, 600, 500, 400, 200],
    rapid: &[400, 600, 400, 300, 200, 100],
    mouse: 800,
    mag: 600,
    blink: 200,
};
const FAST: Pack = Pack {
    sequence: &[400, 600, 400, 250, 150, 50],
    rapid: &[100, 600, 400, 250, 150, 50],
    mouse: 400,
    mag: 300,
    blink: 150,
};

pub struct Session {
    assist: Assist,
    frame: Frame,
    doc: Value,
    raw: String,
    desktop: DesktopSettings,
    expanded: bool,
}

impl Session {
    pub fn load() -> Self {
        let raw = settings::settings_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let doc =
            serde_json::from_str(&raw).unwrap_or_else(|_| Value::Object(serde_json::Map::new()));
        let desktop = apply_desktop_settings(&DesktopSettings::default(), &raw);
        Self {
            assist: Assist {
                look_to_scroll: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
            },
            frame: Frame {
                shift: false,
                shift_locked: false,
                ctrl: false,
                ctrl_locked: false,
                alt: false,
                alt_locked: false,
                win: false,
                win_locked: false,
                left: false,
                middle: false,
                right: false,
                any_mod: false,
            },
            doc,
            raw,
            desktop,
            expanded: false,
        }
    }

    pub fn set_expanded(&mut self, expanded: bool) {
        self.expanded = expanded;
    }

    pub fn apply_desktop(&mut self, desktop: &DesktopSettings) {
        self.desktop = desktop.clone().clamped();
    }

    pub fn desktop(&self) -> &DesktopSettings {
        &self.desktop
    }

    pub fn settings_doc(&self) -> &Value {
        &self.doc
    }

    pub fn locked(&self, bind: &str) -> bool {
        let key = bind.trim();
        if key.is_empty() {
            return false;
        }
        let lock_key =
            if key.starts_with("mod.") && !key.ends_with(".locked") && !key.ends_with(".down") {
                format!("{key}.locked")
            } else {
                key.to_string()
            };
        lock_key.ends_with(".locked") && self.prop(&lock_key)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_frame(
        &mut self,
        shift: bool,
        shift_locked: bool,
        ctrl: bool,
        ctrl_locked: bool,
        alt: bool,
        alt_locked: bool,
        win: bool,
        win_locked: bool,
        left: bool,
        middle: bool,
        right: bool,
    ) {
        self.frame = Frame {
            shift,
            shift_locked,
            ctrl,
            ctrl_locked,
            alt,
            alt_locked,
            win,
            win_locked,
            left,
            middle,
            right,
            any_mod: shift || ctrl || alt || win,
        };
    }

    pub fn prop(&self, key: &str) -> bool {
        match key {
            "hover_custom" | "settings.hover.custom.toggle" => self.bool("hoverCustom"),
            "flash_custom" | "settings.flash.custom.toggle" => self.bool("flashCustom"),
            "settings.dwell.slow" => self.preset() == Some(&SLOW),
            "settings.dwell.normal" => self.preset() == Some(&NORMAL),
            "settings.dwell.fast" => self.preset() == Some(&FAST),
            "settings.dwell.custom" => {
                self.preset().is_none() && self.doc.get("dwellSequence").is_some()
            }
            "mod.any" => self.frame.any_mod,
            "mod.shift" => self.frame.shift,
            "mod.shift.down" => self.frame.shift && !self.frame.shift_locked,
            "mod.shift.locked" => self.frame.shift_locked,
            "mod.ctrl" => self.frame.ctrl,
            "mod.ctrl.down" => self.frame.ctrl && !self.frame.ctrl_locked,
            "mod.ctrl.locked" => self.frame.ctrl_locked,
            "mod.alt" => self.frame.alt,
            "mod.alt.down" => self.frame.alt && !self.frame.alt_locked,
            "mod.alt.locked" => self.frame.alt_locked,
            "mod.win" => self.frame.win,
            "mod.win.down" => self.frame.win && !self.frame.win_locked,
            "mod.win.locked" => self.frame.win_locked,
            "mouse.leftHold" => self.frame.left,
            "mouse.middleHold" => self.frame.middle,
            "mouse.rightHold" => self.frame.right,
            "lookToScroll" => self.assist.look_to_scroll,
            "magnifier" => self.assist.magnifier,
            "mouseMoveMagPick" => self.assist.mag_pick,
            "gazeReticle" => self.assist.reticle,
            "comboMouse" => self.assist.combo_mouse,
            "gazeMouseFollow" => self.assist.gaze_follow,
            "dwellSuspend" => self.assist.dwell_suspend,
            "expanded" => self.expanded,
            _ => false,
        }
    }

    pub fn follows_gaze(&self) -> bool {
        self.assist.gaze_follow || self.assist.combo_mouse
    }

    pub fn show_reticle(&self) -> bool {
        self.assist.reticle
    }

    pub fn show_magnifier(&self) -> bool {
        self.assist.magnifier || self.assist.mag_pick
    }

    pub fn look_to_scroll(&self) -> bool {
        self.assist.look_to_scroll
    }

    pub fn dwell_suspended(&self) -> bool {
        self.assist.dwell_suspend
    }

    pub fn dwell_steps(&self) -> Vec<i32> {
        if self.desktop.dwell_sequence.is_empty() {
            NORMAL.sequence.to_vec()
        } else {
            self.desktop.dwell_sequence.clone()
        }
    }

    pub fn scan_ms(&self) -> i32 {
        self.desktop.scan_grace_ms
    }

    pub fn rapid_steps(&self) -> Vec<i32> {
        if self.desktop.rapid_dwell_sequence.is_empty() {
            NORMAL.rapid.to_vec()
        } else {
            self.desktop.rapid_dwell_sequence.clone()
        }
    }

    pub fn dwell_grace_ms(&self) -> i32 {
        self.desktop.dwell_grace_ms
    }

    pub fn key_gravity_size(&self) -> i32 {
        self.desktop.key_gravity_size
    }

    pub fn key_gravity_duration(&self) -> i32 {
        self.desktop.key_gravity_duration
    }

    pub fn layout_auto_close(&self) -> bool {
        self.desktop.layout_auto_close
    }

    pub fn auto_close_idle_ms(&self) -> i32 {
        self.desktop.layout_auto_close_idle_ms
    }

    pub fn auto_close_fade_ms(&self) -> i32 {
        self.desktop.layout_auto_close_fade_ms
    }

    pub fn flash_ms(&self) -> i32 {
        self.doc
            .get("flashMs")
            .and_then(Value::as_i64)
            .map(|ms| ms as i32)
            .unwrap_or(60)
            .max(40)
    }

    pub fn hover_border_weight(&self) -> f32 {
        self.doc
            .get("hoverBorderWeight")
            .and_then(Value::as_i64)
            .map(|weight| weight as f32)
            .unwrap_or(4.0)
            .clamp(0.0, 16.0)
    }

    pub fn hover_custom(&self) -> bool {
        self.bool("hoverCustom")
    }

    pub fn flash_custom(&self) -> bool {
        self.bool("flashCustom")
    }

    pub fn flash_foreground_opacity(&self) -> i32 {
        self.doc
            .get("flashForegroundOpacity")
            .and_then(Value::as_i64)
            .map(|value| value as i32)
            .unwrap_or(60)
            .clamp(0, 100)
    }

    pub fn color_token(&self, key: &str, fallback: &str) -> String {
        self.doc
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or(fallback)
            .to_string()
    }

    pub fn label(&self, key: &str) -> String {
        match self.doc.get(key) {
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

    pub fn toggle(&mut self, key: &str) -> String {
        let flag = match key {
            "lookToScroll" => &mut self.assist.look_to_scroll,
            "magnifier" => &mut self.assist.magnifier,
            "mouseMoveMagPick" => &mut self.assist.mag_pick,
            "gazeReticle" => &mut self.assist.reticle,
            "comboMouse" => &mut self.assist.combo_mouse,
            "gazeMouseFollow" => &mut self.assist.gaze_follow,
            "dwellSuspend" => &mut self.assist.dwell_suspend,
            _ => return key.to_string(),
        };
        *flag = !*flag;
        format!("{key} {}", if *flag { "on" } else { "off" })
    }

    pub fn setting(&mut self, command: &str) -> Result<String, String> {
        if command.starts_with("settings.edit.") {
            return Ok("That editor stays on the Qt settings form".to_string());
        }
        if let Some(name) = command.strip_prefix("settings.dwell.") {
            return self.dwell_preset_command(name);
        }
        if command == "settings.hover.custom.toggle" {
            return self.flip_bool("hoverCustom");
        }
        if command == "settings.flash.custom.toggle" {
            return self.flip_bool("flashCustom");
        }
        if let Some(rest) = command.strip_prefix("settings.nudge.") {
            return self.nudge(rest);
        }
        Ok(command.to_string())
    }

    fn bool(&self, key: &str) -> bool {
        self.doc.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn preset(&self) -> Option<&'static Pack> {
        let sequence = self.dwell_steps();
        [&SLOW, &NORMAL, &FAST]
            .into_iter()
            .find(|pack| pack.sequence == sequence.as_slice())
    }

    fn dwell_preset_command(&mut self, name: &str) -> Result<String, String> {
        let pack = match name {
            "slow" => SLOW,
            "normal" => NORMAL,
            "fast" => FAST,
            "custom" | "custom.save" | "custom.restore" => {
                return Ok("Custom timing stays on the Qt form".to_string());
            }
            _ => return Ok(name.to_string()),
        };
        self.desktop.dwell_sequence = pack.sequence.to_vec();
        self.desktop.rapid_dwell_sequence = pack.rapid.to_vec();
        self.desktop.mouse_move_dwell_ms = pack.mouse;
        self.desktop.mag_pick_dwell_ms = pack.mag;
        self.desktop.dwell_grace_ms = pack.blink;
        self.put_all(&[
            ("dwellSequence", json!(pack.sequence)),
            ("rapidDwellSequence", json!(pack.rapid)),
            ("mouseMoveDwellMs", json!(pack.mouse)),
            ("magPickDwellMs", json!(pack.mag)),
            ("dwellGraceMs", json!(pack.blink)),
        ])?;
        Ok(format!("Dwell: {name}"))
    }

    fn flip_bool(&mut self, key: &str) -> Result<String, String> {
        let next = !self.bool(key);
        self.put(key, json!(next))?;
        Ok(format!("{key} {}", if next { "on" } else { "off" }))
    }

    fn nudge(&mut self, rest: &str) -> Result<String, String> {
        let (key, dir) = if let Some(key) = rest.strip_suffix(".inc") {
            (key, 1.0)
        } else if let Some(key) = rest.strip_suffix(".dec") {
            (key, -1.0)
        } else {
            return Ok(rest.to_string());
        };
        let step = if key.ends_with("Ms") { 20.0 } else { 1.0 };
        let next = self.doc.get(key).and_then(Value::as_f64).unwrap_or(0.0) + dir * step;
        let value = if key.ends_with("Ms") || next.fract() == 0.0 {
            json!(next as i64)
        } else {
            json!(next)
        };
        self.put(key, value)?;
        Ok(format!("{key} {}", self.label(key)))
    }

    fn put(&mut self, key: &str, value: Value) -> Result<(), String> {
        self.put_all(&[(key, value)])
    }

    fn put_all(&mut self, pairs: &[(&str, Value)]) -> Result<(), String> {
        for (key, value) in pairs {
            self.doc[*key] = value.clone();
            self.raw = splice(&self.raw, key, value);
        }
        let Some(path) = settings::settings_file() else {
            return Err("AppData is not set".to_string());
        };
        write_settings_file(&path, &self.raw)
    }
}

fn splice(document: &str, key: &str, value: &Value) -> String {
    let rendered = serde_json::to_string(value).unwrap_or_else(|_| "null".to_string());
    let needle = format!("\"{key}\"");
    if let Some(at) = document.find(&needle) {
        let colon = skip_ws(document, at + needle.len());
        if document.as_bytes().get(colon) == Some(&b':') {
            let value_at = skip_ws(document, colon + 1);
            let end = json_value_end(document, value_at);
            return format!("{}{rendered}{}", &document[..value_at], &document[end..]);
        }
    }
    let Some(end) = document.rfind('}') else {
        return format!("{{\"{key}\": {rendered}}}");
    };
    let head = document[..end].trim_end();
    let comma = head
        .chars()
        .rev()
        .find(|ch| !ch.is_whitespace())
        .is_some_and(|ch| ch != '{');
    format!(
        "{head}{} \"{key}\": {rendered}\n{}",
        if comma { "," } else { "" },
        &document[end..]
    )
}

fn skip_ws(text: &str, mut index: usize) -> usize {
    let bytes = text.as_bytes();
    while index < bytes.len() && matches!(bytes[index], b' ' | b'\n' | b'\r' | b'\t') {
        index += 1;
    }
    index
}

fn json_value_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    if start >= bytes.len() {
        return start;
    }
    match bytes[start] {
        b'"' => string_end(bytes, start),
        b'{' | b'[' => nested_end(bytes, start),
        _ => {
            let mut index = start;
            while index < bytes.len()
                && !matches!(
                    bytes[index],
                    b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t'
                )
            {
                index += 1;
            }
            index
        }
    }
}

fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == b'"' {
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

fn nested_end(bytes: &[u8], start: usize) -> usize {
    let mut depth = 0;
    let mut in_string = false;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_splice_changes_one_key_and_leaves_the_other_line() {
        let raw = "{\n  \"scanGraceMs\": 100,\n  \"dwellMs\": 800\n}\n";
        let next = splice(raw, "scanGraceMs", &json!(120));
        assert!(next.contains("\"scanGraceMs\": 120"));
        assert!(next.contains("\"dwellMs\": 800"));
        assert!(!next.contains("\"scanGraceMs\": 100"));
    }

    #[test]
    fn live_desktop_settings_drive_scan_and_dwell() {
        let mut session = Session {
            assist: Assist {
                look_to_scroll: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
            },
            frame: Frame {
                shift: false,
                shift_locked: false,
                ctrl: false,
                ctrl_locked: false,
                alt: false,
                alt_locked: false,
                win: false,
                win_locked: false,
                left: false,
                middle: false,
                right: false,
                any_mod: false,
            },
            doc: Value::Object(serde_json::Map::new()),
            raw: String::new(),
            desktop: gazer_core::DesktopSettings::default(),
            expanded: false,
        };
        let desktop = gazer_core::DesktopSettings {
            scan_grace_ms: 180,
            dwell_sequence: vec![900, 300],
            ..gazer_core::DesktopSettings::default()
        };
        session.apply_desktop(&desktop);
        assert_eq!(session.scan_ms(), 180);
        assert_eq!(session.dwell_steps(), vec![900, 300]);
    }

    #[test]
    fn visible_when_props_cover_expanded_and_dwell_suspend() {
        let mut session = Session {
            assist: Assist {
                look_to_scroll: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
            },
            frame: Frame {
                shift: false,
                shift_locked: false,
                ctrl: false,
                ctrl_locked: false,
                alt: false,
                alt_locked: false,
                win: false,
                win_locked: false,
                left: false,
                middle: false,
                right: false,
                any_mod: false,
            },
            doc: Value::Object(serde_json::Map::new()),
            raw: String::new(),
            desktop: gazer_core::DesktopSettings::default(),
            expanded: false,
        };
        assert!(!session.prop("expanded"));
        assert!(!session.prop("dwellSuspend"));
        session.set_expanded(true);
        session.toggle("dwellSuspend");
        assert!(session.prop("expanded"));
        assert!(session.prop("dwellSuspend"));
        assert!(!session.prop("missing"));
    }
}
