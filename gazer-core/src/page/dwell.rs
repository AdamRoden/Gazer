//! Dwell timing, key gravity, progress geometry, and board chrome animation.
//!
//! Timing matches `DwellStateMachine`, `InvalidGazeGrace`, and `KeyGravity`.
//! Chrome curves match `PageSessionChrome`, `PageHostWindow`, and `PageDetector`.

use std::collections::HashMap;

use super::geom::{BoardEffect, BoardRect, TypedText};
use super::types::{FillDir, ProgressStyle};

/// Default blink / invalid-sample grace, matching `DwellStateMachine`.
pub const DEFAULT_INVALID_GRACE_MS: i32 = 180;
/// Default scan grace before dwell progress starts.
pub const DEFAULT_SCAN_GRACE_MS: i32 = 100;
/// Hover fill delay on `PageHostWindow`, independent of scan grace.
pub const HOVER_DELAY_MS: i32 = 100;
/// Drawer appear duration.
pub const DRAWER_APPEAR_MS: i32 = 420;
/// Drawer dismiss duration.
pub const DRAWER_DISMISS_MS: i32 = 500;
/// Smallest drawer scale while sliding.
pub const DRAWER_MIN_SCALE: f64 = 0.05;
/// Idle-close warning opacity on opted-in pages.
pub const PAGE_FADE_OPACITY: f64 = 0.5;
/// Minimum completion-flash duration, matching `qMax(40, flashMs)`.
pub const MIN_FLASH_MS: i32 = 40;

const CORE_INSET: f64 = 0.25;
const STEAL_WIDTHS: f64 = 0.22;
const STICK_WIDTHS: f64 = 0.08;
/// ln(100) * 0.0105 == 0.22^2, so a 100:1 pair meets the steal distance at full strength.
const TEMPERATURE: f64 = 0.0105;
const PROB_FLOOR: f64 = 1e-6;
const PUNCT: &str = ".,?!;:'\"-[]()/=+\\@#$%^&*_<>|~`";

/// Hold through a brief invalid / empty hit so dwell does not rewind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidGazeGrace {
    pub grace_ms: i32,
    holding: bool,
    start_ms: i64,
}

impl Default for InvalidGazeGrace {
    fn default() -> Self {
        Self {
            grace_ms: DEFAULT_INVALID_GRACE_MS,
            holding: false,
            start_ms: 0,
        }
    }
}

/// Result of one invalid sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraceResult {
    Holding,
    Expired,
}

impl InvalidGazeGrace {
    pub fn new(grace_ms: i32) -> Self {
        Self {
            grace_ms: grace_ms.max(0),
            holding: false,
            start_ms: 0,
        }
    }

    pub fn set_grace_ms(&mut self, ms: i32) {
        self.grace_ms = ms.max(0);
    }

    pub fn on_invalid(&mut self, timestamp_ms: i64) -> GraceResult {
        if self.grace_ms <= 0 {
            return GraceResult::Expired;
        }
        if !self.holding {
            self.holding = true;
            self.start_ms = timestamp_ms;
            return GraceResult::Holding;
        }
        if timestamp_ms - self.start_ms < i64::from(self.grace_ms) {
            GraceResult::Holding
        } else {
            GraceResult::Expired
        }
    }

    pub fn on_valid(&mut self) {
        self.holding = false;
    }

    pub fn reset(&mut self) {
        self.holding = false;
    }

    pub fn holding(&self) -> bool {
        self.holding
    }
}

/// Progressive gaze dwell with stable / freeze / cancel radii.
///
/// Matches Qt `GazeDwellTracker` (mouse-move, mag-pick, and Head curve scrub).
#[derive(Debug, Clone, PartialEq)]
pub struct GazeDwellTracker {
    dwell_ms: i32,
    stable_radius_px: i32,
    freeze_radius_px: i32,
    cancel_radius_px: i32,
    commit_track_alpha: f64,
    reverse_scale: f64,
    tracking: bool,
    progress: f64,
    commit_x: f64,
    commit_y: f64,
}

impl Default for GazeDwellTracker {
    fn default() -> Self {
        Self {
            dwell_ms: 700,
            stable_radius_px: 40,
            freeze_radius_px: 80,
            cancel_radius_px: 120,
            commit_track_alpha: 0.16,
            reverse_scale: 1.6,
            tracking: false,
            progress: 0.0,
            commit_x: 0.0,
            commit_y: 0.0,
        }
    }
}

impl GazeDwellTracker {
    pub fn set_dwell_ms(&mut self, ms: i32) {
        self.dwell_ms = ms.max(50);
    }

    pub fn reset(&mut self) {
        self.tracking = false;
        self.progress = 0.0;
        self.commit_x = 0.0;
        self.commit_y = 0.0;
    }

    #[must_use]
    pub fn progress(&self) -> f64 {
        self.progress
    }

    #[must_use]
    pub fn is_tracking(&self) -> bool {
        self.tracking
    }

