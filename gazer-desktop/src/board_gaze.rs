//! Volume drag, color-field picking, settings gaze, and phrase-word grow.

use eframe::egui;
use gazer_core::assist::{hit_pie, look_to_pie_preview_layout, AssistRect, PieBand, PieRegion};
use gazer_core::page::{
    scrollbar_visual, BoardLayout, BoardRect, GazeDwellTracker, GraceResult, InvalidGazeGrace,
    ScrollBarSpec,
};

use crate::actions::Phrase;

use super::BoardView;

/// Gaze state for settings scroll, Head curve scrub, look-to pie, and eyedropper.
#[derive(Clone, Debug)]
pub(super) struct SettingsGaze {
    scroll_arm: crate::volume::Lock,
    scroll_id: String,
    scroll_drag: crate::volume::Drag,
    scroll_grace: InvalidGazeGrace,
    curve_dwell: GazeDwellTracker,
    curve_leave: InvalidGazeGrace,
    curve_last_ms: i64,
    curve_armed: bool,
    pie_hover: i32,
    pie_hover_prog: f64,
    pie_hover_ms: i64,
    pie_grace: InvalidGazeGrace,
    color_arm: crate::volume::Lock,
    color_id: String,
    color_drag: crate::volume::Drag,
    eyedrop_dwell: GazeDwellTracker,
    eyedrop_gate: Option<BoardRect>,
    eyedrop_left: bool,
    eyedrop_last_ms: i64,
}

impl Default for SettingsGaze {
    fn default() -> Self {
        Self {
            scroll_arm: crate::volume::Lock::default(),
            scroll_id: String::new(),
            scroll_drag: crate::volume::Drag::new(),
            scroll_grace: InvalidGazeGrace::default(),
            curve_dwell: GazeDwellTracker::default(),
            curve_leave: InvalidGazeGrace::default(),
            curve_last_ms: -1,
            curve_armed: false,
            pie_hover: -1,
            pie_hover_prog: 0.0,
            pie_hover_ms: -1,
            pie_grace: InvalidGazeGrace::default(),
            color_arm: crate::volume::Lock::default(),
            color_id: String::new(),
            color_drag: crate::volume::Drag::new(),
            eyedrop_dwell: GazeDwellTracker::default(),
            eyedrop_gate: None,
            eyedrop_left: false,
            eyedrop_last_ms: -1,
        }
    }
}

impl SettingsGaze {
    fn stop_scroll(&mut self) {
        self.scroll_arm.clear();
        self.scroll_id.clear();
        self.scroll_drag = crate::volume::Drag::new();
    }

    fn clear_pie_hover(&mut self) -> bool {
        if self.pie_hover < 0 && self.pie_hover_prog <= 0.0 {
            return false;
        }
        self.pie_hover = -1;
        self.pie_hover_prog = 0.0;
        self.pie_hover_ms = -1;
        true
    }

    fn stop_color_slider(&mut self) {
        self.color_arm.clear();
        self.color_id.clear();
        self.color_drag = crate::volume::Drag::new();
    }

    pub(super) fn pie_hover(&self) -> (i32, f64) {
        (self.pie_hover, self.pie_hover_prog)
    }
}

impl BoardView {
    pub(super) fn feed_volume_gaze(
        &mut self,
        layout: &BoardLayout,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
    ) {
        let release = |board: &mut Self| {
            board.volume_arm.clear();
            board.volume_drag = crate::volume::Drag::new();
            board.volume_paint = None;
        };
        let Some((x, y, true)) = sample else {
            release(self);
            return;
        };
        if self.session.dwell_suspended() {
            release(self);
            return;
        }
        let Some(hit) = crate::volume::gaze_at(&layout.targets, x, y, now_ms, &mut self.volume_arm)
        else {
            release(self);
            return;
        };
        if !hit.ready {
            self.volume_drag = crate::volume::Drag::new();
            self.volume_paint = Some((hit.key, hit.arm as f32));
            return;
        }
        let shown = self.session.volume_percent();
        let span = (hit.track1 - hit.track0).max(1.0);
        let thumb = hit.track0 + span * (f64::from(shown) / 100.0);
        let pos = crate::volume::move_thumb(
            &mut self.volume_drag,
            hit.gaze_px,
            thumb,
            hit.track0,
            hit.track1,
            now_ms,
        );
        let next = crate::volume::clamp_percent(((pos - hit.track0) / span * 100.0).round() as i32);
        if next != shown {
            let _ = self.session.volume_mut().set_percent(next);
        }
        self.volume_paint = Some((hit.key, 0.0));
    }

