//! Screen capture for the gaze magnifier, plus the live assist runtime.
//!
//! Geometry and state machines live in `gazer_core::assist`. This module
//! captures pixels and turns machine events into inject / session changes.

use gazer_core::assist::{
    zoom_resolved_level, zoom_uses_mag_pick, AssistRect, AssistSample, ClickLoop, ComboEvent,
    ComboMouse, DwellSuspendState, GazeFollow, GazeFollowProfile, GazeReticle, LeftDrag,
    LeftDragEvent, LeftDragPhase, LookToDest, LookToMapSettings, LookToMaps, LookToOutput,
    LtsMenuAction, MagPick, MagPickEvent, MagPickPhase, PixelRect, RescueMode, RescueState,
    SplashPhase, SplashState, TrackingLossState, SPLASH_BLUR_RADIUS,
};
use gazer_core::page::{GazeCover, MoveMode, PageAction, ZoomMode};

use crate::inject;
use crate::vigem;

/// RGBA8 bitmap captured for the splash frost / mini-screen.
#[derive(Clone)]
pub struct SplashBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Pause flags matching `GazeRouter` for one assist sample.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GazePause {
    pub background: bool,
    pub head: bool,
    pub follow: bool,
    pub aim: bool,
    pub inject: bool,
    pub dwell_off: bool,
    pub over_lts: bool,
    pub over_combo: bool,
    pub over_front: bool,
    pub splash: bool,
    pub over_board: bool,
}

impl GazePause {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn classify(
        cover: GazeCover,
        dwell_off: bool,
        splash: bool,
        free_aim: bool,
        look_to: bool,
        inject: bool,
        over_lts: bool,
        over_combo: bool,
        wheel_visible: bool,
    ) -> Self {
        let over_front = splash || over_lts || over_combo;
        let over_board = cover.over_board;
        let background = over_board || cover.over_master || free_aim || dwell_off || splash;
        let head = over_board || cover.over_master || dwell_off || splash || inject || look_to;
        let follow = dwell_off || splash || inject || free_aim || wheel_visible || look_to;
        let aim = dwell_off || splash || (cover.over_master && !over_front);
        Self {
            background,
            head,
            follow,
            aim,
            inject,
            dwell_off,
            over_lts,
            over_combo,
            over_front,
            splash,
            over_board,
        }
    }
}

/// Live assist tools driven each board frame.
pub struct AssistRuntime {
    pub maps: LookToMaps,
    pub combo: ComboMouse,
    pub mag: MagPick,
    pub drag: LeftDrag,
    pub click_loop: ClickLoop,
    pub follow: GazeFollow,
    pub reticle: GazeReticle,
    pub splash: SplashState,
    pub tracking: TrackingLossState,
    pub suspend: DwellSuspendState,
    pub rescue: RescueState,
    pub combo_placing: bool,
    pub look_placing: Option<LookToDest>,
    pending_left_drag: bool,
    pending_click: Option<String>,
    pending_move: bool,
    pending_drag_end: Option<(i32, i32)>,
    place_finished: bool,
    settings_mag_pick: bool,
    pick_zoom: f64,
    arm_zoom_mode: ZoomMode,
    arm_zoom_level: i32,
    pick_flash_until_ms: i64,
    pick_flash_at: Option<(f64, f64)>,
    pub look_preview: bool,
    pub look_preview_dest: LookToDest,
    lens_grab: Option<Vec<u8>>,
    lens_grab_at: i64,
    lens_grab_key: (i32, i32, i32, i32),
    pick_grab: Option<Vec<u8>>,
    pick_grab_at: i64,
    pick_grab_key: (i32, i32, i32, i32),
    last_ms: i64,
    splash_started: bool,
    view_w: f64,
    view_h: f64,
    pix_w: f64,
    pix_h: f64,
    pub splash_frost: Option<SplashBitmap>,
    pub splash_grab: Option<SplashBitmap>,
    pub splash_frost_tex: Option<eframe::egui::TextureHandle>,
    pub splash_grab_tex: Option<eframe::egui::TextureHandle>,
    splash_capture_phase: Option<SplashPhase>,
}

impl Default for AssistRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl AssistRuntime {
    pub fn new() -> Self {
        Self {
            maps: LookToMaps::default(),
            combo: ComboMouse::default(),
            mag: MagPick::default(),
            drag: LeftDrag::default(),
            click_loop: ClickLoop::default(),
            follow: GazeFollow::default(),
            reticle: GazeReticle::default(),
            splash: SplashState::default(),
            tracking: TrackingLossState::default(),
            suspend: DwellSuspendState::default(),
            rescue: RescueState::default(),
            combo_placing: false,
            look_placing: None,
            pending_left_drag: false,
            pending_click: None,
            pending_move: false,
            pending_drag_end: None,
            place_finished: false,
            settings_mag_pick: false,
            pick_zoom: 4.0,
            arm_zoom_mode: ZoomMode::Settings,
            arm_zoom_level: 0,
            pick_flash_until_ms: 0,
            pick_flash_at: None,
            look_preview: false,
            look_preview_dest: LookToDest::Scroll,
            lens_grab: None,
            lens_grab_at: -1,
            lens_grab_key: (0, 0, 0, 0),
            pick_grab: None,
            pick_grab_at: -1,
            pick_grab_key: (0, 0, 0, 0),
            last_ms: -1,
            splash_started: false,
            view_w: 1.0,
            view_h: 1.0,
            pix_w: 1.0,
            pix_h: 1.0,
            splash_frost: None,
            splash_grab: None,
            splash_frost_tex: None,
            splash_grab_tex: None,
            splash_capture_phase: None,
        }
    }

    pub fn set_space(&mut self, view_w: f64, view_h: f64, pix_w: i32, pix_h: i32) {
        self.view_w = view_w.max(1.0);
        self.view_h = view_h.max(1.0);
        self.pix_w = f64::from(pix_w.max(1));
        self.pix_h = f64::from(pix_h.max(1));
    }

