//! The dock from `resources/layouts/main.xml`, drawn on the window.
//!
//! Boards layout in monitor space even when the host HWND is fitted to chrome
//! (`overlay::layout_viewport`). A click hits the painted rect. Tobii gaze,
//! when a tracker is connected, hits the dwell box. Otherwise the pointer does.
//! Speak-page keys edit that page's phrase. Mouse clicks, moves, and scrolls
//! are sent. Gamepad steps wait for ViGEm.

use std::collections::HashMap;

use eframe::egui;
use gazer_core::mapping::{load_mapping_file, MappingProfile};

use crate::actions::{self, Mods, Phrase, Pointer};
use crate::assist::{AssistRuntime, GazePause};
use crate::commands::{self, CommandOut};
use crate::fonts;
use crate::gaze::{self, Tracker};
use crate::head::Drive;
use crate::head_preview::{HeadPreview, PreviewFrame};
use crate::icons::{self, Icons};
use crate::inject;
use crate::key_glyphs;
use crate::overlay::{self, PaintedRegion};
use crate::pages::PageStack;
use crate::session::Session;
use crate::theme::{contrast_on, mix, mix_tone, progress_on_fill, Rgba, Theme};
use gazer_core::assist::{
    look_to_pie_preview_from_caption, look_to_pie_preview_layout, AssistRect, LookToPie, PieBand,
    LOOK_TO_PIE_MAX, LOOK_TO_PIE_MIN,
};

use gazer_core::page::{
    activation_flash_envelope, anchor_delta, auto_close_envelope, character_symbol,
    choose_rapid_steps, dispatch_decision, drawer_finished, drawer_scale, effects_of,
    gaze_covers_board, hides_until_progress, hit_board_scene, hit_gaze_scene_engaged, hover_shown,
    key_gravity_pick, layout_scene, map_drawer_rect, progress_fill_slice, radial_ring_geom,
    resolve_move_coords, resolved_corners, resolved_edges, uses_rapid_dwell, ActionLoopBank,
    ActionSequence, ActionType, ActionWait, AutoClosePhase, BoardEffect, BoardLayout, BoardRect,
    BoardScreen, BoardSurface, BoardTarget, DispatchDecision, DrawerPhase, DwellPhaseBank,
    DwellStateMachine, FillDir, KeyGravityCell, KeyGravityQuery, MoveMode, MoveSpace, PageAction,
    PageDocument, ProgressStyle, StartHold, HOVER_DELAY_MS,
};

#[path = "board_gaze.rs"]
mod frame;

enum ActionRun {
    Continue,
    Wait,
    Quit,
}

pub struct BoardView {
    stack: PageStack,
    gaze: DwellStateMachine,
    tracker: Tracker,
    painted: Vec<PaintedRegion>,
    profile: MappingProfile,
    icons: Icons,
    pointer: Pointer,
    mods: Mods,
    head: Drive,
    session: Session,
    hover_started_ms: i64,
    flash_id: String,
    flash_started_ms: i64,
    drawer_phase: DrawerPhase,
    drawer_started_ms: i64,
    dismiss_shown: Option<Vec<i32>>,
    last_drawer_shown: bool,
    last_root_shown: Vec<i32>,
    idle_started_ms: i64,
    idle_running: bool,
    sequence: ActionSequence,
    loops: ActionLoopBank,
    phases: DwellPhaseBank,
    last_hover: String,
    now_ms: i64,
    speak_wait: bool,
    phase_src: HashMap<String, Vec<Vec<PageAction>>>,
    key_holds: Vec<(String, i64)>,
    open_editor: bool,
    open_settings: bool,
    last_aim: Option<(f64, f64)>,
    lint_spans: Vec<(i32, i32)>,
    phrase_advances: Vec<f32>,
    phrase_line_height: f32,
    phrase_edit_ms: i64,
    phrase_seen_caret: i32,
    phrase_seen_text: String,
    copy_ack_until_ms: i64,
    copy_dwell_started_ms: i64,
    copy_hot: bool,
    frost_tex: Option<egui::TextureHandle>,
    frost_size: (u32, u32),
    frost_radius: f64,
    frost_page: String,
    left_drag_wait: bool,
    startup_layers_applied: bool,
    assist: AssistRuntime,
    head_preview: HeadPreview,
    preview_open: bool,
    dwell_hold: StartHold,
    tracking_pages_closed: bool,
    tracking_hold_active: bool,
    had_live_eyes: bool,
    last_dwell_suspend: bool,
    splash_board_active: bool,
    splash_saved_suspend: bool,
    splash_saved_layers: Vec<i32>,
    splash_applied_phase: Option<gazer_core::assist::SplashPhase>,
    volume_arm: crate::volume::Lock,
    volume_drag: crate::volume::Drag,
    volume_paint: Option<(String, f32)>,
    word_look: crate::phrase_grow::PhraseWordLook,
    word_look_ms: i64,
    grow_start: i32,
    grow_end: i32,
    grow_scale: f32,
    pending_inbound: Vec<String>,
    tool_bbox: Option<egui::Rect>,
    settings_gaze: frame::SettingsGaze,
}

impl BoardView {
    fn profile_has(&self, name: &str) -> bool {
        !self.profile.outputs_for(name).is_empty()
    }

    pub fn load_dock() -> Self {
        let session = Session::load();
        let tracker = Tracker::start();
        tracker.set_tracker_pref(session.desktop().tracker_pref);
        Self {
            stack: PageStack::load_main(),
            gaze: DwellStateMachine::default(),
            tracker,
            painted: Vec::new(),
            profile: shipped_profile(),
            icons: Icons::new(),
            pointer: Pointer::default(),
            mods: Mods::new(),
            head: Drive::load(),
            session,
            hover_started_ms: 0,
            flash_id: String::new(),
            flash_started_ms: 0,
            drawer_phase: DrawerPhase::Idle,
            drawer_started_ms: 0,
            dismiss_shown: None,
            last_drawer_shown: false,
            last_root_shown: Vec::new(),
            idle_started_ms: 0,
            idle_running: false,
            sequence: ActionSequence::default(),
            loops: ActionLoopBank::default(),
            phases: DwellPhaseBank::default(),
            last_hover: String::new(),
            now_ms: 0,
            speak_wait: false,
            phase_src: HashMap::new(),
            key_holds: Vec::new(),
            open_editor: false,
            open_settings: false,
            last_aim: None,
            lint_spans: Vec::new(),
            phrase_advances: Vec::new(),
            phrase_line_height: 24.0,
            phrase_edit_ms: 0,
            phrase_seen_caret: -1,
            phrase_seen_text: String::new(),
            copy_ack_until_ms: 0,
            copy_dwell_started_ms: 0,
            copy_hot: false,
            frost_tex: None,
            frost_size: (0, 0),
            frost_radius: 0.0,
            frost_page: String::new(),
            left_drag_wait: false,
            startup_layers_applied: false,
            assist: AssistRuntime::new(),
            head_preview: HeadPreview::new(),
            preview_open: false,
            dwell_hold: StartHold::default(),
            tracking_pages_closed: false,
            tracking_hold_active: false,
            had_live_eyes: false,
            last_dwell_suspend: false,
            splash_board_active: false,
            splash_saved_suspend: false,
            splash_saved_layers: Vec::new(),
            splash_applied_phase: None,
            volume_arm: crate::volume::Lock::default(),
            volume_drag: crate::volume::Drag::new(),
            volume_paint: None,
            word_look: crate::phrase_grow::PhraseWordLook::default(),
            word_look_ms: 0,
            grow_start: -1,
            grow_end: -1,
            grow_scale: 1.0,
            pending_inbound: Vec::new(),
            tool_bbox: None,
            settings_gaze: frame::SettingsGaze::default(),
        }
    }

    pub fn take_open_editor(&mut self) -> bool {
        let pending = self.open_editor;
        self.open_editor = false;
        pending
    }

    pub fn take_open_settings(&mut self) -> bool {
        let pending = self.open_settings;
        self.open_settings = false;
        pending
    }

    pub fn toggle_dwell_suspend(&mut self) {
        let on = !self.session.dwell_suspended();
        self.session.set_dwell_suspend(on);
        self.dwell_hold.arm(500);
    }

    pub fn open_preview(&mut self) {
        self.preview_open = !self.preview_open;
    }

    pub fn retry_eye_tracker(&mut self) {
        self.session.set_tracker_pref(0);
        self.tracker.retry();
        self.tracker.set_tracker_pref(0);
    }

    /// Lock/suspend releases holds. Unlock/resume rebinds Tobii.
    pub fn apply_session_action(&mut self, action: crate::session_watch::Action) {
        match action {
            crate::session_watch::Action::None => {}
            crate::session_watch::Action::PauseInject => {
                self.loops.stop_all();
                self.cancel_sequence();
                self.assist.stop_assist_output();
                self.release_held_outputs();
                self.head.release_output();
            }
            crate::session_watch::Action::ResumeAndRebind => {
                if !self.tracker.mouse_only() {
                    self.tracker.rebind();
                }
            }
        }
    }

    pub fn queue_inbound(&mut self, payload: String) {
        self.pending_inbound.push(payload);
    }

    pub fn use_mouse_tracker(&mut self) {
        self.session.set_tracker_pref(1);
        self.tracker.set_tracker_pref(1);
    }

