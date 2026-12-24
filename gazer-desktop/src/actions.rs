//! Phrase edits and pointer actions for one dwell.
//!
//! Speak-page keys change the compose phrase. Other pages type into the OS.
//! Mouse clicks, nudges, and scrolls use `SendInput`.

use gazer_core::page::{BoardEffect, ClickKind, ModEdge, ModifierState, TypedText};

use crate::inject;
use crate::phrase::{apply_live_key, LiveKey, PhraseState};

/// Apply a `volume.*` command to the Speak output endpoint.
pub fn volume_command(session: &mut crate::session::Session, name: &str) -> String {
    session
        .apply_volume_command(name)
        .unwrap_or_else(|| "Volume".to_string())
}

const MOVE_STEPS: [i32; 6] = [1, 5, 10, 20, 50, 100];
const SCROLL_STEPS: [i32; 4] = [1, 3, 6, 10];

pub struct Phrase {
    pub text: String,
    pub caret_utf16: i32,
    pub punct_undo: bool,
    pub shift: bool,
    pub sel_start: i32,
    pub sel_end: i32,
}

impl Phrase {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            caret_utf16: 0,
            punct_undo: false,
            shift: false,
            sel_start: -1,
            sel_end: -1,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.caret_utf16 = 0;
        self.punct_undo = false;
        self.sel_start = -1;
        self.sel_end = -1;
    }

    pub fn selected_text(&self) -> String {
        if self.sel_start < 0 || self.sel_end <= self.sel_start {
            return String::new();
        }
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let start = (self.sel_start as usize).min(units.len());
        let end = (self.sel_end as usize).min(units.len());
        String::from_utf16_lossy(&units[start..end])
    }

    pub fn clear_selection(&mut self) {
        self.sel_start = -1;
        self.sel_end = -1;
    }

    pub(crate) fn backspace(&mut self) {
        let state = self.snapshot();
        if let Some(next) = apply_live_key(&state, LiveKey::Backspace, &[]) {
            self.adopt(next);
            return;
        }
        let mut units: Vec<u16> = self.text.encode_utf16().collect();
        let at = (self.caret_utf16 as usize).min(units.len());
        if at > 0 {
            units.remove(at - 1);
            self.caret_utf16 = (at - 1) as i32;
        }
        self.text = String::from_utf16_lossy(&units);
        self.punct_undo = false;
    }

    pub(crate) fn delete_word(&mut self) {
        let edit = gazer_core::delete_word_before(&self.text, self.caret_utf16);
        self.text = edit.text;
        self.caret_utf16 = edit.caret;
        self.punct_undo = false;
    }

    pub(crate) fn insert(&mut self, text: &str) {
        let mut chars = text.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            let state = self.snapshot();
            if let Some(next) = apply_live_key(&state, LiveKey::Char(ch), &[]) {
                self.adopt(next);
                return;
            }
            let (next, caret) = crate::phrase::replace_utf16(
                &self.text,
                self.caret_utf16,
                self.caret_utf16,
                &ch.to_string(),
            );
            self.text = next;
            self.caret_utf16 = caret;
            self.punct_undo = false;
            return;
        }
        let (next, caret) =
            crate::phrase::replace_utf16(&self.text, self.caret_utf16, self.caret_utf16, text);
        self.text = next;
        self.caret_utf16 = caret;
        self.punct_undo = false;
    }

    pub(crate) fn snapshot(&self) -> PhraseState {
        PhraseState {
            text: self.text.clone(),
            caret_utf16: self.caret_utf16,
            punct_undo: self.punct_undo,
        }
    }

    pub(crate) fn adopt(&mut self, next: PhraseState) {
        self.text = next.text;
        self.caret_utf16 = next.caret_utf16;
        self.punct_undo = next.punct_undo;
    }
}

pub struct Mods {
    state: ModifierState,
    now_ms: i64,
}

impl Mods {
    pub fn new() -> Self {
        Self {
            state: ModifierState::default(),
            now_ms: 0,
        }
    }

    pub fn set_now(&mut self, now_ms: i64) {
        self.now_ms = now_ms;
    }

    pub fn down(&self, key: &str) -> bool {
        self.state.is_held(key)
    }

    pub fn locked(&self, key: &str) -> bool {
        self.state.is_locked(key)
    }