    pub fn view_to_px(&self, x: f64, y: f64) -> (i32, i32) {
        let (ox, oy) = inject::host_origin();
        (
            ox + (x * self.pix_w / self.view_w).round() as i32,
            oy + (y * self.pix_h / self.view_h).round() as i32,
        )
    }

    pub fn px_to_view(&self, x: i32, y: i32) -> (f64, f64) {
        let (ox, oy) = inject::host_origin();
        (
            f64::from(x - ox) * self.view_w / self.pix_w,
            f64::from(y - oy) * self.view_h / self.pix_h,
        )
    }

    pub fn view_len_to_px(&self, len: f64) -> i32 {
        (len * self.pix_w / self.view_w).round().max(1.0) as i32
    }

    pub fn maybe_start_splash(&mut self, show: bool) {
        if self.splash_started {
            return;
        }
        self.splash_started = true;
        if show {
            self.splash.start();
            self.capture_splash();
        }
    }

    pub fn play_splash(&mut self) {
        self.splash_started = true;
        self.splash.start();
        self.capture_splash();
    }

    pub fn capture_splash(&mut self) {
        self.splash_grab = startup_desktop();
        self.splash_frost = self
            .splash_grab
            .as_ref()
            .map(|grab| downscale_blur(grab, SPLASH_BLUR_RADIUS));
        self.splash_frost_tex = None;
        self.splash_grab_tex = None;
        self.splash_capture_phase = Some(self.splash.phase());
    }