    pub fn screen_capture(&self) -> String {
        self.session
            .settings_doc()
            .get("screenCapture")
            .and_then(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| value.as_i64().map(|n| n.to_string()))
            })
            .unwrap_or_else(|| "all".to_string())
    }

    pub fn set_lint_spans(&mut self, spans: Vec<(i32, i32)>) {
        self.lint_spans = spans;
    }

    pub fn load_live_page(&mut self, page: PageDocument) {
        self.stack.load_live_page(page);
        self.gaze.reset();
        self.cancel_sequence();
        self.loops.stop_all();
        let _ = self.mods.release_all();
        self.flash_id.clear();
        self.dismiss_shown = None;
        self.drawer_phase = DrawerPhase::Idle;
    }

    pub fn theme(&self) -> Theme {
        Theme::from_settings(self.session.settings_doc())
    }

    pub fn apply_desktop(&mut self, desktop: &gazer_core::DesktopSettings) {
        self.session.apply_desktop(desktop);
        self.head.apply(desktop.head.clone());
        self.tracker.set_tracker_pref(desktop.tracker_pref);
        self.stack
            .set_auto_collapse_main(desktop.auto_collapse_main);
    }

    fn pointer_step(&self) -> i32 {
        self.pointer.move_step()
    }

    fn sync_live_binds(&mut self) {
        let mut live = crate::session::LiveBind {
            look_scroll_suspended: self
                .assist
                .maps
                .map(gazer_core::assist::LookToDest::Scroll)
                .suspended(),
            combo_drag: self.assist.combo.drag_held(),
            left_drag: self.assist.left_drag_busy(),
            compose_open: self.stack.page_open("compose"),
            compose_speaking: crate::tts::busy(),
            compose_busy: crate::tts::busy(),
            loop_keys: self.loops.active_state_keys(),
            ..crate::session::LiveBind::default()
        };
        if self.assist.mag.armed() {
            live.mouse_move_to_gaze = self.assist.pending_move_armed();
            live.mouse_left_click = self.assist.pending_click_is("left");
            live.mouse_right_click = self.assist.pending_click_is("right");
            live.mouse_middle_click = self.assist.pending_click_is("middle");
        }
        self.session.set_live(live);
    }

    pub fn recenter_head(&mut self) -> Option<gazer_core::HeadConfig> {
        let pose = self.tracker.head()?;
        self.head.recenter(pose);
        let _ = self.session.persist_head(self.head.config());
        Some(self.head.config().clone())
    }

    fn handle_editor_keys(&mut self, ui: &egui::Ui) {
        if !self.session.editor_open() {
            return;
        }
        let events = ui.input(|input| input.events.clone());
        for event in events {
            match event {
                egui::Event::Text(text) => self.session.type_editor_text(&text),
                egui::Event::Paste(text) => {
                    self.session.set_clipboard(&text);
                    self.session.type_editor_text(&text);
                }
                egui::Event::Copy => {
                    ui.ctx().copy_text(self.session.clipboard());
                }
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    pressed: true,
                    ..
                } => self.session.editor_backspace(),
                egui::Event::Key {
                    key: egui::Key::Enter,
                    pressed: true,
                    ..
                } => {
                    let _ = self.session.editor_enter();
                }
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } => self.session.editor_escape(),
                _ => {}
            }
        }
        let clip = self.session.clipboard();
        if !clip.is_empty() {
            ui.ctx().copy_text(clip);
        }
    }

    fn refresh_compose(&mut self, phrase: &Phrase) {
        self.drain_speech_side_effects();
        let predictions = if self.session.settings_doc().get("composePredictions")
            == Some(&serde_json::Value::Bool(false))
        {
            Vec::new()
        } else {
            gazer_predict::suggest(&phrase.text, phrase.caret_utf16, 5)
        };
        self.session.set_predictions(predictions.clone());
        self.stack.set_compose_live(
            phrase.caret_utf16,
            predictions,
            self.session.compose_topic(),
            self.session.board_actions(),
            self.session.history_open(),
            self.session.spoken(),
            self.session.compose(),
            crate::tts::busy(),
            phrase.sel_start,
            phrase.sel_end,
            crate::tts::eleven_latched(),
        );
        if self.session.take_editor_dirty() {
            self.stack.close_live_editors();
            for page in self.session.editor_pages() {
                self.stack.open_document(page);
            }
        }
    }

    fn push_settings_stamp(&mut self) {
        let mut stamp = self.session.settings_stamp();
        if self.stack.shows_settings_face("main_settings_setup")
            || self.stack.page_open("main_update")
        {
            stamp.update_note = crate::updater::setup_note();
        }
        self.stack.set_settings_stamp(stamp);
    }

    fn restamp_and_relayout(
        &mut self,
        screen: BoardScreen,
        phrase_text: &str,
        layout: &mut BoardLayout,
        now_ms: i64,
    ) {
        if self.session.take_editor_dirty() {
            self.stack.close_live_editors();
            for page in self.session.editor_pages() {
                self.stack.open_document(page);
            }
        }
        self.push_settings_stamp();
        let session = &self.session;
        *layout = if let Some(shown) = &self.dismiss_shown {
            self.stack.layout_with_root_shown(
                screen,
                phrase_text,
                &|key| session.prop(key),
                session.dwell_suspended(),
                shown,
            )
        } else {
            self.stack.layout(
                screen,
                phrase_text,
                &|key| session.prop(key),
                session.dwell_suspended(),
            )
        };
        apply_drawer_motion(layout, self.drawer_scale_now(now_ms));
    }

    fn drain_speech_side_effects(&mut self) {
        let mut recorded = false;
        for ready in crate::tts::take_history_ready() {
            self.session.compose_mut().record_utterance(
                &ready.phrase,
                &ready.backend,
                &ready.model_id,
                &ready.voice_id,
                &ready.pcm,
            );
            recorded = true;
        }
        if recorded {
            let compose = self.session.compose_mut();
            if compose.open_sheet.as_deref() == Some(gazer_core::LIVE_HISTORY) {
                compose.history_page = 0;
                compose.sheet_dirty = true;
            }
        }
        match crate::voices_catalog::take_result() {
            Some(Ok(())) => self.session.compose_mut().sheet_dirty = true,
            Some(Err(err)) => {
                let compose = self.session.compose_mut();
                compose.board_note = err;
                compose.sheet_dirty = true;
            }
            None => {}
        }
    }

    fn place_phrase_caret(&mut self, hit: &BoardTarget, phrase: &mut Phrase) {
        let Some((x, y)) = self.last_aim else {
            return;
        };
        let measured = crate::phrase::uniform_advances(&phrase.text, 10.0);
        let advances = if self.phrase_advances.len() == phrase.text.encode_utf16().count() {
            self.phrase_advances.as_slice()
        } else {
            measured.as_slice()
        };
        let line_height = self.phrase_line_height.max(1.0);
        let frame = phrase_frame_for_hit(hit, phrase, advances, line_height);
        let local_x = (x - hit.rect.x) as f32 - frame.text.x;
        let local_y = (y - hit.rect.y) as f32 - frame.text.y;
        let lines = gazer_core::layout_phrase_in_frame(&phrase.text, advances, &frame, line_height);
        let words = gazer_core::word_spans(&lines, &gazer_core::word_tokens(&phrase.text));
        let word = gazer_core::word_index_at(&words, local_x, local_y);
        if word >= 0 {
            if let Some(span) = words.get(word as usize) {
                let picked = gazer_core::select_word_range(
                    phrase.caret_utf16,
                    phrase.sel_start,
                    phrase.sel_end,
                    span.start,
                    span.end,
                    phrase.shift || self.mods.down("shift"),
                );
                phrase.caret_utf16 = picked.caret;
                phrase.sel_start = picked.sel_start;
                phrase.sel_end = picked.sel_end;
                return;
            }
        }
        phrase.caret_utf16 = gazer_core::caret_at_point(&lines, local_x, local_y);
        phrase.clear_selection();
    }

    fn copy_phrase_selection(&mut self, phrase: &Phrase, now_ms: i64) {
        let text = phrase.selected_text();
        if text.is_empty() {
            return;
        }
        self.session.set_clipboard(&text);
        self.copy_ack_until_ms = now_ms + 1000;
        self.copy_hot = false;
        self.copy_dwell_started_ms = 0;
    }

    fn copy_bubble_shown(&self, phrase: &Phrase, now_ms: i64) -> bool {
        (phrase.sel_end > phrase.sel_start && phrase.sel_start >= 0)
            || self.copy_ack_until_ms > now_ms
    }

    fn copy_bubble_rect(layout: &BoardLayout, viewport: egui::Rect) -> Option<egui::Rect> {
        let target = layout
            .targets
            .iter()
            .find(|target| phrase_display(target))?;
        let rect = chip_rect(viewport.min, target);
        Some(copy_bubble_rect(rect, viewport))
    }

    fn copy_bubble_hit(
        &self,
        layout: &BoardLayout,
        phrase: &Phrase,
        viewport: egui::Rect,
        pointer: egui::Pos2,
    ) -> bool {
        if !self.copy_bubble_shown(phrase, self.now_ms) || self.copy_ack_until_ms > self.now_ms {
            return false;
        }
        Self::copy_bubble_rect(layout, viewport).is_some_and(|copy| copy.contains(pointer))
    }

    fn copy_bubble_view(&self, phrase: &Phrase, now_ms: i64, _progress: f32) -> CopyBubbleView {
        let shown = self.copy_bubble_shown(phrase, now_ms);
        let ack = self.copy_ack_until_ms > now_ms;
        let dwell = if self.copy_hot && self.copy_dwell_started_ms > 0 && !ack {
            ((now_ms - self.copy_dwell_started_ms) as f32 / 600.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        CopyBubbleView {
            shown,
            hot: self.copy_hot && !ack,
            progress: dwell,
            ack,
        }
    }

    fn tick_copy_bubble(
        &mut self,
        layout: &BoardLayout,
        phrase: &mut Phrase,
        viewport: egui::Rect,
        now_ms: i64,
    ) {
        if self.copy_ack_until_ms > 0 && now_ms >= self.copy_ack_until_ms {
            self.copy_ack_until_ms = 0;
        }
        if !self.copy_bubble_shown(phrase, now_ms) {
            self.copy_hot = false;
            self.copy_dwell_started_ms = 0;
            return;
        }
        let Some(copy) = Self::copy_bubble_rect(layout, viewport) else {
            return;
        };
        let hot = self.last_aim.is_some_and(|(x, y)| {
            copy.contains(egui::pos2(
                viewport.min.x + x as f32,
                viewport.min.y + y as f32,
            ))
        });
        if hot && self.copy_ack_until_ms <= now_ms {
            if !self.copy_hot {
                self.copy_dwell_started_ms = now_ms;
            }
            self.copy_hot = true;
            if now_ms - self.copy_dwell_started_ms >= 600 {
                self.copy_phrase_selection(phrase, now_ms);
            }
        } else {
            self.copy_hot = false;
            self.copy_dwell_started_ms = 0;
        }
    }

    fn refresh_frost(&mut self, ctx: &egui::Context, viewport: egui::Rect, layout: &BoardLayout) {
        let radius = layout_max_blur(layout);
        if radius <= 0.0 {
            self.frost_tex = None;
            self.frost_size = (0, 0);
            self.frost_radius = 0.0;
            self.frost_page.clear();
            return;
        }
        let width = viewport.width().round().max(1.0) as u32;
        let height = viewport.height().round().max(1.0) as u32;
        let page = self.stack.frost_key();
        if !frost_should_refresh(
            FrostStamp {
                size: self.frost_size,
                radius: self.frost_radius,
                page: &self.frost_page,
            },
            FrostStamp {
                size: (width, height),
                radius,
                page: &page,
            },
        ) {
            return;
        }
        // Record the identity before the blur so a missing grab is not retried
        // on every frame. The startup photo does not change.
        self.frost_size = (width, height);
        self.frost_radius = radius;
        self.frost_page = page;
        let Some(grab) = crate::assist::startup_desktop() else {
            self.frost_tex = None;
            return;
        };
        let blurred = crate::assist::downscale_blur(&grab, radius);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [blurred.width as usize, blurred.height as usize],
            &blurred.rgba,
        );
        self.frost_tex = Some(ctx.load_texture("gazer-frost", image, egui::TextureOptions::LINEAR));
    }

    fn run_command(
        &mut self,
        name: &str,
        page_id: &str,
        phrase: &mut Phrase,
        notes: &mut Vec<String>,
    ) -> bool {
        match commands::classify(&mut self.session, &phrase.text, phrase.caret_utf16, name) {
            CommandOut::Note(note) => {
                if let Some(rest) = note
                    .strip_prefix("undo:")
                    .or_else(|| note.strip_prefix("redo:"))
                {
                    if let Some((caret, text)) = rest.split_once(':') {
                        if let Ok(caret) = caret.parse::<i32>() {
                            phrase.text = text.to_string();
                            phrase.caret_utf16 = caret;
                        }
                    }
                }
                notes.push(note);
                self.head.apply(self.session.desktop().head.clone());
                false
            }
            CommandOut::Quit => true,
            CommandOut::OpenEditor => {
                self.open_editor = true;
                notes.push("Editor".to_string());
                false
            }
            CommandOut::OpenSettings => {
                self.open_settings = true;
                notes.push("Settings".to_string());
                false
            }
            CommandOut::OpenPage(id) => {
                match self.stack.open_page(&id) {
                    Ok(()) => notes.push(if id == "compose" {
                        "Speak".to_string()
                    } else {
                        id
                    }),
                    Err(error) => notes.push(error),
                }
                false
            }
            CommandOut::SpeakOrStop => {
                if crate::tts::busy() {
                    crate::tts::cancel();
                    notes.push("Stopped".to_string());
                } else if phrase.text.trim().is_empty() {
                    notes.push("Nothing to speak".to_string());
                } else {
                    actions::speak(&phrase.text);
                    notes.push("Speaking".to_string());
                }
                false
            }
            CommandOut::StopSpeech => {
                crate::tts::cancel();
                notes.push("Stopped".to_string());
                false
            }
            CommandOut::SelectAll => {
                phrase.sel_start = 0;
                phrase.sel_end = gazer_core::utf16_len(&phrase.text);
                phrase.caret_utf16 = phrase.sel_end;
                false
            }
            CommandOut::Deselect => {
                phrase.clear_selection();
                false
            }
            CommandOut::Copy => {
                let text = phrase.selected_text();
                if !text.is_empty() {
                    self.session.set_clipboard(&text);
                    notes.push("Copied".to_string());
                }
                false
            }
            CommandOut::Cut => {
                let text = phrase.selected_text();
                if !text.is_empty() {
                    self.session.set_clipboard(&text);
                    let (next, caret) = crate::phrase::replace_utf16(
                        &phrase.text,
                        phrase.sel_start,
                        phrase.sel_end,
                        "",
                    );
                    phrase.text = next;
                    phrase.caret_utf16 = caret;
                    phrase.clear_selection();
                    notes.push("Cut".to_string());
                }
                false
            }
            CommandOut::Paste => {
                let clip = self.session.clipboard();
                if !clip.is_empty() {
                    let (start, end) = if phrase.sel_end > phrase.sel_start && phrase.sel_start >= 0
                    {
                        (phrase.sel_start, phrase.sel_end)
                    } else {
                        (phrase.caret_utf16, phrase.caret_utf16)
                    };
                    let (next, caret) =
                        crate::phrase::replace_utf16(&phrase.text, start, end, &clip);
                    phrase.text = next;
                    phrase.caret_utf16 = caret;
                    phrase.clear_selection();
                }
                false
            }
            CommandOut::ClearPhrase => {
                if self.session.compose().captures_keys() {
                    self.session.compose_mut().clear_capture();
                } else {
                    phrase.text.clear();
                    phrase.caret_utf16 = 0;
                    crate::tts::cancel();
                }
                false
            }
            CommandOut::Backspace => {
                if self.session.compose().captures_keys() {
                    self.session.compose_mut().backspace_capture();
                } else {
                    phrase.backspace();
                }
                false
            }
            CommandOut::DeleteWord => {
                if self.session.compose().captures_keys() {
                    self.session.compose_mut().backspace_capture();
                } else {
                    phrase.delete_word();
                }
                false
            }
            CommandOut::Insert(text) => {
                if self.session.compose().captures_keys() {
                    self.session.compose_mut().type_capture(&text);
                } else {
                    phrase.insert(&text);
                }
                false
            }
            CommandOut::ReplacePhrase { text, caret } => {
                phrase.text = text;
                phrase.caret_utf16 = caret;
                phrase.punct_undo = false;
                false
            }
            CommandOut::Rescue => {
                self.panic_reset();
                notes.push("Rescue".to_string());
                false
            }
            CommandOut::OpenPreview => {
                self.preview_open = true;
                notes.push("Preview".to_string());
                false
            }
            CommandOut::OpenLogFolder => {
                notes.push(open_log_folder());
                false
            }
            CommandOut::CycleMod(key) => {
                match actions::apply(
                    phrase,
                    &mut self.pointer,
                    &mut self.mods,
                    &BoardEffect::Mod(key.to_string()),
                ) {
                    Ok(Some(note)) => notes.push(note),
                    Ok(None) => {}
                    Err(error) => notes.push(error),
                }
                false
            }
            CommandOut::RecenterHead => {
                if self.recenter_head().is_some() {
                    notes.push("Recentered".to_string());
                } else {
                    notes.push("No head pose".to_string());
                }
                false
            }
            CommandOut::Scroll(delta) => {
                let _ = self.stack.effect(&BoardEffect::Scroll(delta), page_id);
                notes.push("Scroll".to_string());
                false
            }
            CommandOut::AssistTool(name) => {
                if name == "mouseLeftClickAtGaze" {
                    self.session.note_link_click();
                }
                notes.push(self.run_assist_tool(&name));
                false
            }
            CommandOut::Inject => {
                match inject::run(&self.profile, name) {
                    Ok(Some(summary)) => notes.push(summary),
                    Ok(None) => notes.push(name.to_string()),
                    Err(error) => notes.push(error),
                }
                false
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, phrase: &mut Phrase) {
        let viewport = overlay::layout_viewport(ui.ctx().content_rect());
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click());
        let screen = board_screen(viewport);
        if let Some(error) = self.stack.error() {
            self.painted.clear();
            self.painted.push(PaintedRegion::rect(paint_status(
                &painter,
                response.rect.left_top(),
                error,
            )));
            return;
        }
        let phrase_text = self
            .session
            .compose()
            .capture_display()
            .unwrap_or_else(|| phrase.text.clone());
        self.phrase_advances = measure_phrase_advances(ui.ctx(), &phrase_text);
        self.phrase_line_height = measure_phrase_line_height(ui.ctx());
        self.refresh_compose(phrase);
        self.session.set_frame(
            phrase.shift || self.mods.down("shift"),
            self.mods.locked("shift"),
            self.mods.down("ctrl"),
            self.mods.locked("ctrl"),
            self.mods.down("alt"),
            self.mods.locked("alt"),
            self.mods.down("win"),
            self.mods.locked("win"),
            self.pointer.holding("left"),
            self.pointer.holding("middle"),
            self.pointer.holding("right"),
        );
        self.session.set_expanded(self.stack.expanded());
        self.stack
            .set_auto_collapse_main(self.session.desktop().auto_collapse_main);
        self.sync_live_binds();
        let _ = self.session.poll_speech_link();
        self.handle_editor_keys(ui);
        self.push_settings_stamp();
        if self.session.take_splash() {
            self.assist.play_splash();
        }
        if let Some(page) = self.session.take_pending_close() {
            self.stack.close_page(&page);
        }
        if let Some(page) = self.session.take_pending_page() {
            let _ = self.stack.open_page(&page);
        }
        if !self.startup_layers_applied {
            self.startup_layers_applied = true;
            if !self.session.show_splash() {
                self.stack
                    .apply_start_docked(self.session.desktop().start_docked);
            }
        }
        let now = ui.input(|input| input.time);
        let now_ms = (now * 1000.0) as i64;
        self.now_ms = now_ms;
        if self.phrase_edit_ms == 0 {
            self.phrase_edit_ms = now_ms;
        }
        if phrase.caret_utf16 != self.phrase_seen_caret || phrase.text != self.phrase_seen_text {
            self.phrase_edit_ms = now_ms;
            self.phrase_seen_caret = phrase.caret_utf16;
            self.phrase_seen_text = phrase.text.clone();
        }
        let compose_open = self.stack.page_open("compose");
        let _ = crate::compose_autotype::sync(
            &mut self.session.compose_mut().auto_type,
            compose_open,
            &phrase.text,
        );
        if !compose_open && self.session.compose().auto_type.enabled {
            self.session.compose_mut().auto_type.cancel();
        }
        if !compose_open && self.session.compose().borrow.keyboard_borrowed() {
            let _ = self.session.compose_mut().borrow.end_guest();
            let _ = self.session.compose_mut().borrow.end_settings_files();
        }
        crate::overlay::set_input_focus(
            self.session.compose().wants_input_focus() || self.session.editor_open(),
        );
        self.session.sync_guest_query();
        self.mods.set_now(now_ms);
        let _ = self.mods.tick_timeouts();
        if self.session.dwell_suspended() != self.last_dwell_suspend {
            self.last_dwell_suspend = self.session.dwell_suspended();
            self.dwell_hold.arm(500);
        }
        self.tick_key_holds();
        self.tick_drawer(now_ms);
        self.tick_auto_close(now_ms);
        if self.session.dwell_suspended() {
            let _ = self.mods.release_all();
            self.assist.stop_loops();
            self.cancel_sequence();
            self.loops.stop_all();
        }
        let session = &self.session;
        let mut layout = if let Some(shown) = &self.dismiss_shown {
            self.stack.layout_with_root_shown(
                screen,
                &phrase_text,
                &|key| session.prop(key),
                session.dwell_suspended(),
                shown,
            )
        } else {
            self.stack.layout(
                screen,
                &phrase_text,
                &|key| session.prop(key),
                session.dwell_suspended(),
            )
        };
        apply_drawer_motion(&mut layout, self.drawer_scale_now(now_ms));
        self.phase_src.clear();
        for target in &layout.targets {
            if !target.phases.is_empty() {
                self.phase_src.insert(
                    aim_key(target),
                    target
                        .phases
                        .iter()
                        .map(|phase| phase.actions.clone())
                        .collect(),
                );
            }
        }
        crate::guard::beat();
        self.drain_inbound(phrase);
        let inject_paused = crate::session_watch::inject_paused();
        if inject_paused {
            self.release_held_outputs();
        }
        if self.tracker.using_eyes() {
            self.had_live_eyes = true;
        }
        let raw = gaze_sample(&self.tracker, &response, viewport, self.had_live_eyes);
        let cover = if let Some((x, y, true)) = raw {
            gaze_covers_board(
                &layout.surfaces,
                &layout.targets,
                x,
                y,
                self.stack.root_id(),
            )
        } else {
            Default::default()
        };
        let (gx, gy, gvalid) = raw.unwrap_or((0.0, 0.0, false));
        let pause = self.assist.classify_pause(
            cover,
            self.session.dwell_suspended(),
            inject_paused,
            gvalid,
            gx,
            gy,
        );
        if self.assist.tracking.hold() {
            self.head.hold_through_loss();
        } else {
            let head_commands = self.head.tick(&self.tracker, now, pause.head);
            for name in head_commands {
                let _ = self.run_command(&name, "main", phrase, &mut Vec::new());
            }
        }
        let sample = offset_sample(raw, self.head.gaze_offset(), !pause.head);
        self.last_aim = raw.and_then(|(x, y, valid)| valid.then_some((x, y)));
        self.tick_phrase_word_grow(&layout, phrase, now_ms);
        self.pick_open_color(&layout, raw, now_ms);
        self.feed_volume_gaze(&layout, raw, now_ms);
        let settings_relayout = self.feed_settings_gaze(&layout, raw, now_ms);
        self.drive_assist(viewport, sample, now_ms, pause);
        if self.sync_splash_board() || settings_relayout {
            self.restamp_and_relayout(screen, &phrase_text, &mut layout, now_ms);
        }
        let overlay_owns =
            raw.is_some_and(|(x, y, valid)| self.assist.overlay_owns_sample(valid, x, y));
        let engaged_id = {
            let hovered = self.gaze.hovered_item_id();
            if !hovered.is_empty()
                && (self.gaze.is_scan_grace_complete() || self.gaze.progress() > 0.0)
            {
                Some(hovered.to_string())
            } else {
                None
            }
        };
        let hit_index = raw.and_then(|(x, y, valid)| {
            if !valid || overlay_owns {
                return None;
            }
            let geometric = hit_gaze_scene_engaged(
                &layout.surfaces,
                &layout.targets,
                x,
                y,
                engaged_id.as_deref(),
            )?;
            if !live_target(geometric, self.session.dwell_suspended()) && !phrase_display(geometric)
            {
                return None;
            }
            Some(bias_character(
                &layout.targets,
                geometric,
                x,
                y,
                self.session.key_gravity_size(),
                self.gaze.hovered_item_id(),
            ))
        });
        let aimed = hit_index.and_then(|index| layout.targets.get(index));
        let item_id = aimed.map(aim_key).unwrap_or_default();
        let hold_block = self.dwell_hold.blocking(now_ms);
        let tracking_block = self.assist.tracking.hold();
        let blocked = hold_block
            || tracking_block
            || (self.session.dwell_suspended()
                && aimed.is_some_and(|target| !target.suspend_exempt));
        if let Some(target) = aimed {
            if !blocked && self.gaze.hovered_item_id() != item_id {
                apply_dwell_for(&mut self.gaze, target, &self.session);
                self.hover_started_ms = now_ms;
            }
            if !blocked {
                self.note_activity(now_ms);
            }
        }
        let valid = raw.map(|(_, _, valid)| valid).unwrap_or(false);
        if item_id != self.last_hover {
            if !self.last_hover.is_empty() {
                self.commit_phase(&self.last_hover.clone(), phrase);
            }
            if item_id.is_empty() {
                self.loops.clear_all_engage_latches();
            }
            self.last_hover = item_id.clone();
        }
        self.tick_sequence(phrase);
        self.tick_assist_place(phrase);
        self.tick_loops(phrase);
        if blocked {
            self.gaze.leave();
        }
        let snap = if blocked {
            self.gaze.snapshot(false)
        } else {
            self.gaze.on_gaze_sample(now_ms, valid, &item_id)
        };
        if snap.activated {
            if let Some(hit) = layout
                .targets
                .iter()
                .find(|target| aim_key(target) == snap.hovered_id)
            {
                self.flash_id = snap.hovered_id.clone();
                self.flash_started_ms = now_ms;
                if self.activate_target(hit, phrase) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if self.session.note_settings_session(
            self.stack.shows_settings_face("main_settings_head_pose"),
            self.stack.page_open(gazer_core::LIVE_SPEECH_LINK),
            self.stack
                .page_open(crate::settings_defaults::LIVE_DEFAULTS_CHOICE),
        ) {
            self.restamp_and_relayout(screen, &phrase_text, &mut layout, now_ms);
        }
        let flash_on =
            activation_flash_envelope(now_ms - self.flash_started_ms, self.session.flash_ms())
                > 0.0
                && !self.flash_id.is_empty();
        if !flash_on {
            self.flash_id.clear();
        }
        let hover_on = hover_shown(now_ms - self.hover_started_ms, HOVER_DELAY_MS)
            && !snap.hovered_id.is_empty();
        let fade_ids = self.fade_page_ids(now_ms);
        if self.tracker.using_eyes()
            || !self.gaze.hovered_item_id().is_empty()
            || flash_on
            || self.drawer_phase != DrawerPhase::Idle
            || !fade_ids.is_empty()
            || self.sequence.is_waiting()
            || self.loops.any_active()
            || self.assist.owns_gaze()
            || self.session.show_magnifier()
            || self.session.show_reticle()
            || self.session.follows_gaze()
            || self.session.look_to_scroll()
            || self.session.look_to_mouse()
            || self.session.dwell_suspended()
            || layout_has_head_preview(&layout)
            || layout.targets.iter().any(phrase_display)
            || phrase.sel_end > phrase.sel_start
            || self.copy_ack_until_ms > now_ms
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        self.tick_copy_bubble(&layout, phrase, viewport, now_ms);
        self.refresh_frost(ui.ctx(), viewport, &layout);
        self.painted.clear();
        let theme = Theme::from_settings(self.session.settings_doc());
        let frost = FrostPaint {
            texture: self.frost_tex.as_ref().map(egui::TextureHandle::id),
            origin: viewport.min,
            size: viewport.size(),
        };
        let (pie_hover, pie_hover_prog) = self.settings_gaze.pie_hover();
        let look = PaintLook {
            gaze_id: snap.hovered_id.clone(),
            progress: snap.progress as f32,
            scan_complete: snap.scan_grace_complete,
            hover_on,
            flash_id: if flash_on {
                self.flash_id.clone()
            } else {
                String::new()
            },
            fade_ids,
            shift_held: self.session.prop("mod.shift"),
            volume_arm: self.volume_paint.clone(),
            pie_hover,
            pie_hover_prog,
        };
        paint_layout(
            ui.ctx(),
            &painter,
            viewport,
            &layout,
            &look,
            &self.session,
            &theme,
            &mut self.icons,
            &mut self.painted,
            frost,
        );
        let caret_on = gazer_core::caret_shown(now_ms, self.phrase_edit_ms);
        let copy_view = self.copy_bubble_view(phrase, now_ms, snap.progress as f32);
        paint_compose_chrome(
            ui.ctx(),
            &painter,
            &mut self.icons,
            viewport.min,
            viewport,
            &layout,
            phrase,
            &self.lint_spans,
            &theme,
            &self.phrase_advances,
            self.phrase_line_height,
            caret_on,
            copy_view,
            self.grow_start,
            self.grow_end,
            self.grow_scale,
        );
        paint_head_widgets(
            ui.ctx(),
            &painter,
            viewport,
            &layout,
            &self.session,
            self.tracker.head(),
            self.last_aim,
            &theme,
            &mut self.head_preview,
        );
        self.paint_assist_overlay(ui, &painter, viewport, snap.progress, &layout.targets);
        if self.preview_open {
            paint_floating_preview(
                ui.ctx(),
                &painter,
                viewport,
                &self.session,
                self.tracker.head(),
                self.last_aim,
                &theme,
                &mut self.head_preview,
            );
        }
        if response.clicked() {
            let Some(pointer) = response.interact_pointer_pos() else {
                return;
            };
            if self.assist.splash.active() {
                let x = f64::from(pointer.x - viewport.min.x);
                let y = f64::from(pointer.y - viewport.min.y);
                let screen = gazer_core::assist::AssistRect::new(
                    0.0,
                    0.0,
                    f64::from(viewport.width()),
                    f64::from(viewport.height()),
                );
                let _ = self.assist.splash.click_nav(x, y, screen);
                return;
            }
            let x = f64::from(pointer.x - viewport.min.x);
            let y = f64::from(pointer.y - viewport.min.y);
            if self.copy_bubble_hit(&layout, phrase, viewport, pointer) {
                self.copy_phrase_selection(phrase, now_ms);
                return;
            }
            let Some(hit) = hit_board_scene(&layout.surfaces, &layout.targets, x, y) else {
                return;
            };
            if hit.role.eq_ignore_ascii_case("colorfield") {
                self.session.pick_color_field(hit.rect, x, y);
                return;
            }
            if !live_target(hit, self.session.dwell_suspended()) && !phrase_display(hit) {
                return;
            }
            if self.activate_target(hit, phrase) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn painted(&self) -> &[PaintedRegion] {
        &self.painted
    }

    fn activate_target(&mut self, hit: &BoardTarget, phrase: &mut Phrase) -> bool {
        if phrase_display(hit) {
            self.place_phrase_caret(hit, phrase);
            return false;
        }
        if !hit.phases.is_empty() {
            self.phases
                .on_activated(&aim_key(hit), hit.phases.len() as i32);
            return false;
        }
        if hit.action_loop {
            let started = self.loops.toggle(
                &hit.page_id,
                &hit.id,
                hit.actions.clone(),
                &hit.bind,
                self.now_ms,
            );
            if !started {
                self.sequence_cancel_if(&hit.page_id, &hit.id);
            }
            return false;
        }
        let actions = if hit.actions.is_empty() {
            Vec::new()
        } else {
            hit.actions.clone()
        };
        if actions.is_empty() {
            return self.run_effects(hit, phrase, &hit.effects);
        }
        self.start_sequence(actions, &hit.page_id, &hit.id, phrase)
    }

    fn start_sequence(
        &mut self,
        actions: Vec<PageAction>,
        page_id: &str,
        target_id: &str,
        phrase: &mut Phrase,
    ) -> bool {
        if dispatch_decision(&self.sequence, page_id, target_id) == DispatchDecision::CancelOnly {
            self.cancel_sequence();
            return false;
        }
        self.cancel_sequence();
        self.sequence.begin(actions, page_id, target_id);
        self.pump_sequence(phrase)
    }

    fn pump_sequence(&mut self, phrase: &mut Phrase) -> bool {
        if self.left_drag_wait && self.assist.left_drag_busy() {
            return false;
        }
        if self.left_drag_wait && !self.assist.left_drag_busy() {
            self.left_drag_wait = false;
        }
        let mut quit = false;
        let mut notes = Vec::new();
        loop {
            if self.sequence.tick(self.now_ms) {
                continue;
            }
            let mut step = Vec::new();
            if !self.sequence.pop_step(self.now_ms, &mut step) {
                break;
            }
            if step
                .first()
                .is_some_and(|action| action.ty == ActionType::ShowLayers)
            {
                if step.iter().any(|action| action.breadcrumb) {
                    self.stack.push_breadcrumb();
                }
                let page_id = self.sequence.source_page_id().to_string();
                for action in &step {
                    let effect = BoardEffect::ShowLayers(action.layers.clone());
                    if let Err(error) = self.stack.effect(&effect, &page_id) {
                        notes.push(error);
                    }
                }
                continue;
            }
            for action in &step {
                match self.run_action(action, phrase, &mut notes) {
                    ActionRun::Wait => {
                        return quit;
                    }
                    ActionRun::Quit => quit = true,
                    ActionRun::Continue => {}
                }
            }
        }
        if self.sequence.idle() && !self.sequence.aborted() && !self.left_drag_wait {
            let page = self.sequence.source_page_id().to_string();
            let target = self.sequence.target_id().to_string();
            self.sequence.complete();
            if !page.is_empty() {
                self.loops.notify_pass_finished(&page, &target, self.now_ms);
            }
        }
        if self.sequence.aborted() {
            self.finish_cancelled();
        }
        let _ = notes;
        quit
    }

    fn run_action(
        &mut self,
        action: &PageAction,
        phrase: &mut Phrase,
        notes: &mut Vec<String>,
    ) -> ActionRun {
        if action.breadcrumb
            && matches!(
                action.ty,
                ActionType::Nav | ActionType::HostPage | ActionType::ShowLayers
            )
        {
            self.stack.push_breadcrumb();
        }
        if action.ty == ActionType::GoBack {
            if let Err(error) = self.stack.go_back() {
                notes.push(error);
            }
            return ActionRun::Continue;
        }
        if action.ty == ActionType::Ahk {
            match inject::run_ahk(&action.ahk_source) {
                Ok(note) if !note.is_empty() => notes.push(note),
                Ok(_) => {}
                Err(error) => notes.push(error),
            }
            return ActionRun::Continue;
        }
        if action.ty == ActionType::Run {
            match inject::run_script(action.run_kind, &action.run_file, &action.args) {
                Ok(note) if !note.is_empty() => notes.push(note),
                Ok(_) => {}
                Err(error) => notes.push(error),
            }
            return ActionRun::Continue;
        }
        if action.ty == ActionType::LeftDrag {
            self.assist.arm_xml_left_drag(action);
            notes.push("Drag".to_string());
            if self.assist.left_drag_busy() {
                self.left_drag_wait = true;
                return ActionRun::Wait;
            }
            return ActionRun::Continue;
        }
        if action.ty == ActionType::Move && action.move_mode == MoveMode::Direction {
            let amount = if action.move_amount >= 0 {
                action.move_amount
            } else {
                self.pointer_step()
            };
            let (dx, dy) = anchor_delta(action.move_direction, amount);
            if let Err(error) = inject::move_by(dx, dy) {
                notes.push(error);
            }
            return ActionRun::Continue;
        }
        if action.ty == ActionType::Move
            && matches!(action.move_mode, MoveMode::Absolute | MoveMode::Relative)
        {
            let space = move_space();
            let relative = action.move_mode == MoveMode::Relative;
            let Some((x, y)) = resolve_move_coords(&action.move_x, &action.move_y, relative, space)
            else {
                notes.push("Move needs x and y".to_string());
                return ActionRun::Continue;
            };
            let result = if relative {
                inject::move_by(x, y)
            } else {
                inject::move_to(x, y)
            };
            if let Err(error) = result {
                notes.push(error);
            }
            return ActionRun::Continue;
        }
        if action.ty == ActionType::Move && action.move_mode == MoveMode::Gaze {
            self.assist
                .arm_gaze_move_zoom(action.zoom_mode, action.zoom_level);
            self.sequence.start_wait(action);
            notes.push("Gaze move".to_string());
            return ActionRun::Wait;
        }
        if action.ty == ActionType::MoveAndClick {
            self.assist
                .arm_gaze_click_zoom(&action.button, action.zoom_mode, action.zoom_level);
            self.sequence.start_wait(action);
            notes.push("Gaze click".to_string());
            return ActionRun::Wait;
        }
        if action.ty == ActionType::Speak {
            let text = if action.speak_text.is_empty() {
                phrase.text.clone()
            } else {
                action.speak_text.clone()
            };
            actions::speak(&text);
            notes.push("Speaking".to_string());
            if crate::tts::busy() {
                self.speak_wait = true;
                self.sequence.start_wait(action);
                return ActionRun::Wait;
            }
            return ActionRun::Continue;
        }
        if action.ty == ActionType::Send && action.send_duration_ms > 0 {
            let key = action.send_key.clone();
            let _ = inject::key_down(&key);
            self.key_holds.push((
                key.clone(),
                self.now_ms
                    .saturating_add(i64::from(action.send_duration_ms)),
            ));
            notes.push(key);
            return ActionRun::Continue;
        }
        let page_id = self.sequence.source_page_id().to_string();
        let effects = effects_of(&page_id, std::slice::from_ref(action));
        if effects.is_empty() {
            return ActionRun::Continue;
        }
        let dummy = BoardTarget {
            id: self.sequence.target_id().to_string(),
            label: String::new(),
            rect: BoardRect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
            interactive: true,
            background: String::new(),
            foreground: String::new(),
            dwell: BoardRect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
            scan_ms: None,
            activation: None,
            page_id,
            effects: effects.clone(),
            icon: String::new(),
            bind: String::new(),
            setting_key: String::new(),
            clip: None,
            suspend_exempt: false,
            shell: false,
            border_color: String::new(),
            radius: None,
            thickness: None,
            blur: None,
            caption: String::new(),
            role: String::new(),
            text_style: String::new(),
            icon_tint: String::new(),
            icon_placement: String::new(),
            progress_color: String::new(),
            grid_id: String::new(),
            progress_style: None,
            dwell_grace: None,
            drawer_motion: false,
            auto_close: false,
            actions: Vec::new(),
            phases: Vec::new(),
            action_loop: false,
        };
        if self.run_effects(&dummy, phrase, &effects) {
            ActionRun::Quit
        } else {
            ActionRun::Continue
        }
    }

    fn run_effects(
        &mut self,
        hit: &BoardTarget,
        phrase: &mut Phrase,
        effects: &[BoardEffect],
    ) -> bool {
        let mut notes = Vec::new();
        let mut quit = false;
        for effect in effects {
            let ran = match effect {
                BoardEffect::Speak => {
                    if crate::tts::busy() {
                        crate::tts::cancel();
                        notes.push("Stopped".to_string());
                    } else {
                        crate::tts::speak_without_history(&phrase.text);
                        notes.push("Speaking".to_string());
                    }
                    continue;
                }
                BoardEffect::Quit => {
                    quit = true;
                    continue;
                }
                BoardEffect::Inject(name) => {
                    if hit.page_id == "compose" {
                        if name == "enter" {
                            if self.run_command("compose.speak", &hit.page_id, phrase, &mut notes) {
                                quit = true;
                            }
                            continue;
                        }
                        if let Some(caret) =
                            crate::phrase::move_phrase_caret(&phrase.text, phrase.caret_utf16, name)
                        {
                            phrase.caret_utf16 = caret;
                            phrase.clear_selection();
                            notes.push(name.clone());
                            continue;
                        }
                    }
                    if commands::builtin(name) || (commands::known(name) && !self.profile_has(name))
                    {
                        if self.run_command(name, &hit.page_id, phrase, &mut notes) {
                            quit = true;
                        }
                        continue;
                    }
                    match inject::run(&self.profile, name) {
                        Ok(Some(summary)) => notes.push(summary),
                        Ok(None) => notes.push(name.clone()),
                        Err(error) => notes.push(error),
                    }
                    continue;
                }
                BoardEffect::ShowLayers(_)
                | BoardEffect::Open(_)
                | BoardEffect::Toggle(_)
                | BoardEffect::CloseAll
                | BoardEffect::CloseOthers
                | BoardEffect::CloseSelf
                | BoardEffect::GoBack
                | BoardEffect::Host(_)
                | BoardEffect::Scroll(_) => {
                    if matches!(
                        effect,
                        BoardEffect::CloseAll | BoardEffect::CloseSelf | BoardEffect::CloseOthers
                    ) {
                        let _ = self.mods.release_all();
                        self.loops.stop_all();
                    }
                    if let Err(error) = self.stack.effect(effect, &hit.page_id) {
                        notes.push(error);
                    }
                    continue;
                }
                BoardEffect::GazeMove => {
                    self.assist.arm_gaze_move();
                    Ok(Some("Move to gaze".to_string()))
                }
                BoardEffect::GazeClick { button, .. } => {
                    self.assist.arm_gaze_click(button);
                    Ok(Some("Gaze click".to_string()))
                }
                BoardEffect::LeftDrag { .. } => {
                    self.assist.arm_left_drag();
                    Ok(Some("Drag".to_string()))
                }
                BoardEffect::Ahk(source) => match inject::run_ahk(source) {
                    Ok(note) => Ok(if note.is_empty() { None } else { Some(note) }),
                    Err(error) => Err(error),
                },
                BoardEffect::ClearPhrase
                | BoardEffect::Backspace
                | BoardEffect::DeleteWord
                | BoardEffect::Insert(_)
                | BoardEffect::Type(_)
                    if self.session.compose().captures_keys() =>
                {
                    match effect {
                        BoardEffect::ClearPhrase => self.session.compose_mut().clear_capture(),
                        BoardEffect::Backspace | BoardEffect::DeleteWord => {
                            self.session.compose_mut().backspace_capture();
                        }
                        BoardEffect::Insert(text) | BoardEffect::Type(text) => {
                            let typed = if phrase.shift || self.mods.down("shift") {
                                text.shifted.as_str()
                            } else {
                                text.plain.as_str()
                            };
                            self.session.compose_mut().type_capture(typed);
                        }
                        _ => {}
                    }
                    Ok(None)
                }
                BoardEffect::ClearPhrase
                | BoardEffect::Backspace
                | BoardEffect::DeleteWord
                | BoardEffect::Shift
                | BoardEffect::Insert(_)
                | BoardEffect::Type(_)
                | BoardEffect::Click { .. }
                | BoardEffect::Nudge { .. }
                | BoardEffect::Wheel { .. }
                | BoardEffect::CycleMove
                | BoardEffect::CycleScroll
                | BoardEffect::KeyEdge { .. }
                | BoardEffect::Mod(_)
                | BoardEffect::Say(_) => {
                    actions::apply(phrase, &mut self.pointer, &mut self.mods, effect)
                }
                BoardEffect::Setting(command) => {
                    if self.run_command(command, &hit.page_id, phrase, &mut notes) {
                        quit = true;
                    }
                    continue;
                }
                BoardEffect::ToggleAssist(key) => {
                    notes.push(self.session.toggle(key));
                    continue;
                }
            };
            match ran {
                Ok(Some(note)) => notes.push(note),
                Ok(None) => {}
                Err(error) => notes.push(error),
            }
        }
        let _ = notes;
        quit
    }

    fn tick_key_holds(&mut self) {
        let now = self.now_ms;
        let mut keep = Vec::new();
        for (key, until) in self.key_holds.drain(..) {
            if now >= until {
                let _ = inject::key_up(&key);
                let _ = self.mods.release_one_shot();
            } else {
                keep.push((key, until));
            }
        }
        self.key_holds = keep;
    }

    fn tick_sequence(&mut self, phrase: &mut Phrase) {
        if (self.speak_wait || self.sequence.wait() == ActionWait::Speak) && !crate::tts::busy() {
            self.speak_wait = false;
            if self.sequence.note_speak_finished() {
                let _ = self.pump_sequence(phrase);
            }
        }
        if self.sequence.tick(self.now_ms) {
            let _ = self.pump_sequence(phrase);
        }
    }

    fn tick_loops(&mut self, phrase: &mut Phrase) {
        if !self.sequence.idle() || self.left_drag_wait {
            return;
        }
        let due = self.loops.due(self.now_ms);
        for (page, target, actions) in due {
            let _ = self.start_sequence(actions, &page, &target, phrase);
        }
    }

    fn tick_assist_place(&mut self, phrase: &mut Phrase) {
        if self.left_drag_wait && !self.assist.left_drag_busy() {
            self.left_drag_wait = false;
            let _ = self.pump_sequence(phrase);
        }
        if !self.assist.take_place_finished() {
            return;
        }
        if self.sequence.wait() != ActionWait::GazeMove {
            return;
        }
        self.sequence.note_gaze_moved();
        if self.sequence.note_gaze_disarmed() {
            let _ = self.pump_sequence(phrase);
        } else if self.sequence.aborted() {
            self.finish_cancelled();
        }
    }

    fn commit_phase(&mut self, key: &str, phrase: &mut Phrase) {
        let Some(index) = self.phases.take_commit(key) else {
            return;
        };
        let Some(phases) = self.phase_src.get(key).cloned() else {
            return;
        };
        let Some(actions) = phases.get(index as usize).cloned() else {
            return;
        };
        let Some((page_id, target_id)) = key.split_once(':') else {
            return;
        };
        let page_id = page_id.to_string();
        let target_id = target_id.to_string();
        let _ = self.start_sequence(actions, &page_id, &target_id, phrase);
    }

    fn cancel_sequence(&mut self) {
        if self.sequence.idle()
            && self.sequence.held_buttons().is_empty()
            && !self.sequence.aborted()
            && !self.left_drag_wait
        {
            return;
        }
        let waiting_gaze = self.sequence.wait() == ActionWait::GazeMove;
        let waiting_drag = self.left_drag_wait;
        self.left_drag_wait = false;
        self.finish_cancelled();
        if waiting_gaze || waiting_drag {
            self.assist.stop_loops();
        }
    }

    fn sequence_cancel_if(&mut self, page_id: &str, target_id: &str) {
        if self.sequence.matches_target(page_id, target_id) {
            self.cancel_sequence();
        }
    }

    fn finish_cancelled(&mut self) {
        let held = self.sequence.held_buttons().to_vec();
        self.sequence.cancel();
        for button in held {
            let _ = self.pointer.set_held(&button, false);
        }
        self.speak_wait = false;
    }

    fn drive_assist(
        &mut self,
        viewport: egui::Rect,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
        pause: GazePause,
    ) {
        let (pix_w, pix_h) = inject::primary_pixels();
        self.assist.set_space(
            f64::from(viewport.width()),
            f64::from(viewport.height()),
            pix_w,
            pix_h,
        );
        self.assist.maybe_start_splash(self.session.show_splash());
        let profile =
            gazer_core::assist::GazeFollowProfile::from_token(self.session.mag_follow_token());
        self.assist.sync_pick_settings(
            self.session.pick_zoom(),
            self.session.pick_window_px(),
            self.session.pick_window_round(),
            self.session.mag_pick_center_on_dwell(),
            self.session.mag_pick_full_screen(),
            self.session.mouse_move_select_timeout_ms(),
        );
        self.assist.sync_pie_chrome(
            self.session.combo_inner_radius_px(),
            self.session.combo_shared_radius_px(),
            self.session.combo_outer_radius_px(),
        );
        for dest in [
            gazer_core::assist::LookToDest::Scroll,
            gazer_core::assist::LookToDest::Mouse,
            gazer_core::assist::LookToDest::LeftStick,
            gazer_core::assist::LookToDest::RightStick,
        ] {
            self.assist
                .apply_look_settings(dest, self.session.look_to_map_settings(dest));
        }
        self.assist.sync_flags(
            self.session.look_to_scroll(),
            self.session.look_to_mouse(),
            self.session.look_to_left(),
            self.session.look_to_right(),
            self.session.combo_mouse(),
            self.session.gaze_follow(),
            self.session.show_reticle(),
            self.session.mag_pick(),
            self.session.click_loop(),
            self.session.dwell_suspended(),
            profile,
            self.session.mag_pick_dwell_ms(),
            self.session.mouse_move_dwell_ms(),
        );
        let (x, y, valid) = sample.unwrap_or((0.0, 0.0, false));
        let screen = gazer_core::assist::AssistRect::new(
            0.0,
            0.0,
            f64::from(viewport.width()),
            f64::from(viewport.height()),
        );
        let pointer = inject::cursor().map(|(px, py)| self.assist.px_to_view(px, py));
        let dwell_ms = self.session.dwell_steps().first().copied().unwrap_or(800);
        self.assist.tick(
            now_ms,
            valid,
            x,
            y,
            pause,
            screen,
            pointer,
            self.tracker_stream_up(),
            dwell_ms,
        );
        if !self
            .assist
            .maps
            .map(gazer_core::assist::LookToDest::Scroll)
            .enabled()
        {
            self.session.set_look_to_scroll(false);
        }
        if !self
            .assist
            .maps
            .map(gazer_core::assist::LookToDest::Mouse)
            .enabled()
        {
            self.session.set_look_to_mouse(false);
        }
        if !self
            .assist
            .maps
            .map(gazer_core::assist::LookToDest::LeftStick)
            .enabled()
        {
            self.session.set_look_to_left(false);
        }
        if !self
            .assist
            .maps
            .map(gazer_core::assist::LookToDest::RightStick)
            .enabled()
        {
            self.session.set_look_to_right(false);
        }
        if !self.assist.combo.enabled() {
            self.session.set_combo_mouse(false);
        }
        self.session.set_click_loop(self.assist.click_loop_armed());
        self.apply_tracking_safety(now_ms);
    }

    fn tracker_stream_up(&self) -> bool {
        self.tracker.mouse_only() || self.tracker.stream_running() || !self.had_live_eyes
    }

    fn apply_tracking_safety(&mut self, now_ms: i64) {
        if !self.assist.tracking.hold() {
            if self.tracking_hold_active {
                self.dwell_hold.arm(500);
                self.tracking_hold_active = false;
            }
            self.tracking_pages_closed = false;
            return;
        }
        if !self.tracking_hold_active {
            self.dwell_hold.arm(500);
            self.tracking_hold_active = true;
        }
        self.release_held_outputs();
        self.gaze.leave();
        self.cancel_sequence();
        self.loops.stop_all();
        if self.assist.tracking.pages_should_close(now_ms) && !self.tracking_pages_closed {
            let _ = self.stack.effect(&BoardEffect::CloseAll, "");
            self.tracking_pages_closed = true;
        }
    }

    fn drain_inbound(&mut self, phrase: &mut Phrase) {
        let pending = std::mem::take(&mut self.pending_inbound);
        for payload in pending {
            if crate::inbound::is_raise(&payload) || crate::inbound::is_ping(&payload) {
                continue;
            }
            match crate::inbound::parse_actions(&payload) {
                Ok(actions) if !actions.is_empty() => {
                    let _ = self.start_sequence(actions, "inbound", "inbound", phrase);
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
    }

    fn release_held_outputs(&mut self) {
        let _ = self.pointer.release_all_holds();
        let _ = self.mods.release_all();
        for (key, _) in self.key_holds.drain(..) {
            let _ = inject::key_up(&key);
        }
        self.head.release_output();
    }

    fn panic_reset(&mut self) {
        self.loops.stop_all();
        self.cancel_sequence();
        self.assist.stop_assist_output();
        self.session.disable_live_assist();
        self.release_held_outputs();
        self.session.set_dwell_suspend(false);
        let _ = self.stack.effect(&BoardEffect::CloseAll, "");
        self.assist
            .rescue
            .set_mode(gazer_core::assist::RescueMode::Hidden);
    }

    fn sync_splash_board(&mut self) -> bool {
        let active = self.assist.splash.active();
        if active && !self.splash_board_active {
            self.splash_board_active = true;
            self.splash_saved_suspend = self.session.dwell_suspended();
            self.splash_saved_layers = self.stack.root_shown();
            self.splash_applied_phase = None;
            let _ = self.stack.effect(&BoardEffect::CloseAll, "main");
        }
        if active {
            let phase = self.assist.splash.phase();
            if self.splash_applied_phase == Some(phase) {
                return false;
            }
            self.splash_applied_phase = Some(phase);
            let spec = phase.spec();
            if spec.close_menu {
                let _ = self.stack.effect(&BoardEffect::ShowLayers(vec![1]), "main");
            }
            if spec.open_menu {
                let _ = self.stack.effect(&BoardEffect::ShowLayers(vec![2]), "main");
            }
            if spec.open_more {
                let _ = self.stack.effect(&BoardEffect::ShowLayers(vec![4]), "main");
            }
            if spec.suspend >= 0 {
                self.session.set_dwell_suspend(spec.suspend == 1);
            }
            return true;
        }
        if self.splash_board_active {
            self.splash_board_active = false;
            self.splash_applied_phase = None;
            self.session.set_dwell_suspend(self.splash_saved_suspend);
            let layers = if self.splash_saved_layers.is_empty() {
                if self.session.desktop().start_docked {
                    vec![1]
                } else {
                    vec![2]
                }
            } else {
                self.splash_saved_layers.clone()
            };
            let _ = self.stack.effect(&BoardEffect::ShowLayers(layers), "main");
            return true;
        }
        false
    }

    fn paint_assist_overlay(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        viewport: egui::Rect,
        dwell_progress: f64,
        targets: &[BoardTarget],
    ) {
        let show_mag = self.session.show_magnifier();
        if !crate::overlays::chrome_visible(&self.assist, show_mag, self.last_aim, self.now_ms) {
            self.tool_bbox = None;
            overlay::release_tool_hwnd();
            return;
        }
        let (origin_x, origin_y) = overlay::host_origin_points();
        let (width, height) = overlay::primary_points();
        let bbox = self.tool_bbox.unwrap_or_else(|| {
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, height))
        });
        let builder = egui::ViewportBuilder::default()
            .with_title(overlay::TOOL_WINDOW_TITLE)
            .with_position([origin_x + bbox.min.x, origin_y + bbox.min.y])
            .with_inner_size([bbox.width().max(1.0), bbox.height().max(1.0)])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_mouse_passthrough(true);
        ui.ctx().show_viewport_immediate(
            egui::ViewportId::from_hash_of("gazer-overlay"),
            builder,
            |ui, class| {
                let join_host = class == egui::ViewportClass::EmbeddedWindow;
                if join_host {
                    self.paint_assist(ui, painter, viewport, dwell_progress, targets, true);
                    return;
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        overlay::sync_tool_window();
                        let painter = ui.painter().clone();
                        let local = ui.max_rect();
                        let viewport = egui::Rect::from_min_size(
                            egui::pos2(local.min.x - bbox.min.x, local.min.y - bbox.min.y),
                            egui::vec2(width, height),
                        );
                        self.paint_assist(ui, &painter, viewport, dwell_progress, targets, false);
                    });
            },
        );
    }

    fn paint_assist(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        viewport: egui::Rect,
        dwell_progress: f64,
        targets: &[BoardTarget],
        join_host: bool,
    ) {
        let theme = Theme::from_settings(self.session.settings_doc());
        let mut assist_painted = Vec::new();
        let pause_gaps = crate::overlays::unpause_gap_rects(viewport, targets);
        self.assist.look_preview = self.session.look_to_preview();
        self.assist.look_preview_dest = self.session.look_to_preview_dest();
        crate::overlays::paint(
            ui,
            painter,
            viewport,
            &mut self.assist,
            &theme,
            &mut self.icons,
            self.session.show_magnifier(),
            &mut assist_painted,
            self.now_ms,
            self.last_aim,
            dwell_progress,
            crate::overlays::PickPaint::from_session(&self.session, &theme),
            crate::overlays::LensPaint {
                size: self.session.mag_lens_size(),
                zoom: self.session.mag_zoom(),
            },
            crate::overlays::PieColors::from_session(&self.session, &theme),
            targets,
            &pause_gaps,
        );
        if !join_host {
            let regions: Vec<PaintedRegion> = assist_painted
                .iter()
                .map(|mark| {
                    if mark.visual {
                        PaintedRegion::visual(mark.rect)
                    } else {
                        PaintedRegion::rect(mark.rect)
                    }
                })
                .collect();
            overlay::apply_tool_region(&regions, ui.ctx().pixels_per_point());
            self.tool_bbox =
                crate::overlays::tool_bbox_from_marks(&assist_painted, viewport, &self.assist);
            return;
        }
        self.painted.extend(assist_painted.into_iter().map(|mark| {
            if mark.visual {
                PaintedRegion::visual(mark.rect)
            } else {
                PaintedRegion::rect(mark.rect)
            }
        }));
    }

    fn run_assist_tool(&mut self, name: &str) -> String {
        match name {
            "mouseLeftClick" => self.pointer.click_now("left").unwrap_or_else(|error| error),
            "mouseRightClick" => self
                .pointer
                .click_now("right")
                .unwrap_or_else(|error| error),
            "mouseMiddleClick" => self
                .pointer
                .click_now("middle")
                .unwrap_or_else(|error| error),
            "mouseLeftDownUp" => self
                .pointer
                .toggle_hold("left")
                .unwrap_or_else(|error| error),
            "mouseRightDownUp" => self
                .pointer
                .toggle_hold("right")
                .unwrap_or_else(|error| error),
            "mouseMiddleDownUp" => self
                .pointer
                .toggle_hold("middle")
                .unwrap_or_else(|error| error),
            "mouseMoveUp" => self.pointer.nudge_step(0, -1).unwrap_or_else(|error| error),
            "mouseMoveDown" => self.pointer.nudge_step(0, 1).unwrap_or_else(|error| error),
            "mouseMoveLeft" => self.pointer.nudge_step(-1, 0).unwrap_or_else(|error| error),
            "mouseMoveRight" => self.pointer.nudge_step(1, 0).unwrap_or_else(|error| error),
            "mouseMoveToTop" => self
                .pointer
                .move_to_edge(crate::actions::PointerEdge::Top)
                .unwrap_or_else(|error| error),
            "mouseMoveToBottom" => self
                .pointer
                .move_to_edge(crate::actions::PointerEdge::Bottom)
                .unwrap_or_else(|error| error),
            "mouseMoveToLeft" => self
                .pointer
                .move_to_edge(crate::actions::PointerEdge::Left)
                .unwrap_or_else(|error| error),
            "mouseMoveToRight" => self
                .pointer
                .move_to_edge(crate::actions::PointerEdge::Right)
                .unwrap_or_else(|error| error),
            "mouseLeftDrag" => {
                self.assist.arm_left_drag();
                "Left drag".to_string()
            }
            "leftDragFrom" => {
                self.assist.arm_left_drag_from_cursor();
                "Left drag from".to_string()
            }
            "leftDragTo" => {
                self.assist.arm_left_drag_to_cursor();
                "Left drag to".to_string()
            }
            "mouseMoveToGaze" => {
                self.assist.arm_gaze_move();
                "Move to gaze".to_string()
            }
            "mouseMoveToGazeClickLoop" => {
                self.assist.arm_click_loop();
                self.session.set_click_loop(self.assist.click_loop_armed());
                if self.assist.click_loop_armed() {
                    "Click loop on".to_string()
                } else {
                    "Click loop off".to_string()
                }
            }
            "mouseLeftClickAtGaze" => {
                self.assist.arm_gaze_click("left");
                "Left click at gaze".to_string()
            }
            "mouseMiddleClickAtGaze" => {
                self.assist.arm_gaze_click("middle");
                "Middle click at gaze".to_string()
            }
            "mouseRightClickAtGaze" => {
                self.assist.arm_gaze_click("right");
                "Right click at gaze".to_string()
            }
            "stopAllActionLoops" => {
                self.assist.stop_loops();
                self.session.set_click_loop(false);
                self.loops.stop_all();
                self.cancel_sequence();
                self.release_held_outputs();
                "Stopped".to_string()
            }
            other => self
                .assist
                .apply_look_command(other)
                .unwrap_or_else(|| other.to_string()),
        }
    }

    fn tick_drawer(&mut self, now_ms: i64) {
        let shown_now = self.stack.drawer_motion_shown();
        if self.drawer_phase == DrawerPhase::Idle {
            if shown_now && !self.last_drawer_shown {
                self.drawer_phase = DrawerPhase::Appear;
                self.drawer_started_ms = now_ms;
            } else if !shown_now && self.last_drawer_shown {
                self.dismiss_shown = Some(self.last_root_shown.clone());
                self.drawer_phase = DrawerPhase::Dismiss;
                self.drawer_started_ms = now_ms;
            }
        }
        if self.drawer_phase != DrawerPhase::Idle
            && drawer_finished(self.drawer_phase, now_ms - self.drawer_started_ms)
        {
            if self.drawer_phase == DrawerPhase::Dismiss {
                self.dismiss_shown = None;
            }
            self.drawer_phase = DrawerPhase::Idle;
        }
        self.last_drawer_shown = shown_now || self.drawer_phase == DrawerPhase::Dismiss;
        if self.drawer_phase != DrawerPhase::Dismiss {
            self.last_root_shown = self.stack.root_shown();
        }
    }

    fn drawer_scale_now(&self, now_ms: i64) -> f64 {
        drawer_scale(self.drawer_phase, now_ms - self.drawer_started_ms)
    }

    fn note_activity(&mut self, now_ms: i64) {
        self.idle_started_ms = now_ms;
        self.idle_running = true;
    }

    fn tick_auto_close(&mut self, now_ms: i64) {
        if self.session.dwell_suspended() || !self.session.layout_auto_close() {
            self.idle_running = false;
            return;
        }
        if self.stack.auto_close_page_ids().is_empty() {
            return;
        }
        if !self.idle_running {
            self.note_activity(now_ms);
            return;
        }
        let (phase, _) = auto_close_envelope(
            now_ms - self.idle_started_ms,
            self.session.auto_close_idle_ms(),
            self.session.auto_close_fade_ms(),
            true,
        );
        if phase == AutoClosePhase::Closed {
            let was_drawer = self.stack.drawer_motion_shown();
            let shown = self.stack.root_shown();
            self.stack.close_auto_close_pages();
            self.stack.hide_root_auto_close();
            if was_drawer && !self.stack.drawer_motion_shown() {
                self.dismiss_shown = Some(shown);
                self.drawer_phase = DrawerPhase::Dismiss;
                self.drawer_started_ms = now_ms;
            }
            self.note_activity(now_ms);
        }
    }

    fn fade_page_ids(&self, now_ms: i64) -> Vec<String> {
        if !self.idle_running || self.session.dwell_suspended() {
            return Vec::new();
        }
        let (phase, _) = auto_close_envelope(
            now_ms - self.idle_started_ms,
            self.session.auto_close_idle_ms(),
            self.session.auto_close_fade_ms(),
            self.session.layout_auto_close() && !self.stack.auto_close_page_ids().is_empty(),
        );
        if phase == AutoClosePhase::Fading {
            self.stack.auto_close_page_ids()
        } else {
            Vec::new()
        }
    }
}

impl Drop for BoardView {
    fn drop(&mut self) {
        let _ = self.mods.release_all();
        self.assist.stop_loops();
        self.loops.stop_all();
        self.sequence.cancel();
    }
}

fn shipped_profile() -> MappingProfile {
    let path = crate::paths::mapping_default();
    load_mapping_file(&path).unwrap_or(MappingProfile {
        schema_version: 1,
        id: String::new(),
        name: String::new(),
        commands: HashMap::new(),
    })
}

struct PaintLook {
    gaze_id: String,
    progress: f32,
    scan_complete: bool,
    hover_on: bool,
    flash_id: String,
    fade_ids: Vec<String>,
    shift_held: bool,
    volume_arm: Option<(String, f32)>,
    pie_hover: i32,
    pie_hover_prog: f64,
}

impl PaintLook {
    fn opacity_for(&self, page_id: &str) -> f32 {
        if self.fade_ids.iter().any(|id| id == page_id) {
            gazer_core::page::PAGE_FADE_OPACITY as f32
        } else {
            1.0
        }
    }
}

#[derive(Clone, Copy)]
struct FrostPaint {
    texture: Option<egui::TextureId>,
    origin: egui::Pos2,
    size: egui::Vec2,
}

impl FrostPaint {
    fn none() -> Self {
        Self {
            texture: None,
            origin: egui::Pos2::ZERO,
            size: egui::Vec2::ZERO,
        }
    }
}

#[derive(Clone, Copy)]
struct CopyBubbleView {
    shown: bool,
    hot: bool,
    progress: f32,
    ack: bool,
}

fn aim_key(target: &BoardTarget) -> String {
    format!("{}:{}", target.page_id, target.id)
}

fn apply_dwell_for(gaze: &mut DwellStateMachine, target: &BoardTarget, session: &Session) {
    let rapid = uses_rapid_dwell(&target.effects);
    let scan = target.scan_ms.unwrap_or_else(|| session.scan_ms()).max(0);
    let grace = target
        .dwell_grace
        .unwrap_or_else(|| session.dwell_grace_ms())
        .max(0);
    let authored = target
        .activation
        .as_deref()
        .filter(|steps| !steps.is_empty());
    let steps = if rapid {
        choose_rapid_steps(
            &session.rapid_steps(),
            authored,
            session.key_gravity_duration(),
            0.0,
        )
    } else if let Some(steps) = authored {
        steps.to_vec()
    } else {
        session.dwell_steps()
    };
    gaze.set_scan_grace_ms(scan);
    gaze.set_invalid_grace_ms(grace);
    gaze.set_dwell_sequence(&steps);
    gaze.set_rescan_after_step(!target.phases.is_empty());
}

fn bias_character(
    targets: &[BoardTarget],
    geometric: &BoardTarget,
    x: f64,
    y: f64,
    level: i32,
    sticky_id: &str,
) -> usize {
    let geo_index = targets
        .iter()
        .position(|target| aim_key(target) == aim_key(geometric))
        .unwrap_or(0);
    if level <= 0 {
        return geo_index;
    }
    let cells: Vec<KeyGravityCell> = targets
        .iter()
        .map(|target| KeyGravityCell {
            id: aim_key(target),
            grid_id: target.grid_id.clone(),
            rect: target.dwell,
            symbol: character_symbol(&target.effects),
        })
        .collect();
    let pick = key_gravity_pick(&KeyGravityQuery {
        cells: &cells,
        geometric_index: geo_index as i32,
        gaze_x: x,
        gaze_y: y,
        level,
        probability: None,
        sticky_id,
    });
    if pick < 0 {
        geo_index
    } else {
        pick as usize
    }
}

fn gaze_sample(
    tracker: &Tracker,
    response: &egui::Response,
    viewport: egui::Rect,
    had_live_eyes: bool,
) -> Option<(f64, f64, bool)> {
    if tracker.using_eyes() {
        let Some((nx, ny)) = tracker.normalized() else {
            return Some((0.0, 0.0, false));
        };
        let (x, y) = gaze::viewport_point(
            nx,
            ny,
            f64::from(viewport.width()),
            f64::from(viewport.height()),
        );
        return Some((x, y, true));
    }
    if had_live_eyes && !tracker.mouse_only() {
        return Some((0.0, 0.0, false));
    }
    if let Some(pointer) = response.hover_pos() {
        return Some((
            f64::from(pointer.x - viewport.min.x),
            f64::from(pointer.y - viewport.min.y),
            true,
        ));
    }
    let (px, py) = inject::cursor()?;
    let (origin_x, origin_y) = inject::host_origin();
    let (pix_w, pix_h) = inject::primary_pixels();
    let (x, y) = cursor_viewport_point(px - origin_x, py - origin_y, viewport, pix_w, pix_h);
    Some((x, y, true))
}

fn offset_sample(
    sample: Option<(f64, f64, bool)>,
    offset: (f64, f64),
    apply: bool,
) -> Option<(f64, f64, bool)> {
    let (x, y, valid) = sample?;
    if apply {
        Some((x + offset.0, y + offset.1, valid))
    } else {
        Some((x, y, valid))
    }
}

pub(crate) fn cursor_viewport_point(
    px: i32,
    py: i32,
    viewport: egui::Rect,
    pix_w: i32,
    pix_h: i32,
) -> (f64, f64) {
    (
        f64::from(px) * f64::from(viewport.width()) / f64::from(pix_w.max(1)),
        f64::from(py) * f64::from(viewport.height()) / f64::from(pix_h.max(1)),
    )
}

fn apply_drawer_motion(layout: &mut BoardLayout, scale: f64) {
    if scale >= 0.999 {
        return;
    }
    let Some(union) = drawer_union(layout) else {
        return;
    };
    for surface in &mut layout.surfaces {
        if surface.drawer_motion {
            surface.rect = map_drawer_rect(surface.rect, union, scale);
            if let Some(clip) = surface.clip.as_mut() {
                *clip = map_drawer_rect(*clip, union, scale);
            }
        }
    }
    for target in &mut layout.targets {
        if target.drawer_motion {
            target.rect = map_drawer_rect(target.rect, union, scale);
            target.dwell = map_drawer_rect(target.dwell, union, scale);
            if let Some(clip) = target.clip.as_mut() {
                *clip = map_drawer_rect(*clip, union, scale);
            }
        }
    }
}

fn drawer_union(layout: &BoardLayout) -> Option<BoardRect> {
    let mut union: Option<BoardRect> = None;
    let mut add = |rect: BoardRect| {
        if rect.is_empty() {
            return;
        }
        union = Some(match union {
            Some(current) => union_rect(current, rect),
            None => rect,
        });
    };
    for surface in &layout.surfaces {
        if surface.drawer_motion {
            add(surface.rect);
        }
    }
    for target in &layout.targets {
        if target.drawer_motion {
            add(if target.rect.is_empty() {
                target.dwell
            } else {
                target.rect
            });
        }
    }
    union
}

fn union_rect(a: BoardRect, b: BoardRect) -> BoardRect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let right = (a.x + a.w).max(b.x + b.w);
    let bottom = (a.y + a.h).max(b.y + b.h);
    BoardRect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    }
}

fn board_screen(viewport: egui::Rect) -> BoardScreen {
    let mut screen = BoardScreen::new(f64::from(viewport.width()), f64::from(viewport.height()));
    let work = crate::overlay::work_area_points();
    let local = BoardRect {
        x: work.x,
        y: work.y,
        w: work.w.min(screen.width),
        h: work.h.min(screen.height),
    };
    if local.w > 0.0 && local.h > 0.0 && (local.w < screen.width || local.h < screen.height) {
        screen = screen.with_work_area(local);
    }
    screen
}

fn live_target(target: &BoardTarget, dwell_suspended: bool) -> bool {
    target.interactive && (!dwell_suspended || target.suspend_exempt)
}

fn phrase_display(target: &BoardTarget) -> bool {
    target.page_id == "compose" && target.id == "phrase"
}

fn measure_phrase_line_height(ctx: &egui::Context) -> f32 {
    let font = fonts::font_id(fonts::pt_to_px(gazer_core::PHRASE_FONT_PT), false, false);
    ctx.fonts_mut(|fonts| fonts.row_height(&font)).max(1.0)
}

fn phrase_frame_for_hit(
    hit: &BoardTarget,
    phrase: &Phrase,
    advances: &[f32],
    line_height: f32,
) -> gazer_core::PhraseTextFrame {
    let raw = gazer_core::layout_phrase(
        &phrase.text,
        advances,
        (hit.rect.w as f32 - gazer_core::PHRASE_PAD_X * 2.0).max(1.0),
        line_height,
    );
    let block = gazer_core::phrase_block_height(&raw, line_height);
    gazer_core::phrase_text_frame(
        0.0,
        0.0,
        hit.rect.w as f32,
        hit.rect.h as f32,
        !hit.caption.is_empty(),
        line_height,
        block,
    )
}

fn measure_phrase_advances(ctx: &egui::Context, text: &str) -> Vec<f32> {
    let font = fonts::font_id(fonts::pt_to_px(gazer_core::PHRASE_FONT_PT), false, false);
    let mut out = Vec::new();
    let mut utf16 = 0usize;
    for ch in text.chars() {
        let width = ctx.fonts_mut(|fonts| fonts.glyph_width(&font, ch));
        for _ in 0..ch.len_utf16() {
            out.push(width / ch.len_utf16() as f32);
        }
        utf16 += ch.len_utf16();
    }
    let _ = utf16;
    out
}

#[allow(clippy::too_many_arguments)]
fn paint_layout(
    ctx: &egui::Context,
    painter: &egui::Painter,
    viewport: egui::Rect,
    layout: &BoardLayout,
    look: &PaintLook,
    session: &Session,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<PaintedRegion>,
    frost: FrostPaint,
) {
    let origin = viewport.min;
    let screen = BoardRect {
        x: 0.0,
        y: 0.0,
        w: f64::from(viewport.width()),
        h: f64::from(viewport.height()),
    };
    for page_id in page_paint_order(layout) {
        paint_page_layer(
            ctx, painter, origin, screen, layout, &page_id, false, look, session, theme, icons,
            painted, frost,
        );
        paint_page_layer(
            ctx, painter, origin, screen, layout, &page_id, true, look, session, theme, icons,
            painted, frost,
        );
    }
}

fn page_paint_order(layout: &BoardLayout) -> Vec<String> {
    let mut order = Vec::new();
    let mut note = |id: &str| {
        if !id.is_empty() && !order.iter().any(|seen| seen == id) {
            order.push(id.to_string());
        }
    };
    for surface in &layout.surfaces {
        note(&surface.page_id);
    }
    for target in &layout.targets {
        note(&target.page_id);
    }
    for (page_id, _) in &layout.page_canvases {
        note(page_id);
    }
    order
}

#[allow(clippy::too_many_arguments)]
fn paint_page_layer(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    screen: BoardRect,
    layout: &BoardLayout,
    page_id: &str,
    shell: bool,
    look: &PaintLook,
    session: &Session,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<PaintedRegion>,
    frost: FrostPaint,
) {
    let canvas = page_canvas(layout, page_id, theme);
    let opacity = look.opacity_for(page_id);
    for surface in &layout.surfaces {
        if surface.page_id == page_id && surface.shell == shell {
            painted.push(painted_surface(origin, surface));
            paint_surface(painter, origin, surface, theme, canvas, 1.0, opacity, frost);
        }
    }
    for pass_zones in [false, true] {
        for target in &layout.targets {
            if target.page_id != page_id || target.shell != shell {
                continue;
            }
            let is_zone = target.grid_id.is_empty();
            if is_zone != pass_zones {
                continue;
            }
            paint_live_target(
                ctx, painter, origin, screen, target, look, session, theme, canvas, opacity, icons,
                painted, frost,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_live_target(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    screen: BoardRect,
    target: &BoardTarget,
    look: &PaintLook,
    session: &Session,
    theme: &Theme,
    canvas: Rgba,
    opacity: f32,
    icons: &mut Icons,
    painted: &mut Vec<PaintedRegion>,
    frost: FrostPaint,
) {
    let key = aim_key(target);
    let on_hover = look.gaze_id == key;
    let flashing = look.flash_id == key;
    let progress = if crate::volume::is_volume_slider(&target.role, &target.caption) {
        look.volume_arm
            .as_ref()
            .filter(|(id, _)| id == &aim_key(target))
            .map(|(_, arm)| *arm)
            .unwrap_or(0.0)
    } else if on_hover {
        look.progress
    } else {
        0.0
    };
    let volume_armed = look.volume_arm.as_ref().is_some_and(|(id, _)| id == &key);
    let show_progress =
        flashing || volume_armed || (on_hover && (progress > 0.0 || look.scan_complete));
    if hides_until_progress(target.rect, target.dwell) && !show_progress {
        return;
    }
    let content = target.rect.intersect(screen);
    let progress_zone = if content.is_empty() {
        target.dwell.intersect(screen)
    } else {
        content
    };
    let mut live = target.clone();
    if content.is_empty() {
        if !show_progress || progress_zone.is_empty() {
            return;
        }
        live.rect = progress_zone;
    }
    painted.push(painted_chip(origin, &live));
    stamp_theme_live(&mut live, session, theme);
    let role = target.role.trim().to_ascii_lowercase();
    if role == "swatch" || role == "swatchrect" {
        let color = session.swatch_color(&target.setting_key, &target.bind);
        if !color.is_empty() {
            live.background = color.clone();
            if live.id == "p_swatch" || live.id == "s_swatch" {
                live.caption = color.to_ascii_uppercase();
            }
        }
        if live.id == "hex" || live.id.ends_with("/hex") {
            if let Some(draft) = session.color_draft() {
                live.background = draft.to_string();
                live.label = draft.to_ascii_uppercase();
                live.caption = draft.to_ascii_uppercase();
            }
        }
    }
    if role == "slider" {
        if let Some(draft) = session.color_draft() {
            live.progress_color = draft.to_string();
        }
    }
    let mut label =
        if role == "slider" && (live.id.ends_with("track_h") || live.id.ends_with("track_a")) {
            color_slider_label(session, &live)
        } else if role == "slider" && !target.setting_key.is_empty() {
            ((session.slider_ratio(&target.setting_key) * 100.0).round() as i32).to_string()
        } else if crate::volume::is_volume_slider(&target.role, &target.caption) {
            let mut stamped = live.label.clone();
            crate::volume::stamp_label(
                &target.role,
                &target.caption,
                &mut stamped,
                session.volume_percent(),
            );
            stamped
        } else if target.setting_key.is_empty() {
            live.label.clone()
        } else {
            session.label(&target.setting_key)
        };
    label = key_glyphs::display_label(&label, &target.icon, &target.actions, look.shift_held);
    let active = !target.bind.is_empty() && session.prop(&target.bind);
    let locked = session.locked(&target.bind);
    paint_target(
        ctx,
        painter,
        origin,
        &live,
        1.0,
        progress,
        look.hover_on && on_hover,
        flashing,
        opacity,
        &label,
        theme,
        canvas,
        active,
        locked,
        &ProgressChrome::from_session(session),
        icons,
        frost,
        look.pie_hover,
        look.pie_hover_prog,
    );
}

fn stamp_theme_live(live: &mut BoardTarget, session: &Session, theme: &Theme) {
    let id = live.id.rsplit('/').next().unwrap_or(&live.id);
    if let Some(stamp) = gazer_core::theme_cell_stamp(session.settings_doc(), id) {
        if !stamp.background.is_empty() {
            live.background = stamp.background;
        }
        if !stamp.foreground.is_empty() {
            live.foreground = stamp.foreground;
        }
        if !stamp.border.is_empty() {
            live.border_color = stamp.border;
        }
        if !stamp.progress.is_empty() {
            live.progress_color = stamp.progress;
        }
        if stamp.clear_caption {
            live.caption.clear();
        }
        if !stamp.label.is_empty() || id.starts_with("pal_") {
            live.label = stamp.label;
        }
        if let Some(thickness) = stamp.thickness {
            live.thickness = Some(gazer_core::page::PageBox {
                values: vec![thickness],
            });
        }
    }
    if let Some(index) = id
        .strip_prefix("shade_bg_")
        .and_then(|n| n.parse::<i32>().ok())
    {
        let mut seeds = crate::theme::ThemeSeeds::from_settings(session.settings_doc());
        seeds.brightness = index.clamp(0, 4);
        let pal = seeds.resolve();
        live.background = crate::theme::hex_of(pal.bg_main);
        live.border_color = crate::theme::hex_of(mix_tone(pal.bg_main, 95));
        live.foreground = crate::theme::hex_of(pal.accent);
        live.progress_color = crate::theme::hex_of(pal.progress);
    }
    if id == "tint_none" {
        let mut seeds = crate::theme::ThemeSeeds::from_settings(session.settings_doc());
        seeds.appearance = if theme.appearance.is_dark() {
            crate::theme::Appearance::Dark
        } else {
            crate::theme::Appearance::Light
        };
        seeds.tint = crate::theme::TintFamily::None;
        live.background = crate::theme::hex_of(seeds.resolve().bg_main);
        live.foreground = crate::theme::hex_of(contrast_on(
            crate::theme::parse_hex(&live.background).unwrap_or(theme.bg_main),
        ));
    }
    if id == "hex" {
        if let Some(draft) = session.color_draft() {
            live.background = draft.to_string();
            live.label = draft
                .chars()
                .take(7)
                .collect::<String>()
                .to_ascii_uppercase();
            if let Some(color) = crate::theme::parse_css_color(draft) {
                live.foreground = crate::theme::hex_of(contrast_on(color));
            }
        }
    }
    if matches!(
        live.role.trim().to_ascii_lowercase().as_str(),
        "colorfield" | "preview"
    ) {
        if let Some(draft) = session.color_draft() {
            live.caption = draft.to_string();
        }
    }
}

fn paint_status(painter: &egui::Painter, at: egui::Pos2, text: &str) -> egui::Rect {
    let pos = at + egui::vec2(12.0, 8.0);
    let galley = painter.layout(
        text.to_owned(),
        egui::FontId::proportional(14.0),
        egui::Color32::WHITE,
        f32::INFINITY,
    );
    let rect = egui::Rect::from_min_size(pos, galley.size()).expand(4.0);
    painter.galley(pos, galley, egui::Color32::WHITE);
    rect
}

fn painted_chip(origin: egui::Pos2, target: &BoardTarget) -> PaintedRegion {
    PaintedRegion::rounded(
        chip_rect(origin, target),
        corner_points(target.radius.as_ref(), chip_rect(origin, target), 1.0),
    )
}

fn painted_surface(origin: egui::Pos2, surface: &BoardSurface) -> PaintedRegion {
    let rect = surface_rect(origin, surface);
    PaintedRegion::rounded(rect, corner_points(surface.radius.as_ref(), rect, 1.0))
}

fn chip_rect(origin: egui::Pos2, target: &BoardTarget) -> egui::Rect {
    chip_rect_scaled(origin, target, 1.0)
}

fn chip_rect_scaled(origin: egui::Pos2, target: &BoardTarget, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(target.rect.x as f32 * scale, target.rect.y as f32 * scale),
        egui::vec2(target.rect.w as f32 * scale, target.rect.h as f32 * scale),
    )
}

fn surface_rect(origin: egui::Pos2, surface: &BoardSurface) -> egui::Rect {
    surface_rect_scaled(origin, surface, 1.0)
}

fn surface_rect_scaled(origin: egui::Pos2, surface: &BoardSurface, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(surface.rect.x as f32 * scale, surface.rect.y as f32 * scale),
        egui::vec2(surface.rect.w as f32 * scale, surface.rect.h as f32 * scale),
    )
}

fn clip_rect_scaled(origin: egui::Pos2, clip: BoardRect, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(clip.x as f32 * scale, clip.y as f32 * scale),
        egui::vec2(clip.w as f32 * scale, clip.h as f32 * scale),
    )
}

fn page_canvas(layout: &BoardLayout, page_id: &str, theme: &Theme) -> Rgba {
    layout
        .page_canvases
        .iter()
        .find(|(id, _)| id == page_id)
        .map(|(_, token)| theme.page_canvas(token))
        .unwrap_or(theme.bg_main)
}

#[allow(clippy::too_many_arguments)]
fn paint_surface(
    painter: &egui::Painter,
    origin: egui::Pos2,
    surface: &BoardSurface,
    theme: &Theme,
    canvas: Rgba,
    scale: f32,
    opacity: f32,
    frost: FrostPaint,
) {
    paint_chrome(
        painter,
        origin,
        surface.clip,
        surface_rect_scaled(origin, surface, scale),
        &surface.background,
        &surface.border_color,
        surface.radius.as_ref(),
        surface.thickness.as_ref(),
        surface.blur,
        theme,
        canvas,
        false,
        false,
        true,
        scale,
        opacity,
        frost,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_target(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    target: &BoardTarget,
    scale: f32,
    progress: f32,
    hovered: bool,
    flashing: bool,
    opacity: f32,
    caption: &str,
    theme: &Theme,
    canvas: Rgba,
    active: bool,
    locked: bool,
    chrome: &ProgressChrome,
    icons: &mut Icons,
    frost: FrostPaint,
    pie_hover: i32,
    pie_hover_prog: f64,
) {
    let painter = match target.clip {
        Some(clip) => painter.with_clip_rect(clip_rect_scaled(origin, clip, scale)),
        None => painter.clone(),
    };
    let rect = chip_rect_scaled(origin, target, scale);
    let role = target.role.trim().to_ascii_lowercase();
    let on = active && !target.bind.is_empty();
    let fill = theme.resolve_fill(&target.background, canvas, hovered, on || locked);
    let mut fg = theme.readable_foreground(fill, &target.foreground, canvas);
    if on || locked {
        fg = if crate::theme::contrast_ratio(theme.accent, fill) >= 4.5 {
            theme.accent
        } else {
            contrast_on(fill)
        };
    }
    match role.as_str() {
        "colorfield" => {
            paint_color_field(&painter, rect, &target.caption, scale);
        }
        "preview" => {
            paint_color_preview(&painter, rect, &target.caption, scale);
            paint_chip_content(
                ctx,
                &painter,
                icons,
                target,
                rect,
                caption,
                fade_color(fg, opacity),
                theme,
                scale,
                false,
            );
        }
        "piepreview" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                false,
                false,
                scale,
                opacity,
                frost,
            );
            paint_pie_preview(
                ctx,
                &painter,
                icons,
                rect,
                &target.caption,
                theme,
                pie_hover,
                pie_hover_prog,
            );
        }
        "slider" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                false,
                false,
                scale,
                opacity,
                frost,
            );
            paint_slider(
                &painter, rect, theme, caption, progress, chrome, target, canvas, scale,
            );
        }
        "scrollbar" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                false,
                false,
                scale,
                opacity,
                frost,
            );
            paint_scrollbar(&painter, rect, theme, &target.caption, scale);
        }
        "tab" => paint_tab(
            ctx, &painter, icons, rect, target, caption, theme, canvas, hovered, on, progress,
            scale,
        ),
        "swatch" | "swatchrect" => {
            paint_swatch(
                &painter,
                rect,
                target,
                theme,
                canvas,
                hovered,
                on,
                progress,
                role == "swatchrect",
                scale,
                chrome,
            );
        }
        "label" | "value" | "display" | "face" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                false,
                false,
                scale,
                opacity,
                frost,
            );
            paint_chip_content(
                ctx,
                &painter,
                icons,
                target,
                rect,
                caption,
                fade_color(fg, opacity),
                theme,
                scale,
                false,
            );
        }
        "toggle" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                hovered,
                on || locked,
                true,
                scale,
                opacity,
                frost,
            );
            paint_toggle(
                ctx,
                &painter,
                icons,
                rect,
                target,
                caption,
                fg,
                theme,
                canvas,
                on || locked,
                scale,
            );
        }
        "choice" => {
            let scheme = target.id.contains("shade_bg_")
                && !target.progress_color.is_empty()
                && !target.background.is_empty();
            if scheme {
                paint_theme_card(
                    &painter, rect, target, theme, canvas, hovered, on, progress, scale,
                );
            } else {
                paint_chrome(
                    &painter,
                    origin,
                    None,
                    rect,
                    &target.background,
                    &target.border_color,
                    target.radius.as_ref(),
                    target.thickness.as_ref(),
                    target.blur,
                    theme,
                    canvas,
                    hovered,
                    on,
                    true,
                    scale,
                    opacity,
                    frost,
                );
                let content = rect.with_max_x(rect.right() - control_mark(rect));
                paint_chip_content(
                    ctx, &painter, icons, target, content, caption, fg, theme, scale, false,
                );
                paint_choice_radio(&painter, rect, theme, on, scale);
            }
        }
        _ => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                hovered,
                on || locked,
                target.interactive,
                scale,
                opacity,
                frost,
            );
            paint_chip_content(
                ctx,
                &painter,
                icons,
                target,
                rect,
                caption,
                fade_color(fg, opacity),
                theme,
                scale,
                false,
            );
        }
    }
    let owns_progress = matches!(
        role.as_str(),
        "slider"
            | "scrollbar"
            | "tab"
            | "swatch"
            | "swatchrect"
            | "colorfield"
            | "preview"
            | "piepreview"
            | "headpreview"
    );
    if progress > 0.0 && target.interactive && !owns_progress {
        paint_progress(
            &painter,
            rect,
            f64::from(progress),
            target,
            theme,
            canvas,
            fill,
            fg,
            chrome,
            scale,
            opacity,
        );
    }
    if hovered && target.interactive && chrome.hover_weight > 0.0 {
        let corners = corner_points(target.radius.as_ref(), rect, scale);
        let border = hover_border_color(chrome, theme, canvas);
        stroke_rounded(
            &painter,
            rect,
            corners,
            chrome.hover_weight * scale,
            color32(fade_color(border, opacity)),
        );
    }
    if flashing {
        let corners = corner_points(target.radius.as_ref(), rect, scale);
        let flash = flash_color(chrome, theme, canvas, fg);
        fill_rounded(&painter, rect, corners, color32(fade_color(flash, opacity)));
        stroke_rounded(
            &painter,
            rect,
            corners,
            3.5 * scale,
            color32(fade_color(flash, opacity)),
        );
    }
    if locked {
        paint_lock_radio(&painter, rect, theme.accent, scale);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_chrome(
    painter: &egui::Painter,
    origin: egui::Pos2,
    clip: Option<BoardRect>,
    rect: egui::Rect,
    background: &str,
    border: &str,
    radius: Option<&gazer_core::page::PageBox>,
    thickness: Option<&gazer_core::page::PageBox>,
    blur: Option<f64>,
    theme: &Theme,
    canvas: Rgba,
    hovered: bool,
    active: bool,
    interactive: bool,
    scale: f32,
    opacity: f32,
    frost: FrostPaint,
) {
    let painter = match clip {
        Some(clip) => painter.with_clip_rect(clip_rect_scaled(origin, clip, scale)),
        None => painter.clone(),
    };
    let corners = corner_points(radius, rect, scale);
    let mut fill = theme.resolve_fill(background, canvas, hovered, active);
    if background.trim().is_empty() && interactive {
        fill = theme.resolve_fill("", canvas, hovered, active);
    }
    let frosted = blur.filter(|value| *value > 0.0);
    if let Some(radius) = frosted {
        fill = frost_fill(fill, canvas, radius);
        paint_frost_backdrop(&painter, rect, corners, frost, fill.a);
    }
    fill = fade_color(fill, opacity);
    if fill.a > 0 {
        fill_rounded(&painter, rect, corners, color32(fill));
    }
    let mut edges = resolved_edges(thickness, if interactive { 1.0 } else { 0.0 });
    let mut stroke = theme.resolve_token(border, canvas).unwrap_or(theme.border);
    if active {
        stroke = theme.accent_hover;
        if edges[0] < 1.5 {
            edges = [1.5, 1.5, 1.5, 1.5];
        }
    } else if interactive && thickness.is_none() && background.trim().is_empty() {
        stroke = theme.border.with_alpha(theme.border.a.clamp(28, 70));
    }
    paint_edges(
        &painter,
        rect,
        corners,
        edges,
        fade_color(stroke, opacity),
        scale,
    );
}

fn color_slider_label(session: &Session, target: &BoardTarget) -> String {
    let Some(hex) = session.color_draft() else {
        return "0".to_string();
    };
    let color = crate::theme::parse_css_color(hex).unwrap_or(Rgba::rgb(0, 220, 255));
    if target.id.ends_with("track_h") {
        let (h, _, _, _) = crate::theme::rgb_to_hsv(color);
        ((f32::from(h as u16) / 359.0) * 100.0).round().to_string()
    } else {
        ((f32::from(color.a) * 100.0) / 255.0).round().to_string()
    }
}

fn paint_color_field(painter: &egui::Painter, rect: egui::Rect, caption: &str, scale: f32) {
    let color = crate::theme::parse_css_color(caption).unwrap_or(Rgba::rgb(0, 220, 255));
    let (h, s, v, _) = crate::theme::rgb_to_hsv(color);
    let field = rect.shrink(2.0 * scale);
    if field.width() < 4.0 || field.height() < 4.0 {
        return;
    }
    let radius = (field.width().min(field.height()) * 0.04).clamp(6.0 * scale, 14.0 * scale);
    paint_checker(painter, field, 8.0 * scale);
    let hue = crate::theme::hsv_to_rgb(h, 255, 255, 255);
    let steps = 24;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let x0 = field.left() + field.width() * t0;
        let x1 = field.left() + field.width() * t1;
        let left = mix(Rgba::rgb(255, 255, 255), hue, f64::from(t0));
        let right = mix(Rgba::rgb(255, 255, 255), hue, f64::from(t1));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(egui::pos2(x0, field.top()), color32(left));
        mesh.colored_vertex(egui::pos2(x1, field.top()), color32(right));
        mesh.colored_vertex(egui::pos2(x1, field.bottom()), color32(right));
        mesh.colored_vertex(egui::pos2(x0, field.bottom()), color32(left));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let y0 = field.top() + field.height() * t0;
        let y1 = field.top() + field.height() * t1;
        let a0 = (t0 * 255.0).round() as u8;
        let a1 = (t1 * 255.0).round() as u8;
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(
            egui::pos2(field.left(), y0),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, a0),
        );
        mesh.colored_vertex(
            egui::pos2(field.right(), y0),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, a0),
        );
        mesh.colored_vertex(
            egui::pos2(field.right(), y1),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, a1),
        );
        mesh.colored_vertex(
            egui::pos2(field.left(), y1),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, a1),
        );
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }
    painter.rect_stroke(
        field,
        radius,
        egui::Stroke::new(
            1.2 * scale,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70),
        ),
        egui::StrokeKind::Inside,
    );
    let handle = (field.width().min(field.height()) * 0.035).clamp(7.0 * scale, 12.0 * scale);
    let u = f32::from(s) / 255.0;
    let w = f32::from(v) / 255.0;
    let pos = egui::pos2(
        field.left() + handle + u * (field.width() - 2.0 * handle).max(1.0),
        field.top() + handle + (1.0 - w) * (field.height() - 2.0 * handle).max(1.0),
    );
    painter.circle_stroke(
        pos,
        handle,
        egui::Stroke::new(2.2 * scale, egui::Color32::WHITE),
    );
    painter.circle_stroke(
        pos,
        (handle - 1.4 * scale).max(1.0),
        egui::Stroke::new(
            1.2 * scale,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 180),
        ),
    );
}

