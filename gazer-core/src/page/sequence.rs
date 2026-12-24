//! Action sequences, modifier holds, armed pointer, and GoBack breadcrumbs.
//!
//! Timing and cancel rules match `ActionSequence`, `ActionLoopService`,
//! `DwellPhaseBank`, `KeyStateManager`, and `PageSession` breadcrumbs.
//! Injection stays with the caller: these machines only emit the next step.

use std::collections::{HashMap, HashSet, VecDeque};

use super::types::{ActionType, ClickKind, MoveMode, PageAction};

/// First action-loop pass delay, matching `ActionLoopService`.
pub const LOOP_FIRST_DELAY_MS: i64 = 120;
/// Later action-loop pass delay.
pub const LOOP_NEXT_DELAY_MS: i64 = 30;
/// Sticky loop wall-clock cap.
pub const LOOP_MAX_MS: i64 = 60_000;
/// One-shot modifier hold timeout.
pub const MOD_DOWN_TIMEOUT_MS: i64 = 120_000;
/// Locked modifier hold timeout.
pub const MOD_LOCKED_TIMEOUT_MS: i64 = 300_000;
/// Default GoBack stack cap. Qt is unbounded; the cap keeps a stuck loop from growing forever.
pub const NAV_HISTORY_CAP: usize = 32;

/// Why a sequence is paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionWait {
    #[default]
    None,
    GazeMove,
    Speak,
    Timed,
}

/// One queued step. `Wait` is a non-blocking pause measured in elapsed ms.
#[derive(Debug, Clone, PartialEq)]
pub enum SequenceItem {
    Action(Box<PageAction>),
    Wait { ms: i32 },
}

impl SequenceItem {
    pub fn from_actions(actions: Vec<PageAction>) -> Vec<Self> {
        actions
            .into_iter()
            .map(|action| Self::Action(Box::new(action)))
            .collect()
    }

    pub fn action(action: PageAction) -> Self {
        Self::Action(Box::new(action))
    }
}

/// Wait kind for a page action. Gaze `Move`, `MoveAndClick`, and `Speak` pause.
pub fn action_wait_kind(action: &PageAction) -> ActionWait {
    match action.ty {
        ActionType::Move if action.move_mode == MoveMode::Gaze => ActionWait::GazeMove,
        ActionType::MoveAndClick => ActionWait::GazeMove,
        ActionType::Speak => ActionWait::Speak,
        _ => ActionWait::None,
    }
}

/// One cell (or inbound payload) of actions. Sync steps run immediately.
/// GazeMove, Speak, and timed Wait pause until the predecessor finishes.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionSequence {
    items: VecDeque<SequenceItem>,
    source_page_id: String,
    target_id: String,
    held_buttons: Vec<String>,
    wait: ActionWait,
    wait_until_ms: i64,
    gaze_moved: bool,
    aborted: bool,
}

impl Default for ActionSequence {
    fn default() -> Self {
        Self {
            items: VecDeque::new(),
            source_page_id: String::new(),
            target_id: String::new(),
            held_buttons: Vec::new(),
            wait: ActionWait::None,
            wait_until_ms: 0,
            gaze_moved: false,
            aborted: false,
        }
    }
}

impl ActionSequence {
    pub fn begin(&mut self, actions: Vec<PageAction>, source_page_id: &str, target_id: &str) {
        self.begin_items(
            SequenceItem::from_actions(actions),
            source_page_id,
            target_id,
        );
    }

    pub fn begin_items(&mut self, items: Vec<SequenceItem>, source_page_id: &str, target_id: &str) {
        self.items = items.into();
        self.source_page_id = source_page_id.to_string();
        self.target_id = target_id.to_string();
        self.held_buttons.clear();
        self.aborted = false;
        self.reset_wait();
    }

    pub fn cancel(&mut self) {
        self.items.clear();
        self.held_buttons.clear();
        self.aborted = false;
        self.source_page_id.clear();
        self.target_id.clear();
        self.reset_wait();
    }

    pub fn complete(&mut self) {
        self.held_buttons.clear();
        self.aborted = false;
        self.reset_wait();
    }

    pub fn idle(&self) -> bool {
        self.wait == ActionWait::None && self.items.is_empty()
    }

    pub fn is_waiting(&self) -> bool {
        self.wait != ActionWait::None
    }

    pub fn wait(&self) -> ActionWait {
        self.wait
    }

    pub fn aborted(&self) -> bool {
        self.aborted
    }

    pub fn source_page_id(&self) -> &str {
        &self.source_page_id
    }

    pub fn target_id(&self) -> &str {
        &self.target_id
    }

    pub fn set_source_page_id(&mut self, id: &str) {
        self.source_page_id = id.to_string();
    }

    pub fn held_buttons(&self) -> &[String] {
        &self.held_buttons
    }

    /// Both ids must be non-empty, matching `ActionSequence::matchesTarget`.
    pub fn matches_target(&self, page_id: &str, target_id: &str) -> bool {
        if target_id.is_empty() || self.target_id.is_empty() {
            return false;
        }
        self.source_page_id == page_id && self.target_id == target_id
    }

