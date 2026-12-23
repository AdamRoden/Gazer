//! Apply `headPoseMaps` from the Qt settings file.
//!
//! The switch defaults off. Mouse and scroll steps use the same curve eval as
//! `evalHeadPoseMaps`. Joystick axes go to the virtual pad when it connects.

use gazer_core::mapping::MappingProfile;
use gazer_core::{eval_maps, HeadConfig, HeadState};

use crate::gaze::Tracker;
use crate::inject;
use crate::vigem;

pub struct Drive {
    config: HeadConfig,
    state: HeadState,
    last_s: Option<f64>,
    gaze_offset: (f64, f64),
}

impl Drive {
    pub fn load() -> Self {
        let config = crate::settings::settings_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| HeadConfig::from_json(&text))
            .unwrap_or_default();
        Self {
            config,
            state: HeadState::default(),
            last_s: None,
            gaze_offset: (0.0, 0.0),
        }
    }

    pub fn apply(&mut self, config: HeadConfig) {
        if self.config != config {
            self.config = config;
            self.state = HeadState::default();
        }
    }

    pub fn config(&self) -> &HeadConfig {
        &self.config
    }

    pub fn recenter(&mut self, pose: gazer_core::Pose) {
        self.config.recenter(&pose);
        self.state = HeadState::default();
    }

    pub fn gaze_offset(&self) -> (f64, f64) {
        self.gaze_offset
    }

    pub fn tick(&mut self, tracker: &Tracker, profile: &MappingProfile, now_s: f64) {
        let Some(pose) = tracker.head() else {
            self.last_s = Some(now_s);
            self.gaze_offset = (0.0, 0.0);
            return;
        };
        let dt_ms = self
            .last_s
            .map(|last| ((now_s - last) * 1000.0).round() as i64)
            .unwrap_or(16)
            .clamp(0, 250);
        self.last_s = Some(now_s);
        let out = eval_maps(&self.config, &pose, dt_ms, &mut self.state);
        self.gaze_offset = (out.gaze_x, out.gaze_y);
        if out.mouse_dx != 0 || out.mouse_dy != 0 {
            let _ = inject::move_by(out.mouse_dx, out.mouse_dy);
        }
        if out.scroll_v != 0 {
            let _ = inject::wheel_units(out.scroll_v, false);
        }
        if out.scroll_h != 0 {
            let _ = inject::wheel_units(out.scroll_h, true);
        }
        for (axis, value) in out.axes {
            let _ = vigem::set_axis(axis, value);
        }
        for name in out.commands {
            let _ = inject::run(profile, &name);
        }
    }
}