fn paint_color_preview(painter: &egui::Painter, rect: egui::Rect, caption: &str, scale: f32) {
    let color = crate::theme::parse_css_color(caption).unwrap_or(Rgba::rgb(0, 220, 255));
    paint_checker(painter, rect, 8.0 * scale);
    let radius = (rect.width().min(rect.height()) * 0.12).clamp(6.0 * scale, 16.0 * scale);
    painter.rect_filled(rect, radius, color32(color));
    painter.rect_stroke(
        rect.shrink(1.0 * scale),
        radius,
        egui::Stroke::new(
            1.5 * scale,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 80),
        ),
        egui::StrokeKind::Inside,
    );
}

fn paint_checker(painter: &egui::Painter, rect: egui::Rect, tile: f32) {
    let tile = tile.max(4.0);
    let mut y = rect.top();
    let mut row = 0;
    while y < rect.bottom() {
        let mut x = rect.left();
        let mut col = 0;
        let h = (rect.bottom() - y).min(tile);
        while x < rect.right() {
            let w = (rect.right() - x).min(tile);
            let lite = (row + col) % 2 == 0;
            let fill = if lite {
                egui::Color32::from_rgb(200, 200, 200)
            } else {
                egui::Color32::from_rgb(140, 140, 140)
            };
            painter.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h)),
                0.0,
                fill,
            );
            x += tile;
            col += 1;
        }
        y += tile;
        row += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_pie_preview(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    rect: egui::Rect,
    caption: &str,
    theme: &Theme,
    hover: i32,
    hover_prog: f64,
) {
    let Some(spec) = look_to_pie_preview_from_caption(caption) else {
        return;
    };
    let pie = LookToPie {
        count: spec.icons.len().clamp(LOOK_TO_PIE_MIN, LOOK_TO_PIE_MAX),
        ..LookToPie::default()
    };
    let cell = AssistRect {
        x: 0.0,
        y: 0.0,
        w: f64::from(rect.width()),
        h: f64::from(rect.height()),
    };
    let (ox, oy, layout) = look_to_pie_preview_layout(cell, spec.place, &pie);
    let origin = rect.min + egui::vec2(ox as f32, oy as f32);
    let icon_names = spec.icons;
    let band = if hover >= 0 {
        PieBand::Slice
    } else {
        PieBand::None
    };
    let armed = spec.selected >= 0 && (spec.selected as usize) < icon_names.len();
    let painter = painter.with_clip_rect(rect);
    crate::overlays::paint_pie(
        ctx,
        &painter,
        origin,
        &layout,
        band,
        hover,
        hover_prog,
        theme,
        icons,
        |id| {
            if id >= 0 {
                icon_names.get(id as usize).cloned().unwrap_or_default()
            } else {
                String::new()
            }
        },
        None,
        armed,
        spec.selected,
        (0.0, 0.0),
        crate::overlays::PieColors {
            inner: Rgba::rgba(51, 170, 255, 102),
            outer: Rgba::rgba(255, 170, 51, 102),
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_theme_card(
    painter: &egui::Painter,
    rect: egui::Rect,
    target: &BoardTarget,
    theme: &Theme,
    canvas: Rgba,
    hovered: bool,
    active: bool,
    progress: f32,
    scale: f32,
) {
    let window = theme
        .resolve_token(&target.background, canvas)
        .unwrap_or(theme.bg_main);
    let surface = theme
        .resolve_token(&target.border_color, canvas)
        .unwrap_or(mix(window, theme.text, 0.08));
    let accent = theme
        .resolve_token(&target.foreground, canvas)
        .unwrap_or(theme.accent);
    painter.rect_filled(rect, 10.0 * scale, color32(window));
    if active {
        painter.rect_stroke(
            rect,
            10.0 * scale,
            egui::Stroke::new(2.4 * scale, color32(accent)),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        painter.rect_stroke(
            rect,
            10.0 * scale,
            egui::Stroke::new(1.5 * scale, color32(theme.border)),
            egui::StrokeKind::Inside,
        );
    }
    let pad = (rect.width().min(rect.height()) * 0.06).clamp(6.0 * scale, 12.0 * scale);
    let mock = rect.shrink(pad);
    painter.rect_filled(mock, 8.0 * scale, color32(surface));
    let cell_w = (mock.width() * 0.36).max(12.0 * scale);
    let cell_h = (mock.height() * 0.42).max(14.0 * scale);
    let kb = egui::Rect::from_center_size(
        egui::pos2(mock.center().x - cell_w * 0.55, mock.center().y),
        egui::vec2(cell_w, cell_h),
    );
    let mouse = egui::Rect::from_center_size(
        egui::pos2(mock.center().x + cell_w * 0.55, mock.center().y),
        egui::vec2(cell_w, cell_h),
    );
    painter.rect_filled(kb, 6.0 * scale, color32(mix(surface, accent, 0.38)));
    painter.rect_stroke(
        kb,
        6.0 * scale,
        egui::Stroke::new(2.0 * scale, color32(accent)),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        mouse,
        6.0 * scale,
        egui::Stroke::new(
            2.0 * scale,
            color32(
                theme
                    .resolve_token(&target.progress_color, canvas)
                    .unwrap_or(theme.progress),
            ),
        ),
        egui::StrokeKind::Inside,
    );
    if progress > 0.0 {
        painter.rect_stroke(
            rect.expand(2.0 * scale),
            10.0 * scale,
            egui::Stroke::new(2.0 * scale, color32(accent)),
            egui::StrokeKind::Outside,
        );
    }
}

fn frost_fill(fill: Rgba, canvas: Rgba, _blur: f64) -> Rgba {
    // Qt glass tints the blurred desktop with the authored fill. Keep the
    // authored alpha so frosted chips stay translucent and never go opaque gray.
    if fill.a == 0 {
        canvas.with_alpha(canvas.a.min(0x99))
    } else {
        fill
    }
}

fn paint_frost_backdrop(
    painter: &egui::Painter,
    rect: egui::Rect,
    corners: [f32; 4],
    frost: FrostPaint,
    _tint_alpha: u8,
) {
    let Some(texture) = frost.texture else {
        return;
    };
    if frost.size.x < 1.0 || frost.size.y < 1.0 || rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let points = rounded_rect_points(rect, corners);
    if points.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::with_texture(texture);
    let uv_of = |pos: egui::Pos2| frost_uv(pos, frost.origin, frost.size);
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: uv_of(center),
        color: egui::Color32::WHITE,
    });
    for point in &points {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *point,
            uv: uv_of(*point),
            color: egui::Color32::WHITE,
        });
    }
    let n = points.len() as u32;
    for index in 1..=n {
        let next = if index == n { 1 } else { index + 1 };
        mesh.add_triangle(0, index, next);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Map a chip point onto the frosted desktop texture.
pub(crate) fn frost_uv(pos: egui::Pos2, origin: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    egui::pos2(
        ((pos.x - origin.x) / size.x).clamp(0.0, 1.0),
        ((pos.y - origin.y) / size.y).clamp(0.0, 1.0),
    )
}

/// Cached or requested frost underlay identity.
///
/// The photo is the desktop taken before the window exists. Rebuild only when
/// the viewport, blur radius, or open pages change. A timer would blur that
/// same photo again on the UI thread and stall dwell.
#[derive(Clone, Copy)]
pub(crate) struct FrostStamp<'a> {
    pub size: (u32, u32),
    pub radius: f64,
    pub page: &'a str,
}

/// True when the frosted underlay must be built again.
#[must_use]
pub(crate) fn frost_should_refresh(prev: FrostStamp<'_>, next: FrostStamp<'_>) -> bool {
    prev.size != next.size || (prev.radius - next.radius).abs() >= 0.01 || prev.page != next.page
}

fn move_space() -> MoveSpace {
    crate::overlay::move_space()
}

fn layout_max_blur(layout: &BoardLayout) -> f64 {
    let mut blur = 0.0;
    for surface in &layout.surfaces {
        if let Some(value) = surface.blur {
            blur = f64::max(blur, value);
        }
    }
    for target in &layout.targets {
        if let Some(value) = target.blur {
            blur = f64::max(blur, value);
        }
    }
    blur
}

fn paint_edges(
    painter: &egui::Painter,
    rect: egui::Rect,
    corners: [f32; 4],
    edges: [f64; 4],
    color: Rgba,
    scale: f32,
) {
    if color.a == 0 {
        return;
    }
    let top = (edges[0] as f32 * scale).max(0.0);
    let right = (edges[1] as f32 * scale).max(0.0);
    let bottom = (edges[2] as f32 * scale).max(0.0);
    let left = (edges[3] as f32 * scale).max(0.0);
    if top <= 0.0 && right <= 0.0 && bottom <= 0.0 && left <= 0.0 {
        return;
    }
    let uniform =
        (top - right).abs() < 0.05 && (top - bottom).abs() < 0.05 && (top - left).abs() < 0.05;
    if uniform {
        stroke_rounded(painter, rect, corners, top, color32(color));
        return;
    }
    paint_rounded_edge_ring(painter, rect, corners, [top, right, bottom, left], color);
}

fn paint_rounded_edge_ring(
    painter: &egui::Painter,
    rect: egui::Rect,
    corners: [f32; 4],
    edges: [f32; 4],
    color: Rgba,
) {
    let [top, right, bottom, left] = edges;
    let inner = egui::Rect::from_min_max(
        egui::pos2(rect.left() + left, rect.top() + top),
        egui::pos2(rect.right() - right, rect.bottom() - bottom),
    );
    if inner.width() <= 0.5 || inner.height() <= 0.5 {
        fill_rounded(painter, rect, corners, color32(color));
        return;
    }
    let inner_corners = [
        (corners[0] - top.max(left)).max(0.0),
        (corners[1] - top.max(right)).max(0.0),
        (corners[2] - bottom.max(right)).max(0.0),
        (corners[3] - bottom.max(left)).max(0.0),
    ];
    let mut mesh = egui::Mesh::default();
    let outer = rounded_rect_points(rect, corners);
    let hole = rounded_rect_points(inner, inner_corners);
    let color = color32(color);
    let base = mesh.vertices.len() as u32;
    for point in outer.iter().chain(hole.iter()) {
        mesh.colored_vertex(*point, color);
    }
    let n = outer.len() as u32;
    for i in 0..n {
        let next = (i + 1) % n;
        mesh.add_triangle(base + i, base + next, base + n + next);
        mesh.add_triangle(base + i, base + n + next, base + n + i);
    }
    painter.add(egui::Shape::mesh(mesh));
}

const ROUND_CORNER_STEPS: usize = 12;

pub(crate) fn rounded_rect_points(rect: egui::Rect, radii: [f32; 4]) -> Vec<egui::Pos2> {
    let fitted = overlay::fit_corner_radii(rect.width(), rect.height(), radii);
    let centers = [
        egui::pos2(rect.left() + fitted[0], rect.top() + fitted[0]),
        egui::pos2(rect.right() - fitted[1], rect.top() + fitted[1]),
        egui::pos2(rect.right() - fitted[2], rect.bottom() - fitted[2]),
        egui::pos2(rect.left() + fitted[3], rect.bottom() - fitted[3]),
    ];
    let starts = [180.0_f32, 270.0, 0.0, 90.0];
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    let mut points = Vec::with_capacity(4 * (ROUND_CORNER_STEPS + 1));
    for corner in 0..4 {
        let radius = fitted[corner];
        if radius <= 0.5 {
            for _ in 0..=ROUND_CORNER_STEPS {
                points.push(corners[corner]);
            }
            continue;
        }
        for step in 0..=ROUND_CORNER_STEPS {
            let t = starts[corner] + 90.0 * (step as f32) / (ROUND_CORNER_STEPS as f32);
            let rad = t.to_radians();
            points.push(centers[corner] + egui::vec2(rad.cos(), rad.sin()) * radius);
        }
    }
    points
}

fn fill_rounded(
    painter: &egui::Painter,
    rect: egui::Rect,
    corners: [f32; 4],
    color: egui::Color32,
) {
    fill_polygon(painter, &rounded_rect_points(rect, corners), color);
}

fn fill_polygon(painter: &egui::Painter, points: &[egui::Pos2], color: egui::Color32) {
    if points.len() < 3 || color.a() == 0 {
        return;
    }
    painter.add(egui::Shape::convex_polygon(
        points.to_vec(),
        color,
        egui::Stroke::NONE,
    ));
}

fn stroke_rounded(
    painter: &egui::Painter,
    rect: egui::Rect,
    corners: [f32; 4],
    width: f32,
    color: egui::Color32,
) {
    if width <= 0.0 || color.a() == 0 {
        return;
    }
    paint_rounded_edge_ring(
        painter,
        rect,
        corners,
        [width, width, width, width],
        Rgba {
            r: color.r(),
            g: color.g(),
            b: color.b(),
            a: color.a(),
        },
    );
}

/// Sutherland–Hodgman clip of a convex polygon against an axis-aligned rect.
pub(crate) fn clip_polygon_rect(points: &[egui::Pos2], clip: egui::Rect) -> Vec<egui::Pos2> {
    let mut output = points.to_vec();
    output = clip_half_plane(
        &output,
        |p| p.x >= clip.left(),
        |a, b| intersect_vertical(a, b, clip.left()),
    );
    output = clip_half_plane(
        &output,
        |p| p.x <= clip.right(),
        |a, b| intersect_vertical(a, b, clip.right()),
    );
    output = clip_half_plane(
        &output,
        |p| p.y >= clip.top(),
        |a, b| intersect_horizontal(a, b, clip.top()),
    );
    output = clip_half_plane(
        &output,
        |p| p.y <= clip.bottom(),
        |a, b| intersect_horizontal(a, b, clip.bottom()),
    );
    output
}

fn clip_half_plane(
    points: &[egui::Pos2],
    inside: impl Fn(egui::Pos2) -> bool,
    intersect: impl Fn(egui::Pos2, egui::Pos2) -> egui::Pos2,
) -> Vec<egui::Pos2> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut prev = *points.last().unwrap();
    let mut prev_in = inside(prev);
    for &curr in points {
        let curr_in = inside(curr);
        if curr_in {
            if !prev_in {
                output.push(intersect(prev, curr));
            }
            output.push(curr);
        } else if prev_in {
            output.push(intersect(prev, curr));
        }
        prev = curr;
        prev_in = curr_in;
    }
    output
}