    /// Consecutive `ShowLayers` actions are one step. Timed waits start here.
    /// False when waiting or empty.
    pub fn pop_step(&mut self, now_ms: i64, step: &mut Vec<PageAction>) -> bool {
        step.clear();
        if self.wait != ActionWait::None {
            return false;
        }
        loop {
            let Some(front) = self.items.front() else {
                return false;
            };
            match front {
                SequenceItem::Wait { ms } => {
                    let ms = (*ms).max(0);
                    self.items.pop_front();
                    if ms == 0 {
                        continue;
                    }
                    self.wait = ActionWait::Timed;
                    self.wait_until_ms = now_ms.saturating_add(i64::from(ms));
                    return false;
                }
                SequenceItem::Action(action) if action.ty == ActionType::ShowLayers => {
                    while let Some(SequenceItem::Action(next)) = self.items.front() {
                        if next.ty != ActionType::ShowLayers {
                            break;
                        }
                        if let Some(SequenceItem::Action(taken)) = self.items.pop_front() {
                            step.push(*taken);
                        }
                    }
                    return !step.is_empty();
                }
                SequenceItem::Action(_) => {
                    if let Some(SequenceItem::Action(taken)) = self.items.pop_front() {
                        step.push(*taken);
                        return true;
                    }
                    return false;
                }
            }
        }
    }

    /// Advance a timed wait. True when the wait just finished.
    pub fn tick(&mut self, now_ms: i64) -> bool {
        if self.wait != ActionWait::Timed {
            return false;
        }
        if now_ms < self.wait_until_ms {
            return false;
        }
        self.reset_wait();
        true
    }

    /// Pause for GazeMove / Speak. True when a wait started.
    pub fn start_wait(&mut self, action: &PageAction) -> bool {
        self.wait = action_wait_kind(action);
        self.gaze_moved = false;
        self.wait_until_ms = 0;
        self.wait != ActionWait::None
    }

    pub fn start_timed_wait(&mut self, ms: i32, now_ms: i64) -> bool {
        let ms = ms.max(0);
        if ms == 0 {
            return false;
        }
        self.wait = ActionWait::Timed;
        self.wait_until_ms = now_ms.saturating_add(i64::from(ms));
        self.gaze_moved = false;
        true
    }

    pub fn note_button_down(&mut self, button: &str) {
        if button.is_empty() || self.held_buttons.iter().any(|held| held == button) {
            return;
        }
        self.held_buttons.push(button.to_string());
    }

    pub fn note_button_up(&mut self, button: &str) {
        self.held_buttons.retain(|held| held != button);
    }

    pub fn note_gaze_moved(&mut self) {
        if self.wait == ActionWait::GazeMove {
            self.gaze_moved = true;
        }
    }

    /// True: move finished, run the next step. False: not waiting, or aborted.
    pub fn note_gaze_disarmed(&mut self) -> bool {
        if self.wait != ActionWait::GazeMove {
            return false;
        }
        self.wait = ActionWait::None;
        if !self.gaze_moved {
            self.items.clear();
            self.aborted = true;
            return false;
        }
        self.gaze_moved = false;
        true
    }

    pub fn note_speak_finished(&mut self) -> bool {
        if self.wait != ActionWait::Speak {
            return false;
        }
        self.wait = ActionWait::None;
        true
    }

    fn reset_wait(&mut self) {
        self.wait = ActionWait::None;
        self.wait_until_ms = 0;
        self.gaze_moved = false;
    }
}

/// Same-target redispatch while busy cancels and does not start a new run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchDecision {
    CancelOnly,
    Start,
}

pub fn dispatch_decision(seq: &ActionSequence, page_id: &str, target_id: &str) -> DispatchDecision {
    if !seq.idle() && seq.matches_target(page_id, target_id) {
        DispatchDecision::CancelOnly
    } else {
        DispatchDecision::Start
    }
}

/// Sticky loops for page targets. The caller ticks time and reports pass finish.
#[derive(Debug, Clone, PartialEq)]
struct LoopEntry {
    page_id: String,
    target_id: String,
    active_state_key: String,
    actions: Vec<PageAction>,
    started_ms: i64,
    next_ms: i64,
    in_pass: bool,
    passes: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionLoopBank {
    loops: HashMap<String, LoopEntry>,
    engage: HashSet<String>,
}

impl ActionLoopBank {
    fn key_for(page_id: &str, target_id: &str) -> String {
        format!("{page_id}\u{1f}{target_id}")
    }

    /// Second activation of the same cell while latched is ignored until leave.
    pub fn toggle(
        &mut self,
        page_id: &str,
        target_id: &str,
        actions: Vec<PageAction>,
        active_state_key: &str,
        now_ms: i64,
    ) -> bool {
        let key = Self::key_for(page_id, target_id);
        if self.engage.contains(&key) {
            return self.loops.contains_key(&key);
        }
        if self.loops.contains_key(&key) {
            self.engage.insert(key);
            self.stop(page_id, target_id);
            return false;
        }
        if !self.start(page_id, target_id, actions, active_state_key, now_ms) {
            return false;
        }
        self.engage.insert(Self::key_for(page_id, target_id));
        true
    }