    pub fn apply_edges(edges: Vec<ModEdge>) -> Result<(), String> {
        for edge in edges {
            if edge.down {
                inject::key_down(&edge.key)?;
            } else {
                inject::key_up(&edge.key)?;
            }
        }
        Ok(())
    }

    pub fn release_all(&mut self) -> Result<(), String> {
        Self::apply_edges(self.state.release_all(self.now_ms))
    }

    pub fn release_one_shot(&mut self) -> Result<(), String> {
        Self::apply_edges(self.state.release_one_shot(self.now_ms))
    }

    pub fn tick_timeouts(&mut self) -> Result<(), String> {
        Self::apply_edges(self.state.tick_timeouts(self.now_ms))
    }

    fn toggle(&mut self, key: &str) -> Result<Option<String>, String> {
        if key.is_empty() {
            self.release_all()?;
            return Ok(Some("Modifiers released".to_string()));
        }
        let edges = self.state.cycle(key, self.now_ms)?;
        Self::apply_edges(edges)?;
        let note = if self.state.is_locked(key) {
            format!("{key} locked")
        } else if self.state.is_held(key) {
            format!("{key} down")
        } else {
            format!("{key} up")
        };
        Ok(Some(note))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerEdge {
    Top,
    Bottom,
    Left,
    Right,
}

pub struct Pointer {
    move_px: i32,
    move_index: usize,
    scroll_notches: i32,
    scroll_index: usize,
    held: [bool; 3],
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            move_px: 40,
            move_index: 1,
            scroll_notches: 3,
            scroll_index: 1,
            held: [false; 3],
        }
    }
}

impl Pointer {
    pub fn move_step(&self) -> i32 {
        self.move_px
    }

    fn cycle_move(&mut self) -> String {
        self.move_index = (self.move_index + 1) % MOVE_STEPS.len();
        self.move_px = MOVE_STEPS[self.move_index];
        format!("Move {} px", self.move_px)
    }

    fn cycle_scroll(&mut self) -> String {
        self.scroll_index = (self.scroll_index + 1) % SCROLL_STEPS.len();
        self.scroll_notches = SCROLL_STEPS[self.scroll_index];
        format!("Scroll ×{}", self.scroll_notches)
    }

    fn nudge(&self, dx: i32, dy: i32, step: bool) -> Result<String, String> {
        let (dx, dy) = if step {
            (
                dx.saturating_mul(self.move_px),
                dy.saturating_mul(self.move_px),
            )
        } else {
            (dx, dy)
        };
        inject::move_by(dx, dy)?;
        Ok(format!("Move {dx},{dy}"))
    }

    fn wheel(&self, vertical: i32, horizontal: i32) -> Result<String, String> {
        if vertical != 0 {
            inject::wheel(vertical.saturating_mul(self.scroll_notches), false)?;
        }
        if horizontal != 0 {
            inject::wheel(horizontal.saturating_mul(self.scroll_notches), true)?;
        }
        Ok(format!("Scroll {}", vertical + horizontal))
    }

    pub fn release_all_holds(&mut self) -> Result<(), String> {
        self.set_held("left", false)?;
        self.set_held("right", false)?;
        self.set_held("middle", false)?;
        Ok(())
    }

    pub fn click_now(&mut self, button: &str) -> Result<String, String> {
        self.click(button, ClickKind::Default)
    }

    pub fn toggle_hold(&mut self, button: &str) -> Result<String, String> {
        self.click(button, ClickKind::Toggle)
    }

    pub fn nudge_step(&self, dx: i32, dy: i32) -> Result<String, String> {
        self.nudge(dx, dy, true)
    }

    pub fn move_to_edge(&self, edge: PointerEdge) -> Result<String, String> {
        let (origin_x, origin_y, width, height) = inject::virtual_desktop();
        let mut x = origin_x + width / 2;
        let mut y = origin_y + height / 2;
        match edge {
            PointerEdge::Top => y = origin_y + 4,
            PointerEdge::Bottom => y = origin_y + (height - 5).max(0),
            PointerEdge::Left => x = origin_x + 4,
            PointerEdge::Right => x = origin_x + (width - 5).max(0),
        }
        inject::move_to(x, y)?;
        Ok(format!("Move to {x},{y}"))
    }