fn intersect_vertical(a: egui::Pos2, b: egui::Pos2, x: f32) -> egui::Pos2 {
    let dx = b.x - a.x;
    if dx.abs() < 1e-6 {
        return egui::pos2(x, a.y);
    }
    let t = ((x - a.x) / dx).clamp(0.0, 1.0);
    egui::pos2(x, a.y + (b.y - a.y) * t)
}

fn intersect_horizontal(a: egui::Pos2, b: egui::Pos2, y: f32) -> egui::Pos2 {
    let dy = b.y - a.y;
    if dy.abs() < 1e-6 {
        return egui::pos2(a.x, y);
    }
    let t = ((y - a.y) / dy).clamp(0.0, 1.0);
    egui::pos2(a.x + (b.x - a.x) * t, y)
}

pub(crate) fn progress_fill_polygon(
    rect: egui::Rect,
    corners: [f32; 4],
    progress: f64,
    dir: FillDir,
) -> Vec<egui::Pos2> {
    let t = progress.clamp(0.0, 1.0) as f32;
    let shape = rounded_rect_points(rect, corners);
    if t <= 0.0 {
        return Vec::new();
    }
    if t >= 1.0 {
        return shape;
    }
    if dir == FillDir::Center {
        let c = rect.center();
        return shape
            .into_iter()
            .map(|p| egui::pos2(c.x + (p.x - c.x) * t, c.y + (p.y - c.y) * t))
            .collect();
    }
    let slice = progress_fill_slice(
        BoardRect {
            x: f64::from(rect.left()),
            y: f64::from(rect.top()),
            w: f64::from(rect.width()),
            h: f64::from(rect.height()),
        },
        progress,
        dir,
    );
    let fill_rect = egui::Rect::from_min_size(
        egui::pos2(slice.x as f32, slice.y as f32),
        egui::vec2(slice.w as f32, slice.h as f32),
    )
    .intersect(rect);
    clip_polygon_rect(&shape, fill_rect)
}