    /// True when progress reaches 1.0 on this sample.
    pub fn sample(&mut self, gaze_x: f64, gaze_y: f64, dt_sec: f64) -> bool {
        if !self.tracking {
            self.tracking = true;
            self.commit_x = gaze_x;
            self.commit_y = gaze_y;
            self.progress = 0.0;
            return false;
        }
        let dx = gaze_x - self.commit_x;
        let dy = gaze_y - self.commit_y;
        let dist = (dx * dx + dy * dy).sqrt();
        let dwell = f64::from(self.dwell_ms).max(1.0);
        if dist <= f64::from(self.stable_radius_px) {
            let a = self.commit_track_alpha;
            self.commit_x = self.commit_x * (1.0 - a) + gaze_x * a;
            self.commit_y = self.commit_y * (1.0 - a) + gaze_y * a;
            self.progress = (self.progress + dt_sec * 1000.0 / dwell).clamp(0.0, 1.0);
        } else {
            let bleed = if dist <= f64::from(self.freeze_radius_px) {
                self.reverse_scale
            } else if dist <= f64::from(self.cancel_radius_px) {
                self.reverse_scale * 1.8
            } else {
                self.reverse_scale * 2.6
            };
            self.progress = (self.progress - dt_sec * 1000.0 / dwell * bleed).clamp(0.0, 1.0);
            let pull = if dist <= f64::from(self.freeze_radius_px) {
                0.28
            } else {
                0.42
            };
            self.commit_x = self.commit_x * (1.0 - pull) + gaze_x * pull;
            self.commit_y = self.commit_y * (1.0 - pull) + gaze_y * pull;
            if self.progress <= 0.001 {
                self.commit_x = gaze_x;
                self.commit_y = gaze_y;
                self.progress = 0.0;
            }
        }
        self.progress >= 1.0
    }
}

/// Block a new dwell until `hold_ms` after the first sample that checks it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StartHold {
    pub hold_ms: i32,
    started: bool,
    start_ms: i64,
}

impl StartHold {
    pub fn arm(&mut self, ms: i32) {
        self.hold_ms = ms.max(0);
        self.started = false;
        self.start_ms = 0;
    }

    pub fn blocking(&mut self, timestamp_ms: i64) -> bool {
        if self.hold_ms <= 0 {
            return false;
        }
        if !self.started {
            self.started = true;
            self.start_ms = timestamp_ms;
        }
        if timestamp_ms - self.start_ms < i64::from(self.hold_ms) {
            return true;
        }
        self.reset();
        false
    }

    pub fn reset(&mut self) {
        self.hold_ms = 0;
        self.started = false;
        self.start_ms = 0;
    }
}

/// Snapshot after one gaze sample.
#[derive(Debug, Clone, PartialEq)]
pub struct DwellSnapshot {
    pub hovered_id: String,
    pub progress: f64,
    pub activated: bool,
    pub scan_grace_complete: bool,
}

/// Hold gaze on one item; activate using a dwell-time sequence while gaze remains.
#[derive(Debug, Clone)]
pub struct DwellStateMachine {
    enabled: bool,
    sequence: Vec<i32>,
    scan_grace_ms: i32,
    rescan_after_step: bool,
    current_id: String,
    elapsed_ms: i64,
    last_ts: i64,
    progress: f64,
    step_index: usize,
    scan_grace_complete: bool,
    invalid_grace: InvalidGazeGrace,
}

impl Default for DwellStateMachine {
    fn default() -> Self {
        Self {
            enabled: true,
            sequence: vec![800],
            scan_grace_ms: DEFAULT_SCAN_GRACE_MS,
            rescan_after_step: false,
            current_id: String::new(),
            elapsed_ms: 0,
            last_ts: 0,
            progress: 0.0,
            step_index: 0,
            scan_grace_complete: false,
            invalid_grace: InvalidGazeGrace::default(),
        }
    }
}