    pub fn start(
        &mut self,
        page_id: &str,
        target_id: &str,
        actions: Vec<PageAction>,
        active_state_key: &str,
        now_ms: i64,
    ) -> bool {
        if actions.is_empty() {
            return false;
        }
        let key = Self::key_for(page_id, target_id);
        if self.loops.contains_key(&key) {
            self.stop(page_id, target_id);
        }
        let state_key = if active_state_key.is_empty() {
            target_id.to_string()
        } else {
            active_state_key.to_string()
        };
        self.loops.insert(
            key,
            LoopEntry {
                page_id: page_id.to_string(),
                target_id: target_id.to_string(),
                active_state_key: state_key,
                actions,
                started_ms: now_ms,
                next_ms: now_ms.saturating_add(LOOP_FIRST_DELAY_MS),
                in_pass: false,
                passes: 0,
            },
        );
        true
    }

    pub fn stop(&mut self, page_id: &str, target_id: &str) {
        self.loops.remove(&Self::key_for(page_id, target_id));
    }

    pub fn stop_page(&mut self, page_id: &str) {
        self.loops.retain(|_, entry| entry.page_id != page_id);
        let prefix = format!("{page_id}\u{1f}");
        self.engage.retain(|key| !key.starts_with(&prefix));
    }

    pub fn stop_all(&mut self) {
        self.loops.clear();
        self.engage.clear();
    }

    pub fn clear_all_engage_latches(&mut self) {
        self.engage.clear();
    }

    pub fn is_active(&self, page_id: &str, target_id: &str) -> bool {
        self.loops.contains_key(&Self::key_for(page_id, target_id))
    }

    pub fn is_active_state(&self, active_state_key: &str) -> bool {
        if active_state_key.is_empty() {
            return false;
        }
        self.loops
            .values()
            .any(|entry| entry.active_state_key == active_state_key)
    }

    pub fn any_active(&self) -> bool {
        !self.loops.is_empty()
    }

    /// Active-state keys currently lit by running loops.
    #[must_use]
    pub fn active_state_keys(&self) -> Vec<String> {
        self.loops
            .values()
            .map(|entry| entry.active_state_key.clone())
            .filter(|key| !key.is_empty())
            .collect()
    }

    /// Loops whose delay elapsed and that are not already in a pass.
    /// A loop past `LOOP_MAX_MS` is dropped instead of firing.
    pub fn due(&mut self, now_ms: i64) -> Vec<(String, String, Vec<PageAction>)> {
        let mut expired = Vec::new();
        let mut ready = Vec::new();
        for (key, entry) in &self.loops {
            if now_ms.saturating_sub(entry.started_ms) >= LOOP_MAX_MS {
                expired.push(key.clone());
                continue;
            }
            if !entry.in_pass && now_ms >= entry.next_ms {
                ready.push((
                    entry.page_id.clone(),
                    entry.target_id.clone(),
                    entry.actions.clone(),
                ));
            }
        }
        for key in expired {
            self.loops.remove(&key);
        }
        for (page_id, target_id, _) in &ready {
            if let Some(entry) = self.loops.get_mut(&Self::key_for(page_id, target_id)) {
                entry.in_pass = true;
            }
        }
        ready
    }

    /// Call after a dispatch of this target finished successfully. Cancel does
    /// not call this; the loop sits until the next toggle, timeout, or stop.
    pub fn notify_pass_finished(&mut self, page_id: &str, target_id: &str, now_ms: i64) {
        let key = Self::key_for(page_id, target_id);
        let Some(entry) = self.loops.get_mut(&key) else {
            return;
        };
        entry.in_pass = false;
        entry.passes = entry.passes.saturating_add(1);
        entry.next_ms = now_ms.saturating_add(LOOP_NEXT_DELAY_MS);
    }
}

/// Per-cell dwell phases: first activation enters phase 0; each later
/// activation advances, wrapping last → first. Leave commits the current phase.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DwellPhaseBank {
    index: HashMap<String, i32>,
}

impl DwellPhaseBank {
    pub fn on_activated(&mut self, key: &str, phase_count: i32) {
        if key.is_empty() || phase_count <= 0 {
            return;
        }
        match self.index.get_mut(key) {
            Some(current) => *current = (*current + 1) % phase_count,
            None => {
                self.index.insert(key.to_string(), 0);
            }
        }
    }

    pub fn current(&self, key: &str) -> Option<i32> {
        self.index.get(key).copied()
    }

    pub fn take_commit(&mut self, key: &str) -> Option<i32> {
        self.index.remove(key)
    }

    pub fn clear(&mut self) {
        self.index.clear();
    }
}

/// Sticky hold for modifiers: one-shot Down auto-releases after a standard key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModHold {
    #[default]
    Up,
    Down,
    Locked,
}

/// One planned key edge. The caller injects these in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModEdge {
    pub key: String,
    pub down: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ModSlot {
    state: ModHold,
    inject_name: String,
    held_since_ms: i64,
}

/// Cycles modifier keys Up → Down → Locked → Up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModifierState {
    slots: HashMap<String, ModSlot>,
    transient_shift_refs: i32,
}