    pub(super) fn pick_open_color(
        &mut self,
        layout: &BoardLayout,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
    ) {
        if self.session.color_draft().is_none() || !self.session.color_pick_at_gaze() {
            self.settings_gaze.stop_color_slider();
            return;
        }
        let Some((x, y, true)) = sample else {
            self.settings_gaze.stop_color_slider();
            return;
        };
        for target in &layout.targets {
            if !target.rect.contains(x, y) {
                continue;
            }
            if target.role.eq_ignore_ascii_case("colorfield") || target.id.ends_with("colorfield") {
                self.settings_gaze.stop_color_slider();
                self.session.pick_color_field(target.rect, x, y);
                return;
            }
            if let Some(index) = target
                .id
                .strip_prefix("palette_")
                .and_then(|rest| rest.parse::<usize>().ok())
            {
                self.settings_gaze.stop_color_slider();
                let _ = self
                    .session
                    .setting(&format!("settings.color.palette.{index}"));
                return;
            }
            if target.id.ends_with("track_h") || target.id.ends_with("track_a") {
                let channel = if target.id.ends_with("track_h") {
                    "h"
                } else {
                    "a"
                };
                let id = format!("{}:{}", target.page_id, target.id);
                if self.settings_gaze.color_id != id {
                    self.settings_gaze.color_id = id.clone();
                    self.settings_gaze.color_drag = crate::volume::Drag::new();
                }
                let grace = target
                    .scan_ms
                    .unwrap_or(crate::volume::TRACK_LOCK_MS as i32);
                let progress = self.settings_gaze.color_arm.arm(&id, now_ms, grace);
                if progress < 1.0 {
                    return;
                }
                let cell = egui::Rect::from_min_size(
                    egui::pos2(target.rect.x as f32, target.rect.y as f32),
                    egui::vec2(target.rect.w as f32, target.rect.h as f32),
                );
                let geom = super::slider_visual(cell, false, 1.0);
                let Some(hex) = self.session.color_draft().map(str::to_string) else {
                    return;
                };
                let color = crate::theme::parse_css_color(&hex)
                    .unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
                let (h, _, _, a) = crate::theme::rgb_to_hsv(color);
                let shown_t = if channel == "h" {
                    f64::from(h) / 359.0
                } else {
                    f64::from(a) / 255.0
                };
                let track0 = f64::from(geom.value_left);
                let track1 = f64::from(geom.value_right);
                let span = (track1 - track0).max(1.0);
                let thumb = track0 + span * shown_t.clamp(0.0, 1.0);
                let pos = crate::volume::move_thumb(
                    &mut self.settings_gaze.color_drag,
                    x,
                    thumb,
                    track0,
                    track1,
                    now_ms,
                );
                let t = ((pos - track0) / span).clamp(0.0, 1.0);
                self.session.pick_color_slider(channel, t);
                return;
            }
        }
        self.settings_gaze.stop_color_slider();
    }

