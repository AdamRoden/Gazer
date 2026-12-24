//! Apply `headPoseMaps` from the Qt settings file.
//!
//! The switch defaults off. Mouse and scroll steps use the same curve eval as
//! `evalHeadPoseMaps`. Joystick axes go to the virtual pad when it connects.
//! Tracking loss and disable zero those axes and drop command latches, matching
//! Qt `HeadPoseMapper::zeroJoystick`.

use gazer_core::{eval_maps, HeadConfig, HeadState};

use crate::gaze::Tracker;
use crate::inject;
use crate::vigem;

const STICK_AXES: [&str; 4] = ["lx", "ly", "rx", "ry"];

pub struct Drive {
    config: HeadConfig,
    state: HeadState,
    last_s: Option<f64>,
    gaze_offset: (f64, f64),
    driven: [bool; 4],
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
            driven: [false; 4],
        }
    }

    pub fn apply(&mut self, config: HeadConfig) {
        if self.config != config {
            self.config = config;
            self.state = HeadState::default();
        }
        if !self.config.enabled {
            self.release_output();
        }
    }

    pub fn config(&self) -> &HeadConfig {
        &self.config
    }

    pub fn recenter(&mut self, pose: gazer_core::Pose) {
        self.config.recenter(&pose);
        self.state = HeadState::default();
        self.release_output();
    }

    pub fn gaze_offset(&self) -> (f64, f64) {
        self.gaze_offset
    }

    pub fn tick(&mut self, tracker: &Tracker, now_s: f64) -> Vec<String> {
        if !self.config.enabled {
            self.last_s = Some(now_s);
            self.release_output();
            return Vec::new();
        }
        let Some(pose) = tracker.head() else {
            self.last_s = Some(now_s);
            self.release_output();
            return Vec::new();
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
        let mut seen = [false; 4];
        for (axis, value) in out.axes {
            if let Some(index) = stick_index(axis) {
                seen[index] = true;
                self.driven[index] = true;
            }
            let _ = vigem::set_axis(axis, value);
        }
        for (index, axis) in STICK_AXES.iter().enumerate() {
            if self.driven[index] && !seen[index] {
                let _ = vigem::set_axis(axis, 0.0);
                self.driven[index] = false;
            }
        }
        out.commands
    }

    /// Zero every stick this mapper drove and drop command latches.
    pub fn release_output(&mut self) {
        self.gaze_offset = (0.0, 0.0);
        self.state = HeadState::default();
        for (index, axis) in STICK_AXES.iter().enumerate() {
            if self.driven[index] {
                let _ = vigem::set_axis(axis, 0.0);
                self.driven[index] = false;
            }
        }
    }
}

fn stick_index(axis: &str) -> Option<usize> {
    STICK_AXES.iter().position(|name| *name == axis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::HeadConfig;

    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn disable_zeros_sticks_and_clears_latches() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        vigem::reset_test_axes();
        let mut drive = Drive {
            config: HeadConfig {
                enabled: true,
                ..HeadConfig::default()
            },
            state: HeadState::default(),
            last_s: None,
            gaze_offset: (1.0, 2.0),
            driven: [true, true, false, false],
        };
        let _ = vigem::set_axis("lx", 0.8);
        let _ = vigem::set_axis("ly", -0.4);
        drive.apply(HeadConfig {
            enabled: false,
            ..HeadConfig::default()
        });
        assert_eq!(drive.gaze_offset(), (0.0, 0.0));
        assert_eq!(vigem::test_axis("lx"), Some(0.0));
        assert_eq!(vigem::test_axis("ly"), Some(0.0));
        assert_eq!(vigem::test_axis("rx"), None);
        assert_eq!(vigem::test_axis("ry"), None);
    }

    #[test]
    fn tracking_loss_zeros_sticks() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        vigem::reset_test_axes();
        let mut drive = Drive {
            config: HeadConfig {
                enabled: true,
                ..HeadConfig::default()
            },
            state: HeadState::default(),
            last_s: None,
            gaze_offset: (3.0, 4.0),
            driven: [true, false, true, false],
        };
        let _ = vigem::set_axis("lx", 0.5);
        let _ = vigem::set_axis("rx", -0.7);
        drive.release_output();
        assert_eq!(drive.gaze_offset(), (0.0, 0.0));
        assert_eq!(vigem::test_axis("lx"), Some(0.0));
        assert_eq!(vigem::test_axis("rx"), Some(0.0));
        let tracker = Tracker::start();
        if tracker.head().is_none() {
            drive.driven[1] = true;
            let _ = vigem::set_axis("ly", 0.9);
            let commands = drive.tick(&tracker, 1.0);
            assert!(commands.is_empty());
            assert_eq!(vigem::test_axis("ly"), Some(0.0));
            // Subsequent idle ticks do not overwrite sticks driven by other tools.
            let _ = vigem::set_axis("ly", 0.6);
            let _ = drive.tick(&tracker, 2.0);
            assert_eq!(vigem::test_axis("ly"), Some(0.6));
        }
    }
}
