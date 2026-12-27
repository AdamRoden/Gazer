//! Volume drag, color-field picking, and phrase-word grow for one board frame.

use gazer_core::page::BoardLayout;

use crate::actions::Phrase;

use super::BoardView;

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
    ) {
        if self.session.color_draft().is_none() {
            return;
        }
        let Some((x, y, true)) = sample else {
            return;
        };
        for target in &layout.targets {
            if !target.rect.contains(x, y) {
                continue;
            }
            if target.role.eq_ignore_ascii_case("colorfield") || target.id.ends_with("colorfield") {
                self.session.pick_color_field(target.rect, x, y);
                return;
            }
            if target.id.ends_with("track_h") || target.id.ends_with("track_a") {
                let t = ((x - target.rect.x) / target.rect.w.max(1.0)).clamp(0.0, 1.0);
                let channel = if target.id.ends_with("track_h") {
                    "h"
                } else {
                    "a"
                };
                self.session.pick_color_slider(channel, t);
                return;
            }
        }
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
}