    pub(super) fn tick_phrase_word_grow(
        &mut self,
        layout: &BoardLayout,
        phrase: &Phrase,
        now_ms: i64,
    ) {
        let dt = if self.word_look_ms > 0 {
            (now_ms - self.word_look_ms).clamp(0, 80) as f64
        } else {
            0.0
        };
        self.word_look_ms = now_ms;
        self.grow_start = -1;
        self.grow_end = -1;
        self.grow_scale = 1.0;
        let Some(target) = layout
            .targets
            .iter()
            .find(|target| super::phrase_display(target))
        else {
            self.word_look = crate::phrase_grow::PhraseWordLook::default();
            return;
        };
        let Some((x, y)) = self.last_aim else {
            self.word_look = crate::phrase_grow::PhraseWordLook::default();
            return;
        };
        let measured = crate::phrase::uniform_advances(&phrase.text, 10.0);
        let advances = if self.phrase_advances.len() == phrase.text.encode_utf16().count() {
            self.phrase_advances.as_slice()
        } else {
            measured.as_slice()
        };
        let line_height = self.phrase_line_height.max(1.0);
        let frame = super::phrase_frame_for_hit(target, phrase, advances, line_height);
        let local_x = (x - target.rect.x) as f32 - frame.text.x;
        let local_y = (y - target.rect.y) as f32 - frame.text.y;
        let lines = gazer_core::layout_phrase_in_frame(&phrase.text, advances, &frame, line_height);
        let words = gazer_core::word_spans(&lines, &gazer_core::word_tokens(&phrase.text));
        let word = gazer_core::word_index_at(&words, local_x, local_y);
        let step = crate::phrase_grow::step_phrase_word(
            self.word_look,
            word,
            dt,
            crate::phrase_grow::PHRASE_WORD_SCAN_MS,
            crate::phrase_grow::PHRASE_WORD_DWELL_MS,
        );
        self.word_look = step.look;
        if step.fired {
            if let Some(span) = words.get(word as usize) {
                self.grow_start = span.start;
                self.grow_end = span.end;
                self.grow_scale = 1.5;
            }
            return;
        }
        if word >= 0 {
            if let Some(span) = words.get(word as usize) {
                let scale = crate::phrase_grow::grow_scale_for(self.word_look) as f32;
                if scale > 1.0 {
                    self.grow_start = span.start;
                    self.grow_end = span.end;
                    self.grow_scale = scale;
                }
            }
        }
    }

    pub(super) fn feed_settings_gaze(
        &mut self,
        layout: &BoardLayout,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
    ) -> bool {
        self.feed_color_eyedropper(layout, sample, now_ms);
        if self.session.curve_scrubbing() {
            return self.feed_curve_gaze(layout, sample, now_ms);
        }
        let mut relayout = false;
        if self.session.look_to_pie_open() {
            relayout |= self.feed_look_to_pie_gaze(layout, sample, now_ms);
        } else {
            let _ = self.settings_gaze.clear_pie_hover();
        }
        relayout |= self.feed_settings_scroll(layout, sample, now_ms);
        relayout
    }

    fn feed_settings_scroll(
        &mut self,
        layout: &BoardLayout,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
    ) -> bool {
        self.settings_gaze
            .scroll_grace
            .set_grace_ms(self.session.dwell_grace_ms().max(0));
        let release = |board: &mut Self| board.settings_gaze.stop_scroll();
        let Some((x, y, valid)) = sample else {
            release(self);
            return false;
        };
        if self.session.dwell_suspended() {
            release(self);
            return false;
        }
        if !valid {
            if self.settings_gaze.scroll_grace.on_invalid(now_ms) != GraceResult::Holding {
                release(self);
            }
            return false;
        }
        if layout.targets.iter().rev().any(|target| {
            target.interactive && !target.rect.is_empty() && target.rect.contains(x, y)
        }) {
            release(self);
            return false;
        }
        let Some(track) = layout.targets.iter().rev().find(|target| {
            target.role.eq_ignore_ascii_case("scrollbar")
                && target.page_id.starts_with("main_settings")
        }) else {
            release(self);
            return false;
        };
        let cell = track.rect;
        let expanded = BoardRect {
            x: cell.x - 2.0,
            y: cell.y - 6.0,
            w: cell.w + 4.0,
            h: cell.h + 12.0,
        };
        if cell.is_empty() || !expanded.contains(x, y) {
            if self.settings_gaze.scroll_grace.on_invalid(now_ms) != GraceResult::Holding {
                release(self);
            }
            return false;
        }
        self.settings_gaze.scroll_grace.on_valid();
        let spec = ScrollBarSpec::parse(&track.caption);
        if spec.max_offset() <= 0 {
            release(self);
            return false;
        }
        let id = format!("{}:{}", track.page_id, track.id);
        if self.settings_gaze.scroll_id != id {
            self.settings_gaze.scroll_id = id.clone();
            self.settings_gaze.scroll_drag = crate::volume::Drag::new();
        }
        let grace = track.scan_ms.unwrap_or(crate::volume::TRACK_LOCK_MS as i32);
        let progress = self.settings_gaze.scroll_arm.arm(&id, now_ms, grace);
        if progress < 1.0 {
            return false;
        }
        let vis = scrollbar_visual(cell, spec, None);
        let travel0 = vis.track.y + vis.thumb.h * 0.5;
        let travel1 = vis.track.y + vis.track.h - vis.thumb.h * 0.5;
        if travel1 - travel0 <= 1.0 {
            return false;
        }
        let thumb = vis.thumb.y + vis.thumb.h * 0.5;
        let pos = crate::volume::move_thumb(
            &mut self.settings_gaze.scroll_drag,
            y,
            thumb,
            travel0,
            travel1,
            now_ms,
        );
        let t = ((pos - travel0) / (travel1 - travel0)).clamp(0.0, 1.0);
        let offset =
            ((t * f64::from(spec.max_offset())).round() as i32).clamp(0, spec.max_offset());
        if offset == spec.offset {
            return false;
        }
        self.stack.set_settings_scroll(&track.page_id, offset)
    }