impl ModifierState {
    pub fn canonical_modifier(key_name: &str) -> Option<&'static str> {
        let n = normalize_key(key_name);
        Some(match n.as_str() {
            "shift" | "lshift" | "rshift" | "leftshift" | "rightshift" => "shift",
            "control" | "ctrl" | "lcontrol" | "rcontrol" | "lctrl" | "rctrl" | "leftctrl"
            | "rightctrl" | "leftcontrol" | "rightcontrol" => "ctrl",
            "alt" | "menu" | "lalt" | "ralt" | "lmenu" | "rmenu" | "leftalt" | "rightalt" => "alt",
            "win" | "lwin" | "rwin" | "windows" | "leftwin" | "rightwin" | "meta" | "lmeta"
            | "rmeta" => "win",
            _ => return None,
        })
    }

    pub fn is_modifier(key_name: &str) -> bool {
        Self::canonical_modifier(key_name).is_some()
    }

    pub fn inject_name_for(canonical: &str) -> &'static str {
        match canonical {
            "shift" => "Shift",
            "ctrl" => "Control",
            "alt" => "Alt",
            "win" => "LWin",
            _ => "",
        }
    }

    pub fn state(&self, key_name: &str) -> ModHold {
        let Some(id) = Self::canonical_modifier(key_name) else {
            return ModHold::Up;
        };
        self.slots
            .get(id)
            .map(|slot| slot.state)
            .unwrap_or(ModHold::Up)
    }

    pub fn is_held(&self, key_name: &str) -> bool {
        matches!(self.state(key_name), ModHold::Down | ModHold::Locked)
    }

    pub fn is_locked(&self, key_name: &str) -> bool {
        self.state(key_name) == ModHold::Locked
    }

    pub fn any_held(&self) -> bool {
        self.slots.values().any(|slot| slot.state != ModHold::Up)
    }

    pub fn held_canonical(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, slot)| slot.state != ModHold::Up)
            .map(|(id, _)| id.clone())
            .collect();
        out.sort();
        out
    }

    /// Modifier tap: Up→Down→Locked→Up.
    pub fn cycle(&mut self, key_name: &str, now_ms: i64) -> Result<Vec<ModEdge>, String> {
        let Some(id) = Self::canonical_modifier(key_name) else {
            return Err(format!("Not a modifier: {key_name}"));
        };
        let inject = {
            let trimmed = key_name.trim();
            if trimmed.is_empty() {
                Self::inject_name_for(id).to_string()
            } else {
                trimmed.to_string()
            }
        };
        let cur = self.state(id);
        let next = match cur {
            ModHold::Up => ModHold::Down,
            ModHold::Down => ModHold::Locked,
            ModHold::Locked => ModHold::Up,
        };
        self.set_slot(id, next, &inject, now_ms)
    }

    pub fn down(&mut self, key_name: &str, now_ms: i64) -> Result<Vec<ModEdge>, String> {
        let Some(id) = Self::canonical_modifier(key_name) else {
            return Ok(Vec::new());
        };
        if self.state(id) != ModHold::Up {
            return Ok(Vec::new());
        }
        self.set_slot(id, ModHold::Down, key_name.trim(), now_ms)
    }

    pub fn up(&mut self, key_name: &str, now_ms: i64) -> Result<Vec<ModEdge>, String> {
        let Some(id) = Self::canonical_modifier(key_name) else {
            return Ok(Vec::new());
        };
        if self.state(id) == ModHold::Up {
            return Ok(Vec::new());
        }
        self.set_slot(id, ModHold::Up, key_name.trim(), now_ms)
    }

    /// Release Down (not Locked) modifiers after a standard-key activation.
    pub fn release_one_shot(&mut self, now_ms: i64) -> Vec<ModEdge> {
        let ids: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, slot)| slot.state == ModHold::Down)
            .map(|(id, _)| id.clone())
            .collect();
        let mut edges = Vec::new();
        for id in ids {
            if let Ok(mut next) = self.set_slot(&id, ModHold::Up, "", now_ms) {
                edges.append(&mut next);
            }
        }
        edges
    }

    /// Release every held modifier, including locked.
    pub fn release_all(&mut self, now_ms: i64) -> Vec<ModEdge> {
        self.transient_shift_refs = 0;
        let ids: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, slot)| slot.state != ModHold::Up)
            .map(|(id, _)| id.clone())
            .collect();
        let mut edges = Vec::new();
        for id in ids {
            if let Ok(mut next) = self.set_slot(&id, ModHold::Up, "", now_ms) {
                edges.append(&mut next);
            }
        }
        edges
    }

    /// After a combo, re-send key-down for each locked modifier.
    pub fn reassert_locked(&self) -> Vec<ModEdge> {
        self.slots
            .iter()
            .filter(|(_, slot)| slot.state == ModHold::Locked)
            .map(|(id, slot)| ModEdge {
                key: if slot.inject_name.is_empty() {
                    Self::inject_name_for(id).to_string()
                } else {
                    slot.inject_name.clone()
                },
                down: true,
            })
            .collect()
    }

    pub fn push_transient_shift(&mut self, now_ms: i64) -> Result<Vec<ModEdge>, String> {
        let mut edges = Vec::new();
        if self.transient_shift_refs == 0 && self.state("shift") == ModHold::Up {
            edges.extend(self.set_slot("shift", ModHold::Down, "Shift", now_ms)?);
        }
        self.transient_shift_refs = self.transient_shift_refs.saturating_add(1);
        Ok(edges)
    }

    pub fn pop_transient_shift(&mut self, now_ms: i64) -> Vec<ModEdge> {
        if self.transient_shift_refs <= 0 {
            return Vec::new();
        }
        self.transient_shift_refs -= 1;
        if self.transient_shift_refs > 0 {
            return Vec::new();
        }
        if self.state("shift") != ModHold::Down {
            return Vec::new();
        }
        self.set_slot("shift", ModHold::Up, "Shift", now_ms)
            .unwrap_or_default()
    }

    /// Force-up holds that exceeded the Qt safety timeouts.
    pub fn tick_timeouts(&mut self, now_ms: i64) -> Vec<ModEdge> {
        let drop: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, slot)| {
                if slot.state == ModHold::Up {
                    return false;
                }
                let lim = if slot.state == ModHold::Locked {
                    MOD_LOCKED_TIMEOUT_MS
                } else {
                    MOD_DOWN_TIMEOUT_MS
                };
                now_ms.saturating_sub(slot.held_since_ms) >= lim
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut edges = Vec::new();
        for id in drop {
            if let Ok(mut next) = self.set_slot(&id, ModHold::Up, "", now_ms) {
                edges.append(&mut next);
            }
        }
        edges
    }

    fn set_slot(
        &mut self,
        canonical: &str,
        next: ModHold,
        inject_name: &str,
        now_ms: i64,
    ) -> Result<Vec<ModEdge>, String> {
        let slot = self
            .slots
            .entry(canonical.to_string())
            .or_insert_with(|| ModSlot {
                state: ModHold::Up,
                inject_name: String::new(),
                held_since_ms: 0,
            });
        let prev = slot.state;
        if prev == next {
            if slot.inject_name.is_empty() {
                slot.inject_name = inject_name.to_string();
            }
            return Ok(Vec::new());
        }
        let was_held = prev != ModHold::Up;
        let will_hold = next != ModHold::Up;
        let mut name = if slot.inject_name.is_empty() {
            inject_name.to_string()
        } else {
            slot.inject_name.clone()
        };
        if name.is_empty() {
            name = Self::inject_name_for(canonical).to_string();
        }
        let mut edges = Vec::new();
        if !was_held && will_hold {
            edges.push(ModEdge {
                key: name.clone(),
                down: true,
            });
        } else if was_held && !will_hold {
            edges.push(ModEdge {
                key: name.clone(),
                down: false,
            });
        }
        slot.state = next;
        slot.inject_name = if will_hold { name } else { String::new() };
        slot.held_since_ms = if will_hold { now_ms } else { 0 };
        Ok(edges)
    }
}

