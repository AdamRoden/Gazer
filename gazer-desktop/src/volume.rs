//! Speak-output master volume and the `caption="volume"` board slider.
//!
//! Matches Qt `SystemVolume` / `VolumeBoard`: 0–100, step 10, mute, and a
//! gaze drag that waits `kTrackLockMs` (or the cell's `scanGrace`) first.

use gazer_core::page::{BoardRect, BoardTarget};

/// Lowest master-volume percent.
pub const MIN: i32 = 0;
/// Highest master-volume percent.
pub const MAX: i32 = 100;
/// Nudge step used by `volume.inc` / `volume.dec`.
pub const STEP: i32 = 10;
/// Default arm time before a volume slider follows gaze.
pub const TRACK_LOCK_MS: i64 = 400;
const SLIDER_DEADZONE_PX: f64 = 40.0;
const SLIDER_MAX_NOTCHES: f64 = 3.0;
const PIXELS_PER_NOTCH: f64 = 80.0;

/// Clamp a percent into 0–100.
#[must_use]
pub fn clamp_percent(percent: i32) -> i32 {
    percent.clamp(MIN, MAX)
}

/// Live readout stamped onto volume sliders.
#[must_use]
pub fn format_percent(percent: i32) -> String {
    format!("{}%", clamp_percent(percent))
}

/// True for `role="slider"` `caption="volume"`.
#[must_use]
pub fn is_volume_slider(role: &str, caption: &str) -> bool {
    role.eq_ignore_ascii_case("slider") && caption.eq_ignore_ascii_case("volume")
}

/// Handle travel along a volume bar, matching the painted insets.
#[must_use]
pub fn volume_value_axis(cell: BoardRect) -> (f64, f64) {
    if cell.is_empty() {
        return (0.0, 1.0);
    }
    let track_h = (cell.h * 0.42).clamp(10.0, 22.0);
    let track_left = cell.x + 6.0;
    let track_w = (cell.w - 12.0).max(8.0);
    let inset = track_h * 0.5;
    let mut from = track_left + inset;
    let mut to = track_left + track_w - inset;
    if to <= from + 1.0 {
        let mid = track_left + track_w * 0.5;
        from = mid - 1.0;
        to = mid + 1.0;
    }
    (from, to)
}

/// Shared arm clock for the volume slider.
#[derive(Clone, Debug, Default)]
pub struct Lock {
    key: String,
    since_ms: i64,
}

impl Lock {
    pub fn clear(&mut self) {
        self.key.clear();
        self.since_ms = -1;
    }

    /// A changed id restarts at this sample. `grace_ms` <= 0 is already armed.
    #[must_use]
    pub fn arm(&mut self, id: &str, now_ms: i64, grace_ms: i32) -> f64 {
        if self.key != id {
            self.key = id.to_string();
            self.since_ms = now_ms;
        }
        if grace_ms <= 0 {
            return 1.0;
        }
        let elapsed = (now_ms - self.since_ms).max(0);
        if elapsed >= i64::from(grace_ms) {
            return 1.0;
        }
        elapsed as f64 / f64::from(grace_ms)
    }
}

/// Thumb drag state for a volume slider.
#[derive(Clone, Debug, Default)]
pub struct Drag {
    placed: bool,
    pos_px: f64,
    at_ms: i64,
}

impl Drag {
    #[must_use]
    pub fn new() -> Self {
        Self {
            placed: false,
            pos_px: 0.0,
            at_ms: -1,
        }
    }
}