    fn click(&mut self, button: &str, kind: ClickKind) -> Result<String, String> {
        let name = button_name(button);
        match kind {
            ClickKind::Double => {
                self.release_if_held(button)?;
                inject::click(button, 2)?;
                self.mark_up(button);
                Ok(format!("{name} double-click"))
            }
            ClickKind::Down => {
                self.set_held(button, true)?;
                Ok(format!("{name} down"))
            }
            ClickKind::Up => {
                self.set_held(button, false)?;
                Ok(format!("{name} up"))
            }
            ClickKind::Toggle => {
                let down = !self.held[held_index(button)?];
                self.set_held(button, down)?;
                Ok(format!("{name} {}", if down { "down" } else { "up" }))
            }
            ClickKind::Default => {
                self.release_if_held(button)?;
                inject::click(button, 1)?;
                self.mark_up(button);
                Ok(format!("{name} click"))
            }
        }
    }

    pub(crate) fn set_held(&mut self, button: &str, down: bool) -> Result<(), String> {
        let index = held_index(button)?;
        if self.held[index] == down {
            return Ok(());
        }
        inject::button(button, down)?;
        self.held[index] = down;
        Ok(())
    }

    pub fn holding(&self, button: &str) -> bool {
        held_index(button).is_ok_and(|index| self.held[index])
    }

    fn mark_up(&mut self, button: &str) {
        if let Ok(index) = held_index(button) {
            self.held[index] = false;
        }
    }

    fn release_if_held(&mut self, button: &str) -> Result<(), String> {
        if self.holding(button) {
            self.set_held(button, false)?;
        }
        Ok(())
    }
}

/// Phrase and pointer effects. The board handles pages, speech, quit, and inject.
pub fn apply(
    phrase: &mut Phrase,
    pointer: &mut Pointer,
    mods: &mut Mods,
    effect: &BoardEffect,
) -> Result<Option<String>, String> {
    match effect {
        BoardEffect::ClearPhrase => {
            phrase.clear();
            crate::tts::cancel();
            Ok(None)
        }
        BoardEffect::Backspace => {
            phrase.backspace();
            Ok(None)
        }
        BoardEffect::DeleteWord => {
            phrase.delete_word();
            Ok(None)
        }
        BoardEffect::Shift => {
            let note = mods.toggle("Shift")?;
            phrase.shift = mods.down("shift");
            Ok(note)
        }
        BoardEffect::Insert(text) => write(phrase, mods, text, true),
        BoardEffect::Type(text) => write(phrase, mods, text, false),
        BoardEffect::KeyEdge { key, down } => {
            if *down {
                inject::key_down(key)?
            } else {
                inject::key_up(key)?
            }
            Ok(Some(key.clone()))
        }
        BoardEffect::Mod(key) => {
            let note = mods.toggle(key)?;
            phrase.shift = mods.down("shift");
            Ok(note)
        }
        BoardEffect::Say(text) => {
            speak(text);
            Ok(Some("Speaking".to_string()))
        }
        BoardEffect::Click { button, kind } => Ok(Some(pointer.click(button, *kind)?)),
        BoardEffect::Nudge { dx, dy, step } => Ok(Some(pointer.nudge(*dx, *dy, *step)?)),
        BoardEffect::Wheel {
            vertical,
            horizontal,
        } => Ok(Some(pointer.wheel(*vertical, *horizontal)?)),
        BoardEffect::CycleMove => Ok(Some(pointer.cycle_move())),
        BoardEffect::CycleScroll => Ok(Some(pointer.cycle_scroll())),
        _ => Err("Not a phrase or pointer effect".to_string()),
    }
}

fn write(
    phrase: &mut Phrase,
    mods: &mut Mods,
    text: &TypedText,
    into_phrase: bool,
) -> Result<Option<String>, String> {
    let shift = phrase.shift || mods.down("shift");
    phrase.shift = false;
    let text = glyph(&text.plain, &text.shifted, shift);
    if into_phrase {
        phrase.insert(&text);
        mods.release_one_shot()?;
        phrase.shift = mods.down("shift");
        return Ok(None);
    }
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() == 1
        && text
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
    {
        let extra = shift && !mods.down("shift");
        if extra {
            inject::key_down("Shift")?;
        }
        inject::tap_key(&text)?;
        if extra {
            inject::key_up("Shift")?;
        }
    } else {
        inject::type_text(&text)?;
    }
    mods.release_one_shot()?;
    Ok(Some(text))
}

pub fn speak(text: &str) {
    crate::tts::speak(text);
}