fn normalize_key(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|ch| *ch != ' ' && *ch != '_' && *ch != '-')
        .collect()
}

/// Armed gaze-pointer purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmKind {
    Move,
    LeftClick,
    RightClick,
    MiddleClick,
    DoubleClick,
    LeftDrag,
}

/// Left-drag progress after arming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DragPhase {
    #[default]
    Idle,
    Armed,
    Pressed,
}

/// Pointer work the caller injects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PointerEvent {
    MoveTo { x: i32, y: i32 },
    Button { button: String, down: bool },
    Click { button: String, times: u32 },
}

/// Armed gaze-move, click-at-gaze, and two-point LeftDrag.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArmedPointer {
    kind: Option<ArmKind>,
    drag: DragPhase,
    press: Option<(i32, i32)>,
    last: Option<(i32, i32)>,
}

impl ArmedPointer {
    pub fn armed(&self) -> bool {
        self.kind.is_some() || self.drag != DragPhase::Idle
    }

    pub fn kind(&self) -> Option<ArmKind> {
        self.kind
    }

    pub fn drag_phase(&self) -> DragPhase {
        self.drag
    }

    pub fn arm(&mut self, kind: ArmKind) {
        self.kind = Some(kind);
        if kind == ArmKind::LeftDrag {
            self.drag = DragPhase::Armed;
            self.press = None;
        }
    }

    pub fn arm_click(&mut self, button: &str, kind: ClickKind) {
        let arm = if kind == ClickKind::Double {
            ArmKind::DoubleClick
        } else if button.eq_ignore_ascii_case("right") {
            ArmKind::RightClick
        } else if button.eq_ignore_ascii_case("middle") {
            ArmKind::MiddleClick
        } else {
            ArmKind::LeftClick
        };
        self.arm(arm);
    }