/// Absolute thumb position along the track.
#[must_use]
pub fn move_thumb(
    drag: &mut Drag,
    gaze_px: f64,
    thumb_px: f64,
    mut track0: f64,
    mut track1: f64,
    now_ms: i64,
) -> f64 {
    if track1 < track0 {
        std::mem::swap(&mut track0, &mut track1);
    }
    let dt = if drag.at_ms < 0 {
        0.016
    } else {
        ((now_ms - drag.at_ms) as f64 / 1000.0).clamp(0.004, 0.05)
    };
    drag.at_ms = now_ms;
    if track1 - track0 <= 1.0 {
        drag.placed = false;
        return thumb_px;
    }
    let set = gaze_px.clamp(track0, track1);
    let error = set - thumb_px;
    let dist = error.abs();
    let end = if error >= 0.0 { track1 } else { track0 };
    let span = (end - thumb_px).abs();
    let zone = SLIDER_DEADZONE_PX.min(span * 0.35);
    if !(dist > zone && span > 0.5) {
        drag.placed = false;
        return thumb_px;
    }
    if !drag.placed {
        drag.placed = true;
        drag.pos_px = thumb_px;
    }
    let gain = ((dist - zone) / (span - zone).max(1.0)).clamp(0.0, 1.0);
    let rate = SLIDER_MAX_NOTCHES * PIXELS_PER_NOTCH * gain;
    let sign = if error > 0.0 { 1.0 } else { -1.0 };
    let step = sign * dist.min(rate * dt);
    drag.pos_px = (drag.pos_px + step).clamp(track0, track1);
    drag.pos_px
}

/// Gaze hit on the front volume slider.
#[derive(Clone, Debug)]
pub struct Gaze {
    pub key: String,
    pub arm: f64,
    pub ready: bool,
    pub gaze_px: f64,
    pub track0: f64,
    pub track1: f64,
}

/// Front volume slider under `gaze`. A miss leaves `arm` so the caller can release.
#[must_use]
pub fn gaze_at(
    targets: &[BoardTarget],
    gaze_x: f64,
    gaze_y: f64,
    now_ms: i64,
    arm: &mut Lock,
) -> Option<Gaze> {
    for target in targets.iter().rev() {
        let cell = if target.rect.is_empty() {
            target.dwell
        } else {
            target.rect
        };
        if cell.is_empty() || !cell.contains(gaze_x, gaze_y) {
            continue;
        }
        if !is_volume_slider(&target.role, &target.caption) {
            return None;
        }
        let key = format!("{}:{}", target.page_id, target.id);
        let grace = target.scan_ms.unwrap_or(TRACK_LOCK_MS as i32);
        let progress = arm.arm(&key, now_ms, grace);
        let (track0, track1) = volume_value_axis(cell);
        return Some(Gaze {
            key,
            gaze_px: gaze_x,
            track0,
            track1,
            ready: progress >= 1.0,
            arm: progress,
        });
    }
    None
}

/// Stamp every volume slider label. Used by tests and live paint.
pub fn stamp_label(role: &str, caption: &str, label: &mut String, percent: i32) {
    if is_volume_slider(role, caption) {
        *label = format_percent(percent);
    }
}

/// Mockable master-volume endpoint.
pub struct SystemVolume {
    device_key: String,
    bound_id: String,
    mock_percent: i32,
    mock_muted: bool,
    use_mock: bool,
    #[cfg(windows)]
    win: win::Endpoint,
}

impl Default for SystemVolume {
    fn default() -> Self {
        Self::open()
    }
}

impl SystemVolume {
    /// Open the default Speak endpoint. Tests and machines without WASAPI use a mock.
    #[must_use]
    pub fn open() -> Self {
        let mut vol = Self {
            device_key: String::new(),
            bound_id: String::new(),
            mock_percent: 50,
            mock_muted: false,
            use_mock: !cfg!(windows) || cfg!(test),
            #[cfg(windows)]
            win: win::Endpoint::new(),
        };
        if !vol.use_mock {
            let _ = vol.retarget();
            if vol.bound_id.is_empty() {
                vol.use_mock = true;
            }
        }
        vol
    }

    /// In-memory endpoint for unit tests.
    #[cfg(test)]
    #[must_use]
    pub fn mock() -> Self {
        Self {
            device_key: String::new(),
            bound_id: "mock".to_string(),
            mock_percent: 50,
            mock_muted: false,
            use_mock: true,
            #[cfg(windows)]
            win: win::Endpoint::new(),
        }
    }