fn corner_points(
    radius: Option<&gazer_core::page::PageBox>,
    rect: egui::Rect,
    scale: f32,
) -> [f32; 4] {
    let raw = resolved_corners(radius, 8.0);
    overlay::fit_corner_radii(
        rect.width(),
        rect.height(),
        [
            raw[0] as f32 * scale,
            raw[1] as f32 * scale,
            raw[2] as f32 * scale,
            raw[3] as f32 * scale,
        ],
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_chip_content(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    target: &BoardTarget,
    rect: egui::Rect,
    caption: &str,
    fg: Rgba,
    theme: &Theme,
    scale: f32,
    _row: bool,
) {
    if phrase_display(target) {
        return;
    }
    let style = target.text_style.trim().to_ascii_lowercase();
    if style == "row" {
        paint_row_style(ctx, painter, icons, target, rect, caption, fg, theme, scale);
        return;
    }
    if style == "section" {
        let bar = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 10.0 * scale, rect.center().y),
            egui::vec2(4.0 * scale, 14.0 * scale),
        );
        painter.rect_filled(bar, 2.0, color32(theme.accent));
        paint_fitted_text_aligned(
            painter,
            rect.with_min_x(rect.left() + 16.0 * scale),
            caption,
            fonts::pt_to_px(13.0) * scale,
            fonts::pt_to_px(10.0) * scale,
            color32(theme.text),
            true,
            false,
            TextAlign::Left,
        );
        return;
    }
    let placement = icon_placement_for(target, rect);
    let icon_fg = icon_tint_for(target, fg, theme);
    let mut has_icon = !target.icon.is_empty();
    let has_label = !caption.is_empty();
    let mut align = text_align_for(target);
    if has_icon && placement == "left" {
        align = TextAlign::Left;
    }
    let pad = phrase_pad(rect, scale);
    if has_icon {
        let icon = icons::icon_rect(rect, &placement, has_label, scale);
        has_icon = icons.paint(ctx, painter, &target.icon, icon, icon_fg);
    }
    if !has_label && !target.icon.is_empty() && !has_icon {
        paint_fitted_text_aligned(
            painter,
            pad,
            &target.icon,
            fonts::pt_to_px(14.0) * scale,
            fonts::pt_to_px(10.0) * scale,
            color32(fg),
            true,
            false,
            TextAlign::Center,
        );
        return;
    }
    if has_label {
        let text_box = if has_icon {
            icons::label_rect(rect, &placement, true, scale)
        } else {
            pad
        };
        let (start, min, bold, mono) = type_metrics(&style, scale);
        let key_fill = style == "key" && !has_icon;
        let stacked = !target.caption.is_empty() && target.caption != caption;
        let (label_box, cap_box) = if stacked {
            stacked_label_caption(text_box, start, scale)
        } else {
            (text_box, egui::Rect::NOTHING)
        };
        if key_fill {
            paint_key_glyph(painter, label_box, caption, color32(fg), scale);
        } else {
            paint_fitted_text_aligned(
                painter,
                label_box,
                caption,
                start,
                min,
                color32(
                    if style == "caption" && target.foreground.trim().is_empty() {
                        theme.text_secondary
                    } else {
                        fg
                    },
                ),
                bold,
                mono,
                align,
            );
        }
        if stacked {
            paint_fitted_text_aligned(
                painter,
                cap_box,
                &target.caption,
                fonts::pt_to_px(12.0) * scale,
                fonts::pt_to_px(9.0) * scale,
                color32(theme.text_secondary),
                false,
                false,
                align,
            );
        }
    } else if !target.caption.is_empty() {
        paint_fitted_text_aligned(
            painter,
            rect.shrink(6.0 * scale),
            &target.caption,
            fonts::pt_to_px(12.0) * scale,
            fonts::pt_to_px(9.0) * scale,
            color32(theme.text_secondary),
            false,
            false,
            TextAlign::Center,
        );
    }
}

fn phrase_pad(rect: egui::Rect, scale: f32) -> egui::Rect {
    rect.shrink2(egui::vec2(12.0 * scale, 6.0 * scale))
}