    /// Gaze left the activator. Completes move/click, or advances LeftDrag.
    pub fn place(&mut self, x: i32, y: i32) -> Vec<PointerEvent> {
        let Some(kind) = self.kind else {
            if self.drag == DragPhase::Pressed {
                return self.finish_drag(x, y, false);
            }
            return Vec::new();
        };
        match kind {
            ArmKind::Move => {
                self.clear_arm();
                vec![PointerEvent::MoveTo { x, y }]
            }
            ArmKind::LeftClick => {
                self.clear_arm();
                vec![
                    PointerEvent::MoveTo { x, y },
                    PointerEvent::Click {
                        button: "left".into(),
                        times: 1,
                    },
                ]
            }
            ArmKind::RightClick => {
                self.clear_arm();
                vec![
                    PointerEvent::MoveTo { x, y },
                    PointerEvent::Click {
                        button: "right".into(),
                        times: 1,
                    },
                ]
            }
            ArmKind::MiddleClick => {
                self.clear_arm();
                vec![
                    PointerEvent::MoveTo { x, y },
                    PointerEvent::Click {
                        button: "middle".into(),
                        times: 1,
                    },
                ]
            }
            ArmKind::DoubleClick => {
                self.clear_arm();
                vec![
                    PointerEvent::MoveTo { x, y },
                    PointerEvent::Click {
                        button: "left".into(),
                        times: 2,
                    },
                ]
            }
            ArmKind::LeftDrag => {
                self.kind = None;
                self.drag = DragPhase::Pressed;
                self.press = Some((x, y));
                self.last = Some((x, y));
                vec![
                    PointerEvent::MoveTo { x, y },
                    PointerEvent::Button {
                        button: "left".into(),
                        down: true,
                    },
                ]
            }
        }
    }

    /// Follow gaze while the left button is held.
    pub fn follow(&mut self, x: i32, y: i32) -> Vec<PointerEvent> {
        if self.drag != DragPhase::Pressed {
            return Vec::new();
        }
        if self.last == Some((x, y)) {
            return Vec::new();
        }
        self.last = Some((x, y));
        vec![PointerEvent::MoveTo { x, y }]
    }

    /// Second gaze point: warp there and release.
    pub fn release_at(&mut self, x: i32, y: i32) -> Vec<PointerEvent> {
        self.finish_drag(x, y, false)
    }

    /// Cancel: release at the press point when a drag is down, otherwise disarm.
    pub fn cancel(&mut self) -> Vec<PointerEvent> {
        if self.drag == DragPhase::Pressed {
            let (x, y) = self.press.or(self.last).unwrap_or((0, 0));
            return self.finish_drag(x, y, true);
        }
        self.clear_arm();
        self.drag = DragPhase::Idle;
        Vec::new()
    }

    fn finish_drag(&mut self, x: i32, y: i32, cancel: bool) -> Vec<PointerEvent> {
        if self.drag != DragPhase::Pressed {
            self.clear_arm();
            self.drag = DragPhase::Idle;
            return Vec::new();
        }
        let mut events = Vec::new();
        if cancel {
            if let Some((px, py)) = self.press {
                events.push(PointerEvent::MoveTo { x: px, y: py });
            }
        } else {
            events.push(PointerEvent::MoveTo { x, y });
        }
        events.push(PointerEvent::Button {
            button: "left".into(),
            down: false,
        });
        self.clear_arm();
        self.drag = DragPhase::Idle;
        self.press = None;
        self.last = None;
        events
    }

    fn clear_arm(&mut self) {
        self.kind = None;
    }
}

/// Snapshot of shown layers and open page ids for `GoBack`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavMark {
    pub root_id: String,
    pub root_shown: Vec<i32>,
    pub pages: Vec<(String, Vec<i32>)>,
}

/// `GoBack` breadcrumb stack with consecutive dedupe and a cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavHistory<T = NavMark> {
    stack: Vec<T>,
    cap: usize,
}

impl<T> Default for NavHistory<T> {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            cap: NAV_HISTORY_CAP,
        }
    }
}

impl<T: PartialEq> NavHistory<T> {
    pub fn new(cap: usize) -> Self {
        Self {
            stack: Vec::new(),
            cap: cap.max(1),
        }
    }

    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn clear(&mut self) {
        self.stack.clear();
    }

    /// Skip a consecutive duplicate. Drop the oldest mark when over cap.
    pub fn push(&mut self, mark: T) {
        if self.stack.last() == Some(&mark) {
            return;
        }
        self.stack.push(mark);
        while self.stack.len() > self.cap {
            self.stack.remove(0);
        }
    }

    pub fn pop(&mut self) -> Option<T> {
        self.stack.pop()
    }
}