impl DwellStateMachine {
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !self.enabled {
            self.clear_hover();
        }
    }

    pub fn set_dwell_ms(&mut self, ms: i32) {
        self.set_dwell_sequence(&[if ms > 0 { ms } else { 1 }]);
    }

    pub fn set_dwell_sequence(&mut self, ms_steps: &[i32]) {
        let mut next: Vec<i32> = ms_steps.iter().copied().filter(|ms| *ms >= 0).collect();
        if next.is_empty() {
            next = vec![800];
        }
        if next == self.sequence {
            return;
        }
        self.sequence = next;
        if self.step_index >= self.sequence.len() {
            self.step_index = self.sequence.len() - 1;
        }
    }

    pub fn set_invalid_grace_ms(&mut self, ms: i32) {
        self.invalid_grace.set_grace_ms(ms);
    }

    pub fn set_scan_grace_ms(&mut self, ms: i32) {
        self.scan_grace_ms = ms.max(0);
    }

    pub fn set_rescan_after_step(&mut self, on: bool) {
        self.rescan_after_step = on;
    }

    pub fn reset(&mut self) {
        self.clear_hover();
    }

    pub fn leave(&mut self) {
        self.clear_hover();
    }

    pub fn hovered_item_id(&self) -> &str {
        &self.current_id
    }

    pub fn progress(&self) -> f64 {
        self.progress
    }

    pub fn current_step_ms(&self) -> i32 {
        self.step_ms_at(self.step_index)
    }

    pub fn scan_grace_ms(&self) -> i32 {
        self.scan_grace_ms
    }

    pub fn is_scan_grace_complete(&self) -> bool {
        self.scan_grace_complete && !self.current_id.is_empty()
    }

    pub fn snapshot(&self, activated: bool) -> DwellSnapshot {
        DwellSnapshot {
            hovered_id: self.current_id.clone(),
            progress: self.progress,
            activated,
            scan_grace_complete: self.is_scan_grace_complete(),
        }
    }

    /// Feed one sample. `item_id` empty or `valid` false uses blink grace.
    pub fn on_gaze_sample(
        &mut self,
        timestamp_ms: i64,
        valid: bool,
        item_id: &str,
    ) -> DwellSnapshot {
        if !self.enabled {
            self.clear_hover();
            return self.snapshot(false);
        }

        if !valid || item_id.is_empty() {
            if self.current_id.is_empty() {
                return self.snapshot(false);
            }
            if self.invalid_grace.on_invalid(timestamp_ms) == GraceResult::Holding {
                return self.snapshot(false);
            }
            self.clear_hover();
            return self.snapshot(false);
        }

        if self.invalid_grace.holding() {
            self.last_ts = timestamp_ms;
        }
        self.invalid_grace.on_valid();

        if item_id != self.current_id {
            self.current_id = item_id.to_string();
            self.elapsed_ms = 0;
            self.last_ts = timestamp_ms;
            self.progress = 0.0;
            self.step_index = 0;
            self.scan_grace_complete = self.scan_grace_ms <= 0;
            return self.snapshot(false);
        }

        let dt = timestamp_ms - self.last_ts;
        if dt > 0 {
            self.elapsed_ms += dt;
        }
        self.last_ts = timestamp_ms;

        if !self.scan_grace_complete {
            if self.elapsed_ms < i64::from(self.scan_grace_ms) {
                if self.rescan_after_step && self.progress >= 1.0 {
                    return self.snapshot(false);
                }
                self.progress = 0.0;
                return self.snapshot(false);
            }
            self.scan_grace_complete = true;
            self.elapsed_ms = 0;
            self.progress = 0.0;
        }

        let mut activated = false;
        loop {
            let need_ms = self.step_ms_at(self.step_index);
            if need_ms <= 0 {
                activated = true;
                let more = self.step_index + 1 < self.sequence.len();
                if more {
                    self.step_index += 1;
                }
                self.after_activation();
                if more && self.scan_grace_complete {
                    continue;
                }
                break;
            }

            self.progress = (self.elapsed_ms as f64 / f64::from(need_ms)).clamp(0.0, 1.0);
            if self.elapsed_ms < i64::from(need_ms) {
                break;
            }
            activated = true;
            if self.step_index + 1 < self.sequence.len() {
                self.step_index += 1;
            }
            self.after_activation();
            break;
        }
        self.snapshot(activated)
    }

    fn clear_hover(&mut self) {
        self.invalid_grace.reset();
        self.step_index = 0;
        self.scan_grace_complete = false;
        self.elapsed_ms = 0;
        self.last_ts = 0;
        self.current_id.clear();
        self.progress = 0.0;
    }

    fn after_activation(&mut self) {
        self.elapsed_ms = 0;
        if self.rescan_after_step && self.scan_grace_ms > 0 {
            self.scan_grace_complete = false;
            self.progress = 1.0;
            return;
        }
        self.progress = 0.0;
    }

    fn step_ms_at(&self, index: usize) -> i32 {
        if self.sequence.is_empty() {
            return 800;
        }
        self.sequence[index % self.sequence.len()]
    }
}

/// One character or command cell used by key gravity.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyGravityCell {
    pub id: String,
    pub grid_id: String,
    pub rect: BoardRect,
    /// `None` when the cell is not a character key.
    pub symbol: Option<char>,
}

/// Query for [`key_gravity_pick`].
#[derive(Debug, Clone)]
pub struct KeyGravityQuery<'a> {
    pub cells: &'a [KeyGravityCell],
    pub geometric_index: i32,
    pub gaze_x: f64,
    pub gaze_y: f64,
    pub level: i32,
    pub probability: Option<&'a HashMap<char, f64>>,
    pub sticky_id: &'a str,
}