/// Label in the upper band, caption below it. Matches Qt `paintLabel` / `phraseTextFrame`.
pub(crate) fn stacked_label_caption(
    pad: egui::Rect,
    label_px: f32,
    scale: f32,
) -> (egui::Rect, egui::Rect) {
    let cap_line = fonts::pt_to_px(12.0) * scale;
    let reserved = cap_line + 2.0 * scale;
    let _ = label_px;
    let label_h = (pad.height() - reserved)
        .max(1.0)
        .min(pad.height().max(1.0));
    let label = egui::Rect::from_min_size(pad.min, egui::vec2(pad.width(), label_h));
    let cap_top = (label.bottom() + 2.0 * scale).min(pad.bottom());
    let caption = egui::Rect::from_min_max(
        egui::pos2(pad.left(), cap_top),
        egui::pos2(pad.right(), pad.bottom().max(cap_top + 1.0)),
    );
    (label, caption)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowStyleSplit {
    pub name_limit: f32,
    pub meta_w: f32,
}

/// Place the caption after the label when both fit; otherwise elide. Matches Qt `paintRowStyle`.
pub(crate) fn row_style_split(
    name_width: f32,
    natural_name: f32,
    natural_meta: f32,
    gap: f32,
    scale: f32,
) -> RowStyleSplit {
    if natural_meta <= 0.0 || name_width <= gap + 48.0 * scale {
        return RowStyleSplit {
            name_limit: name_width,
            meta_w: 0.0,
        };
    }
    if natural_name + gap + natural_meta <= name_width {
        return RowStyleSplit {
            name_limit: natural_name,
            meta_w: natural_meta,
        };
    }
    let mut meta_w = natural_meta.min((name_width * 0.40).max(48.0 * scale));
    meta_w = meta_w.min(name_width - 24.0 * scale - gap);
    let name_limit = (name_width - meta_w - gap).max(24.0 * scale);
    RowStyleSplit { name_limit, meta_w }
}

fn text_width(painter: &egui::Painter, text: &str, font: egui::FontId) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    painter
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x
}

fn elide_to_width(painter: &egui::Painter, text: &str, font: egui::FontId, max_w: f32) -> String {
    if text.is_empty() || max_w <= 0.0 {
        return String::new();
    }
    if text_width(painter, text, font.clone()) <= max_w + 0.5 {
        return text.to_string();
    }
    let ellipsis = "…";
    let ellipsis_w = text_width(painter, ellipsis, font.clone());
    if ellipsis_w >= max_w {
        return ellipsis.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let mut candidate: String = chars.iter().collect();
        candidate.push('…');
        if text_width(painter, &candidate, font.clone()) <= max_w + 0.5 {
            return candidate;
        }
    }
    ellipsis.to_string()
}

fn paint_line_text(
    painter: &egui::Painter,
    rect: egui::Rect,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
) {
    if text.is_empty() || rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let pos = egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5);
    painter.galley(pos, galley, color);
}

fn text_align_for(target: &BoardTarget) -> TextAlign {
    let role = target.role.trim().to_ascii_lowercase();
    if role == "label" || role == "display" {
        TextAlign::Left
    } else {
        TextAlign::Center
    }
}

#[derive(Clone, Copy)]
enum TextAlign {
    Left,
    Center,
    Right,
}

#[allow(clippy::too_many_arguments)]
fn paint_row_style(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    target: &BoardTarget,
    rect: egui::Rect,
    caption: &str,
    fg: Rgba,
    theme: &Theme,
    scale: f32,
) {
    let pad_x = (rect.width() * 0.02).clamp(8.0 * scale, 14.0 * scale);
    let box_ = egui::Rect::from_min_max(
        egui::pos2(rect.left() + pad_x, rect.top() + 4.0 * scale),
        egui::pos2(rect.right() - pad_x, rect.bottom() - 4.0 * scale),
    );
    if box_.width() < 2.0 || box_.height() < 2.0 {
        return;
    }
    let has_icon = !target.icon.is_empty();
    let has_text = !caption.is_empty();
    if has_icon && !has_text {
        let side = (box_.width().min(box_.height()) * 0.55).clamp(16.0 * scale, 28.0 * scale);
        let icon = egui::Rect::from_center_size(box_.center(), egui::vec2(side, side));
        let icon_fg = icon_tint_for(target, fg, theme);
        if !icons.paint(ctx, painter, &target.icon, icon, icon_fg) {
            paint_fitted_text_aligned(
                painter,
                box_,
                &target.icon,
                fonts::pt_to_px(14.0) * scale,
                fonts::pt_to_px(10.0) * scale,
                color32(icon_fg),
                true,
                false,
                TextAlign::Center,
            );
        }
        return;
    }
    let mut text_left = box_.left();
    if has_icon {
        let side = (box_.height() * 0.62).clamp(16.0 * scale, 28.0 * scale);
        let icon = egui::Rect::from_min_size(
            egui::pos2(box_.left(), box_.center().y - side * 0.5),
            egui::vec2(side, side),
        );
        let icon_fg = icon_tint_for(target, fg, theme);
        if icons.paint(ctx, painter, &target.icon, icon, icon_fg) {
            text_left = icon.right() + 10.0 * scale;
        }
    }
    let name_width = (box_.right() - text_left).max(0.0);
    let caption_meta = target.caption.trim();
    let gap = 10.0 * scale;
    let name_font = fonts::font_id(fonts::pt_to_px(16.0) * scale, true, false);
    let meta_font = fonts::font_id(fonts::pt_to_px(13.0) * scale, false, false);
    let natural_name = text_width(painter, caption, name_font.clone());
    let natural_meta = if caption_meta.is_empty() {
        0.0
    } else {
        text_width(painter, caption_meta, meta_font.clone())
    };
    let split = row_style_split(name_width, natural_name, natural_meta, gap, scale);
    let name = elide_to_width(painter, caption, name_font.clone(), split.name_limit);
    let name_drawn = text_width(painter, &name, name_font.clone()).min(split.name_limit);
    paint_line_text(
        painter,
        egui::Rect::from_min_size(
            egui::pos2(text_left, box_.top()),
            egui::vec2(split.name_limit.max(1.0), box_.height()),
        ),
        &name,
        name_font,
        color32(fg),
    );
    if split.meta_w > 1.0 {
        let meta = elide_to_width(painter, caption_meta, meta_font.clone(), split.meta_w);
        paint_line_text(
            painter,
            egui::Rect::from_min_size(
                egui::pos2(text_left + name_drawn + gap, box_.top()),
                egui::vec2(split.meta_w, box_.height()),
            ),
            &meta,
            meta_font,
            color32(theme.text_secondary),
        );
    }
}

fn paint_key_glyph(
    painter: &egui::Painter,
    rect: egui::Rect,
    text: &str,
    color: egui::Color32,
    _scale: f32,
) {
    if text.is_empty() || rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let mut px = (rect.width().min(rect.height()) * 0.72).max(10.0);
    let font = |size: f32| fonts::font_id(size, false, false);
    while px > 10.0 {
        let galley = painter.layout(text.to_owned(), font(px), color, rect.width());
        if galley.size().x <= rect.width() + 0.5 && galley.size().y <= rect.height() + 0.5 {
            break;
        }
        px -= 1.0;
    }
    let galley = painter.layout(text.to_owned(), font(px.max(10.0)), color, rect.width());
    let pos = egui::pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(pos, galley, color);
}

fn live_placement(target: &BoardTarget, rect: egui::Rect) -> String {
    if target.icon.is_empty() {
        return String::new();
    }
    if target.label.is_empty() {
        return "center".to_string();
    }
    let style = target.text_style.trim().to_ascii_lowercase();
    if style == "row" || style == "title" {
        return "left".to_string();
    }
    if rect.height() >= 52.0 && rect.width() >= 40.0 {
        "above".to_string()
    } else {
        "left".to_string()
    }
}

fn icon_placement_for(target: &BoardTarget, rect: egui::Rect) -> String {
    let parsed = target.icon_placement.trim();
    if parsed.is_empty() {
        return live_placement(target, rect);
    }
    if parsed == "above"
        && !target.label.is_empty()
        && (rect.height() < 52.0 || rect.width() < 40.0)
    {
        return "left".to_string();
    }
    parsed.to_string()
}

fn icon_tint_for(target: &BoardTarget, fg: Rgba, theme: &Theme) -> Rgba {
    let token = target.icon_tint.trim();
    if token.is_empty() {
        return fg;
    }
    theme.resolve_token(token, fg).unwrap_or(fg)
}

fn type_metrics(style: &str, scale: f32) -> (f32, f32, bool, bool) {
    let px = |pt: f32| fonts::pt_to_px(pt) * scale;
    match style {
        "caption" => (px(12.0), px(9.0), false, false),
        "body" => (px(18.0), px(11.0), false, false),
        "subtitle" => (px(20.0), px(11.0), true, false),
        "title" | "heading" => (px(24.0), px(12.0), true, false),
        "key" => (px(22.0), px(10.0), false, false),
        "mono" => (px(16.0), px(10.0), false, true),
        "section" => (px(13.0), px(10.0), true, false),
        _ => (px(14.0), px(10.0), true, false),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_fitted_text(
    painter: &egui::Painter,
    rect: egui::Rect,
    text: &str,
    start: f32,
    min: f32,
    color: egui::Color32,
    bold: bool,
    mono: bool,
) {
    paint_fitted_text_aligned(
        painter,
        rect,
        text,
        start,
        min,
        color,
        bold,
        mono,
        TextAlign::Center,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_fitted_text_aligned(
    painter: &egui::Painter,
    rect: egui::Rect,
    text: &str,
    start: f32,
    min: f32,
    color: egui::Color32,
    bold: bool,
    mono: bool,
    align: TextAlign,
) {
    if text.is_empty() || rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let font_id = |size: f32| fonts::font_id(size, bold, mono);
    let px = fit_font_px(start, min, text, rect.width(), rect.height(), |size| {
        let galley = painter.layout(text.to_owned(), font_id(size), color, rect.width());
        (galley.size().x, galley.size().y)
    });
    let galley = painter.layout(text.to_owned(), font_id(px), color, rect.width());
    let x = match align {
        TextAlign::Left => rect.left(),
        TextAlign::Center => rect.center().x - galley.size().x * 0.5,
        TextAlign::Right => rect.right() - galley.size().x,
    };
    let pos = egui::pos2(x, rect.center().y - galley.size().y * 0.5);
    painter.galley(pos, galley, color);
}

/// Shrink `start` until wrapped text fits in the box, matching Qt `fitFontPx`.
pub(crate) fn fit_font_px(
    start: f32,
    min: f32,
    _text: &str,
    width: f32,
    height: f32,
    mut measure: impl FnMut(f32) -> (f32, f32),
) -> f32 {
    let min = min.max(1.0);
    let mut lo = min;
    let mut hi = start.max(min);
    let fits = |size: f32, measure: &mut dyn FnMut(f32) -> (f32, f32)| {
        let (w, h) = measure(size);
        w <= width + 0.5 && h <= height + 0.5
    };
    if fits(hi, &mut measure) {
        return hi;
    }
    for _ in 0..12 {
        let mid = (lo + hi) * 0.5;
        if fits(mid, &mut measure) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo.max(min)
}

#[allow(clippy::too_many_arguments)]
fn paint_toggle(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    rect: egui::Rect,
    target: &BoardTarget,
    label: &str,
    fg: Rgba,
    theme: &Theme,
    canvas: Rgba,
    on: bool,
    scale: f32,
) {
    let pad = 10.0 * scale;
    let gap = 8.0 * scale;
    let mut h = (rect.height() * 0.42).clamp(14.0 * scale, 22.0 * scale);
    if rect.height() < h + 8.0 * scale {
        h = (rect.height() - 8.0 * scale).max(8.0 * scale);
    }
    let mut w = h * 1.8;
    let max_track = (rect.width() - pad * 2.0 - gap).max(0.0);
    if w > max_track {
        w = max_track;
        h = w / 1.8;
    }
    let track = egui::Rect::from_min_size(
        egui::pos2(rect.right() - pad - w, rect.center().y - h * 0.5),
        egui::vec2(w, h),
    );
    let seed = if canvas.a == 0 { theme.bg_main } else { canvas };
    let mut fill = if on { theme.accent } else { mix_tone(seed, 80) };
    if fill.a == 0 {
        fill = mix_tone(seed, 80);
    }
    painter.rect_filled(track, h * 0.5, color32(fill));
    let d = (h - 6.0 * scale).max(8.0 * scale);
    let x = if on {
        track.right() - d - 3.0 * scale
    } else {
        track.left() + 3.0 * scale
    };
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(x, track.center().y - d * 0.5), egui::vec2(d, d)),
        d * 0.5,
        color32(contrast_on(fill)),
    );
    let text = egui::Rect::from_min_max(
        egui::pos2(rect.left() + pad, rect.top()),
        egui::pos2((track.left() - gap).max(rect.left() + pad), rect.bottom()),
    );
    if text.width() <= 2.0 {
        return;
    }
    if !target.icon.is_empty() {
        paint_chip_content(
            ctx, painter, icons, target, text, label, fg, theme, scale, false,
        );
    } else if !label.is_empty() {
        paint_fitted_text_aligned(
            painter,
            text,
            label,
            fonts::pt_to_px(13.0) * scale,
            fonts::pt_to_px(10.0) * scale,
            color32(fg),
            true,
            false,
            TextAlign::Right,
        );
    }
}

fn paint_choice_radio(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    on: bool,
    scale: f32,
) {
    let d = (rect.width().min(rect.height()) * 0.28).clamp(12.0 * scale, 22.0 * scale);
    if rect.width() < d + 16.0 * scale {
        return;
    }
    let outer = egui::Rect::from_center_size(
        egui::pos2(rect.right() - d * 0.5 - 10.0 * scale, rect.center().y),
        egui::vec2(d, d),
    );
    let ring = if on {
        theme.accent
    } else {
        theme.text_secondary
    };
    painter.circle_stroke(
        outer.center(),
        d * 0.5,
        egui::Stroke::new(1.6 * scale, color32(ring)),
    );
    if on {
        painter.circle_filled(outer.center(), d * 0.22, color32(ring));
    }
}

fn paint_lock_radio(painter: &egui::Painter, rect: egui::Rect, color: Rgba, scale: f32) {
    let d = (rect.width().min(rect.height()) * 0.22).clamp(8.0 * scale, 16.0 * scale);
    let center = egui::pos2(
        rect.right() - d * 0.5 - 3.5 * scale,
        rect.top() + d * 0.5 + 3.5 * scale,
    );
    painter.circle_stroke(
        center,
        d * 0.5,
        egui::Stroke::new(1.3 * scale, color32(color)),
    );
    painter.circle_filled(center, d * 0.22, color32(color));
}

#[allow(clippy::too_many_arguments)]
fn paint_swatch(
    painter: &egui::Painter,
    rect: egui::Rect,
    target: &BoardTarget,
    theme: &Theme,
    canvas: Rgba,
    hovered: bool,
    on: bool,
    progress: f32,
    rounded: bool,
    scale: f32,
    chrome: &ProgressChrome,
) {
    let fill = theme
        .resolve_token(&target.background, canvas)
        .unwrap_or(theme.accent);
    if fill.a == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let ink = contrast_on(fill);
    let (well, rad) = if rounded {
        let pad = (rect.width().min(rect.height()) * 0.06).clamp(1.5 * scale, 5.0 * scale);
        let well = rect.shrink(pad);
        let rad = (well.width().min(well.height()) * 0.28).clamp(3.0 * scale, 10.0 * scale);
        (well, rad)
    } else {
        let pad = (rect.width().min(rect.height()) * 0.14).clamp(4.0 * scale, 16.0 * scale);
        let d = (rect.width().min(rect.height()) - 2.0 * pad).max(8.0 * scale);
        (
            egui::Rect::from_center_size(rect.center(), egui::vec2(d, d)),
            d * 0.5,
        )
    };
    if well.width() <= 0.0 || well.height() <= 0.0 {
        return;
    }
    let ring_w = if on {
        (rad * 0.35).clamp(2.0 * scale, 3.2 * scale)
    } else if hovered {
        1.5 * scale
    } else {
        1.0 * scale
    };
    let ring = if on { ink } else { mix(fill, ink, 0.22) };
    painter.rect_filled(well, rad, color32(fill));
    painter.rect_stroke(
        well,
        rad,
        egui::Stroke::new(ring_w, color32(ring)),
        egui::StrokeKind::Inside,
    );
    if progress > 0.0 && target.interactive {
        paint_progress(
            painter,
            well.expand(3.0 * scale),
            f64::from(progress),
            target,
            theme,
            canvas,
            fill,
            ink,
            chrome,
            scale,
            1.0,
        );
    }
    if !target.caption.is_empty() {
        paint_fitted_text(
            painter,
            well.shrink(4.0 * scale),
            &target.caption,
            fonts::pt_to_px(11.0) * scale,
            fonts::pt_to_px(8.0) * scale,
            color32(ink),
            true,
            false,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_tab(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    rect: egui::Rect,
    target: &BoardTarget,
    caption: &str,
    theme: &Theme,
    canvas: Rgba,
    hovered: bool,
    selected: bool,
    progress: f32,
    scale: f32,
) {
    let fill = theme.resolve_fill(&target.background, canvas, hovered && !selected, selected);
    if selected || hovered {
        let mut painted = fill;
        if !selected {
            painted.a = painted.a.clamp(24, 80);
        }
        let pill = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 4.0 * scale, rect.top() + 4.0 * scale),
            egui::pos2(rect.right() - 4.0 * scale, rect.bottom() - 6.0 * scale),
        );
        fill_rounded(
            painter,
            pill,
            corner_points(target.radius.as_ref(), rect, scale),
            color32(painted),
        );
    }
    let fg = if selected {
        theme.readable_foreground(fill, &target.foreground, canvas)
    } else {
        theme.text_secondary
    };
    let content = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 8.0 * scale, rect.top() + 4.0 * scale),
        egui::pos2(rect.right() - 8.0 * scale, rect.bottom() - 12.0 * scale),
    );
    if !target.icon.is_empty() {
        paint_chip_content(
            ctx, painter, icons, target, content, caption, fg, theme, scale, false,
        );
    } else {
        paint_fitted_text(
            painter,
            content,
            caption,
            fonts::pt_to_px(14.0) * scale,
            fonts::pt_to_px(11.0) * scale,
            color32(fg),
            selected,
            false,
        );
    }
    let bar_t = if selected { 1.0 } else { progress };
    if bar_t > 0.01 {
        let max_w = (rect.width() - 36.0 * scale).max(24.0 * scale);
        let bar_w = max_w * bar_t;
        let bar = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.bottom() - 7.0 * scale),
            egui::vec2(bar_w, if selected { 3.0 * scale } else { 2.0 * scale }),
        );
        painter.rect_filled(bar, 1.5 * scale, color32(theme.accent));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_slider(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    label: &str,
    progress: f32,
    chrome: &ProgressChrome,
    target: &BoardTarget,
    canvas: Rgba,
    scale: f32,
) {
    let channel = target.caption.trim().to_ascii_lowercase();
    if channel == "volume" {
        paint_volume_slider(
            painter, rect, theme, label, progress, chrome, target, canvas, scale,
        );
        return;
    }
    let geom = slider_visual(rect, false, scale);
    let preview = crate::theme::parse_css_color(&target.progress_color)
        .or_else(|| crate::theme::parse_css_color(&target.background))
        .unwrap_or(theme.accent);
    let (t, value_text) = slider_channel_value(&channel, label, preview);
    paint_slider_channel(painter, geom.track, &channel, preview, scale);
    painter.rect_stroke(
        geom.track.shrink(0.5 * scale),
        geom.track.height() * 0.5,
        egui::Stroke::new(
            1.1 * scale,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70),
        ),
        egui::StrokeKind::Inside,
    );
    let name = if target.label.is_empty() {
        slider_channel_name(&channel)
    } else {
        target.label.clone()
    };
    paint_line_text(
        painter,
        geom.header,
        &name,
        fonts::font_id(fonts::pt_to_px(10.0) * scale, true, false),
        color32(theme.text),
    );
    let value_galley = painter.layout_no_wrap(
        value_text.clone(),
        fonts::font_id(fonts::pt_to_px(10.0) * scale, false, false),
        color32(theme.text_secondary),
    );
    painter.galley(
        egui::pos2(
            geom.header.right() - value_galley.size().x,
            geom.header.center().y - value_galley.size().y * 0.5,
        ),
        value_galley,
        color32(theme.text_secondary),
    );
    let thumb_x = geom.value_left + (geom.value_right - geom.value_left) * t;
    let thumb = egui::pos2(thumb_x, geom.track_cy);
    let ring_r = geom.ring_diameter * 0.5;
    painter.circle_filled(thumb, ring_r, color32(theme.bg_main));
    painter.circle_stroke(
        thumb,
        ring_r,
        egui::Stroke::new(2.0 * scale, egui::Color32::WHITE),
    );
    painter.circle_stroke(
        thumb,
        (ring_r - 1.5 * scale).max(1.0),
        egui::Stroke::new(
            1.0 * scale,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        ),
    );
    if progress > 0.01 {
        let ring =
            egui::Rect::from_center_size(thumb, egui::vec2(geom.ring_diameter, geom.ring_diameter))
                .expand(3.0 * scale);
        paint_progress(
            painter,
            ring,
            f64::from(progress),
            target,
            theme,
            canvas,
            theme.bg_main,
            theme.text,
            chrome,
            scale,
            1.0,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SliderVisual {
    pub header: egui::Rect,
    pub track: egui::Rect,
    pub value_left: f32,
    pub value_right: f32,
    pub track_cy: f32,
    pub ring_diameter: f32,
}

/// Header, 40 px track, and 40/52 px thumb. Matches Qt `SliderTrack::visual`.
pub(crate) fn slider_visual(cell: egui::Rect, scrubbing: bool, scale: f32) -> SliderVisual {
    let header_h = (cell.height() * 0.30).clamp(16.0 * scale, 22.0 * scale);
    let header = egui::Rect::from_min_size(
        egui::pos2(cell.left() + 8.0 * scale, cell.top() + 2.0 * scale),
        egui::vec2((cell.width() - 16.0 * scale).max(1.0), header_h),
    );
    let track_h = 40.0 * scale;
    let ring_diameter = if scrubbing {
        52.0 * scale
    } else {
        40.0 * scale
    };
    let inset = ring_diameter * 0.5;
    let band_top = header.bottom();
    let band_h = (track_h + 10.0 * scale).max(cell.bottom() - band_top);
    let track_cy = band_top + band_h * 0.5;
    let track = egui::Rect::from_min_size(
        egui::pos2(cell.left() + 6.0 * scale, track_cy - track_h * 0.5),
        egui::vec2((cell.width() - 12.0 * scale).max(8.0 * scale), track_h),
    );
    let mut value_left = track.left() + inset;
    let mut value_right = track.right() - inset;
    if value_right <= value_left + 1.0 {
        let mid = track.center().x;
        value_left = mid - 1.0;
        value_right = mid + 1.0;
    }
    SliderVisual {
        header,
        track,
        value_left,
        value_right,
        track_cy,
        ring_diameter,
    }
}

fn slider_channel_name(channel: &str) -> String {
    match channel {
        "h" | "hue" => "Hue".to_string(),
        "s" | "sat" => "Saturation".to_string(),
        "l" | "light" | "lightness" => "Lightness".to_string(),
        "a" | "alpha" | "opacity" => "Opacity".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "Value".to_string(),
    }
}

fn slider_channel_value(channel: &str, label: &str, preview: Rgba) -> (f32, String) {
    let parsed = label
        .trim()
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()
        .map(|n| (n / 100.0).clamp(0.0, 1.0));
    match channel {
        "h" | "hue" => {
            let (h, _, _, _) = crate::theme::rgb_to_hsv(preview);
            let t = parsed.unwrap_or(h as f32 / 359.0);
            (
                (t).clamp(0.0, 1.0),
                format!("{}", (t * 359.0).round() as i32),
            )
        }
        "a" | "alpha" | "opacity" => {
            let t = parsed.unwrap_or(f32::from(preview.a) / 255.0);
            (
                t.clamp(0.0, 1.0),
                format!("{}%", (t * 100.0).round() as i32),
            )
        }
        _ => {
            let t = parsed.unwrap_or(0.0);
            let text = if label.trim().is_empty() {
                format!("{}%", (t * 100.0).round() as i32)
            } else if label.contains('%') {
                label.to_string()
            } else {
                format!("{}%", label.trim())
            };
            (t, text)
        }
    }
}

fn paint_slider_channel(
    painter: &egui::Painter,
    track: egui::Rect,
    channel: &str,
    preview: Rgba,
    scale: f32,
) {
    let radius = track.height() * 0.5;
    if matches!(channel, "a" | "alpha" | "opacity") {
        paint_checker(painter, track, 6.0 * scale);
    }
    let steps = 24;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let color = slider_channel_color(channel, preview, (t0 + t1) * 0.5);
        let slice = egui::Rect::from_min_max(
            egui::pos2(track.left() + track.width() * t0, track.top()),
            egui::pos2(track.left() + track.width() * t1, track.bottom()),
        );
        painter.rect_filled(slice, 0.0, color32(color));
    }
    painter.rect_stroke(
        track,
        radius,
        egui::Stroke::new(0.0, egui::Color32::TRANSPARENT),
        egui::StrokeKind::Inside,
    );
}

fn slider_channel_color(channel: &str, preview: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    match channel {
        "h" | "hue" => {
            let (r, g, b) = hsv_rgb((t * 359.0).round() as i32, 255, 255);
            Rgba::rgb(r, g, b)
        }
        "a" | "alpha" | "opacity" => preview.with_alpha((t * 255.0).round() as u8),
        _ => {
            let mut fill = preview;
            fill.a = ((t * 255.0).round() as u8).max(24);
            fill
        }
    }
}

fn hsv_rgb(h: i32, s: i32, v: i32) -> (u8, u8, u8) {
    let color = crate::theme::hsv_to_rgb(h, s as u8, v as u8, 255);
    (color.r, color.g, color.b)
}

#[allow(clippy::too_many_arguments)]
fn paint_volume_slider(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    label: &str,
    progress: f32,
    chrome: &ProgressChrome,
    target: &BoardTarget,
    canvas: Rgba,
    scale: f32,
) {
    let t = label
        .trim()
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()
        .map(|n| (n / 100.0).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let track_h = (rect.height() * 0.42).clamp(10.0 * scale, 22.0 * scale);
    let track = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(rect.width() - 12.0 * scale, track_h),
    );
    painter.rect_filled(track, track_h * 0.5, color32(theme.bg_main));
    let inset = track_h * 0.5;
    let value_left = track.left() + inset;
    let value_right = track.right() - inset;
    let fill_right = value_left + (value_right - value_left) * t + track_h * 0.075;
    let mut filled = track;
    filled.set_right(fill_right.clamp(track.left() + track_h * 0.5, track.right()));
    painter.rect_filled(filled, track_h * 0.5, color32(theme.accent));
    painter.rect_stroke(
        track.shrink(0.5 * scale),
        track_h * 0.5,
        egui::Stroke::new(
            1.1 * scale,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70),
        ),
        egui::StrokeKind::Inside,
    );
    let thumb_x = value_left + (value_right - value_left) * t;
    let thumb = egui::pos2(thumb_x, track.center().y);
    painter.circle_filled(thumb, track_h * 0.5, color32(theme.bg_main));
    painter.circle_stroke(
        thumb,
        track_h * 0.5,
        egui::Stroke::new(2.0 * scale, egui::Color32::WHITE),
    );
    painter.circle_stroke(
        thumb,
        (track_h * 0.5 - 1.5 * scale).max(1.0),
        egui::Stroke::new(
            1.0 * scale,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        ),
    );
    if progress > 0.01 {
        let ring =
            egui::Rect::from_center_size(thumb, egui::vec2(track_h, track_h)).expand(3.0 * scale);
        paint_progress(
            painter,
            ring,
            f64::from(progress),
            target,
            theme,
            canvas,
            theme.bg_main,
            theme.text,
            chrome,
            scale,
            1.0,
        );
    }
}

fn paint_scrollbar(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    caption: &str,
    scale: f32,
) {
    let parts: Vec<i32> = caption
        .split(',')
        .filter_map(|part| part.trim().parse().ok())
        .collect();
    let (offset, visible, total) = if parts.len() >= 3 {
        (parts[0], parts[1], parts[2])
    } else {
        (0, 1, 1)
    };
    let t = if total <= visible {
        0.0
    } else {
        (offset as f32 / (total - visible) as f32).clamp(0.0, 1.0)
    };
    let w = (rect.width() * 0.42).clamp(10.0 * scale, 28.0 * scale);
    let inset = (rect.height() * 0.04).clamp(6.0 * scale, 12.0 * scale);
    let track = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(w, (rect.height() - inset * 2.0).max(w)),
    );
    let frac = if total <= 0 || visible <= 0 {
        1.0
    } else {
        (visible as f32 / total as f32).clamp(0.0, 1.0)
    };
    let thumb_h = (track.height() * frac).clamp((w * 1.8).max(28.0 * scale), track.height());
    let thumb = egui::Rect::from_min_size(
        egui::pos2(track.left(), track.top() + (track.height() - thumb_h) * t),
        egui::vec2(track.width(), thumb_h),
    );
    let well = theme.bg_main;
    let mut fill = theme.accent;
    if total <= visible {
        fill = mix(well, fill, 0.35);
    }
    painter.rect_filled(track, w * 0.5, color32(well));
    painter.rect_filled(thumb, w * 0.5, color32(fill));
    painter.rect_stroke(
        track.shrink(0.5 * scale),
        w * 0.5,
        egui::Stroke::new(
            1.1 * scale,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70),
        ),
        egui::StrokeKind::Inside,
    );
}