    /// Bind `speechOutputId`. Empty selects the Windows default.
    pub fn set_device_key(&mut self, key: &str) -> bool {
        let next = key.trim().to_string();
        if next == self.device_key && (!self.bound_id.is_empty() || self.use_mock) {
            return true;
        }
        self.device_key = next;
        if self.use_mock {
            self.bound_id = if self.device_key.is_empty() {
                "mock".to_string()
            } else {
                self.device_key.clone()
            };
            return true;
        }
        self.retarget()
    }

    #[cfg(test)]
    #[must_use]
    pub fn bound_endpoint_id(&self) -> &str {
        &self.bound_id
    }

    #[must_use]
    pub fn percent(&self) -> i32 {
        if self.muted() {
            return 0;
        }
        if self.use_mock {
            return clamp_percent(self.mock_percent);
        }
        #[cfg(windows)]
        {
            self.win.percent()
        }
        #[cfg(not(windows))]
        {
            clamp_percent(self.mock_percent)
        }
    }

    #[must_use]
    pub fn muted(&self) -> bool {
        if self.use_mock {
            return self.mock_muted;
        }
        #[cfg(windows)]
        {
            self.win.muted()
        }
        #[cfg(not(windows))]
        {
            self.mock_muted
        }
    }

    /// 0–100 scalar. Unmutes.
    pub fn set_percent(&mut self, percent: i32) -> bool {
        let p = clamp_percent(percent);
        if self.use_mock {
            self.mock_muted = false;
            self.mock_percent = p;
            return true;
        }
        #[cfg(windows)]
        {
            if !self.ensure_endpoint() {
                return false;
            }
            self.win.set_percent(p)
        }
        #[cfg(not(windows))]
        {
            let _ = p;
            false
        }
    }

    pub fn set_muted(&mut self, on: bool) -> bool {
        if self.use_mock {
            self.mock_muted = on;
            return true;
        }
        #[cfg(windows)]
        {
            if !self.ensure_endpoint() {
                return false;
            }
            self.win.set_muted(on)
        }
        #[cfg(not(windows))]
        {
            let _ = on;
            false
        }
    }

    /// ±10. Unmutes on increase. Mute + down is a no-op success.
    pub fn nudge(&mut self, dir: i32) -> bool {
        if dir == 0 {
            return false;
        }
        if self.muted() {
            if dir < 0 {
                return true;
            }
            return self.set_muted(false);
        }
        self.set_percent(self.percent() + if dir > 0 { STEP } else { -STEP })
    }

    fn retarget(&mut self) -> bool {
        #[cfg(windows)]
        {
            if self.use_mock {
                return true;
            }
            let resolved = crate::audio_out::resolve_output_id(&self.device_key);
            match self.win.open(&resolved) {
                Some(id) => {
                    self.bound_id = id;
                    true
                }
                None => {
                    self.bound_id.clear();
                    false
                }
            }
        }
        #[cfg(not(windows))]
        {
            true
        }
    }

    #[cfg(windows)]
    fn ensure_endpoint(&mut self) -> bool {
        if self.win.is_open() {
            return true;
        }
        self.retarget()
    }
}

/// Apply a `volume.*` command. Returns the status note.
pub fn apply_command(volume: &mut SystemVolume, name: &str) -> Option<String> {
    let name = name.trim();
    match name {
        "volume.dec" | "compose.volume.dec" | "volume.down" => {
            let _ = volume.nudge(-1);
            Some("Volume down".to_string())
        }
        "volume.inc" | "compose.volume.inc" | "volume.up" => {
            let _ = volume.nudge(1);
            Some("Volume up".to_string())
        }
        "volume.mute" => {
            let next = !volume.muted();
            let _ = volume.set_muted(next);
            Some(if next {
                "Volume mute".to_string()
            } else {
                "Volume unmute".to_string()
            })
        }
        "volume.set" => Some(format_percent(volume.percent())),
        other if other.starts_with("volume.set.") => {
            let tail = other.trim_start_matches("volume.set.");
            if let Ok(percent) = tail.parse::<i32>() {
                let _ = volume.set_percent(percent);
                Some(format_percent(volume.percent()))
            } else {
                Some("Volume".to_string())
            }
        }
        _ => None,
    }
}