/// Index into `cells`, or `geometric_index` when gravity does not move the hit.
/// A gap (`geometric_index < 0`) stays a miss. The inner half of a key never moves.
pub fn key_gravity_pick(query: &KeyGravityQuery<'_>) -> i32 {
    if query.level <= 0
        || query.geometric_index < 0
        || query.geometric_index as usize >= query.cells.len()
    {
        return query.geometric_index;
    }
    let geo = &query.cells[query.geometric_index as usize];
    let Some(_) = geo.symbol else {
        return query.geometric_index;
    };
    let core = inset_rect(geo.rect, CORE_INSET);
    if !core.is_empty() && core.contains(query.gaze_x, query.gaze_y) {
        return query.geometric_index;
    }

    let mut letters = Vec::new();
    let mut characters = Vec::new();
    for cell in query.cells {
        if cell.grid_id != geo.grid_id || cell.symbol.is_none() || cell.rect.w <= 0.0 {
            continue;
        }
        characters.push(cell.rect.w);
        if cell.symbol.is_some_and(|ch| ch.is_alphabetic()) {
            letters.push(cell.rect.w);
        }
    }
    let width = median_of(if letters.is_empty() {
        characters
    } else {
        letters
    });
    let amount = level_fraction(query.level);
    let steal = STEAL_WIDTHS * width * amount;
    let temperature = TEMPERATURE * amount * width * width;
    let stick = (STICK_WIDTHS * width) * (STICK_WIDTHS * width);

    let mut best = -1;
    let mut best_score = 0.0;
    for (i, cell) in query.cells.iter().enumerate() {
        if cell.symbol.is_none() || cell.grid_id != geo.grid_id {
            continue;
        }
        let reached = expand_rect(cell.rect, steal).contains(query.gaze_x, query.gaze_y);
        if i as i32 != query.geometric_index && !reached {
            continue;
        }
        let mut score = outside_distance2(query.gaze_x, query.gaze_y, cell.rect)
            - temperature * probability_of(query, cell.symbol).ln();
        if !query.sticky_id.is_empty() && cell.id == query.sticky_id {
            score -= stick;
        }
        if best < 0
            || score < best_score - 1e-6
            || (i as i32 == query.geometric_index && score <= best_score + 1e-6)
        {
            best = i as i32;
            best_score = score;
        }
    }
    if best < 0 {
        query.geometric_index
    } else {
        best
    }
}

/// Multiplier for the settings rapid sequence. `level` is 0–5.
pub fn rapid_dwell_scale(level: i32, surprise: f64) -> f64 {
    let z = surprise.clamp(-1.0, 1.0);
    (1.0 - 0.25 * level_fraction(level) * z).clamp(0.75, 1.20)
}

/// `authored` non-empty wins. Otherwise scale `settings_rapid` by [`rapid_dwell_scale`].
pub fn choose_rapid_steps(
    settings_rapid: &[i32],
    authored: Option<&[i32]>,
    level: i32,
    surprise: f64,
) -> Vec<i32> {
    if let Some(steps) = authored.filter(|steps| !steps.is_empty()) {
        return steps.to_vec();
    }
    let scale = rapid_dwell_scale(level, surprise);
    settings_rapid
        .iter()
        .map(|step| {
            if *step == 0 {
                0
            } else {
                ((*step as f64) * scale).round().max(1.0) as i32
            }
        })
        .collect()
}

/// Symbol a rapid character cell types. `None` for Shift, Backspace, Enter, and the rest.
pub fn character_symbol(effects: &[BoardEffect]) -> Option<char> {
    for effect in effects {
        match effect {
            BoardEffect::Insert(text) | BoardEffect::Type(text) => {
                if let Some(symbol) = typed_symbol(text) {
                    return Some(symbol);
                }
            }
            BoardEffect::Inject(name) if name.eq_ignore_ascii_case("space") => {
                return Some(' ');
            }
            _ => {}
        }
    }
    None
}

/// Rapid dwell for keys, composer typing, modifiers, and mapping key commands.
pub fn uses_rapid_dwell(effects: &[BoardEffect]) -> bool {
    effects.iter().any(effect_uses_rapid)
}

fn effect_uses_rapid(effect: &BoardEffect) -> bool {
    match effect {
        BoardEffect::Insert(_)
        | BoardEffect::Type(_)
        | BoardEffect::KeyEdge { .. }
        | BoardEffect::Backspace
        | BoardEffect::DeleteWord
        | BoardEffect::Shift
        | BoardEffect::Mod(_) => true,
        BoardEffect::Inject(name) => is_rapid_dwell_command(name),
        BoardEffect::Setting(name) => is_rapid_dwell_command(name),
        _ => false,
    }
}

fn is_rapid_dwell_command(name: &str) -> bool {
    let n = name.trim();
    if n.is_empty() {
        return false;
    }
    if n == "compose.backspace" || n == "compose.deleteWord" {
        return true;
    }
    if n.starts_with("settings.")
        || n.starts_with("theme.")
        || n.starts_with("speech.")
        || n.starts_with("history.")
        || n.starts_with("soundboard.")
        || n.starts_with("compose.")
        || n.starts_with("headPose.")
        || n.starts_with("lts.")
        || n.starts_with("lookTo")
        || n.starts_with("gazer.")
        || n.starts_with("toggle")
        || n.starts_with("mouse")
        || n.starts_with("cycleMouse")
        || n.starts_with("leftDrag")
    {
        return false;
    }
    !matches!(
        n,
        "quitApp"
            | "openPageEditor"
            | "openPreview"
            | "openLogFolder"
            | "suspendDwell"
            | "resumeDwell"
            | "stopAllActionLoops"
    )
}

fn typed_symbol(text: &TypedText) -> Option<char> {
    let key = text.plain.as_str();
    if key.eq_ignore_ascii_case("space") {
        return Some(' ');
    }
    let mut chars = key.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    if first.is_alphabetic() {
        return Some(first.to_lowercase().next().unwrap_or(first));
    }
    if first.is_ascii_digit() || first == ' ' || PUNCT.contains(first) {
        return Some(first);
    }
    None
}