fn control_mark(rect: egui::Rect) -> f32 {
    (rect.width() * 0.22)
        .min(rect.height() * 0.85)
        .clamp(28.0, 56.0)
}

fn color32(color: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// Draw a page into `viewport`, scaled to fit, with the same surfaces and chips as the live board.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_preview(
    ctx: &egui::Context,
    painter: &egui::Painter,
    viewport: egui::Rect,
    page: &PageDocument,
    shown: &[i32],
    screen: BoardScreen,
    theme: &Theme,
    icons: &mut Icons,
) {
    if viewport.width() <= 0.0
        || viewport.height() <= 0.0
        || screen.width <= 0.0
        || screen.height <= 0.0
    {
        return;
    }
    let layout = layout_scene(page, screen, shown, &|_| false, false);
    let scale = ((viewport.width() as f64 / screen.width)
        .min(viewport.height() as f64 / screen.height)) as f32;
    let fitted = egui::vec2(screen.width as f32 * scale, screen.height as f32 * scale);
    let origin = egui::pos2(
        viewport.min.x + (viewport.width() - fitted.x) * 0.5,
        viewport.min.y + (viewport.height() - fitted.y) * 0.5,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(origin, fitted),
        0.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );
    for page_id in page_paint_order(&layout) {
        let canvas = page_canvas(&layout, &page_id, theme);
        for shell in [false, true] {
            for surface in layout
                .surfaces
                .iter()
                .filter(|s| s.page_id == page_id && s.shell == shell)
            {
                paint_surface(
                    painter,
                    origin,
                    surface,
                    theme,
                    canvas,
                    scale,
                    1.0,
                    FrostPaint::none(),
                );
            }
            for pass_zones in [false, true] {
                for target in layout.targets.iter().filter(|t| {
                    t.page_id == page_id && t.shell == shell && t.grid_id.is_empty() == pass_zones
                }) {
                    paint_preview_target(ctx, painter, origin, target, scale, theme, canvas, icons);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_preview_target(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    target: &BoardTarget,
    scale: f32,
    theme: &Theme,
    canvas: Rgba,
    icons: &mut Icons,
) {
    paint_target(
        ctx,
        painter,
        origin,
        target,
        scale,
        0.0,
        false,
        false,
        1.0,
        &target.label,
        theme,
        canvas,
        false,
        false,
        &ProgressChrome::preview(),
        icons,
        FrostPaint::none(),
        -1,
        0.0,
    );
}

struct ProgressChrome {
    hover_weight: f32,
    hover_custom: bool,
    flash_custom: bool,
    flash_opacity: i32,
    progress_color: String,
    fill_color: String,
    hover_color: String,
    flash_color: String,
    default_style: ProgressStyle,
}

impl ProgressChrome {
    fn from_session(session: &Session) -> Self {
        Self {
            hover_weight: session.hover_border_weight(),
            hover_custom: session.hover_custom(),
            flash_custom: session.flash_custom(),
            flash_opacity: session.flash_foreground_opacity(),
            progress_color: session.color_token("progressColor", "#99FF473D"),
            fill_color: session.color_token("progressFillColor", "#99FF473D"),
            hover_color: session.color_token("hoverColor", "#99FF473D"),
            flash_color: session.color_token("flashColor", "#FFFFFF"),
            default_style: session.progress_style(),
        }
    }

    fn preview() -> Self {
        Self {
            hover_weight: 0.0,
            hover_custom: false,
            flash_custom: false,
            flash_opacity: 60,
            progress_color: "#99FF473D".to_string(),
            fill_color: "#99FF473D".to_string(),
            hover_color: "#99FF473D".to_string(),
            flash_color: "#FFFFFF".to_string(),
            default_style: ProgressStyle::default(),
        }
    }
}

fn fade_color(color: Rgba, opacity: f32) -> Rgba {
    if opacity >= 0.999 {
        return color;
    }
    let alpha = (f32::from(color.a) * opacity.clamp(0.0, 1.0)).round() as u8;
    color.with_alpha(alpha)
}

fn hover_border_color(chrome: &ProgressChrome, theme: &Theme, canvas: Rgba) -> Rgba {
    let token = if chrome.hover_custom {
        chrome.hover_color.as_str()
    } else {
        chrome.progress_color.as_str()
    };
    theme.resolve_token(token, canvas).unwrap_or(theme.progress)
}

fn flash_color(chrome: &ProgressChrome, theme: &Theme, canvas: Rgba, foreground: Rgba) -> Rgba {
    if chrome.flash_custom {
        return theme
            .resolve_token(&chrome.flash_color, canvas)
            .unwrap_or(Rgba::rgb(255, 255, 255));
    }
    let alpha = ((255.0 * chrome.flash_opacity as f32) / 100.0)
        .round()
        .clamp(0.0, 255.0) as u8;
    foreground.with_alpha(alpha)
}

#[allow(clippy::too_many_arguments)]
fn paint_progress(
    painter: &egui::Painter,
    rect: egui::Rect,
    progress: f64,
    target: &BoardTarget,
    theme: &Theme,
    canvas: Rgba,
    fill: Rgba,
    fg: Rgba,
    chrome: &ProgressChrome,
    scale: f32,
    opacity: f32,
) {
    if progress <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let style = target.progress_style.unwrap_or(chrome.default_style);
    let mut progress_color = theme
        .resolve_token(&target.progress_color, canvas)
        .or_else(|| theme.resolve_token(&chrome.progress_color, canvas))
        .unwrap_or(theme.progress);
    progress_color = progress_on_fill(fill, progress_color, fg, canvas);
    progress_color = fade_color(progress_color, opacity);
    let mut fill_color = theme
        .resolve_token(&chrome.fill_color, canvas)
        .unwrap_or(progress_color);
    fill_color = progress_on_fill(fill, fill_color, fg, canvas);
    let fill_alpha = (f32::from(fill_color.a) * progress as f32 + 20.0 * progress as f32)
        .round()
        .clamp(0.0, 255.0) as u8;
    fill_color = fade_color(fill_color.with_alpha(fill_alpha), opacity);
    if style.fill {
        let slice = progress_fill_slice(
            BoardRect {
                x: f64::from(rect.left()),
                y: f64::from(rect.top()),
                w: f64::from(rect.width()),
                h: f64::from(rect.height()),
            },
            progress,
            style.fill_dir,
        );
        let fill_rect = egui::Rect::from_min_size(
            egui::pos2(slice.x as f32, slice.y as f32),
            egui::vec2(slice.w as f32, slice.h as f32),
        )
        .intersect(rect);
        if fill_rect.width() > 0.0 && fill_rect.height() > 0.0 {
            let corners = corner_points(target.radius.as_ref(), rect, scale);
            let filled = progress_fill_polygon(rect, corners, progress, style.fill_dir);
            fill_polygon(painter, &filled, color32(fill_color));
        }
    }
    let ring = radial_ring_geom(BoardRect {
        x: f64::from(rect.left()),
        y: f64::from(rect.top()),
        w: f64::from(rect.width()),
        h: f64::from(rect.height()),
    });
    if style.pie {
        paint_pie(painter, rect, &ring, progress, progress_color);
    }
    if style.radial {
        let track_a = ((f32::from(progress_color.a) * 80.0) / 255.0).round() as u8;
        let track = progress_color.with_alpha(track_a);
        let center = rect.center();
        let radius = (ring.arc.w as f32) * 0.5;
        painter.circle_stroke(
            center,
            radius,
            egui::Stroke::new(ring.stroke as f32 * scale, color32(track)),
        );
        paint_arc(
            painter,
            center,
            radius,
            progress,
            egui::Stroke::new(ring.stroke as f32 * scale, color32(progress_color)),
        );
    }
}

fn paint_pie(
    painter: &egui::Painter,
    clip: egui::Rect,
    ring: &gazer_core::page::RadialRing,
    progress: f64,
    color: Rgba,
) {
    let painter = painter.with_clip_rect(clip);
    let center = egui::pos2(
        (ring.disk.x + ring.disk.w * 0.5) as f32,
        (ring.disk.y + ring.disk.h * 0.5) as f32,
    );
    let radius = (ring.disk.w as f32) * 0.5;
    let steps = 32;
    let mut points = vec![center];
    let start = -std::f32::consts::FRAC_PI_2;
    let sweep = -std::f32::consts::TAU * progress as f32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start + sweep * t;
        points.push(center + egui::vec2(angle.cos(), angle.sin()) * radius);
    }
    painter.add(egui::Shape::convex_polygon(
        points,
        color32(color),
        egui::Stroke::NONE,
    ));
}

fn paint_arc(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    progress: f64,
    stroke: egui::Stroke,
) {
    let steps = 32;
    let start = -std::f32::consts::FRAC_PI_2;
    let sweep = -std::f32::consts::TAU * progress as f32;
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start + sweep * t;
        points.push(center + egui::vec2(angle.cos(), angle.sin()) * radius);
    }
    painter.add(egui::Shape::line(points, stroke));
}

fn copy_bubble_rect(phrase: egui::Rect, screen: egui::Rect) -> egui::Rect {
    let r = 28.0;
    let mut mid_x = phrase.center().x;
    let min_x = screen.left() + 8.0 + r;
    let max_x = screen.right() - 8.0 - r;
    if min_x <= max_x {
        mid_x = mid_x.clamp(min_x, max_x);
    }
    let mut cy = phrase.top() - r;
    let min_y = screen.top() + 8.0 + r;
    let max_y = screen.bottom() - 8.0 - r;
    if min_y <= max_y {
        cy = cy.clamp(min_y, max_y);
    }
    egui::Rect::from_center_size(egui::pos2(mid_x, cy), egui::vec2(r * 2.0, r * 2.0))
}

fn utf16_slice(text: &str, start: i32, end: i32) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = start.max(0) as usize;
    let end = (end.max(0) as usize).min(units.len()).max(start);
    String::from_utf16_lossy(&units[start..end])
}

#[allow(clippy::too_many_arguments)]
fn paint_compose_chrome(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    origin: egui::Pos2,
    viewport: egui::Rect,
    layout: &BoardLayout,
    phrase: &Phrase,
    lints: &[(i32, i32)],
    theme: &Theme,
    advances: &[f32],
    line_height: f32,
    caret_on: bool,
    copy: CopyBubbleView,
    grow_start: i32,
    grow_end: i32,
    grow_scale: f32,
) {
    let Some(target) = layout.targets.iter().find(|target| phrase_display(target)) else {
        return;
    };
    let rect = chip_rect(origin, target);
    let fallback = crate::phrase::uniform_advances(&phrase.text, 10.0);
    let advances = if advances.len() == phrase.text.encode_utf16().count() {
        advances
    } else {
        fallback.as_slice()
    };
    let line_height = line_height.max(1.0);
    let raw = gazer_core::layout_phrase(
        &phrase.text,
        advances,
        (rect.width() - gazer_core::PHRASE_PAD_X * 2.0).max(1.0),
        line_height,
    );
    let block = gazer_core::phrase_block_height(&raw, line_height);
    let frame = gazer_core::phrase_text_frame(
        rect.left(),
        rect.top(),
        rect.width(),
        rect.height(),
        !target.caption.is_empty(),
        line_height,
        block,
    );
    let lines = gazer_core::layout_phrase_in_frame(&phrase.text, advances, &frame, line_height);
    let text_origin = egui::pos2(frame.text.x, frame.text.y);
    let font = fonts::font_id(fonts::pt_to_px(gazer_core::PHRASE_FONT_PT), false, false);
    let ink = theme.text;
    if phrase.sel_end > phrase.sel_start && phrase.sel_start >= 0 {
        for line in &lines {
            let a = phrase.sel_start.max(line.start);
            let b = phrase.sel_end.min(line.end);
            if a >= b {
                continue;
            }
            let x1 = line
                .cursor_x
                .get((a - line.start) as usize)
                .copied()
                .unwrap_or(0.0);
            let x2 = line
                .cursor_x
                .get((b - line.start) as usize)
                .copied()
                .unwrap_or(x1);
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(text_origin.x + x1, text_origin.y + line.y),
                    egui::pos2(
                        text_origin.x + x2.max(x1 + 2.0),
                        text_origin.y + line.y + line.height,
                    ),
                ),
                2.0,
                color32(theme.accent).linear_multiply(0.35),
            );
        }
    }
    for line in &lines {
        let slice = utf16_slice(&phrase.text, line.start, line.end);
        if slice.is_empty() {
            continue;
        }
        painter.text(
            egui::pos2(text_origin.x, text_origin.y + line.y),
            egui::Align2::LEFT_TOP,
            slice,
            font.clone(),
            color32(ink),
        );
    }
    if grow_end > grow_start && grow_scale > 1.001 {
        let grown = utf16_slice(&phrase.text, grow_start, grow_end);
        if !grown.is_empty() {
            let (gx, gy, _) = gazer_core::caret_xy(&lines, grow_start);
            let size = fonts::pt_to_px(gazer_core::PHRASE_FONT_PT) * grow_scale;
            painter.text(
                egui::pos2(text_origin.x + gx, text_origin.y + gy),
                egui::Align2::LEFT_TOP,
                grown,
                fonts::font_id(size, true, false),
                color32(ink),
            );
        }
    }
    if caret_on {
        let (cx, cy, ch) = gazer_core::caret_xy(&lines, phrase.caret_utf16);
        painter.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(text_origin.x + cx, text_origin.y + cy),
                egui::vec2(2.0, ch.max(10.0)),
            ),
            0.0,
            color32(ink),
        );
    }
    let proof = theme.danger;
    for (start, end) in lints {
        paint_wavy_proof(painter, &lines, text_origin, *start, *end, proof);
    }
    if let Some(caption) = frame.caption {
        if !target.caption.is_empty() {
            paint_fitted_text_aligned(
                painter,
                egui::Rect::from_min_size(
                    egui::pos2(caption.x, caption.y),
                    egui::vec2(caption.w, caption.h),
                ),
                &target.caption,
                fonts::pt_to_px(gazer_core::PHRASE_CAPTION_PT),
                fonts::pt_to_px(9.0),
                color32(theme.text_secondary),
                false,
                false,
                TextAlign::Left,
            );
        }
    }
    if copy.shown {
        paint_copy_bubble(
            ctx,
            painter,
            icons,
            copy_bubble_rect(rect, viewport),
            theme,
            copy,
        );
    }
}

fn paint_wavy_proof(
    painter: &egui::Painter,
    lines: &[gazer_core::PhraseLine],
    origin: egui::Pos2,
    start: i32,
    end: i32,
    color: Rgba,
) {
    if end <= start {
        return;
    }
    let stroke = egui::Stroke::new(1.6, color32(color));
    for line in lines {
        let from = start.max(line.start);
        let to = end.min(line.end);
        if from >= to {
            continue;
        }
        let x1 = line
            .cursor_x
            .get((from - line.start) as usize)
            .copied()
            .unwrap_or(0.0);
        let x2 = line
            .cursor_x
            .get((to - line.start) as usize)
            .copied()
            .unwrap_or(x1);
        let left = origin.x + x1.min(x2);
        let right = origin.x + x1.max(x2);
        let base = origin.y + line.y + line.height - 2.0;
        let mut points = Vec::new();
        let mut x = left;
        let mut i = 0;
        while x <= right {
            let amp = if i & 1 == 1 { 1.15 } else { -1.15 };
            points.push(egui::pos2(x, base + amp));
            x += 3.0;
            i += 1;
        }
        if points.len() >= 2 {
            painter.add(egui::Shape::line(points, stroke));
        }
    }
}

fn paint_copy_bubble(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    disc: egui::Rect,
    theme: &Theme,
    view: CopyBubbleView,
) {
    let c = disc.center();
    let r = disc.width() * 0.5;
    painter.circle_filled(
        egui::pos2(c.x, c.y + 2.0),
        r,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 80),
    );
    let fill = if view.hot {
        egui::Color32::from_rgba_unmultiplied(48, 54, 64, 242)
    } else {
        egui::Color32::from_rgba_unmultiplied(28, 32, 40, 235)
    };
    painter.circle_filled(c, r, fill);
    painter.circle_stroke(c, r, egui::Stroke::new(2.0, color32(theme.accent)));
    if view.hot && !view.ack {
        painter.circle_stroke(
            c,
            r + 8.0,
            egui::Stroke::new(
                2.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 90),
            ),
        );
        if view.progress > 0.001 {
            paint_arc(
                painter,
                c,
                r + 8.0,
                f64::from(view.progress),
                egui::Stroke::new(4.0, egui::Color32::WHITE),
            );
        }
    }
    let side = r * 1.35;
    let icon = egui::Rect::from_center_size(c, egui::vec2(side, side));
    let tint = if view.ack {
        Rgba::rgb(0x34, 0xA8, 0x53)
    } else {
        Rgba::rgba(255, 255, 255, 235)
    };
    let name = if view.ack { "check" } else { "contentCopy" };
    if !icons.paint(ctx, painter, name, icon, tint) {
        painter.text(
            c,
            egui::Align2::CENTER_CENTER,
            if view.ack { "✓" } else { "⧉" },
            egui::FontId::proportional(16.0),
            color32(tint),
        );
    }
}

fn layout_has_head_preview(layout: &BoardLayout) -> bool {
    layout
        .targets
        .iter()
        .any(|target| target.role.trim().eq_ignore_ascii_case("headpreview"))
}