    fn maybe_recapture_splash(&mut self) {
        if !self.splash.active() {
            if self.splash_capture_phase.is_some() {
                self.splash_frost = None;
                self.splash_grab = None;
                self.splash_frost_tex = None;
                self.splash_grab_tex = None;
                self.splash_capture_phase = None;
            }
            return;
        }
        let phase = self.splash.phase();
        if self.splash_capture_phase == Some(phase) {
            return;
        }
        if phase.spec().recapture_ms >= 0 {
            self.capture_splash();
        } else {
            self.splash_capture_phase = Some(phase);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_flags(
        &mut self,
        look_scroll: bool,
        look_mouse: bool,
        look_left: bool,
        look_right: bool,
        combo: bool,
        follow: bool,
        reticle: bool,
        mag_pick: bool,
        click_loop: bool,
        dwell_suspend: bool,
        profile: GazeFollowProfile,
        mag_dwell_ms: i32,
        move_dwell_ms: i32,
    ) {
        self.settings_mag_pick = mag_pick;
        self.mag.mag_enabled = mag_pick;
        arm_map(self, LookToDest::Scroll, look_scroll);
        arm_map(self, LookToDest::Mouse, look_mouse);
        arm_map(self, LookToDest::LeftStick, look_left);
        arm_map(self, LookToDest::RightStick, look_right);
        if self.combo.enabled() != combo {
            self.combo.set_enabled(combo);
            self.combo_placing = combo;
        }
        self.follow.set_enabled(follow || combo);
        self.follow.set_profile(profile);
        self.reticle.set_enabled(reticle);
        self.reticle.set_profile(profile);
        self.mag.dwell_ms = move_dwell_ms.max(1);
        self.mag.mag_dwell_ms = mag_dwell_ms.max(1);
        self.drag.set_dwell_ms(move_dwell_ms.max(1));
        if click_loop != self.click_loop.armed() {
            self.click_loop.set_armed(click_loop);
        }
        self.suspend.set_suspended(dwell_suspend);
        self.combo.set_paused(dwell_suspend);
    }

    pub fn placing(&self) -> bool {
        self.combo_placing
            || self.look_placing.is_some()
            || self.mag.armed()
            || self.click_loop.armed()
            || self.drag.active()
            || self.pending_left_drag
            || self.pending_click.is_some()
            || self.pending_move
            || self.pending_drag_end.is_some()
    }

    pub fn owns_gaze(&self) -> bool {
        self.placing()
            || self.splash.active()
            || self.rescue.mode() != RescueMode::Hidden
            || self.combo.wheel_visible()
            || self.maps.any_pie_open()
    }

    /// True when this sample hits an assist overlay, matching `overFrontOverlay`.
    #[must_use]
    pub fn overlay_owns_sample(&self, valid: bool, x: f64, y: f64) -> bool {
        self.placing()
            || self.splash.active()
            || self.rescue.mode() != RescueMode::Hidden
            || self.maps.contains_gaze(valid, x, y)
            || self.combo.contains_gaze(valid, x, y)
    }

    /// Named `GazeRouter` flags for this sample. Overlay hits use the live pie.
    #[must_use]
    pub fn classify_pause(
        &self,
        cover: GazeCover,
        dwell_off: bool,
        inject: bool,
        valid: bool,
        x: f64,
        y: f64,
    ) -> GazePause {
        GazePause::classify(
            cover,
            dwell_off,
            self.splash.active(),
            self.placing(),
            self.maps.any_enabled(),
            inject,
            self.maps.contains_gaze(valid, x, y),
            self.combo.contains_gaze(valid, x, y),
            self.combo.wheel_visible(),
        )
    }

    /// Drive tools for one frame. Coordinates are viewport points.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        now_ms: i64,
        valid: bool,
        x: f64,
        y: f64,
        pause: GazePause,
        screen: AssistRect,
        pointer: Option<(f64, f64)>,
        tracker_running: bool,
        dwell_ms: i32,
    ) {
        if tracker_running {
            self.tracking.note_running(now_ms);
        } else {
            self.tracking.note_stopped();
        }
        self.tracking.on_gaze(now_ms, valid);
        self.tracking.poll(now_ms);
        if self.tracking.hold() {
            self.neutralize_for_tracking();
        }
        if self.mag.select_timed_out(now_ms) {
            self.cancel_place();
        }
        if self.last_ms >= 0 {
            self.splash.tick((now_ms - self.last_ms) as i32);
        }
        self.last_ms = now_ms;
        self.maybe_recapture_splash();
        self.tick_left_drag_glide(now_ms, pause.dwell_off || self.splash.active());

        let pause_maps = pause.background && !pause.over_lts;
        let pause_combo = pause.dwell_off || (pause.background && !pause.over_combo);
        let pause_follow = pause.follow;
        let sample = AssistSample {
            now_ms,
            valid,
            x,
            y,
            pause_input: pause_maps,
        };

        if self.splash.active() {
            self.splash.on_gaze(
                now_ms,
                valid,
                x,
                y,
                AssistRect::new(0.0, 0.0, screen.w, screen.h),
            );
            return;
        }

        if self.tracking.hold() {
            return;
        }

        if self.rescue.mode() != RescueMode::Hidden {
            if self.rescue.on_aim(now_ms, valid, x, y, screen).is_some() {
                self.rescue.set_mode(RescueMode::Hidden);
            }
            return;
        }

        let wants_place = self.combo_placing
            || self.look_placing.is_some()
            || self.click_loop.armed()
            || self.pending_left_drag
            || self.pending_click.is_some()
            || self.pending_move;
        if wants_place && valid && !pause.aim && !self.mag.armed() && !self.drag.active() {
            let mag = self.arm_uses_mag() && !self.combo_placing && self.look_placing.is_none();
            let zoom = zoom_resolved_level(self.arm_zoom_mode, self.arm_zoom_level, self.pick_zoom);
            self.mag.arm_with_zoom(mag, zoom);
            self.mag.dwell_ms = dwell_ms.max(1);
        }

        if self.mag.armed() && !pause.aim {
            let pixel_screen = PixelRect::new(
                screen.x.round() as i32,
                screen.y.round() as i32,
                screen.w.round() as i32,
                screen.h.round() as i32,
            );
            let from_zoom = self.mag.phase == MagPickPhase::MagPoint;
            match self.mag.on_gaze(now_ms, valid, x, y, pixel_screen) {
                MagPickEvent::RegionReady { x: rx, y: ry } => {
                    let _ = self.mag.begin_zoom(rx, ry, pixel_screen);
                    self.grab_mag_pick_source();
                    self.mag.mark_select_deadline(now_ms);
                }
                MagPickEvent::Placed { x: px, y: py } => {
                    self.mag.clear_select_deadline();
                    if from_zoom {
                        self.pick_flash_at = Some((f64::from(px), f64::from(py)));
                        self.pick_flash_until_ms = now_ms + 60;
                    } else {
                        self.pick_flash_at = None;
                        self.pick_flash_until_ms = 0;
                    }
                    self.clear_mag_pick_grab();
                    self.finish_place(px, py, screen);
                }
                MagPickEvent::None => {}
            }
        }

        let pause_drag = pause.dwell_off
            || pause.splash
            || (!self.drag.is_gliding()
                && (pause.inject || (self.drag.is_aiming() && pause.over_board)));
        if self.drag.active() && !pause_drag {
            match self.drag.on_gaze(now_ms, valid, x, y, screen) {
                LeftDragEvent::DragTo { x: dx, y: dy } => {
                    let (px, py) = self.view_to_px(f64::from(dx), f64::from(dy));
                    let _ = inject::move_to(px, py);
                }
                LeftDragEvent::Released { x: ex, y: ey } => {
                    let (px, py) = self.view_to_px(f64::from(ex), f64::from(ey));
                    let _ = inject::move_to(px, py);
                    let _ = inject::button("left", false);
                }
                LeftDragEvent::Cancelled { x: sx, y: sy } => {
                    let (px, py) = self.view_to_px(f64::from(sx), f64::from(sy));
                    let _ = inject::move_to(px, py);
                    let _ = inject::button("left", false);
                }
                LeftDragEvent::Reaim
                | LeftDragEvent::Pressed
                | LeftDragEvent::None
                | LeftDragEvent::Glide { .. } => {}
            }
        }

        if self.combo.wheel_visible() {
            match self.combo.on_gaze(now_ms, valid, x, y, pause_combo, screen) {
                ComboEvent::Place => {
                    self.combo_placing = true;
                }
                ComboEvent::LeftClick => {
                    let (ox, oy) = self.combo.origin();
                    let (px, py) = self.view_to_px(ox, oy);
                    let _ = inject::move_to(px, py);
                    let _ = inject::click("left", 1);
                }
                ComboEvent::RightClick => {
                    let (ox, oy) = self.combo.origin();
                    let (px, py) = self.view_to_px(ox, oy);
                    let _ = inject::move_to(px, py);
                    let _ = inject::click("right", 1);
                }
                ComboEvent::Drag(held) => {
                    let _ = inject::button("left", held);
                }
                ComboEvent::Nudge { .. } => {
                    let (ox, oy) = self.combo.origin();
                    let (px, py) = self.view_to_px(ox, oy);
                    let _ = inject::move_to(px, py);
                }
                ComboEvent::Cancel => {
                    self.combo_placing = false;
                }
                ComboEvent::None => {}
            }
        }

        for dest in [
            LookToDest::Scroll,
            LookToDest::Mouse,
            LookToDest::LeftStick,
            LookToDest::RightStick,
        ] {
            if !self.maps.map(dest).enabled() {
                continue;
            }
            if !self.maps.map(dest).has_origin() && self.look_placing != Some(dest) {
                if let Some((px, py)) = pointer.or(Some((x, y))) {
                    self.maps.map_mut(dest).set_origin(px, py);
                }
            }
            let (out, action) = self.maps.map_mut(dest).on_gaze(sample, screen, pointer);
            apply_look_output(
                dest,
                out,
                self.pix_w / self.view_w,
                self.pix_h / self.view_h,
            );
            if dest == LookToDest::Scroll && (out.paused || !out.engaged) {
                inject::pixel_scroll_lift();
            }
            if action == Some(LtsMenuAction::Reset) || self.maps.map(dest).replacing() {
                self.look_placing = Some(dest);
            }
            if action == Some(LtsMenuAction::Quit) {
                self.maps.map_mut(dest).set_enabled(false);
                if dest == LookToDest::Scroll {
                    inject::pixel_scroll_reset();
                }
            }
            if action == Some(LtsMenuAction::Reset) && dest == LookToDest::Scroll {
                inject::pixel_scroll_reset();
            }
        }

        if let Some((fx, fy)) = self.follow.on_gaze(valid, x, y, pause_follow) {
            if !self.combo.wheel_visible() {
                let (px, py) = self.view_to_px(fx, fy);
                let _ = inject::move_to(px, py);
            }
        }
        let _ = self.reticle.on_gaze(now_ms, valid, x, y);
    }

    fn finish_place(&mut self, x: i32, y: i32, screen: AssistRect) {
        let (px, py) = self.view_to_px(f64::from(x), f64::from(y));
        let _ = inject::move_to(px, py);
        if self.combo_placing {
            self.combo.show_at(f64::from(x), f64::from(y), screen);
            self.combo_placing = false;
            return;
        }
        if let Some(dest) = self.look_placing.take() {
            self.maps
                .map_mut(dest)
                .place_origin(f64::from(x), f64::from(y));
            return;
        }
        if self.pending_move {
            self.pending_move = false;
            self.place_finished = true;
            self.clear_arm_zoom();
            return;
        }
        if let Some(button) = self.pending_click.take() {
            let _ = inject::click(&button, 1);
            self.place_finished = true;
            self.clear_arm_zoom();
            return;
        }
        if self.pending_left_drag {
            self.pending_left_drag = false;
            let _ = inject::button("left", true);
            self.drag.begin(x, y);
            self.finish_pending_drag_end();
            self.place_finished = true;
            self.clear_arm_zoom();
            return;
        }
        if self.click_loop.armed() && self.drag.phase == LeftDragPhase::Idle {
            let _ = inject::click("left", 1);
            self.mag.arm(self.settings_mag_pick);
        }
    }

    fn finish_pending_drag_end(&mut self) {
        let Some((ex, ey)) = self.pending_drag_end.take() else {
            return;
        };
        self.drag.begin_glide(ex, ey);
    }

    fn tick_left_drag_glide(&mut self, now_ms: i64, paused: bool) {
        if !self.drag.is_gliding() {
            return;
        }
        match self.drag.tick(now_ms, paused) {
            LeftDragEvent::Glide { x, y } => {
                let (px, py) = self.view_to_px(f64::from(x), f64::from(y));
                let _ = inject::move_to(px, py);
            }
            LeftDragEvent::Released { x, y } => {
                let (px, py) = self.view_to_px(f64::from(x), f64::from(y));
                let _ = inject::move_to(px, py);
                let _ = inject::button("left", false);
            }
            _ => {}
        }
    }

    pub fn arm_left_drag(&mut self) {
        if self.drag.active() || self.pending_left_drag {
            let _ = self.drag.cancel();
            let _ = inject::button("left", false);
            self.pending_left_drag = false;
            self.pending_drag_end = None;
            self.mag.cancel();
            self.clear_mag_pick_grab();
            return;
        }
        self.pending_left_drag = true;
        self.arm_zoom_mode = ZoomMode::Settings;
        self.arm_zoom_level = 0;
        let zoom = self.pick_zoom;
        self.mag.arm_with_zoom(self.settings_mag_pick, zoom);
        self.mag.mark_select_deadline(self.last_ms.max(0));
    }

    /// `leftDragFrom` command: press at the current cursor.
    pub fn arm_left_drag_from_cursor(&mut self) {
        if self.drag.active() || self.pending_left_drag {
            self.cancel_place();
            let _ = inject::button("left", false);
            return;
        }
        let (vx, vy) = inject::cursor()
            .map(|(px, py)| {
                let (x, y) = self.px_to_view(px, py);
                (x.round() as i32, y.round() as i32)
            })
            .unwrap_or((0, 0));
        let (px, py) = self.view_to_px(f64::from(vx), f64::from(vy));
        let _ = inject::move_to(px, py);
        let _ = inject::button("left", true);
        self.drag.begin(vx, vy);
        self.place_finished = true;
    }

    /// `leftDragTo` command: gaze-place the press, then release at the cursor snapshotted now.
    pub fn arm_left_drag_to_cursor(&mut self) {
        if self.drag.active() || self.pending_left_drag {
            self.cancel_place();
            let _ = inject::button("left", false);
            return;
        }
        self.pending_left_drag = true;
        self.pending_drag_end = inject::cursor().map(|(px, py)| {
            let (x, y) = self.px_to_view(px, py);
            (x.round() as i32, y.round() as i32)
        });
        self.arm_zoom_mode = ZoomMode::Settings;
        self.mag
            .arm_with_zoom(self.settings_mag_pick, self.pick_zoom);
        self.mag.mark_select_deadline(self.last_ms.max(0));
    }

    /// XML `LeftDrag` / `leftDragFrom` / `leftDragTo`.
    pub fn arm_xml_left_drag(&mut self, action: &PageAction) {
        if self.drag.active() || self.pending_left_drag {
            let _ = self.drag.cancel();
            let _ = inject::button("left", false);
            self.pending_left_drag = false;
            self.pending_drag_end = None;
            self.mag.cancel();
            self.clear_mag_pick_grab();
            return;
        }
        let gaze_start = action.drag_to || action.move_mode == MoveMode::Gaze;
        let gaze_end = !action.drag_to || action.move_mode == MoveMode::Gaze;
        if !gaze_end {
            self.pending_drag_end = Some(self.drag_end_point(action));
        } else {
            self.pending_drag_end = None;
        }
        if gaze_start {
            self.pending_left_drag = true;
            self.arm_zoom_mode = ZoomMode::Settings;
            self.mag
                .arm_with_zoom(self.settings_mag_pick, self.pick_zoom);
            self.mag.mark_select_deadline(self.last_ms.max(0));
            return;
        }
        let (vx, vy) = self.drag_start_point(action);
        let (px, py) = self.view_to_px(f64::from(vx), f64::from(vy));
        let _ = inject::move_to(px, py);
        let _ = inject::button("left", true);
        self.drag.begin(vx, vy);
        self.finish_pending_drag_end();
        self.place_finished = true;
    }

    fn drag_start_point(&self, action: &PageAction) -> (i32, i32) {
        if action.move_x.is_set() && action.move_y.is_set() {
            let space = crate::overlay::move_space();
            if let Some(point) = gazer_core::page::resolve_move_coords(
                &action.move_x,
                &action.move_y,
                action.move_mode == MoveMode::Relative,
                space,
            ) {
                let (vx, vy) = self.px_to_view(point.0, point.1);
                return (vx.round() as i32, vy.round() as i32);
            }
        }
        inject::cursor()
            .map(|(px, py)| {
                let (vx, vy) = self.px_to_view(px, py);
                (vx.round() as i32, vy.round() as i32)
            })
            .unwrap_or((0, 0))
    }

    fn drag_end_point(&self, action: &PageAction) -> (i32, i32) {
        self.drag_start_point(action)
    }

    pub fn arm_click_loop(&mut self) {
        self.click_loop.toggle();
        if self.click_loop.armed() {
            self.arm_zoom_mode = ZoomMode::Settings;
            self.mag
                .arm_with_zoom(self.settings_mag_pick, self.pick_zoom);
            self.mag.mark_select_deadline(self.last_ms.max(0));
        } else {
            self.mag.cancel();
            self.clear_mag_pick_grab();
        }
    }

    pub fn arm_gaze_click(&mut self, button: &str) {
        self.arm_gaze_click_zoom(button, ZoomMode::Settings, 0);
    }

    pub fn arm_gaze_click_zoom(&mut self, button: &str, mode: ZoomMode, level: i32) {
        if self.pending_click.as_deref() == Some(button) && !self.pending_move {
            self.cancel_place();
            return;
        }
        self.pending_click = Some(button.to_string());
        self.pending_move = false;
        self.arm_zoom_mode = mode;
        self.arm_zoom_level = level;
        let mag = zoom_uses_mag_pick(mode, level, self.settings_mag_pick);
        let zoom = zoom_resolved_level(mode, level, self.pick_zoom);
        self.mag.arm_with_zoom(mag, zoom);
        self.mag.mark_select_deadline(self.last_ms.max(0));
    }

    pub fn arm_gaze_move(&mut self) {
        self.arm_gaze_move_zoom(ZoomMode::Settings, 0);
    }

    pub fn arm_gaze_move_zoom(&mut self, mode: ZoomMode, level: i32) {
        if self.pending_move && self.pending_click.is_none() {
            self.cancel_place();
            return;
        }
        self.pending_move = true;
        self.pending_click = None;
        self.arm_zoom_mode = mode;
        self.arm_zoom_level = level;
        let mag = zoom_uses_mag_pick(mode, level, self.settings_mag_pick);
        let zoom = zoom_resolved_level(mode, level, self.pick_zoom);
        self.mag.arm_with_zoom(mag, zoom);
        self.mag.mark_select_deadline(self.last_ms.max(0));
    }

    fn arm_uses_mag(&self) -> bool {
        zoom_uses_mag_pick(
            self.arm_zoom_mode,
            self.arm_zoom_level,
            self.settings_mag_pick,
        )
    }

    fn clear_arm_zoom(&mut self) {
        self.arm_zoom_mode = ZoomMode::Settings;
        self.arm_zoom_level = 0;
    }

    pub fn take_place_finished(&mut self) -> bool {
        let done = self.place_finished;
        self.place_finished = false;
        done
    }

    /// True while an XML or command left-drag is placing or holding.
    #[must_use]
    pub fn left_drag_busy(&self) -> bool {
        self.pending_left_drag || self.drag.active()
    }

    #[must_use]
    pub fn pending_move_armed(&self) -> bool {
        self.pending_move
    }

    #[must_use]
    pub fn pending_click_is(&self, button: &str) -> bool {
        self.pending_click.as_deref() == Some(button)
    }

    pub fn sync_pick_settings(
        &mut self,
        zoom: f64,
        window_px: i32,
        round: bool,
        center_on_dwell: bool,
        full_screen: bool,
        select_timeout_ms: i32,
    ) {
        self.pick_zoom = zoom.clamp(1.25, 8.0);
        self.mag.window_px = window_px;
        self.mag.round_window = round;
        self.mag.center_on_dwell = center_on_dwell;
        self.mag.full_screen = full_screen;
        self.mag.set_select_timeout_ms(select_timeout_ms);
        if !self.mag.armed() {
            self.mag.zoom = self.pick_zoom;
        }
    }

    pub fn sync_pie_chrome(&mut self, inner: f64, shared: f64, outer: f64) {
        self.combo.set_radii(inner, shared, outer);
        for dest in [
            LookToDest::Scroll,
            LookToDest::Mouse,
            LookToDest::LeftStick,
            LookToDest::RightStick,
        ] {
            self.maps.map_mut(dest).set_pie_radii(inner, shared, outer);
        }
    }

    pub fn apply_look_settings(&mut self, dest: LookToDest, cfg: LookToMapSettings) {
        self.maps.map_mut(dest).set_config(cfg);
    }

    pub fn pick_flashing(&self, now_ms: i64) -> bool {
        self.pick_flash_at.is_some() && now_ms < self.pick_flash_until_ms
    }

    pub fn pick_flash_at(&self) -> Option<(f64, f64)> {
        self.pick_flash_at
    }

    pub fn stop_loops(&mut self) {
        self.cancel_place();
        self.click_loop.set_armed(false);
    }

    pub fn stop_assist_output(&mut self) {
        self.stop_loops();
        self.maps.disable_all();
        self.combo.set_enabled(false);
        self.combo_placing = false;
        self.look_placing = None;
        self.follow.set_enabled(false);
        inject::pixel_scroll_reset();
        let _ = vigem::set_axis("lx", 0.0);
        let _ = vigem::set_axis("ly", 0.0);
        let _ = vigem::set_axis("rx", 0.0);
        let _ = vigem::set_axis("ry", 0.0);
    }

    pub fn neutralize_for_tracking(&mut self) {
        self.stop_loops();
        self.combo.set_paused(true);
        self.follow.set_enabled(false);
        let _ = vigem::set_axis("lx", 0.0);
        let _ = vigem::set_axis("ly", 0.0);
        let _ = vigem::set_axis("rx", 0.0);
        let _ = vigem::set_axis("ry", 0.0);
    }

    fn cancel_place(&mut self) {
        self.pending_click = None;
        self.pending_move = false;
        self.pending_left_drag = false;
        self.pending_drag_end = None;
        self.place_finished = false;
        self.clear_arm_zoom();
        if self.drag.active() {
            let _ = self.drag.cancel();
            let _ = inject::button("left", false);
        }
        self.mag.cancel();
        self.clear_mag_pick_grab();
    }

    pub fn apply_look_command(&mut self, name: &str) -> Option<String> {
        let (dest, action) = parse_look_command(name)?;
        if action == LtsMenuAction::Reset {
            self.look_placing = Some(dest);
        }
        let fired = self.maps.map_mut(dest).apply_menu(action);
        if fired == Some(LtsMenuAction::Quit) {
            self.maps.map_mut(dest).set_enabled(false);
        }
        Some(name.to_string())
    }

    pub fn click_loop_armed(&self) -> bool {
        self.click_loop.armed()
    }
}

fn arm_map(runtime: &mut AssistRuntime, dest: LookToDest, on: bool) {
    let enabled = runtime.maps.map(dest).enabled();
    if enabled == on {
        return;
    }
    runtime.maps.map_mut(dest).set_enabled(on);
    if on {
        runtime.look_placing = Some(dest);
    } else if runtime.look_placing == Some(dest) {
        runtime.look_placing = None;
    }
    if dest == LookToDest::Scroll && !on {
        inject::pixel_scroll_reset();
    }
}

fn parse_look_command(name: &str) -> Option<(LookToDest, LtsMenuAction)> {
    let rest = name
        .strip_prefix("lookTo.scroll.")
        .map(|tail| (LookToDest::Scroll, tail))
        .or_else(|| {
            name.strip_prefix("lookTo.mouse.")
                .map(|tail| (LookToDest::Mouse, tail))
        })
        .or_else(|| {
            name.strip_prefix("lookTo.leftStick.")
                .map(|tail| (LookToDest::LeftStick, tail))
        })
        .or_else(|| {
            name.strip_prefix("lookTo.rightStick.")
                .map(|tail| (LookToDest::RightStick, tail))
        })
        .or_else(|| {
            name.strip_prefix("lts.")
                .map(|tail| (LookToDest::Scroll, tail))
        })?;
    let action = match rest.1 {
        "resume" => LtsMenuAction::Resume,
        "quit" => LtsMenuAction::Quit,
        "reset" => LtsMenuAction::Reset,
        "cycleMode" => LtsMenuAction::CycleMode,
        "speed.faster" | "faster" => LtsMenuAction::Faster,
        "speed.slower" | "slower" => LtsMenuAction::Slower,
        _ => return None,
    };
    Some((rest.0, action))
}

fn apply_look_output(dest: LookToDest, out: LookToOutput, scale_x: f64, scale_y: f64) {
    match dest {
        LookToDest::Scroll => {
            if out.scroll_v_px.abs() > 1e-6 || out.scroll_h_px.abs() > 1e-6 {
                let _ = inject::pixel_scroll(out.scroll_h_px, out.scroll_v_px);
            } else {
                inject::pixel_scroll_lift();
            }
        }
        LookToDest::Mouse => {
            if out.mouse_dx != 0 || out.mouse_dy != 0 {
                let dx = (f64::from(out.mouse_dx) * scale_x).round() as i32;
                let dy = (f64::from(out.mouse_dy) * scale_y).round() as i32;
                let _ = inject::move_by(dx, dy);
            }
        }
        LookToDest::LeftStick => {
            let _ = vigem::set_axis("lx", out.stick_x);
            let _ = vigem::set_axis("ly", out.stick_y);
        }
        LookToDest::RightStick => {
            let _ = vigem::set_axis("rx", out.stick_x);
            let _ = vigem::set_axis("ry", out.stick_y);
        }
    }
}

/// Cheap frost: downscale then upscale. Matches Qt `downscaleBlur`.
pub fn downscale_blur(src: &SplashBitmap, radius: f64) -> SplashBitmap {
    if src.width == 0 || src.height == 0 || radius < 1.0 {
        return src.clone();
    }
    let factor = ((radius / 2.0).round() as u32).clamp(2, 12);
    let small_w = (src.width / factor).max(1);
    let small_h = (src.height / factor).max(1);
    let small = resample(src, small_w, small_h);
    resample(&small, src.width, src.height)
}

fn resample(src: &SplashBitmap, width: u32, height: u32) -> SplashBitmap {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    if src.width == 0 || src.height == 0 {
        return SplashBitmap {
            width,
            height,
            rgba,
        };
    }
    for y in 0..height {
        let src_y = (y as f32 + 0.5) * src.height as f32 / height as f32 - 0.5;
        let y0 = src_y.floor().clamp(0.0, (src.height - 1) as f32) as u32;
        let y1 = (y0 + 1).min(src.height - 1);
        let fy = (src_y - y0 as f32).clamp(0.0, 1.0);
        for x in 0..width {
            let src_x = (x as f32 + 0.5) * src.width as f32 / width as f32 - 0.5;
            let x0 = src_x.floor().clamp(0.0, (src.width - 1) as f32) as u32;
            let x1 = (x0 + 1).min(src.width - 1);
            let fx = (src_x - x0 as f32).clamp(0.0, 1.0);
            let i00 = ((y0 * src.width + x0) * 4) as usize;
            let i10 = ((y0 * src.width + x1) * 4) as usize;
            let i01 = ((y1 * src.width + x0) * 4) as usize;
            let i11 = ((y1 * src.width + x1) * 4) as usize;
            let dst = ((y * width + x) * 4) as usize;
            for c in 0..4 {
                let top = src.rgba[i00 + c] as f32 * (1.0 - fx) + src.rgba[i10 + c] as f32 * fx;
                let bot = src.rgba[i01 + c] as f32 * (1.0 - fx) + src.rgba[i11 + c] as f32 * fx;
                rgba[dst + c] = (top * (1.0 - fy) + bot * fy).round() as u8;
            }
        }
    }
    SplashBitmap {
        width,
        height,
        rgba,
    }
}

static STARTUP_DESKTOP: std::sync::OnceLock<Option<SplashBitmap>> = std::sync::OnceLock::new();

/// Photograph the primary screen once, before the host window exists.
///
/// Frost and the splash reuse this bitmap. A grab after the window is shown
/// includes the topmost host, so the glass becomes a picture of itself.
pub fn remember_desktop() {
    let _ = STARTUP_DESKTOP.get_or_init(|| {
        let (origin_x, origin_y, width, height) = crate::overlay::host_pixels();
        capture(origin_x, origin_y, width, height).map(|rgba| SplashBitmap {
            width: width.max(1) as u32,
            height: height.max(1) as u32,
            rgba,
        })
    });
}

/// The desktop photographed by [`remember_desktop`], if that grab succeeded.
pub fn startup_desktop() -> Option<SplashBitmap> {
    STARTUP_DESKTOP.get().cloned().flatten()
}

/// Capture a screen rectangle as RGBA8. Overlay chrome is omitted via
/// `WDA_EXCLUDEFROMCAPTURE`; the page host stays in the shot unless Setup → None.
pub fn capture(x: i32, y: i32, width: i32, height: i32) -> Option<Vec<u8>> {
    if width <= 0 || height <= 0 {
        return None;
    }
    crate::overlay::with_capture_excluded(|| capture_impl(x, y, width, height))
}

/// 1×1 screen sample for the color eyedropper. Alpha is forced to 255 in the grab.
#[must_use]
pub fn sample_rgba(x: i32, y: i32) -> Option<[u8; 4]> {
    let bytes = capture(x, y, 1, 1)?;
    if bytes.len() < 4 {
        return None;
    }
    Some([bytes[0], bytes[1], bytes[2], bytes[3]])
}

const LENS_GRAB_MS: i64 = 100;

impl AssistRuntime {
    pub(crate) fn lens_pixels(
        &mut self,
        now_ms: i64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Option<&[u8]> {
        let key = (x, y, width, height);
        let reuse = self.lens_grab.is_some()
            && self.lens_grab_key == key
            && self.lens_grab_at >= 0
            && now_ms.saturating_sub(self.lens_grab_at) < LENS_GRAB_MS;
        if !reuse {
            self.lens_grab = capture(x, y, width, height);
            self.lens_grab_at = now_ms;
            self.lens_grab_key = key;
        }
        self.lens_grab.as_deref()
    }

    /// Qt `beginMagPick`: one static zoom of the source, grabbed before the
    /// pick overlay paints. Overlay HWND WDA keeps pick chrome out of later shots.
    pub(crate) fn mag_pick_pixels(
        &mut self,
        now_ms: i64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Option<&[u8]> {
        let key = (x, y, width, height);
        if self.pick_grab_key != key || self.pick_grab.is_none() {
            self.pick_grab_key = key;
            self.pick_grab = capture(x, y, width, height);
            self.pick_grab_at = now_ms;
        }
        self.pick_grab.as_deref()
    }

    fn grab_mag_pick_source(&mut self) {
        let src = self.mag.source;
        if src.width < 2 || src.height < 2 {
            return;
        }
        let (left, top) = self.view_to_px(f64::from(src.left), f64::from(src.top));
        let width = self.view_len_to_px(f64::from(src.width));
        let height = self.view_len_to_px(f64::from(src.height));
        self.pick_grab_key = (left, top, width, height);
        self.pick_grab = capture(left, top, width, height);
        self.pick_grab_at = self.last_ms;
    }

    pub(crate) fn clear_mag_pick_grab(&mut self) {
        self.pick_grab = None;
        self.pick_grab_at = -1;
        self.pick_grab_key = (0, 0, 0, 0);
    }
}

#[cfg(not(windows))]
fn capture_impl(_x: i32, _y: i32, _width: i32, _height: i32) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn capture_impl(x: i32, y: i32, width: i32, height: i32) -> Option<Vec<u8>> {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, bitmap);
        let copied = BitBlt(memory, 0, 0, width, height, screen, x, y, 0x00CC_0020);
        let mut header = BitmapInfo {
            size: 40,
            width,
            height: -height,
            planes: 1,
            bit_count: 32,
            compression: 0,
            size_image: 0,
            x_ppm: 0,
            y_ppm: 0,
            colors: 0,
            important: 0,
        };
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        let rows = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            bgra.as_mut_ptr().cast(),
            &mut header,
            0,
        );
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        if copied == 0 || rows == 0 {
            return None;
        }
        let (pixels, _) = bgra.as_chunks_mut::<4>();
        for pixel in pixels {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Some(bgra)
    }
}

#[cfg(windows)]
#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    colors: u32,
    important: u32,
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn CreateCompatibleBitmap(
        dc: *mut std::ffi::c_void,
        width: i32,
        height: i32,
    ) -> *mut std::ffi::c_void;
    fn SelectObject(
        dc: *mut std::ffi::c_void,
        object: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;
    fn BitBlt(
        dest: *mut std::ffi::c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        src: *mut std::ffi::c_void,
        src_x: i32,
        src_y: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        dc: *mut std::ffi::c_void,
        bitmap: *mut std::ffi::c_void,
        start: u32,
        lines: u32,
        bits: *mut std::ffi::c_void,
        info: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    fn DeleteObject(object: *mut std::ffi::c_void) -> i32;
    fn DeleteDC(dc: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetDC(hwnd: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn ReleaseDC(hwnd: *mut std::ffi::c_void, dc: *mut std::ffi::c_void) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::assist::MagPickPhase;
    use gazer_core::page::ZoomMode;

    fn armed_runtime() -> AssistRuntime {
        let mut runtime = AssistRuntime::new();
        runtime.set_space(1920.0, 1080.0, 1920, 1080);
        runtime.settings_mag_pick = false;
        runtime
    }

    #[test]
    fn xml_move_to_gaze_arms_dwell_instead_of_firing() {
        let mut runtime = armed_runtime();
        runtime.arm_gaze_move_zoom(ZoomMode::Settings, 0);
        assert!(runtime.placing());
        assert!(runtime.mag.armed());
        assert_eq!(runtime.mag.phase, MagPickPhase::Direct);
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        runtime.tick(
            0,
            true,
            400.0,
            300.0,
            GazePause::default(),
            screen,
            None,
            true,
            200,
        );
        runtime.tick(
            16,
            true,
            520.0,
            340.0,
            GazePause::default(),
            screen,
            None,
            true,
            200,
        );
        assert!(runtime.placing());
        assert!(!runtime.take_place_finished());
        assert!(runtime.pending_move);
    }

    #[test]
    fn xml_click_zoom_zero_stays_direct_and_level_opens_mag() {
        let mut runtime = armed_runtime();
        runtime.settings_mag_pick = true;
        runtime.arm_gaze_click_zoom("left", ZoomMode::Off, 0);
        assert_eq!(runtime.mag.phase, MagPickPhase::Direct);

        runtime.arm_gaze_click_zoom("right", ZoomMode::Level, 4);
        assert_eq!(runtime.mag.phase, MagPickPhase::MagRegion);
        assert!((runtime.mag.zoom - 4.0).abs() < f64::EPSILON);
    }

    #[test]
    fn rearming_the_same_gaze_purpose_cancels() {
        let mut runtime = armed_runtime();
        runtime.arm_gaze_move();
        assert!(runtime.pending_move);
        runtime.arm_gaze_move();
        assert!(!runtime.pending_move);
        assert!(!runtime.mag.armed());

        runtime.arm_gaze_click("left");
        assert_eq!(runtime.pending_click.as_deref(), Some("left"));
        runtime.arm_gaze_click("left");
        assert!(runtime.pending_click.is_none());
        assert!(!runtime.mag.armed());
    }

    #[test]
    fn select_timeout_cancels_an_armed_move() {
        let mut runtime = armed_runtime();
        runtime.sync_pick_settings(4.0, 880, false, true, false, 100);
        runtime.mag.dwell_ms = 50;
        runtime.last_ms = 0;
        runtime.arm_gaze_move();
        assert!(runtime.mag.armed());
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        runtime.tick(
            0,
            true,
            400.0,
            300.0,
            GazePause::default(),
            screen,
            None,
            true,
            50,
        );
        assert!(runtime.pending_move);
        runtime.tick(
            150,
            true,
            400.0,
            300.0,
            GazePause::default(),
            screen,
            None,
            true,
            50,
        );
        assert!(!runtime.pending_move);
        assert!(!runtime.mag.armed());
    }

    #[test]
    fn stop_assist_output_clears_holds_without_yield() {
        let mut runtime = armed_runtime();
        runtime.arm_gaze_move();
        runtime.maps.map_mut(LookToDest::Scroll).set_enabled(true);
        runtime.combo.set_enabled(true);
        runtime.follow.set_enabled(true);
        runtime.stop_assist_output();
        assert!(!runtime.pending_move);
        assert!(!runtime.mag.armed());
        assert!(!runtime.maps.map(LookToDest::Scroll).enabled());
        assert!(!runtime.combo.enabled());
        assert_eq!(runtime.rescue.mode(), RescueMode::Hidden);
    }

    #[test]
    fn tracking_hold_releases_assist_output() {
        let mut runtime = armed_runtime();
        runtime.arm_gaze_move();
        runtime.combo.set_enabled(true);
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        runtime.tick(
            0,
            true,
            10.0,
            10.0,
            GazePause::default(),
            screen,
            None,
            true,
            200,
        );
        runtime.tracking.note_stopped();
        runtime.tick(
            16,
            false,
            10.0,
            10.0,
            GazePause::default(),
            screen,
            None,
            false,
            200,
        );
        assert!(runtime.tracking.hold());
        assert!(!runtime.pending_move);
        assert!(!runtime.mag.armed());
    }

    #[test]
    fn combo_place_arms_direct_dwell_while_background_is_paused() {
        let mut runtime = armed_runtime();
        runtime.combo_placing = true;
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        let pause = GazePause {
            background: true,
            ..GazePause::default()
        };
        runtime.tick(0, true, 400.0, 300.0, pause, screen, None, true, 200);
        assert!(runtime.mag.armed());
        assert_eq!(runtime.mag.phase, MagPickPhase::Direct);
    }

    #[test]
    fn mag_does_not_arm_when_aim_is_paused() {
        let mut runtime = armed_runtime();
        runtime.combo_placing = true;
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        let pause = GazePause {
            background: true,
            aim: true,
            ..GazePause::default()
        };
        runtime.tick(0, true, 400.0, 300.0, pause, screen, None, true, 200);
        assert!(!runtime.mag.armed());
    }

    #[test]
    fn left_drag_pauses_aim_over_a_board() {
        let mut runtime = AssistRuntime::new();
        runtime.drag.begin(10, 20);
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        let pause = GazePause {
            over_board: true,
            ..GazePause::default()
        };
        runtime.tick(16, true, 80.0, 40.0, pause, screen, None, true, 800);
        assert_eq!(runtime.drag.end_x, 10);
        assert_eq!(runtime.drag.end_y, 20);
        assert!(runtime.drag.is_aiming());
        let live = GazePause::default();
        runtime.tick(32, true, 80.0, 40.0, live, screen, None, true, 800);
        assert_eq!(runtime.drag.end_x, 80);
        assert_eq!(runtime.drag.end_y, 40);
        assert!(runtime.drag.is_aiming());
    }

    #[test]
    fn open_pie_does_not_mask_over_board() {
        let cover = GazeCover {
            over_board: true,
            over_master: false,
        };
        let pause =
            GazePause::classify(cover, false, false, false, true, false, false, false, true);
        assert!(pause.background);
        assert!(pause.over_board);
        assert!(!pause.over_front);
        assert!(!pause.aim);
    }

    #[test]
    fn gaze_on_pie_keeps_maps_live() {
        let cover = GazeCover {
            over_board: true,
            over_master: false,
        };
        let pause =
            GazePause::classify(cover, false, false, false, true, false, true, false, false);
        assert!(pause.background);
        assert!(pause.over_lts);
        assert!(pause.over_front);
        assert!(!(pause.background && !pause.over_lts));
    }
}