impl NavHistory<NavMark> {
    pub fn go_back(&mut self) -> Result<NavMark, String> {
        self.pop()
            .ok_or_else(|| "No page breadcrumb to go back to".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::types::ActionType;

    fn click() -> PageAction {
        PageAction {
            ty: ActionType::Click,
            ..PageAction::default()
        }
    }

    fn gaze_move() -> PageAction {
        PageAction {
            ty: ActionType::Move,
            move_mode: MoveMode::Gaze,
            ..PageAction::default()
        }
    }

    fn show_layers() -> PageAction {
        PageAction {
            ty: ActionType::ShowLayers,
            ..PageAction::default()
        }
    }

    #[test]
    fn ordered_sequence_runs_wait_then_cancel() {
        let mut seq = ActionSequence::default();
        seq.begin_items(
            vec![
                SequenceItem::action(click()),
                SequenceItem::Wait { ms: 40 },
                SequenceItem::action(gaze_move()),
            ],
            "p",
            "c",
        );
        let mut step = Vec::new();
        assert!(seq.pop_step(0, &mut step));
        assert_eq!(step[0].ty, ActionType::Click);
        assert!(!seq.pop_step(0, &mut step));
        assert_eq!(seq.wait(), ActionWait::Timed);
        assert!(!seq.tick(39));
        assert!(seq.is_waiting());
        assert!(seq.tick(40));
        assert!(!seq.is_waiting());
        assert!(seq.pop_step(40, &mut step));
        assert_eq!(step[0].ty, ActionType::Move);
        seq.cancel();
        assert!(seq.idle());
        assert!(!seq.pop_step(40, &mut step));
    }

    #[test]
    fn pop_batches_show_layers_and_gaze_wait_matches_qt() {
        assert_eq!(action_wait_kind(&gaze_move()), ActionWait::GazeMove);
        let nudge = PageAction {
            ty: ActionType::Move,
            move_mode: MoveMode::Direction,
            ..PageAction::default()
        };
        assert_eq!(action_wait_kind(&nudge), ActionWait::None);
        let drag = PageAction {
            ty: ActionType::LeftDrag,
            move_mode: MoveMode::Gaze,
            ..PageAction::default()
        };
        assert_eq!(action_wait_kind(&drag), ActionWait::None);

        let mut seq = ActionSequence::default();
        seq.begin(vec![show_layers(), show_layers(), click()], "p", "c");
        let mut step = Vec::new();
        assert!(seq.pop_step(0, &mut step));
        assert_eq!(step.len(), 2);
        assert!(seq.pop_step(0, &mut step));
        assert_eq!(step[0].ty, ActionType::Click);

        seq.begin(vec![gaze_move(), click()], "p", "c");
        assert!(seq.pop_step(0, &mut step));
        assert!(seq.start_wait(&gaze_move()));
        assert!(!seq.pop_step(0, &mut step));
        seq.note_gaze_moved();
        assert!(seq.note_gaze_disarmed());
        assert!(seq.pop_step(0, &mut step));
        assert_eq!(step[0].ty, ActionType::Click);

        seq.begin(vec![gaze_move(), click()], "p", "c");
        assert!(seq.pop_step(0, &mut step));
        assert!(seq.start_wait(&gaze_move()));
        assert!(!seq.note_gaze_disarmed());
        assert!(seq.aborted());
        assert!(seq.idle());
    }

    #[test]
    fn same_target_busy_cancels_only() {
        let mut seq = ActionSequence::default();
        seq.begin(vec![click()], "p", "c");
        assert_eq!(
            dispatch_decision(&seq, "p", "c"),
            DispatchDecision::CancelOnly
        );
        assert_eq!(
            dispatch_decision(&seq, "p", "other"),
            DispatchDecision::Start
        );
        assert_eq!(dispatch_decision(&seq, "p", ""), DispatchDecision::Start);
        seq.note_button_down("left");
        seq.note_button_down("left");
        assert_eq!(seq.held_buttons().len(), 1);
        seq.cancel();
        assert!(seq.held_buttons().is_empty());
    }

    #[test]
    fn action_loop_repeats_until_cancelled() {
        let mut loops = ActionLoopBank::default();
        assert!(loops.start("p", "c", vec![click()], "", 0));
        assert!(loops.due(119).is_empty());
        let first = loops.due(120);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].2.len(), 1);
        assert!(loops.due(200).is_empty());
        loops.notify_pass_finished("p", "c", 120);
        let second = loops.due(150);
        assert_eq!(second.len(), 1);
        loops.stop("p", "c");
        loops.notify_pass_finished("p", "c", 150);
        assert!(loops.due(200).is_empty());
        assert!(!loops.any_active());

        assert!(loops.toggle("p", "cell", vec![click(), click()], "loop.cell", 0));
        assert!(loops.is_active_state("loop.cell"));
        assert!(loops.toggle("p", "cell", vec![click()], "loop.cell", 10));
        assert!(loops.any_active());
        loops.clear_all_engage_latches();
        assert!(!loops.toggle("p", "cell", vec![click()], "loop.cell", 12));
        assert!(!loops.any_active());
    }

    #[test]
    fn dwell_phases_advance_then_commit_on_leave() {
        let mut bank = DwellPhaseBank::default();
        bank.on_activated("p:a", 3);
        assert_eq!(bank.current("p:a"), Some(0));
        bank.on_activated("p:a", 3);
        assert_eq!(bank.current("p:a"), Some(1));
        bank.on_activated("p:a", 3);
        bank.on_activated("p:a", 3);
        assert_eq!(bank.current("p:a"), Some(0));
        assert_eq!(bank.take_commit("p:a"), Some(0));
        assert_eq!(bank.current("p:a"), None);
    }