#[allow(clippy::too_many_arguments)]
fn paint_head_widgets(
    ctx: &egui::Context,
    painter: &egui::Painter,
    viewport: egui::Rect,
    layout: &BoardLayout,
    session: &Session,
    pose: Option<gazer_core::Pose>,
    gaze: Option<(f64, f64)>,
    theme: &Theme,
    preview: &mut HeadPreview,
) {
    for target in &layout.targets {
        let role = target.role.trim().to_ascii_lowercase();
        let rect = chip_rect(viewport.min, target);
        if role == "headpreview" {
            paint_head_preview(
                ctx, painter, rect, target, pose, gaze, viewport, session, theme, preview,
            );
        } else if role == "curvefield" {
            paint_curve_field(painter, rect, session, pose, theme);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_head_preview(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: egui::Rect,
    target: &BoardTarget,
    pose: Option<gazer_core::Pose>,
    gaze: Option<(f64, f64)>,
    viewport: egui::Rect,
    session: &Session,
    theme: &Theme,
    preview: &mut HeadPreview,
) {
    let painter = match target.clip {
        Some(clip) => painter.with_clip_rect(clip_rect_scaled(viewport.min, clip, 1.0)),
        None => painter.clone(),
    };
    let ppp = ctx.pixels_per_point();
    let width = (rect.width() * ppp).round().max(0.0) as u32;
    let height = (rect.height() * ppp).round().max(0.0) as u32;
    let config = &session.desktop().head;
    if preview.mesh_ready() {
        if let Some(id) = preview.texture(
            ctx,
            PreviewFrame {
                pose: pose.unwrap_or_default(),
                origin: config.origin,
                origin_set: config.origin_set,
                gaze,
                desktop: (f64::from(viewport.width()), f64::from(viewport.height())),
                bg: theme.bg_main.with_alpha(255),
                width,
                height,
            },
        ) {
            painter.image(
                id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_floating_preview(
    ctx: &egui::Context,
    painter: &egui::Painter,
    viewport: egui::Rect,
    session: &Session,
    pose: Option<gazer_core::Pose>,
    gaze: Option<(f64, f64)>,
    theme: &Theme,
    preview: &mut HeadPreview,
) {
    let side = 220.0;
    let rect = egui::Rect::from_min_size(
        egui::pos2(viewport.right() - side - 16.0, viewport.top() + 16.0),
        egui::vec2(side, side),
    );
    painter.rect_filled(rect, 12.0, color32(theme.bg_main));
    let ppp = ctx.pixels_per_point();
    let width = (rect.width() * ppp).round().max(0.0) as u32;
    let height = (rect.height() * ppp).round().max(0.0) as u32;
    let config = &session.desktop().head;
    if preview.mesh_ready() {
        if let Some(id) = preview.texture(
            ctx,
            PreviewFrame {
                pose: pose.unwrap_or_default(),
                origin: config.origin,
                origin_set: config.origin_set,
                gaze,
                desktop: (f64::from(viewport.width()), f64::from(viewport.height())),
                bg: theme.bg_main.with_alpha(255),
                width,
                height,
            },
        ) {
            painter.image(
                id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
    }
}

fn open_log_folder() -> String {
    let dir = crate::paths::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    if open_folder(&dir) {
        "Log folder".to_string()
    } else {
        "Could not open the log folder".to_string()
    }
}

fn open_folder(path: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .is_ok()
    }
}

fn paint_curve_field(
    painter: &egui::Painter,
    rect: egui::Rect,
    session: &Session,
    pose: Option<gazer_core::Pose>,
    theme: &Theme,
) {
    painter.rect_filled(rect, 12.0, color32(theme.bg_main));
    let view = gazer_core::curve_view(session.settings_doc(), session.head_point_index());
    let points = if view.points.len() < 2 {
        gazer_core::default_head_pose_points()
    } else {
        view.points.clone()
    };
    let (px, py, pw, ph) = gazer_core::curve_plot_rect(
        f64::from(rect.left()),
        f64::from(rect.top()),
        f64::from(rect.width()),
        f64::from(rect.height()),
    );
    let plot = egui::Rect::from_min_size(
        egui::pos2(px as f32, py as f32),
        egui::vec2(pw as f32, ph as f32),
    );
    let (in_min, in_max, out_min, out_max) = gazer_core::curve_bounds(&points);
    let plot_bg = mix(theme.bg_main, theme.border, 0.22);
    painter.rect_filled(plot, 8.0, color32(plot_bg));
    painter.rect_stroke(
        plot,
        8.0,
        egui::Stroke::new(1.0, color32(theme.border)),
        egui::StrokeKind::Inside,
    );
    let grid = theme.border.with_alpha(70);
    for i in 1..4 {
        let u = i as f32 / 4.0;
        dashed_line(
            painter,
            egui::pos2(plot.left() + plot.width() * u, plot.top() + 4.0),
            egui::pos2(plot.left() + plot.width() * u, plot.bottom() - 4.0),
            color32(grid),
        );
        dashed_line(
            painter,
            egui::pos2(plot.left() + 4.0, plot.top() + plot.height() * u),
            egui::pos2(plot.right() - 4.0, plot.top() + plot.height() * u),
            color32(grid),
        );
    }
    let to_plot = |input: f64, output: f64| {
        let u = ((input - in_min) / (in_max - in_min).max(1e-9)) as f32;
        let v = ((output - out_min) / (out_max - out_min).max(1e-9)) as f32;
        egui::pos2(
            plot.left() + u * plot.width(),
            plot.bottom() - v * plot.height(),
        )
    };
    let origin = to_plot(0.0, 0.0);
    if plot.contains(origin) {
        let dash = theme.border;
        dashed_line(
            painter,
            egui::pos2(plot.left(), origin.y),
            egui::pos2(plot.right(), origin.y),
            color32(dash),
        );
        dashed_line(
            painter,
            egui::pos2(origin.x, plot.top()),
            egui::pos2(origin.x, plot.bottom()),
            color32(dash),
        );
    }
    if points.len() >= 2 {
        let line: Vec<_> = points
            .iter()
            .map(|(input, output)| to_plot(*input, *output))
            .collect();
        painter.add(egui::Shape::line(
            line,
            egui::Stroke::new(2.4, color32(theme.accent)),
        ));
    }
    if plot.contains(origin) {
        let d = 6.0;
        let diamond = vec![
            egui::pos2(origin.x, origin.y - d),
            egui::pos2(origin.x + d, origin.y),
            egui::pos2(origin.x, origin.y + d),
            egui::pos2(origin.x - d, origin.y),
        ];
        painter.add(egui::Shape::closed_line(
            diamond,
            egui::Stroke::new(1.5, color32(theme.text)),
        ));
    }
    for (index, (input, output)) in points.iter().enumerate() {
        let pt = to_plot(*input, *output);
        let selected = view.selected >= 0 && index == view.selected as usize;
        if selected {
            painter.circle_filled(pt, 11.0, color32(theme.accent.with_alpha(70)));
        }
        painter.circle_filled(
            pt,
            if selected { 6.5 } else { 4.5 },
            color32(if selected { theme.accent } else { plot_bg }),
        );
        painter.circle_stroke(
            pt,
            if selected { 6.5 } else { 4.5 },
            egui::Stroke::new(
                if selected { 2.2 } else { 1.5 },
                color32(if selected { theme.text } else { theme.accent }),
            ),
        );
    }
    let live_in = pose.map(|pose| {
        let head = &session.desktop().head;
        gazer_core::relative_axis(&pose, &head.origin, head.origin_set, &view.source)
    });
    if let Some(live_in) = live_in {
        let live_out = gazer_core::eval_curve(&points, live_in);
        let live = to_plot(live_in, live_out);
        dashed_line(
            painter,
            egui::pos2(live.x, plot.top()),
            egui::pos2(live.x, plot.bottom()),
            color32(theme.text),
        );
        dashed_line(
            painter,
            egui::pos2(plot.left(), live.y),
            egui::pos2(plot.right(), live.y),
            color32(theme.text),
        );
        painter.circle_filled(live, 4.0, color32(theme.text));
        painter.text(
            egui::pos2(rect.left() + 12.0, rect.top() + 8.0),
            egui::Align2::LEFT_TOP,
            format!("{live_in:.1}  →  {live_out:.1}"),
            egui::FontId::proportional(11.0),
            color32(theme.text),
        );
    }
    let muted = color32(theme.text_secondary);
    let output_galley = painter.layout_no_wrap(
        "Output".to_string(),
        egui::FontId::proportional(11.0),
        muted,
    );
    let output_pos = egui::pos2(rect.left() + 8.0, plot.center().y);
    painter.add(
        egui::epaint::TextShape::new(output_pos, output_galley, muted)
            .with_angle(-std::f32::consts::FRAC_PI_2),
    );
    painter.text(
        egui::pos2(plot.center().x, rect.bottom() - 13.0),
        egui::Align2::CENTER_CENTER,
        "Input",
        egui::FontId::proportional(11.0),
        muted,
    );
}

fn dashed_line(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2, color: egui::Color32) {
    let delta = to - from;
    let length = delta.length().max(1.0);
    let dir = delta / length;
    let dash = 5.0;
    let gap = 4.0;
    let mut walked = 0.0;
    while walked < length {
        let start = from + dir * walked;
        let end = from + dir * (walked + dash).min(length);
        painter.line_segment([start, end], egui::Stroke::new(1.0, color));
        walked += dash + gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_dwell_step_is_shorter() {
        let mut gaze = DwellStateMachine::default();
        gaze.set_scan_grace_ms(0);
        gaze.set_dwell_sequence(&[800, 200]);
        gaze.on_gaze_sample(0, true, "a");
        assert!(gaze.on_gaze_sample(800, true, "a").activated);
        let mid = gaze.on_gaze_sample(800, true, "a");
        assert!(!mid.activated);
        assert!(mid.progress >= 0.0);
        assert!(gaze.on_gaze_sample(1000, true, "a").activated);
    }

    #[test]
    fn suspend_keeps_exempt_chips_and_blocks_the_rest() {
        let page = gazer_core::page::load_page_file(&crate::paths::layout_file("main")).unwrap();
        let layout = layout_scene(
            &page,
            BoardScreen::new(1920.0, 1080.0),
            &page.show_layers,
            &|_| false,
            true,
        );
        let show = layout
            .targets
            .iter()
            .find(|target| target.id == "show")
            .unwrap();
        assert!(show.suspend_exempt);
        assert!(live_target(show, true));
        let sleep = layout
            .targets
            .iter()
            .find(|target| target.id == "sleep")
            .unwrap();
        assert!(sleep.suspend_exempt);
    }

    #[test]
    fn mouse_tracker_maps_desktop_cursor_into_the_viewport() {
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 1080.0));
        let (x, y) = cursor_viewport_point(960, 540, viewport, 1920, 1080);
        assert!((x - 960.0).abs() < 0.01);
        assert!((y - 540.0).abs() < 0.01);
        let scaled = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        let (sx, sy) = cursor_viewport_point(960, 540, scaled, 1920, 1080);
        assert!((sx - 640.0).abs() < 0.01);
        assert!((sy - 360.0).abs() < 0.01);
    }

    #[test]
    fn suspend_blocks_keyboard_letters() {
        let sleep_page =
            gazer_core::page::load_page_file(&crate::paths::layout_file("main")).unwrap();
        let layout = layout_scene(
            &sleep_page,
            BoardScreen::new(1920.0, 1080.0),
            &sleep_page.show_layers,
            &|_| false,
            true,
        );
        let sleep = layout
            .targets
            .iter()
            .find(|target| target.id == "sleep")
            .unwrap();
        assert!(live_target(sleep, true));

        let keyboard =
            gazer_core::page::load_page_file(&crate::paths::layout_file("qwerty_main")).unwrap();
        let keys = layout_scene(
            &keyboard,
            BoardScreen::new(1920.0, 1080.0),
            &keyboard.show_layers,
            &|_| false,
            true,
        );
        let letter = keys
            .targets
            .iter()
            .find(|target| target.interactive || !target.suspend_exempt)
            .unwrap();
        assert!(!letter.suspend_exempt);
        assert!(!live_target(letter, true));
        assert!(!letter.interactive);
    }

    #[test]
    fn visible_when_reads_expanded_and_dwell_suspend() {
        let xml = r#"
            <Page id="when">
              <Grid id="board" rows="2" columns="2" size="400,200">
                <Button id="open" label="Open" visibleWhen="expanded"/>
                <Button id="closed" label="Closed" visibleWhen="!expanded"/>
                <Button id="paused" label="Paused" visibleWhen="dwellSuspend"/>
                <Button id="live" label="Live" visibleWhen="!dwellSuspend"/>
              </Grid>
            </Page>
        "#;
        let page = gazer_core::page::load_page_xml(xml).unwrap();
        let screen = BoardScreen::new(1920.0, 1080.0);
        let collapsed = layout_scene(&page, screen, &page.show_layers, &|key| key == "x", false);
        let ids: Vec<_> = collapsed
            .targets
            .iter()
            .map(|target| target.id.as_str())
            .collect();
        assert!(ids.contains(&"closed"));
        assert!(ids.contains(&"live"));
        assert!(!ids.contains(&"open"));
        assert!(!ids.contains(&"paused"));

        let open = layout_scene(
            &page,
            screen,
            &page.show_layers,
            &|key| key == "expanded",
            false,
        );
        let ids: Vec<_> = open
            .targets
            .iter()
            .map(|target| target.id.as_str())
            .collect();
        assert!(ids.contains(&"open"));
        assert!(!ids.contains(&"closed"));

        let paused = layout_scene(
            &page,
            screen,
            &page.show_layers,
            &|key| key == "dwellSuspend",
            false,
        );
        let ids: Vec<_> = paused
            .targets
            .iter()
            .map(|target| target.id.as_str())
            .collect();
        assert!(ids.contains(&"paused"));
        assert!(!ids.contains(&"live"));
    }

    #[test]
    fn per_corner_and_per_edge_boxes_convert() {
        let radius = gazer_core::page::PageBox {
            values: vec![900.0, 900.0, 0.0, 0.0],
        };
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 100.0));
        let corners = corner_points(Some(&radius), rect, 1.0);
        assert_eq!(corners, [100.0, 100.0, 0.0, 0.0]);
        let outline = rounded_rect_points(rect, corners);
        let top = outline
            .iter()
            .map(|point| point.y)
            .fold(f32::INFINITY, f32::min);
        assert!(top.abs() < 0.01);
        let dome = outline
            .iter()
            .any(|point| (point.x - 100.0).abs() < 1.0 && point.y < 1.0);
        assert!(dome, "true 100 px radii form a half-disc dome");
        let frost = frost_fill(Rgba::rgba(0, 0, 0, 0x99), Rgba::rgb(10, 10, 11), 15.0);
        assert_eq!(frost, Rgba::rgba(0, 0, 0, 0x99));
        assert!(frost.a < 255);
        let empty = frost_fill(Rgba::rgba(0, 0, 0, 0), Rgba::rgb(10, 10, 11), 15.0);
        assert!(empty.a < 255);
        let edges = gazer_core::page::resolved_edges(
            Some(&gazer_core::page::PageBox {
                values: vec![4.0, 1.0, 0.0, 2.0],
            }),
            1.0,
        );
        assert_eq!(edges, [4.0, 1.0, 0.0, 2.0]);
    }

    #[test]
    fn fit_to_box_shrinks_until_the_label_fits() {
        let px = fit_font_px(24.0, 10.0, "Settings", 120.0, 24.0, |size| {
            (size * 8.0, size * 1.2)
        });
        assert!(px < 24.0);
        assert!(px >= 10.0);
        assert!(px * 8.0 <= 120.5);
        let clamped = fit_font_px(24.0, 10.0, "Settings", 40.0, 16.0, |size| {
            (size * 8.0, size * 1.2)
        });
        assert_eq!(clamped, 10.0);
        let roomy = fit_font_px(18.0, 10.0, "OK", 80.0, 40.0, |size| (size * 2.0, size));
        assert_eq!(roomy, 18.0);
    }

    #[test]
    fn hide_chip_progress_clip_follows_the_true_dome() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 100.0));
        let corners = [100.0, 100.0, 0.0, 0.0];
        let full = progress_fill_polygon(rect, corners, 1.0, FillDir::Up);
        assert!(full.len() >= 8);
        for point in &full {
            assert!(point.x >= -0.01 && point.x <= 200.01);
            assert!(point.y >= -0.01 && point.y <= 100.01);
            let dx = point.x - 100.0;
            if point.y < 100.0 {
                assert!(
                    dx * dx + (point.y - 100.0) * (point.y - 100.0) <= 100.0 * 100.0 + 2.0,
                    "vertex {point:?} left the 100 px dome"
                );
            }
        }
        let half = progress_fill_polygon(rect, corners, 0.5, FillDir::Up);
        assert!(!half.is_empty());
        for point in &half {
            assert!(
                point.y >= 50.0 - 0.05,
                "fillup 0.5 should stay in the bottom half, got {point:?}"
            );
            assert!(point.x >= -0.01 && point.x <= 200.01);
            assert!(point.y <= 100.01);
        }
        let down = progress_fill_polygon(rect, corners, 0.25, FillDir::Down);
        for point in &down {
            assert!(point.y <= 25.0 + 0.05);
        }
        let left = progress_fill_polygon(rect, corners, 0.4, FillDir::Left);
        for point in &left {
            assert!(point.x >= 120.0 - 0.05);
        }
        let right = progress_fill_polygon(rect, corners, 0.4, FillDir::Right);
        for point in &right {
            assert!(point.x <= 80.0 + 0.05);
        }
    }

    #[test]
    fn frost_refresh_follows_size_radius_and_page() {
        let empty = FrostStamp {
            size: (0, 0),
            radius: 0.0,
            page: "",
        };
        let live = FrostStamp {
            size: (100, 80),
            radius: 15.0,
            page: "1",
        };
        assert!(frost_should_refresh(
            empty,
            FrostStamp {
                size: (100, 80),
                radius: 15.0,
                page: "1",
            }
        ));
        assert!(!frost_should_refresh(live, live));
        let origin = egui::pos2(0.0, 0.0);
        let size = egui::vec2(1920.0, 1080.0);
        let chip = egui::pos2(810.0, 880.0);
        let uv = frost_uv(chip, origin, size);
        assert!(uv.x > 0.4 && uv.x < 0.5);
        assert!(uv.y > 0.8 && uv.y < 0.85);
        assert!(frost_should_refresh(
            live,
            FrostStamp {
                size: (120, 80),
                radius: 15.0,
                page: "1",
            }
        ));
        assert!(frost_should_refresh(
            live,
            FrostStamp {
                size: (100, 80),
                radius: 8.0,
                page: "1",
            }
        ));
        assert!(frost_should_refresh(
            live,
            FrostStamp {
                size: (100, 80),
                radius: 15.0,
                page: "1|compose",
            }
        ));
    }

    #[test]
    fn move_percent_and_direction_resolve_against_the_screen() {
        let space = MoveSpace::primary(1920, 1080);
        let half = gazer_core::page::PageDim::proportion(0.5);
        let quarter = gazer_core::page::PageDim::proportion(0.25);
        assert_eq!(
            resolve_move_coords(&half, &quarter, false, space),
            Some((960, 270))
        );
        assert_eq!(
            anchor_delta(gazer_core::page::PageAnchor::Left, 40),
            (-40, 0)
        );
        assert_eq!(
            anchor_delta(gazer_core::page::PageAnchor::Bottom, 12),
            (0, 12)
        );
    }

    #[test]
    fn left_drag_stays_busy_until_the_drag_ends() {
        let mut runtime = AssistRuntime::new();
        assert!(!runtime.left_drag_busy());
        runtime.arm_left_drag();
        assert!(runtime.left_drag_busy());
        runtime.stop_loops();
        assert!(!runtime.left_drag_busy());

        let mut board = BoardView::load_dock();
        board.assist.arm_left_drag();
        board.left_drag_wait = true;
        let mut phrase = Phrase::new();
        assert!(!board.pump_sequence(&mut phrase));
        assert!(board.left_drag_wait);
        board.assist.stop_loops();
        let _ = board.pump_sequence(&mut phrase);
        assert!(!board.left_drag_wait);
    }

    #[test]
    fn icon_placement_and_tint_honor_the_target_fields() {
        let mut target = BoardTarget {
            id: "a".into(),
            label: "Go".into(),
            rect: BoardRect {
                x: 0.0,
                y: 0.0,
                w: 80.0,
                h: 80.0,
            },
            interactive: true,
            background: String::new(),
            foreground: String::new(),
            dwell: BoardRect {
                x: 0.0,
                y: 0.0,
                w: 80.0,
                h: 80.0,
            },
            scan_ms: None,
            activation: None,
            page_id: "main".into(),
            effects: Vec::new(),
            icon: "menu".into(),
            bind: String::new(),
            setting_key: String::new(),
            clip: None,
            suspend_exempt: false,
            shell: false,
            border_color: String::new(),
            radius: None,
            thickness: None,
            blur: None,
            caption: String::new(),
            role: String::new(),
            text_style: String::new(),
            icon_tint: "accent".into(),
            icon_placement: "above".into(),
            progress_color: String::new(),
            grid_id: String::new(),
            progress_style: None,
            dwell_grace: None,
            drawer_motion: false,
            auto_close: false,
            actions: Vec::new(),
            phases: Vec::new(),
            action_loop: false,
        };
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(80.0, 80.0));
        assert_eq!(icon_placement_for(&target, rect), "above");
        let short = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(80.0, 30.0));
        assert_eq!(icon_placement_for(&target, short), "left");
        let theme = Theme::default();
        assert_eq!(icon_tint_for(&target, theme.text, &theme), theme.accent);
        target.icon_tint.clear();
        assert_eq!(icon_tint_for(&target, theme.text, &theme), theme.text);
    }

    #[test]
    fn combo_cancel_clears_the_session_flag() {
        let mut board = BoardView::load_dock();
        board.session.toggle("comboMouse");
        assert!(board.session.combo_mouse());
        let profile =
            gazer_core::assist::GazeFollowProfile::from_token(board.session.mag_follow_token());
        board.assist.sync_flags(
            false,
            false,
            false,
            false,
            board.session.combo_mouse(),
            board.session.gaze_follow(),
            board.session.show_reticle(),
            board.session.mag_pick(),
            board.session.click_loop(),
            board.session.dwell_suspended(),
            profile,
            board.session.mag_pick_dwell_ms(),
            board.session.mouse_move_dwell_ms(),
        );
        assert!(board.assist.combo.enabled());
        board.assist.combo.set_enabled(false);
        if !board.assist.combo.enabled() {
            board.session.set_combo_mouse(false);
        }
        board.assist.sync_flags(
            false,
            false,
            false,
            false,
            board.session.combo_mouse(),
            board.session.gaze_follow(),
            board.session.show_reticle(),
            board.session.mag_pick(),
            board.session.click_loop(),
            board.session.dwell_suspended(),
            profile,
            board.session.mag_pick_dwell_ms(),
            board.session.mouse_move_dwell_ms(),
        );
        assert!(!board.session.combo_mouse());
        assert!(!board.assist.combo.enabled());
    }

    #[test]
    fn stop_all_and_rescue_clear_holds_without_yield() {
        let mut board = BoardView::load_dock();
        board.assist.arm_gaze_move();
        board.session.toggle("lookToScroll");
        board.session.toggle("comboMouse");
        board.session.toggle("magnifier");
        let _ = board.pointer.toggle_hold("left");
        let _ = board.run_assist_tool("stopAllActionLoops");
        assert!(!board.assist.placing());
        assert!(!board.pointer.holding("left"));
        assert!(!board.mods.down("shift"));

        board.assist.arm_gaze_click("left");
        board.session.toggle("lookToMouse");
        let mut notes = Vec::new();
        let mut phrase = Phrase::new();
        let _ = board.run_command("rescue.reset", "main", &mut phrase, &mut notes);
        assert!(!board.assist.placing());
        assert!(!board.session.look_to_mouse());
        assert!(!board.session.combo_mouse());
        assert!(!board.session.show_magnifier());
        assert_eq!(
            board.assist.rescue.mode(),
            gazer_core::assist::RescueMode::Hidden
        );
    }

    #[test]
    fn tracking_loss_closes_pages_after_ten_seconds() {
        let mut board = BoardView::load_dock();
        let _ = board.stack.open_page("compose");
        assert!(board.stack.has_open_pages());
        board.assist.tracking.note_running(0);
        board.assist.tracking.on_gaze(0, true);
        board.assist.tracking.on_gaze(100, false);
        board
            .assist
            .tracking
            .on_gaze(100 + gazer_core::assist::GAZE_ABSENT_MS, false);
        board.apply_tracking_safety(100 + gazer_core::assist::GAZE_ABSENT_MS);
        assert!(board.assist.tracking.hold());
        assert!(board.stack.has_open_pages());
        board.apply_tracking_safety(
            100 + gazer_core::assist::GAZE_ABSENT_MS + gazer_core::assist::GAZE_LOSS_NOTICE_MS,
        );
        assert!(!board.stack.has_open_pages());
        assert_eq!(
            board.assist.rescue.mode(),
            gazer_core::assist::RescueMode::Hidden
        );
    }

    #[test]
    fn row_style_places_caption_after_the_label_when_both_fit() {
        let split = row_style_split(300.0, 80.0, 60.0, 10.0, 1.0);
        assert_eq!(split.name_limit, 80.0);
        assert_eq!(split.meta_w, 60.0);
        assert!(
            (split.name_limit + 10.0 + split.meta_w - 150.0).abs() < 0.01,
            "caption follows the label instead of a reserved 40% gap"
        );
        let tight = row_style_split(120.0, 90.0, 80.0, 10.0, 1.0);
        assert!(tight.meta_w > 1.0);
        assert!(tight.name_limit + 10.0 + tight.meta_w <= 120.5);
        assert!(tight.name_limit < 90.0);
    }

    #[test]
    fn stacked_label_and_caption_do_not_overlap() {
        let pad = egui::Rect::from_min_size(egui::pos2(12.0, 6.0), egui::vec2(200.0, 80.0));
        let (label, caption) = stacked_label_caption(pad, 24.0, 1.0);
        assert!(caption.top() >= label.bottom() + 1.5);
        assert!(label.bottom() <= caption.top());
        assert!(caption.bottom() <= pad.bottom() + 0.01);
        assert!(label.top() >= pad.top() - 0.01);
    }

    #[test]
    fn slider_visual_matches_qt_header_track_and_thumb() {
        let cell = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(320.0, 96.0));
        let idle = slider_visual(cell, false, 1.0);
        assert!((idle.header.height() - 22.0).abs() < 0.01 || idle.header.height() >= 16.0);
        assert!((idle.track.height() - 40.0).abs() < 0.01);
        assert!((idle.ring_diameter - 40.0).abs() < 0.01);
        assert!(idle.header.bottom() <= idle.track.top() + 0.01);
        let scrub = slider_visual(cell, true, 1.0);
        assert!((scrub.ring_diameter - 52.0).abs() < 0.01);
        assert!(idle.value_right > idle.value_left);
    }

    #[test]
    fn phrase_layout_keeps_18pt_and_centers_caret_with_selection() {
        let line_h = 24.0;
        let frame = gazer_core::phrase_text_frame(0.0, 0.0, 400.0, 96.0, false, line_h, line_h);
        assert_eq!(frame.font_pt, 18.0);
        let text = "Hello";
        let advances: Vec<f32> = text.encode_utf16().map(|_| 10.0).collect();
        let lines = gazer_core::layout_phrase_in_frame(text, &advances, &frame, line_h);
        let expected = ((frame.text.h - line_h) * 0.5).max(0.0);
        assert!((lines[0].y - expected).abs() < 0.01);
        let (_, cy, ch) = gazer_core::caret_xy(&lines, 2);
        assert!((cy - lines[0].y).abs() < 0.01);
        assert_eq!(ch, line_h);
        assert!(lines[0].y + lines[0].height <= frame.text.h + 0.01);
    }

    #[test]
    fn phrase_word_grow_follows_scan_and_dwell_timing() {
        let mut look = crate::phrase_grow::PhraseWordLook::default();
        let scan = crate::phrase_grow::step_phrase_word(
            look,
            0,
            200.0,
            crate::phrase_grow::PHRASE_WORD_SCAN_MS,
            crate::phrase_grow::PHRASE_WORD_DWELL_MS,
        );
        look = scan.look;
        assert!(!look.scanning);
        let mid = crate::phrase_grow::step_phrase_word(
            look,
            0,
            300.0,
            crate::phrase_grow::PHRASE_WORD_SCAN_MS,
            crate::phrase_grow::PHRASE_WORD_DWELL_MS,
        );
        assert!((crate::phrase_grow::grow_scale_for(mid.look) - 1.25).abs() < 1e-9);
        let done = crate::phrase_grow::step_phrase_word(
            mid.look,
            0,
            300.0,
            crate::phrase_grow::PHRASE_WORD_SCAN_MS,
            crate::phrase_grow::PHRASE_WORD_DWELL_MS,
        );
        assert!(done.fired);
        assert!((crate::phrase_grow::phrase_word_grow_scale(600.0, 600.0) - 1.5).abs() < 1e-9);
    }
}