#[cfg(test)]
pub fn gaze_pixels(nx: f64, ny: f64, width: i32, height: i32) -> (i32, i32) {
    (
        (nx * f64::from(width)).round() as i32,
        (ny * f64::from(height)).round() as i32,
    )
}

fn glyph(plain: &str, shifted: &str, shift: bool) -> String {
    if !shift {
        return plain.to_string();
    }
    if !shifted.is_empty() {
        return shifted.to_string();
    }
    let mut chars = plain.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => shift_char(ch).to_string(),
        _ => plain.to_string(),
    }
}

fn shift_char(ch: char) -> char {
    if ch.is_ascii_alphabetic() {
        return ch.to_ascii_uppercase();
    }
    match ch {
        '`' => '~',
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        ';' => ':',
        '\'' => '"',
        '\\' => '|',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        other => other,
    }
}

fn button_name(button: &str) -> &'static str {
    let button = button.trim();
    if button.is_empty() || button.eq_ignore_ascii_case("left") {
        "Left"
    } else if button.eq_ignore_ascii_case("right") {
        "Right"
    } else if button.eq_ignore_ascii_case("middle") {
        "Middle"
    } else {
        "Mouse"
    }
}

fn held_index(button: &str) -> Result<usize, String> {
    match button.trim().to_ascii_lowercase().as_str() {
        "" | "left" => Ok(0),
        "right" => Ok(1),
        "middle" => Ok(2),
        other => Err(format!("Unknown mouse button: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(phrase: &mut Phrase, effect: BoardEffect) {
        let mut pointer = Pointer::default();
        let mut mods = Mods::new();
        apply(phrase, &mut pointer, &mut mods, &effect).unwrap();
    }

    fn text(plain: &str, shifted: &str) -> TypedText {
        TypedText {
            plain: plain.into(),
            shifted: shifted.into(),
        }
    }

    #[test]
    fn speak_keys_edit_the_phrase() {
        let mut phrase = Phrase::new();
        phrase.insert("ab");
        run(&mut phrase, BoardEffect::Backspace);
        assert_eq!(phrase.text, "a");
        let mut phrase = Phrase::new();
        phrase.insert("hello word");
        run(&mut phrase, BoardEffect::DeleteWord);
        assert_eq!(phrase.text, "hello ");
        let mut phrase = Phrase::new();
        run(&mut phrase, BoardEffect::Shift);
        run(&mut phrase, BoardEffect::Insert(text(",", "!")));
        run(&mut phrase, BoardEffect::Insert(text("q", "")));
        assert_eq!(phrase.text, "!q");
        let mut phrase = Phrase::new();
        phrase.insert("im");
        run(&mut phrase, BoardEffect::Insert(text(" ", "")));
        assert_eq!(phrase.text, "I'm ");
    }

    #[test]
    fn os_shift_cycles_up_down_locked_up() {
        let mut phrase = Phrase::new();
        let mut pointer = Pointer::default();
        let mut mods = Mods::new();
        apply(&mut phrase, &mut pointer, &mut mods, &BoardEffect::Shift).unwrap();
        assert!(mods.down("shift"));
        assert!(!mods.locked("shift"));
        assert!(phrase.shift);
        apply(&mut phrase, &mut pointer, &mut mods, &BoardEffect::Shift).unwrap();
        assert!(mods.down("shift"));
        assert!(mods.locked("shift"));
        apply(&mut phrase, &mut pointer, &mut mods, &BoardEffect::Shift).unwrap();
        assert!(!mods.down("shift"));
        assert!(!mods.locked("shift"));
        assert!(!phrase.shift);
        apply(
            &mut phrase,
            &mut pointer,
            &mut mods,
            &BoardEffect::Mod("RShift".to_string()),
        )
        .unwrap();
        assert!(mods.down("shift"));
        mods.release_all().unwrap();
        assert!(!mods.down("shift"));
    }

    #[test]
    fn move_and_scroll_steps_follow_the_qt_cycle() {
        let mut pointer = Pointer::default();
        assert_eq!(pointer.move_px, 40);
        assert_eq!(pointer.cycle_move(), "Move 10 px");
        assert_eq!(pointer.scroll_notches, 3);
        assert_eq!(pointer.cycle_scroll(), "Scroll ×6");
    }

    #[test]
    fn gaze_pixels_use_screen_pixels() {
        assert_eq!(gaze_pixels(0.5, 1.2, 1920, 1080), (960, 1296));
    }
}