    #[test]
    fn modifier_cycles_up_down_locked_up() {
        let mut mods = ModifierState::default();
        assert_eq!(ModifierState::canonical_modifier("LeftCtrl"), Some("ctrl"));
        assert_eq!(ModifierState::canonical_modifier("l-shift"), Some("shift"));
        assert!(!ModifierState::is_modifier("AltGr"));

        let down = mods.cycle("Control", 0).unwrap();
        assert_eq!(
            down,
            vec![ModEdge {
                key: "Control".into(),
                down: true
            }]
        );
        assert_eq!(mods.state("ctrl"), ModHold::Down);
        assert!(mods.is_held("leftCtrl"));
        assert!(!mods.is_locked("Control"));

        let lock = mods.cycle("Control", 1).unwrap();
        assert!(lock.is_empty());
        assert_eq!(mods.state("Control"), ModHold::Locked);
        assert!(mods.is_locked("ctrl"));

        let up = mods.cycle("Control", 2).unwrap();
        assert_eq!(
            up,
            vec![ModEdge {
                key: "Control".into(),
                down: false
            }]
        );
        assert!(!mods.is_held("Control"));
    }

    #[test]
    fn transient_shift_releases_after_the_next_key() {
        let mut mods = ModifierState::default();
        mods.cycle("Shift", 0).unwrap();
        assert_eq!(mods.state("Shift"), ModHold::Down);
        let released = mods.release_one_shot(1);
        assert_eq!(
            released,
            vec![ModEdge {
                key: "Shift".into(),
                down: false
            }]
        );
        assert_eq!(mods.state("Shift"), ModHold::Up);

        mods.cycle("Shift", 2).unwrap();
        mods.cycle("Shift", 3).unwrap();
        assert!(mods.release_one_shot(4).is_empty());
        assert!(mods.is_locked("Shift"));

        mods.push_transient_shift(5).unwrap();
        assert!(mods.is_held("shift"));
        let popped = mods.pop_transient_shift(6);
        assert!(popped.is_empty());
        assert!(mods.is_locked("Shift"));
    }

    #[test]
    fn release_all_clears_locked_on_close() {
        let mut mods = ModifierState::default();
        mods.cycle("Alt", 0).unwrap();
        mods.cycle("Alt", 1).unwrap();
        mods.cycle("LWin", 2).unwrap();
        assert!(mods.any_held());
        let edges = mods.release_all(3);
        assert_eq!(edges.len(), 2);
        assert!(!mods.any_held());
        assert!(!mods.is_locked("alt"));
        assert!(!mods.is_held("win"));
    }

    #[test]
    fn armed_click_and_two_point_left_drag() {
        let mut pointer = ArmedPointer::default();
        pointer.arm_click("right", ClickKind::Default);
        assert!(pointer.armed());
        let click = pointer.place(10, 20);
        assert_eq!(
            click,
            vec![
                PointerEvent::MoveTo { x: 10, y: 20 },
                PointerEvent::Click {
                    button: "right".into(),
                    times: 1
                }
            ]
        );
        assert!(!pointer.armed());

        pointer.arm(ArmKind::LeftDrag);
        assert_eq!(pointer.drag_phase(), DragPhase::Armed);
        let press = pointer.place(4, 5);
        assert_eq!(
            press,
            vec![
                PointerEvent::MoveTo { x: 4, y: 5 },
                PointerEvent::Button {
                    button: "left".into(),
                    down: true
                }
            ]
        );
        assert_eq!(pointer.drag_phase(), DragPhase::Pressed);
        assert_eq!(
            pointer.follow(8, 9),
            vec![PointerEvent::MoveTo { x: 8, y: 9 }]
        );
        let release = pointer.release_at(12, 13);
        assert_eq!(
            release,
            vec![
                PointerEvent::MoveTo { x: 12, y: 13 },
                PointerEvent::Button {
                    button: "left".into(),
                    down: false
                }
            ]
        );
        assert!(!pointer.armed());

        pointer.arm(ArmKind::LeftDrag);
        pointer.place(1, 1);
        let cancel = pointer.cancel();
        assert_eq!(
            cancel,
            vec![
                PointerEvent::MoveTo { x: 1, y: 1 },
                PointerEvent::Button {
                    button: "left".into(),
                    down: false
                }
            ]
        );
        pointer.arm(ArmKind::Move);
        assert!(pointer.cancel().is_empty());
        assert!(!pointer.armed());
    }

    #[test]
    fn nav_history_dedupes_caps_and_pops() {
        let mut history = NavHistory::new(2);
        let a = NavMark {
            root_id: "main".into(),
            root_shown: vec![1],
            pages: Vec::new(),
        };
        let b = NavMark {
            root_id: "main".into(),
            root_shown: vec![2],
            pages: vec![("qwerty_main".into(), vec![1])],
        };
        let c = NavMark {
            root_id: "main".into(),
            root_shown: vec![1],
            pages: vec![("compose".into(), vec![1])],
        };
        history.push(a.clone());
        history.push(a.clone());
        assert_eq!(history.len(), 1);
        history.push(b.clone());
        history.push(c.clone());
        assert_eq!(history.len(), 2);
        assert_eq!(history.go_back().unwrap(), c);
        assert_eq!(history.go_back().unwrap(), b);
        assert_eq!(
            history.go_back().unwrap_err(),
            "No page breadcrumb to go back to"
        );
    }
}
