//! Live assist flags and the settings keys the boards edit.
//!
//! A change splices that key into the existing file. Other lines stay as they were.
//! A missing file is created on the first write.

use gazer_core::{
    apply_board_command, apply_desktop_settings, set_color, set_numeric, setting_label,
    setting_prop, slider_ratio, swatch_color, write_settings_file, BoardSideEffect,
    DesktopSettings,
};
use serde_json::{json, Value};

use crate::settings;

struct Assist {
    look_to_scroll: bool,
    look_to_mouse: bool,
    look_to_left: bool,
    look_to_right: bool,
    magnifier: bool,
    mag_pick: bool,
    reticle: bool,
    combo_mouse: bool,
    gaze_follow: bool,
    dwell_suspend: bool,
    click_loop: bool,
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

struct Editor {
    key: String,
    buffer: String,
    color: bool,
}

pub struct Session {
    assist: Assist,
    frame: Frame,
    doc: Value,
    raw: String,
    desktop: DesktopSettings,
    expanded: bool,
    editor: Option<Editor>,
    pending_recenter: bool,
    pending_editor: bool,
    pending_scroll: Option<i32>,
    compose_topic: String,
    board_actions: bool,
    history_open: bool,
    spoken: Vec<String>,
    predictions: Vec<String>,
    undo: Vec<(String, i32)>,
    redo: Vec<(String, i32)>,
    editor_dirty: bool,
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
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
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
            editor: None,
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            compose_topic: "starter-everyday".to_string(),
            board_actions: false,
            history_open: false,
            spoken: Vec::new(),
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
        }
    }

    #[cfg(test)]
    pub fn blank() -> Self {
        Self {
            assist: Assist {
                look_to_scroll: false,
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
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
            desktop: DesktopSettings::default(),
            expanded: false,
            editor: None,
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            compose_topic: "starter-everyday".to_string(),
            board_actions: false,
            history_open: false,
            spoken: Vec::new(),
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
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
            "lookToMouse" => self.assist.look_to_mouse,
            "lookToLeftStick" => self.assist.look_to_left,
            "lookToRightStick" => self.assist.look_to_right,
            "magnifier" => self.assist.magnifier,
            "mouseMoveMagPick" => self.assist.mag_pick,
            "gazeReticle" => self.assist.reticle,
            "comboMouse" => self.assist.combo_mouse,
            "gazeMouseFollow" => self.assist.gaze_follow,
            "dwellSuspend" => self.assist.dwell_suspend,
            "mouseMoveToGazeClickLoop" => self.assist.click_loop,
            "expanded" => self.expanded,
            "headPose.enabled" => self.desktop.head.enabled,
            name if name.starts_with("soundboard.topic.") => {
                name.trim_start_matches("soundboard.topic.") == self.compose_topic
            }
            "compose.boardActions" => self.board_actions,
            "compose.history" => self.history_open,
            other => setting_prop(&self.doc, other).unwrap_or(false),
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

    pub fn look_to_mouse(&self) -> bool {
        self.assist.look_to_mouse
    }

    pub fn look_to_left(&self) -> bool {
        self.assist.look_to_left
    }

    pub fn look_to_right(&self) -> bool {
        self.assist.look_to_right
    }

    pub fn combo_mouse(&self) -> bool {
        self.assist.combo_mouse
    }

    pub fn gaze_follow(&self) -> bool {
        self.assist.gaze_follow
    }

    pub fn mag_pick(&self) -> bool {
        self.assist.mag_pick
    }

    pub fn click_loop(&self) -> bool {
        self.assist.click_loop
    }

    pub fn set_click_loop(&mut self, on: bool) {
        self.assist.click_loop = on;
    }

    pub fn set_look_to_scroll(&mut self, on: bool) {
        self.assist.look_to_scroll = on;
    }

    pub fn set_look_to_mouse(&mut self, on: bool) {
        self.assist.look_to_mouse = on;
    }

    pub fn set_look_to_left(&mut self, on: bool) {
        self.assist.look_to_left = on;
    }

    pub fn set_look_to_right(&mut self, on: bool) {
        self.assist.look_to_right = on;
    }

    pub fn mouse_move_dwell_ms(&self) -> i32 {
        self.desktop.mouse_move_dwell_ms
    }

    pub fn mag_pick_dwell_ms(&self) -> i32 {
        self.desktop.mag_pick_dwell_ms
    }

    pub fn show_splash(&self) -> bool {
        self.doc
            .get("showSplash")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    pub fn mag_follow_token(&self) -> &str {
        self.doc
            .get("magFollow")
            .and_then(Value::as_str)
            .unwrap_or("smooth")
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
        if self
            .doc
            .get("hoverCustom")
            .and_then(Value::as_bool)
            .is_some()
        {
            return self.bool("hoverCustom");
        }
        if let Some(use_progress) = self
            .doc
            .get("hoverUseProgressColor")
            .and_then(Value::as_bool)
        {
            return !use_progress;
        }
        false
    }

    pub fn progress_style(&self) -> gazer_core::page::ProgressStyle {
        style_from_flags(gazer_core::progress_style_flags(&self.doc, false))
    }

    pub fn mouse_progress_style(&self) -> gazer_core::page::ProgressStyle {
        style_from_flags(gazer_core::progress_style_flags(&self.doc, true))
    }

    pub fn mouse_pick_style(&self) -> i32 {
        gazer_core::mouse_pick_flags(&self.doc)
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
        setting_label(&self.doc, key)
    }

    pub fn slider_ratio(&self, key: &str) -> f32 {
        slider_ratio(&self.doc, key)
    }

    pub fn swatch_color(&self, setting_key: &str, bind: &str) -> String {
        swatch_color(&self.doc, setting_key, bind)
    }

    pub fn set_dwell_suspend(&mut self, on: bool) {
        self.assist.dwell_suspend = on;
    }

    pub fn compose_topic(&self) -> &str {
        &self.compose_topic
    }

    pub fn set_compose_topic(&mut self, id: &str) {
        if !id.is_empty() {
            self.compose_topic = id.to_string();
            self.history_open = false;
        }
    }

    pub fn history_open(&self) -> bool {
        self.history_open
    }

    pub fn set_history_open(&mut self, open: bool) {
        self.history_open = open;
        if open {
            self.board_actions = false;
        }
    }

    pub fn spoken(&self) -> &[String] {
        &self.spoken
    }

    pub fn remember_spoken(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.spoken.retain(|line| line != text);
        self.spoken.insert(0, text.to_string());
        self.spoken.truncate(24);
    }

    pub fn spoken_line(&self, index: usize) -> Option<String> {
        self.spoken.get(index).cloned()
    }

    pub fn board_actions(&self) -> bool {
        self.board_actions
    }

    pub fn toggle_board_actions(&mut self) {
        self.board_actions = !self.board_actions;
        if self.board_actions {
            self.history_open = false;
        }
    }

    pub fn set_predictions(&mut self, words: Vec<String>) {
        self.predictions = words;
    }

    pub fn prediction(&self, index: usize) -> Option<String> {
        self.predictions.get(index).cloned()
    }

    pub fn remember_phrase(&mut self, text: &str) {
        self.undo.push((text.to_string(), 0));
        self.redo.clear();
    }

    pub fn compose_history(&mut self, command: &str) -> String {
        if command == "compose.undo" {
            if let Some((text, caret)) = self.undo.pop() {
                self.redo.push((text.clone(), caret));
                return format!("undo:{caret}:{text}");
            }
        } else if let Some((text, caret)) = self.redo.pop() {
            self.undo.push((text.clone(), caret));
            return format!("redo:{caret}:{text}");
        }
        command.to_string()
    }

    pub fn take_recenter(&mut self) -> bool {
        let pending = self.pending_recenter;
        self.pending_recenter = false;
        pending
    }

    pub fn take_open_editor(&mut self) -> bool {
        let pending = self.pending_editor;
        self.pending_editor = false;
        pending
    }

    pub fn take_scroll(&mut self) -> Option<i32> {
        self.pending_scroll.take()
    }

    pub fn take_editor_dirty(&mut self) -> bool {
        let dirty = self.editor_dirty;
        self.editor_dirty = false;
        dirty
    }

    pub fn editor_page(&self) -> Option<gazer_core::page::PageDocument> {
        let editor = self.editor.as_ref()?;
        if editor.color {
            Some(crate::commands::color_page(&editor.key, &editor.buffer))
        } else {
            Some(crate::commands::numpad_page(&editor.key, &editor.buffer))
        }
    }

    pub fn persist_head(&mut self, head: &gazer_core::HeadConfig) -> Result<(), String> {
        self.desktop.head = head.clone();
        if let Some(object) = self.doc.as_object_mut() {
            head.write_into(object);
        }
        self.raw = serde_json::to_string_pretty(&self.doc).unwrap_or_else(|_| self.raw.clone());
        self.write_raw()
    }

    pub fn toggle(&mut self, key: &str) -> String {
        let flag = match key {
            "lookToScroll" => &mut self.assist.look_to_scroll,
            "lookToMouse" => &mut self.assist.look_to_mouse,
            "lookToLeftStick" => &mut self.assist.look_to_left,
            "lookToRightStick" => &mut self.assist.look_to_right,
            "magnifier" => &mut self.assist.magnifier,
            "mouseMoveMagPick" => &mut self.assist.mag_pick,
            "gazeReticle" => &mut self.assist.reticle,
            "comboMouse" => &mut self.assist.combo_mouse,
            "gazeMouseFollow" => &mut self.assist.gaze_follow,
            "dwellSuspend" => &mut self.assist.dwell_suspend,
            "mouseMoveToGazeClickLoop" => &mut self.assist.click_loop,
            _ => return key.to_string(),
        };
        *flag = !*flag;
        let on = *flag;
        if key == "magnifier" && on {
            self.assist.reticle = false;
        }
        if key == "gazeReticle" && on {
            self.assist.magnifier = false;
        }
        format!("{key} {}", if on { "on" } else { "off" })
    }

    pub fn setting(&mut self, command: &str) -> Result<String, String> {
        if let Some(note) = self.editor_command(command)? {
            return Ok(note);
        }
        let Some(outcome) = apply_board_command(&mut self.doc, command) else {
            return Ok(command.to_string());
        };
        match outcome.side {
            BoardSideEffect::OpenNumpad(key) => {
                self.editor_dirty = true;
                let buffer = match self.doc.get(&key) {
                    Some(Value::Number(number)) => number.to_string(),
                    Some(Value::Array(items)) => items
                        .iter()
                        .filter_map(|item| item.as_i64().map(|n| n.to_string()))
                        .collect::<Vec<_>>()
                        .join(", "),
                    Some(Value::String(text)) => text.clone(),
                    _ => String::new(),
                };
                self.editor = Some(Editor {
                    key,
                    buffer,
                    color: false,
                });
            }
            BoardSideEffect::OpenColor(key) => {
                self.editor_dirty = true;
                let buffer = swatch_color(&self.doc, &key, "");
                self.editor = Some(Editor {
                    key,
                    buffer,
                    color: true,
                });
            }
            BoardSideEffect::OpenEditor => self.pending_editor = true,
            BoardSideEffect::RecenterHead => self.pending_recenter = true,
            BoardSideEffect::ResetAll => {}
            BoardSideEffect::Scroll(delta) => self.pending_scroll = Some(delta),
            BoardSideEffect::None => {}
        }
        if outcome.changed {
            self.refresh_from_doc()?;
        }
        Ok(outcome.note)
    }

    fn editor_command(&mut self, command: &str) -> Result<Option<String>, String> {
        if command.starts_with("settings.numpad.") {
            return self.numpad_command(command).map(Some);
        }
        if command.starts_with("settings.color.") || command.starts_with("settings.hex.") {
            return self.color_command(command).map(Some);
        }
        Ok(None)
    }

    fn numpad_command(&mut self, command: &str) -> Result<String, String> {
        let Some(editor) = self.editor.as_mut() else {
            return Ok(command.to_string());
        };
        if editor.color {
            return Ok(command.to_string());
        }
        if let Some(digit) = command.strip_prefix("settings.numpad.digit.") {
            editor.buffer.push_str(digit);
            let note = editor.buffer.clone();
            self.editor_dirty = true;
            return Ok(note);
        }
        match command {
            "settings.numpad.period" => {
                if !editor.buffer.contains('.') {
                    editor.buffer.push('.');
                }
            }
            "settings.numpad.minus" => {
                if editor.buffer.starts_with('-') {
                    editor.buffer.remove(0);
                } else {
                    editor.buffer.insert(0, '-');
                }
            }
            "settings.numpad.backspace" => {
                editor.buffer.pop();
            }
            "settings.numpad.clear" => editor.buffer.clear(),
            "settings.numpad.reset" => {
                editor.buffer = setting_label(&self.doc, &editor.key);
            }
            "settings.numpad.cancel" => {
                self.editor = None;
                self.editor_dirty = true;
                return Ok("Cancel".to_string());
            }
            "settings.numpad.save" => {
                let key = editor.key.clone();
                let buffer = editor.buffer.clone();
                let label = set_numeric(&mut self.doc, &key, &buffer)?;
                self.editor = None;
                self.editor_dirty = true;
                self.refresh_from_doc()?;
                return Ok(label);
            }
            _ => {}
        }
        self.editor_dirty = true;
        Ok(self
            .editor
            .as_ref()
            .map(|editor| editor.buffer.clone())
            .unwrap_or_default())
    }

    pub fn color_draft(&self) -> Option<&str> {
        self.editor
            .as_ref()
            .filter(|editor| editor.color)
            .map(|editor| editor.buffer.as_str())
    }

    pub fn set_color_draft(&mut self, hex: &str) {
        if let Some(editor) = self.editor.as_mut().filter(|editor| editor.color) {
            if editor.buffer != hex {
                editor.buffer = hex.to_string();
                self.editor_dirty = true;
            }
        }
    }

    pub fn pick_color_field(&mut self, rect: gazer_core::page::BoardRect, x: f64, y: f64) {
        let Some(hex) = self.color_draft().map(str::to_string) else {
            return;
        };
        let color =
            crate::theme::parse_css_color(&hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (h, _, _, a) = crate::theme::rgb_to_hsv(color);
        let field_x = rect.x + 2.0;
        let field_y = rect.y + 2.0;
        let field_w = (rect.w - 4.0).max(1.0);
        let field_h = (rect.h - 4.0).max(1.0);
        let handle = (field_w.min(field_h) * 0.035).clamp(7.0, 12.0);
        let span_x = (field_w - 2.0 * handle).max(1.0);
        let span_y = (field_h - 2.0 * handle).max(1.0);
        let s = ((x - field_x - handle) / span_x).clamp(0.0, 1.0);
        let v = (1.0 - (y - field_y - handle) / span_y).clamp(0.0, 1.0);
        let next =
            crate::theme::hsv_to_rgb(h, (s * 255.0).round() as u8, (v * 255.0).round() as u8, a);
        self.set_color_draft(&crate::theme::hex_of(next));
    }

    pub fn pick_color_slider(&mut self, channel: &str, t: f64) {
        let Some(hex) = self.color_draft().map(str::to_string) else {
            return;
        };
        let mut color =
            crate::theme::parse_css_color(&hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (_, s, v, _) = crate::theme::rgb_to_hsv(color);
        let t = t.clamp(0.0, 1.0);
        match channel {
            "h" => {
                color = crate::theme::hsv_to_rgb((t * 359.0).round() as i32, s, v, color.a);
            }
            "a" => {
                color.a = (t * 255.0).round() as u8;
            }
            _ => return,
        }
        self.set_color_draft(&crate::theme::hex_of(color));
    }

    fn color_command(&mut self, command: &str) -> Result<String, String> {
        if let Some(index) = command.strip_prefix("settings.color.palette.") {
            if let (Some(editor), Ok(index)) = (self.editor.as_mut(), index.parse::<usize>()) {
                let alpha = crate::theme::parse_css_color(&editor.buffer)
                    .map(|color| color.a)
                    .unwrap_or(255);
                if let Some(color) = crate::theme::picker_palette_color(index, alpha) {
                    editor.buffer = crate::theme::hex_of(color);
                    let note = editor.buffer.clone();
                    self.editor_dirty = true;
                    return Ok(note);
                }
            }
        }
        if let Some(dir) = command.strip_prefix("settings.color.nudge.") {
            return self.nudge_color_channel(dir);
        }
        if let Some(dir) = command.strip_prefix("settings.color.field.") {
            return self.nudge_color_field(dir);
        }
        match command {
            "settings.color.cancel" | "settings.hex.cancel" => {
                self.editor = None;
                self.editor_dirty = true;
                Ok("Cancel".to_string())
            }
            "settings.color.save" | "settings.hex.save" => {
                let Some(editor) = self.editor.as_ref() else {
                    return Ok(command.to_string());
                };
                let key = editor.key.clone();
                let buffer = editor.buffer.clone();
                let hex = set_color(&mut self.doc, &key, &buffer)?;
                self.editor = None;
                self.editor_dirty = true;
                self.refresh_from_doc()?;
                Ok(hex)
            }
            "settings.color.editHex" => Ok(self
                .editor
                .as_ref()
                .map(|editor| editor.buffer.clone())
                .unwrap_or_default()),
            _ => Ok(command.to_string()),
        }
    }

    fn nudge_color_channel(&mut self, rest: &str) -> Result<String, String> {
        let Some(editor) = self.editor.as_mut().filter(|editor| editor.color) else {
            return Ok(rest.to_string());
        };
        let (channel, dir) = if let Some(channel) = rest.strip_suffix(".inc") {
            (channel, 1)
        } else if let Some(channel) = rest.strip_suffix(".dec") {
            (channel, -1)
        } else {
            return Ok(rest.to_string());
        };
        let mut color = crate::theme::parse_css_color(&editor.buffer)
            .unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (h, s, v, a) = crate::theme::rgb_to_hsv(color);
        match channel {
            "h" => {
                let next = (h + dir).rem_euclid(360);
                color = crate::theme::hsv_to_rgb(next, s, v, a);
            }
            "a" => {
                let pct = ((f32::from(a) * 100.0) / 255.0).round() as i32;
                let next = (pct + dir).clamp(0, 100);
                color.a = ((next as f32) * 255.0 / 100.0).round() as u8;
            }
            _ => return Ok(rest.to_string()),
        }
        editor.buffer = crate::theme::hex_of(color);
        self.editor_dirty = true;
        Ok(editor.buffer.clone())
    }

    fn nudge_color_field(&mut self, dir: &str) -> Result<String, String> {
        let Some(editor) = self.editor.as_mut().filter(|editor| editor.color) else {
            return Ok(dir.to_string());
        };
        let mut color = crate::theme::parse_css_color(&editor.buffer)
            .unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (h, s, v, a) = crate::theme::rgb_to_hsv(color);
        let pct = |value: u8| ((f32::from(value) * 100.0) / 255.0).round() as i32;
        let from_pct = |value: i32| ((value.clamp(0, 100) as f32) * 255.0 / 100.0).round() as u8;
        let (ds, dv) = match dir {
            "up" => (0, 1),
            "down" => (0, -1),
            "left" => (-1, 0),
            "right" => (1, 0),
            _ => return Ok(dir.to_string()),
        };
        color = crate::theme::hsv_to_rgb(h, from_pct(pct(s) + ds), from_pct(pct(v) + dv), a);
        editor.buffer = crate::theme::hex_of(color);
        self.editor_dirty = true;
        Ok(editor.buffer.clone())
    }

    fn refresh_from_doc(&mut self) -> Result<(), String> {
        self.raw = serde_json::to_string_pretty(&self.doc).unwrap_or_else(|_| "{}".to_string());
        self.desktop = apply_desktop_settings(&DesktopSettings::default(), &self.raw);
        self.write_raw()
    }

    #[cfg(test)]
    fn write_raw(&self) -> Result<(), String> {
        Ok(())
    }

    #[cfg(not(test))]
    fn write_raw(&self) -> Result<(), String> {
        let Some(path) = settings::settings_file() else {
            return Ok(());
        };
        write_settings_file(&path, &self.raw)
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

    #[allow(dead_code)]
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

    #[allow(dead_code)]
    fn flip_bool(&mut self, key: &str) -> Result<String, String> {
        let next = !self.bool(key);
        self.put(key, json!(next))?;
        Ok(format!("{key} {}", if next { "on" } else { "off" }))
    }

    #[allow(dead_code)]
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

    #[allow(dead_code)]
    fn put(&mut self, key: &str, value: Value) -> Result<(), String> {
        self.put_all(&[(key, value)])
    }

    #[allow(dead_code)]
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

fn style_from_flags(flags: (bool, bool, bool)) -> gazer_core::page::ProgressStyle {
    gazer_core::page::ProgressStyle {
        radial: flags.0,
        pie: flags.1,
        fill: flags.2,
        fill_dir: gazer_core::page::FillDir::Center,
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
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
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
            editor: None,
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            compose_topic: "starter-everyday".to_string(),
            board_actions: false,
            history_open: false,
            spoken: Vec::new(),
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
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
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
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
            editor: None,
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            compose_topic: "starter-everyday".to_string(),
            board_actions: false,
            history_open: false,
            spoken: Vec::new(),
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
        };
        assert!(!session.prop("expanded"));
        assert!(!session.prop("dwellSuspend"));
        session.set_expanded(true);
        session.toggle("dwellSuspend");
        assert!(session.prop("expanded"));
        assert!(session.prop("dwellSuspend"));
        assert!(!session.prop("missing"));
    }

    #[test]
    fn settings_toggle_step_theme_and_reset() {
        let mut session = Session::blank();
        session.setting("settings.hover.custom.toggle").unwrap();
        assert!(session.prop("settings.hover.custom.toggle"));
        session.setting("settings.nudge.scanGraceMs.inc").unwrap();
        assert_eq!(session.label("scanGraceMs"), "120 ms");
        session.setting("theme.dark").unwrap();
        session.setting("theme.light").unwrap();
        assert!(session.prop("theme.light"));
        session.setting("settings.reset").unwrap();
        assert!(session.prop("theme.dark"));
        session.setting("settings.edit.scanGraceMs").unwrap();
        assert!(session.editor_page().is_some());
        session.setting("settings.numpad.clear").unwrap();
        session.setting("settings.numpad.digit.2").unwrap();
        session.setting("settings.numpad.digit.0").unwrap();
        session.setting("settings.numpad.digit.0").unwrap();
        session.setting("settings.numpad.save").unwrap();
        assert_eq!(session.label("scanGraceMs"), "200 ms");
    }

    #[test]
    fn color_picker_uses_the_full_palette_and_keeps_alpha() {
        let mut session = Session::blank();
        session
            .setting("settings.edit.color.customPrimaryColor")
            .unwrap();
        session.setting("settings.color.nudge.a.dec").unwrap();
        session.setting("settings.color.palette.0").unwrap();
        let draft = session.color_draft().unwrap().to_string();
        assert!(draft.starts_with('#') && draft.len() == 9, "{draft}");
        session.setting("settings.color.field.right").unwrap();
        session.setting("settings.color.save").unwrap();
        let saved = session
            .settings_doc()
            .get("customPrimaryColor")
            .and_then(|value| value.as_str())
            .unwrap();
        assert!(saved.starts_with('#'));
    }
}