    fn feed_curve_gaze(
        &mut self,
        layout: &BoardLayout,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
    ) -> bool {
        if !self.session.curve_scrubbing() {
            self.settings_gaze.curve_armed = false;
            return false;
        }
        if !self.settings_gaze.curve_armed {
            self.settings_gaze.curve_dwell.reset();
            self.settings_gaze.curve_leave.reset();
            self.settings_gaze
                .curve_leave
                .set_grace_ms(self.session.dwell_grace_ms().max(0));
            self.settings_gaze
                .curve_dwell
                .set_dwell_ms(self.session.mouse_move_dwell_ms());
            self.settings_gaze.curve_last_ms = -1;
            self.settings_gaze.curve_armed = true;
        }
        let Some(cell) = layout.targets.iter().rev().find(|target| {
            target.role.eq_ignore_ascii_case("curvefield") || target.id == "pose_curve"
        }) else {
            self.session.end_curve_scrub();
            self.settings_gaze.curve_armed = false;
            return true;
        };
        let Some((x, y, valid)) = sample else {
            if self.settings_gaze.curve_leave.on_invalid(now_ms) != GraceResult::Holding {
                self.session.end_curve_scrub();
                self.settings_gaze.curve_armed = false;
                return true;
            }
            return false;
        };
        let on_curve = valid && !cell.rect.is_empty() && cell.rect.contains(x, y);
        if !on_curve {
            if self.settings_gaze.curve_leave.on_invalid(now_ms) != GraceResult::Holding {
                self.session.end_curve_scrub();
                self.settings_gaze.curve_armed = false;
                return true;
            }
            return false;
        }
        self.settings_gaze.curve_leave.on_valid();
        let _ = self.session.apply_curve_scrub(cell.rect, x, y, false);
        let dt = if self.settings_gaze.curve_last_ms < 0 {
            0.016
        } else {
            ((now_ms - self.settings_gaze.curve_last_ms) as f64 / 1000.0).clamp(0.004, 0.08)
        };
        self.settings_gaze.curve_last_ms = now_ms;
        if self.settings_gaze.curve_dwell.sample(x, y, dt) {
            let _ = self.session.apply_curve_scrub(cell.rect, x, y, true);
            self.session.end_curve_scrub();
            self.settings_gaze.curve_armed = false;
            return true;
        }
        false
    }