/// Dock edge chips: dwell sits outside the visual, so chrome stays hidden until scan grace.
pub fn hides_until_progress(visual: BoardRect, dwell: BoardRect) -> bool {
    if visual.is_empty() || dwell.is_empty() {
        return false;
    }
    let cx = dwell.x + dwell.w * 0.5;
    let cy = dwell.y + dwell.h * 0.5;
    !visual.contains(cx, cy)
}

/// Opacity for an edge chip that hides until progress. Hidden chips stay at 0.
pub fn hides_until_progress_opacity(hides: bool, show_progress: bool) -> f64 {
    if hides && !show_progress {
        0.0
    } else {
        1.0
    }
}

/// Hover outline appears after [`HOVER_DELAY_MS`] on the same item.
pub fn hover_shown(elapsed_on_item_ms: i64, delay_ms: i32) -> bool {
    delay_ms <= 0 || elapsed_on_item_ms >= i64::from(delay_ms)
}

/// Completion flash envelope. Full strength for `max(40, flash_ms)`, then off.
pub fn activation_flash_envelope(elapsed_ms: i64, flash_ms: i32) -> f64 {
    let dur = i64::from(flash_ms.max(MIN_FLASH_MS));
    if elapsed_ms < 0 || elapsed_ms >= dur {
        0.0
    } else {
        1.0
    }
}

/// Drawer motion phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerPhase {
    #[default]
    Idle,
    Appear,
    Dismiss,
}

/// Drawer scale for appear (ease-out quadratic) and dismiss (ease-in quadratic).
pub fn drawer_scale(phase: DrawerPhase, elapsed_ms: i64) -> f64 {
    match phase {
        DrawerPhase::Idle => 1.0,
        DrawerPhase::Appear => {
            let t = (elapsed_ms as f64 / f64::from(DRAWER_APPEAR_MS)).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - t) * (1.0 - t);
            DRAWER_MIN_SCALE + (1.0 - DRAWER_MIN_SCALE) * e
        }
        DrawerPhase::Dismiss => {
            let t = (elapsed_ms as f64 / f64::from(DRAWER_DISMISS_MS)).clamp(0.0, 1.0);
            let e = t * t;
            1.0 - (1.0 - DRAWER_MIN_SCALE) * e
        }
    }
}

/// True when the drawer animation has reached its end scale.
pub fn drawer_finished(phase: DrawerPhase, elapsed_ms: i64) -> bool {
    match phase {
        DrawerPhase::Idle => true,
        DrawerPhase::Appear => elapsed_ms >= i64::from(DRAWER_APPEAR_MS),
        DrawerPhase::Dismiss => elapsed_ms >= i64::from(DRAWER_DISMISS_MS),
    }
}

/// Scale `rect` toward the bottom-center of `union`, matching `drawerTransform`.
pub fn map_drawer_rect(rect: BoardRect, union: BoardRect, scale: f64) -> BoardRect {
    if scale >= 0.999 || union.is_empty() {
        return rect;
    }
    let cx = union.x + union.w * 0.5;
    let bottom = union.y + union.h;
    BoardRect {
        x: cx + (rect.x - cx) * scale,
        y: bottom + (rect.y - bottom) * scale,
        w: rect.w * scale,
        h: rect.h * scale,
    }
}

/// Idle auto-close phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AutoClosePhase {
    Idle,
    Fading,
    Closed,
}

/// Idle auto-close envelope. Opacity stays 1 until idle, then [`PAGE_FADE_OPACITY`]
/// through the fade window, then 0 when the close commits.
pub fn auto_close_envelope(
    elapsed_idle_ms: i64,
    idle_ms: i32,
    fade_ms: i32,
    enabled: bool,
) -> (AutoClosePhase, f64) {
    if !enabled || idle_ms < 0 {
        return (AutoClosePhase::Idle, 1.0);
    }
    if elapsed_idle_ms < i64::from(idle_ms) {
        return (AutoClosePhase::Idle, 1.0);
    }
    if elapsed_idle_ms < i64::from(idle_ms) + i64::from(fade_ms.max(0)) {
        return (AutoClosePhase::Fading, PAGE_FADE_OPACITY);
    }
    (AutoClosePhase::Closed, 0.0)
}

/// Stroke width: 10% of the short side, clamped 4–10 px.
pub fn radial_stroke_px(short_side: f64) -> f64 {
    (short_side * 0.10).clamp(4.0, 10.0)
}

/// Outer pie disk and stroke centerline for a rounded-rect cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialRing {
    pub disk: BoardRect,
    pub arc: BoardRect,
    pub stroke: f64,
}

/// `disk` is the outer visual circle (pie). `arc` is the stroke centerline.
pub fn radial_ring_geom(rect: BoardRect) -> RadialRing {
    let short_side = rect.w.min(rect.h);
    let stroke = radial_stroke_px(short_side);
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let max_outer = short_side - 12.0;
    let outer = (stroke + 8.0).max((short_side * 0.9).min(max_outer));
    let side = 8.0_f64.max(outer - stroke);
    RadialRing {
        disk: BoardRect {
            x: cx - outer / 2.0,
            y: cy - outer / 2.0,
            w: outer,
            h: outer,
        },
        arc: BoardRect {
            x: cx - side / 2.0,
            y: cy - side / 2.0,
            w: side,
            h: side,
        },
        stroke,
    }
}