#[cfg(windows)]
mod win {
    use super::clamp_percent;
    use windows::core::HSTRING;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    pub struct Endpoint {
        volume: Option<IAudioEndpointVolume>,
        com_init: bool,
    }

    impl Endpoint {
        pub fn new() -> Self {
            Self {
                volume: None,
                com_init: false,
            }
        }

        pub fn is_open(&self) -> bool {
            self.volume.is_some()
        }

        pub fn open(&mut self, device_id: &str) -> Option<String> {
            self.volume = None;
            unsafe {
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                if hr.is_ok() && hr.0 == 0 {
                    self.com_init = true;
                }
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
                let device = if device_id.trim().is_empty() {
                    enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?
                } else {
                    match enumerator.GetDevice(&HSTRING::from(device_id)) {
                        Ok(found) => found,
                        Err(_) => enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?,
                    }
                };
                let id = device
                    .GetId()
                    .ok()
                    .and_then(|value| value.to_string().ok())
                    .unwrap_or_default();
                let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
                self.volume = Some(volume);
                Some(if id.is_empty() {
                    "default".to_string()
                } else {
                    id
                })
            }
        }

        pub fn percent(&self) -> i32 {
            let Some(endpoint) = self.volume.as_ref() else {
                return 0;
            };
            unsafe {
                if endpoint.GetMute().map(|m| m.0 != 0).unwrap_or(false) {
                    return 0;
                }
                let scalar = endpoint.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                clamp_percent((f64::from(scalar) * 100.0).round() as i32)
            }
        }

        pub fn muted(&self) -> bool {
            self.volume
                .as_ref()
                .and_then(|endpoint| unsafe { endpoint.GetMute() }.ok())
                .map(|m| m.0 != 0)
                .unwrap_or(false)
        }

        pub fn set_percent(&self, percent: i32) -> bool {
            let Some(endpoint) = self.volume.as_ref() else {
                return false;
            };
            unsafe {
                if endpoint
                    .SetMute(windows::Win32::Foundation::BOOL(0), std::ptr::null())
                    .is_err()
                {
                    return false;
                }
                endpoint
                    .SetMasterVolumeLevelScalar(percent as f32 / 100.0, std::ptr::null())
                    .is_ok()
            }
        }

        pub fn set_muted(&self, on: bool) -> bool {
            let Some(endpoint) = self.volume.as_ref() else {
                return false;
            };
            unsafe {
                endpoint
                    .SetMute(
                        windows::Win32::Foundation::BOOL(if on { 1 } else { 0 }),
                        std::ptr::null(),
                    )
                    .is_ok()
            }
        }
    }