    fn feed_look_to_pie_gaze(
        &mut self,
        layout: &BoardLayout,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
    ) -> bool {
        self.settings_gaze
            .pie_grace
            .set_grace_ms(self.session.dwell_grace_ms().max(0));
        if !self.session.look_to_pie_open() {
            return self.settings_gaze.clear_pie_hover();
        }
        let Some((x, y, valid)) = sample else {
            if self.settings_gaze.pie_grace.on_invalid(now_ms) != GraceResult::Holding {
                return self.settings_gaze.clear_pie_hover();
            }
            return false;
        };
        if !valid {
            if self.settings_gaze.pie_grace.on_invalid(now_ms) != GraceResult::Holding {
                return self.settings_gaze.clear_pie_hover();
            }
            return false;
        }
        self.settings_gaze.pie_grace.on_valid();
        let Some(view) = layout.targets.iter().rev().find(|target| {
            target.id == "pie_view" || target.role.eq_ignore_ascii_case("piepreview")
        }) else {
            return self.settings_gaze.clear_pie_hover();
        };
        if view.rect.is_empty() || !view.rect.contains(x, y) {
            return self.settings_gaze.clear_pie_hover();
        }
        let pie = self.session.look_to_pie();
        let place = PieRegion::from_place_id(&self.session.look_to_pie_place());
        let cell = AssistRect::new(0.0, 0.0, view.rect.w, view.rect.h);
        let (origin_x, origin_y, pie_layout) = look_to_pie_preview_layout(cell, place, &pie);
        let hit = hit_pie(
            x - view.rect.x,
            y - view.rect.y,
            origin_x,
            origin_y,
            &pie_layout,
        );
        let wedge = if hit.band == PieBand::Slice {
            hit.wedge
        } else {
            -1
        };
        let current = self.session.look_to_pie_slot();
        if wedge < 0 || wedge == current {
            return self.settings_gaze.clear_pie_hover();
        }
        if wedge != self.settings_gaze.pie_hover {
            self.settings_gaze.pie_hover = wedge;
            self.settings_gaze.pie_hover_prog = 0.0;
            self.settings_gaze.pie_hover_ms = now_ms;
            return false;
        }
        let dt = if self.settings_gaze.pie_hover_ms < 0 {
            0.016
        } else {
            ((now_ms - self.settings_gaze.pie_hover_ms) as f64 / 1000.0).clamp(0.004, 0.08)
        };
        self.settings_gaze.pie_hover_ms = now_ms;
        let dwell_ms = self
            .session
            .dwell_steps()
            .first()
            .copied()
            .unwrap_or(800)
            .max(50);
        self.settings_gaze.pie_hover_prog =
            (self.settings_gaze.pie_hover_prog + dt * 1000.0 / f64::from(dwell_ms)).clamp(0.0, 1.0);
        if self.settings_gaze.pie_hover_prog >= 1.0 {
            let _ = self.settings_gaze.clear_pie_hover();
            let _ = self
                .session
                .setting(&format!("lookTo.map.pie.select.{wedge}"));
            return true;
        }
        false
    }

    fn feed_color_eyedropper(
        &mut self,
        layout: &BoardLayout,
        sample: Option<(f64, f64, bool)>,
        now_ms: i64,
    ) {
        if !self.session.color_eyedropper() || self.session.color_draft().is_none() {
            self.settings_gaze.eyedrop_gate = None;
            self.settings_gaze.eyedrop_left = false;
            self.settings_gaze.eyedrop_dwell.reset();
            self.settings_gaze.eyedrop_last_ms = -1;
            return;
        }
        if self.settings_gaze.eyedrop_gate.is_none() {
            if let Some(cell) = layout
                .targets
                .iter()
                .rev()
                .find(|target| target.id == "eyedrop")
            {
                self.settings_gaze.eyedrop_gate = Some(cell.rect);
                self.settings_gaze.eyedrop_left = false;
                self.settings_gaze.eyedrop_dwell.reset();
                self.settings_gaze
                    .eyedrop_dwell
                    .set_dwell_ms(self.session.mouse_move_dwell_ms());
                self.settings_gaze.eyedrop_last_ms = -1;
            }
        }
        let Some((x, y, true)) = sample else {
            return;
        };
        if let Some(gate) = self.settings_gaze.eyedrop_gate {
            if !self.settings_gaze.eyedrop_left {
                if gate.contains(x, y) {
                    return;
                }
                self.settings_gaze.eyedrop_left = true;
                self.settings_gaze.eyedrop_dwell.reset();
            }
        }
        let dt = if self.settings_gaze.eyedrop_last_ms < 0 {
            0.016
        } else {
            ((now_ms - self.settings_gaze.eyedrop_last_ms) as f64 / 1000.0).clamp(0.004, 0.08)
        };
        self.settings_gaze.eyedrop_last_ms = now_ms;
        if !self.settings_gaze.eyedrop_dwell.sample(x, y, dt) {
            return;
        }
        if let Some([r, g, b, _]) = crate::assist::sample_rgba(x.round() as i32, y.round() as i32) {
            let _ = self.session.apply_sampled_rgb(r, g, b);
        }
        self.session.end_color_eyedropper();
        self.settings_gaze.eyedrop_gate = None;
        self.settings_gaze.eyedrop_left = false;
        self.settings_gaze.eyedrop_dwell.reset();
    }
}