/// Fill slice for directional progress. `t` is clamped to 0..1.
pub fn progress_fill_slice(rect: BoardRect, t: f64, dir: FillDir) -> BoardRect {
    let t = t.clamp(0.0, 1.0);
    match dir {
        FillDir::Up => BoardRect {
            x: rect.x,
            y: rect.y + rect.h - rect.h * t,
            w: rect.w,
            h: rect.h * t,
        },
        FillDir::Down => BoardRect {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h * t,
        },
        FillDir::Right => BoardRect {
            x: rect.x,
            y: rect.y,
            w: rect.w * t,
            h: rect.h,
        },
        FillDir::Left => BoardRect {
            x: rect.x + rect.w - rect.w * t,
            y: rect.y,
            w: rect.w * t,
            h: rect.h,
        },
        FillDir::Center => {
            let hw = rect.w * 0.5 * t;
            let hh = rect.h * 0.5 * t;
            BoardRect {
                x: rect.x + rect.w * 0.5 - hw,
                y: rect.y + rect.h * 0.5 - hh,
                w: hw * 2.0,
                h: hh * 2.0,
            }
        }
    }
}

/// Default dwell ring when a cell has no authored `progressStyle`.
pub fn default_progress_style() -> ProgressStyle {
    ProgressStyle::default()
}

fn inset_rect(rect: BoardRect, inset: f64) -> BoardRect {
    BoardRect {
        x: rect.x + rect.w * inset,
        y: rect.y + rect.h * inset,
        w: rect.w * (1.0 - 2.0 * inset),
        h: rect.h * (1.0 - 2.0 * inset),
    }
}

fn expand_rect(rect: BoardRect, amount: f64) -> BoardRect {
    BoardRect {
        x: rect.x - amount,
        y: rect.y - amount,
        w: rect.w + 2.0 * amount,
        h: rect.h + 2.0 * amount,
    }
}

fn outside_distance2(x: f64, y: f64, rect: BoardRect) -> f64 {
    let dx = if x < rect.x {
        rect.x - x
    } else if x > rect.x + rect.w {
        x - (rect.x + rect.w)
    } else {
        0.0
    };
    let dy = if y < rect.y {
        rect.y - y
    } else if y > rect.y + rect.h {
        y - (rect.y + rect.h)
    } else {
        0.0
    };
    dx * dx + dy * dy
}

fn median_of(mut widths: Vec<f64>) -> f64 {
    if widths.is_empty() {
        return 48.0;
    }
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = widths.len();
    if n % 2 == 1 {
        widths[n / 2]
    } else {
        0.5 * (widths[n / 2 - 1] + widths[n / 2])
    }
}

fn probability_of(query: &KeyGravityQuery<'_>, symbol: Option<char>) -> f64 {
    let Some(symbol) = symbol else {
        return PROB_FLOOR;
    };
    let Some(map) = query.probability else {
        return PROB_FLOOR;
    };
    let p = map.get(&symbol).copied().unwrap_or(0.0);
    if p > 0.0 {
        p
    } else {
        PROB_FLOOR
    }
}