    impl Drop for Endpoint {
        fn drop(&mut self) {
            self.volume = None;
            if self.com_init {
                unsafe {
                    windows::Win32::System::Com::CoUninitialize();
                }
                self.com_init = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::page::BoardTarget;

    fn slider(id: &str, rect: BoardRect) -> BoardTarget {
        BoardTarget {
            id: id.to_string(),
            label: "50%".to_string(),
            rect,
            interactive: false,
            background: String::new(),
            foreground: String::new(),
            dwell: rect,
            scan_ms: Some(0),
            activation: None,
            page_id: "page".to_string(),
            effects: Vec::new(),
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
            caption: "volume".to_string(),
            role: "slider".to_string(),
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
        }
    }

    fn key(id: &str, rect: BoardRect) -> BoardTarget {
        let mut t = slider(id, rect);
        t.role.clear();
        t.caption.clear();
        t.interactive = true;
        t.label = "a".to_string();
        t
    }

    #[test]
    fn clamp_mute_step_and_commands() {
        assert_eq!(clamp_percent(-4), 0);
        assert_eq!(clamp_percent(140), 100);
        assert_eq!(format_percent(37), "37%");
        let mut vol = SystemVolume::mock();
        assert!(vol.set_percent(40));
        assert_eq!(vol.percent(), 40);
        assert_eq!(vol.bound_endpoint_id(), "mock");
        assert!(vol.set_device_key("speakers"));
        assert_eq!(vol.bound_endpoint_id(), "speakers");
        assert!(vol.nudge(1));
        assert_eq!(vol.percent(), 50);
        assert!(vol.nudge(-1));
        assert_eq!(vol.percent(), 40);
        assert_eq!(
            apply_command(&mut vol, "volume.up").as_deref(),
            Some("Volume up")
        );
        assert_eq!(vol.percent(), 50);
        assert_eq!(
            apply_command(&mut vol, "volume.down").as_deref(),
            Some("Volume down")
        );
        assert_eq!(vol.percent(), 40);
        assert!(vol.set_muted(true));
        assert!(vol.muted());
        assert_eq!(vol.percent(), 0);
        assert!(vol.nudge(-1));
        assert!(vol.muted());
        assert!(vol.nudge(1));
        assert!(!vol.muted());
        assert_eq!(
            apply_command(&mut vol, "volume.set.25").as_deref(),
            Some("25%")
        );
        assert_eq!(vol.percent(), 25);
        apply_command(&mut vol, "volume.mute");
        assert!(vol.muted());
        apply_command(&mut vol, "volume.mute");
        assert!(!vol.muted());
    }

    #[test]
    fn stamp_writes_volume_sliders_only() {
        let mut label = "50%".to_string();
        stamp_label("slider", "volume", &mut label, 37);
        assert_eq!(label, "37%");
        let mut other = "a".to_string();
        stamp_label("", "", &mut other, 37);
        assert_eq!(other, "a");
    }

    #[test]
    fn slider_follows_gaze_after_grace() {
        let bar = BoardRect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 40.0,
        };
        let mut vol = slider("vol", bar);
        vol.scan_ms = Some(2000);
        let mut arm = Lock::default();
        let start = gaze_at(&[vol.clone()], 80.0, 20.0, 0, &mut arm).unwrap();
        assert!(!start.ready);
        assert_eq!(start.arm, 0.0);
        let mid = gaze_at(&[vol.clone()], 80.0, 20.0, 1000, &mut arm).unwrap();
        assert!(!mid.ready);
        assert!(mid.arm > 0.45 && mid.arm < 0.55);
        let armed = gaze_at(&[vol.clone()], 80.0, 20.0, 2000, &mut arm).unwrap();
        assert!(armed.ready);
        assert!(gaze_at(&[vol], -10.0, -10.0, 2500, &mut arm).is_none());
    }

    #[test]
    fn front_key_blocks_the_slider() {
        let bar = BoardRect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 40.0,
        };
        let targets = [slider("vol", bar), key("key", bar)];
        let mut arm = Lock::default();
        assert!(gaze_at(&targets, 50.0, 20.0, 0, &mut arm).is_none());
    }

    #[test]
    fn drag_uses_slider_rate() {
        fn drag_thumb(thumb: f64, gaze: f64, frames: i32) -> f64 {
            let mut drag = Drag::new();
            let mut pos = thumb;
            for i in 0..frames {
                pos = move_thumb(&mut drag, gaze, pos, 0.0, 400.0, i64::from(i) * 16);
            }
            pos
        }
        assert_eq!(drag_thumb(100.0, 140.0, 30), 100.0);
        let from_low = drag_thumb(100.0, 400.0, 8);
        let from_high = drag_thumb(300.0, 400.0, 8);
        assert!(from_low - 100.0 > 25.0);
        assert!(from_high - 300.0 > 25.0);
        assert!((from_low - 100.0 - (from_high - 300.0)).abs() < 1.0);
        assert!(drag_thumb(390.0, 400.0, 8) > 399.0);
        let partway = drag_thumb(0.0, 200.0, 8);
        let at_end = drag_thumb(0.0, 400.0, 8);
        assert!(partway > 5.0);
        assert!(partway < at_end * 0.6);
    }
}