fn level_fraction(level: i32) -> f64 {
    f64::from(level.clamp(0, 5)) / 5.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::TypedText;

    fn sample_hold(sm: &mut DwellStateMachine, t: i64, id: &str) -> DwellSnapshot {
        sm.on_gaze_sample(t, true, id)
    }

    #[test]
    fn hover_delay_then_dwell_progress_then_fire_then_rapid_repeat() {
        let mut sm = DwellStateMachine::default();
        sm.set_scan_grace_ms(100);
        sm.set_dwell_sequence(&[800, 200]);

        let first = sample_hold(&mut sm, 0, "a");
        assert_eq!(first.hovered_id, "a");
        assert_eq!(first.progress, 0.0);
        assert!(!first.scan_grace_complete);

        let still_scan = sample_hold(&mut sm, 99, "a");
        assert!(!still_scan.scan_grace_complete);
        assert_eq!(still_scan.progress, 0.0);

        let after_scan = sample_hold(&mut sm, 100, "a");
        assert!(after_scan.scan_grace_complete);
        assert_eq!(after_scan.progress, 0.0);

        let mid = sample_hold(&mut sm, 500, "a");
        assert!((mid.progress - 0.5).abs() < 1e-9);
        assert!(!mid.activated);

        let fire = sample_hold(&mut sm, 900, "a");
        assert!(fire.activated);
        assert_eq!(sm.current_step_ms(), 200);

        let rapid_mid = sample_hold(&mut sm, 1000, "a");
        assert!((rapid_mid.progress - 0.5).abs() < 1e-9);
        let rapid_fire = sample_hold(&mut sm, 1100, "a");
        assert!(rapid_fire.activated);
        assert_eq!(sm.current_step_ms(), 200);
    }

    #[test]
    fn leading_zero_fires_after_scan_grace() {
        let mut sm = DwellStateMachine::default();
        sm.set_scan_grace_ms(100);
        sm.set_dwell_sequence(&[0, 640]);
        assert!(!sample_hold(&mut sm, 0, "a").activated);
        assert!(!sample_hold(&mut sm, 99, "a").activated);
        assert!(sample_hold(&mut sm, 100, "a").activated);
        assert!(!sample_hold(&mut sm, 739, "a").activated);
        assert!(sample_hold(&mut sm, 740, "a").activated);
    }

    #[test]
    fn blink_grace_preserves_progress_and_resets_after_timeout() {
        let mut sm = DwellStateMachine::default();
        sm.set_scan_grace_ms(0);
        sm.set_invalid_grace_ms(180);
        sm.set_dwell_sequence(&[800]);

        sample_hold(&mut sm, 0, "a");
        sample_hold(&mut sm, 400, "a");
        assert!((sm.progress() - 0.5).abs() < 1e-9);

        sm.on_gaze_sample(400, false, "");
        sm.on_gaze_sample(500, false, "");
        assert!((sm.progress() - 0.5).abs() < 1e-9);
        assert_eq!(sm.hovered_item_id(), "a");

        sample_hold(&mut sm, 500, "a");
        assert!((sm.progress() - 0.5).abs() < 1e-9);
        assert!(!sample_hold(&mut sm, 799, "a").activated);
        assert!(sample_hold(&mut sm, 900, "a").activated);

        let mut expire = DwellStateMachine::default();
        expire.set_scan_grace_ms(0);
        expire.set_invalid_grace_ms(180);
        expire.set_dwell_sequence(&[800]);
        sample_hold(&mut expire, 0, "a");
        sample_hold(&mut expire, 200, "a");
        expire.on_gaze_sample(200, false, "");
        expire.on_gaze_sample(379, false, "");
        assert_eq!(expire.hovered_item_id(), "a");
        expire.on_gaze_sample(380, false, "");
        assert_eq!(expire.hovered_item_id(), "");
        sample_hold(&mut expire, 380, "a");
        assert_eq!(expire.progress(), 0.0);
        assert!(!sample_hold(&mut expire, 1179, "a").activated);
        assert!(sample_hold(&mut expire, 1180, "a").activated);
    }

    #[test]
    fn invalid_grace_does_not_shorten_scan_grace() {
        let mut sm = DwellStateMachine::default();
        sm.set_scan_grace_ms(200);
        sm.set_invalid_grace_ms(180);
        sm.set_dwell_sequence(&[10]);
        sample_hold(&mut sm, 0, "a");
        sample_hold(&mut sm, 50, "a");
        sm.on_gaze_sample(50, true, "");
        sm.on_gaze_sample(150, true, "");
        sample_hold(&mut sm, 150, "a");
        assert!(!sm.is_scan_grace_complete());
        sample_hold(&mut sm, 299, "a");
        assert!(!sm.is_scan_grace_complete());
        let ready = sample_hold(&mut sm, 300, "a");
        assert!(ready.scan_grace_complete);
        assert!(!ready.activated);
        assert!(sample_hold(&mut sm, 310, "a").activated);
    }

    fn key(id: &str, x: f64, width: f64, symbol: Option<char>) -> KeyGravityCell {
        KeyGravityCell {
            id: id.to_string(),
            grid_id: "board".to_string(),
            rect: BoardRect {
                x,
                y: 0.0,
                w: width,
                h: 40.0,
            },
            symbol,
        }
    }

    fn letter_row() -> Vec<KeyGravityCell> {
        vec![
            key("g", 0.0, 100.0, Some('g')),
            key("h", 100.0, 100.0, Some('h')),
            key("j", 200.0, 100.0, Some('j')),
            key("backspace", 300.0, 100.0, None),
            key("y", 1000.0, 100.0, Some('y')),
        ]
    }

    fn pick_at(
        cells: &[KeyGravityCell],
        geometric: i32,
        x: f64,
        y: f64,
        level: i32,
        probability: &HashMap<char, f64>,
        sticky: &str,
    ) -> i32 {
        key_gravity_pick(&KeyGravityQuery {
            cells,
            geometric_index: geometric,
            gaze_x: x,
            gaze_y: y,
            level,
            probability: Some(probability),
            sticky_id: sticky,
        })
    }

    #[test]
    fn key_gravity_holds_within_release_margin_and_switches_outside() {
        let cells = letter_row();
        let mut probability = HashMap::new();
        probability.insert('h', 1000.0);
        probability.insert('g', 1.0);

        assert_eq!(pick_at(&cells, 0, 50.0, 20.0, 5, &probability, ""), 0);
        assert_eq!(pick_at(&cells, 0, 90.0, 20.0, 3, &probability, ""), 1);
        assert_eq!(pick_at(&cells, 0, 90.0, 20.0, 0, &probability, ""), 0);
        assert_eq!(pick_at(&cells, 3, 350.0, 20.0, 5, &probability, ""), 3);

        probability.insert('h', 1.1);
        probability.insert('g', 1.0);
        assert_eq!(pick_at(&cells, 0, 99.0, 20.0, 3, &probability, ""), 1);
        assert_eq!(pick_at(&cells, 0, 99.0, 20.0, 3, &probability, "g"), 0);
        probability.insert('h', 1000.0);
        assert_eq!(pick_at(&cells, 1, 101.0, 20.0, 5, &probability, "g"), 1);
    }

    #[test]
    fn character_symbol_letters_and_space() {
        let letter = [BoardEffect::Type(TypedText {
            plain: "A".to_string(),
            shifted: String::new(),
        })];
        assert_eq!(character_symbol(&letter), Some('a'));
        let space = [BoardEffect::Insert(TypedText {
            plain: " ".to_string(),
            shifted: String::new(),
        })];
        assert_eq!(character_symbol(&space), Some(' '));
        assert!(uses_rapid_dwell(&letter));
        assert!(!uses_rapid_dwell(&[BoardEffect::Open("compose".into())]));
    }

    #[test]
    fn activation_flash_hides_until_progress_drawer_and_auto_close_curves() {
        assert_eq!(activation_flash_envelope(0, 60), 1.0);
        assert_eq!(activation_flash_envelope(59, 60), 1.0);
        assert_eq!(activation_flash_envelope(60, 60), 0.0);
        assert_eq!(activation_flash_envelope(10, 20), 1.0);
        assert_eq!(activation_flash_envelope(40, 20), 0.0);

        let visual = BoardRect {
            x: 0.0,
            y: 0.0,
            w: 40.0,
            h: 20.0,
        };
        let dwell = BoardRect {
            x: 0.0,
            y: 30.0,
            w: 40.0,
            h: 20.0,
        };
        assert!(hides_until_progress(visual, dwell));
        assert_eq!(hides_until_progress_opacity(true, false), 0.0);
        assert_eq!(hides_until_progress_opacity(true, true), 1.0);
        assert!(!hides_until_progress(visual, visual));

        assert!((drawer_scale(DrawerPhase::Appear, 0) - DRAWER_MIN_SCALE).abs() < 1e-9);
        let mid = drawer_scale(DrawerPhase::Appear, DRAWER_APPEAR_MS as i64 / 2);
        assert!(mid > DRAWER_MIN_SCALE && mid < 1.0);
        assert!((drawer_scale(DrawerPhase::Appear, DRAWER_APPEAR_MS as i64) - 1.0).abs() < 1e-9);
        assert!((drawer_scale(DrawerPhase::Dismiss, 0) - 1.0).abs() < 1e-9);
        let dismiss_mid = drawer_scale(DrawerPhase::Dismiss, DRAWER_DISMISS_MS as i64 / 2);
        assert!(dismiss_mid < 1.0 && dismiss_mid > DRAWER_MIN_SCALE);
        assert!(
            (drawer_scale(DrawerPhase::Dismiss, DRAWER_DISMISS_MS as i64) - DRAWER_MIN_SCALE).abs()
                < 1e-9
        );

        let (phase, opacity) = auto_close_envelope(0, 10_000, 3_000, true);
        assert_eq!(phase, AutoClosePhase::Idle);
        assert_eq!(opacity, 1.0);
        let (phase, opacity) = auto_close_envelope(10_000, 10_000, 3_000, true);
        assert_eq!(phase, AutoClosePhase::Fading);
        assert_eq!(opacity, PAGE_FADE_OPACITY);
        let (phase, opacity) = auto_close_envelope(13_000, 10_000, 3_000, true);
        assert_eq!(phase, AutoClosePhase::Closed);
        assert_eq!(opacity, 0.0);
        let (phase, opacity) = auto_close_envelope(20_000, 10_000, 3_000, false);
        assert_eq!(phase, AutoClosePhase::Idle);
        assert_eq!(opacity, 1.0);
    }

    #[test]
    fn progress_fill_slices_follow_direction() {
        let rect = BoardRect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 40.0,
        };
        let up = progress_fill_slice(rect, 0.5, FillDir::Up);
        assert!((up.y - 20.0).abs() < 1e-9);
        assert!((up.h - 20.0).abs() < 1e-9);
        let left = progress_fill_slice(rect, 0.25, FillDir::Left);
        assert!((left.x - 75.0).abs() < 1e-9);
        let ring = radial_ring_geom(rect);
        assert!(ring.stroke >= 4.0 && ring.stroke <= 10.0);
        assert!(ring.arc.w > 0.0);
    }

    #[test]
    fn hover_delay_waits_one_tenth_second() {
        assert!(!hover_shown(99, HOVER_DELAY_MS));
        assert!(hover_shown(100, HOVER_DELAY_MS));
        assert!(hover_shown(0, 0));
    }

    #[test]
    fn gaze_dwell_tracker_commits_when_gaze_stays_put() {
        let mut dwell = GazeDwellTracker::default();
        dwell.set_dwell_ms(50);
        assert!(!dwell.sample(10.0, 10.0, 0.016));
        assert!(dwell.is_tracking());
        let mut now = 0.0;
        let mut fired = false;
        while now < 0.2 {
            now += 0.016;
            if dwell.sample(12.0, 11.0, 0.016) {
                fired = true;
                break;
            }
        }
        assert!(fired);
        assert!(dwell.progress() >= 1.0);
        dwell.reset();
        assert!(!dwell.is_tracking());
        assert_eq!(dwell.progress(), 0.0);
    }
}
