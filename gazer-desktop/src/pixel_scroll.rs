//! Pixel-level scroll of the window under the cursor.
//!
//! Matches Qt `PixelScroller`: classify the HWND, then drain a logical-pixel
//! remainder through high-res wheel, Scintilla, ListView, pixel scrollbars,
//! UI Automation, or sub-notch `MOUSEEVENTF_WHEEL`.

#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

/// Logical pixels treated as one mouse-wheel notch.
pub const PIXELS_PER_NOTCH: f64 = 80.0;
/// `WHEEL_DELTA` units in one notch.
pub const WHEEL_UNITS_PER_NOTCH: i32 = 120;
/// Cursor cell size used to cache a probe.
#[cfg(any(windows, test))]
pub const PROBE_CELL_PX: i32 = 8;
/// How long a probe stays valid.
#[cfg(any(windows, test))]
pub const PROBE_TTL: Duration = Duration::from_millis(80);

#[cfg(windows)]
const SCI_LINESCROLL: u32 = 2168;
#[cfg(windows)]
const SCI_TEXTHEIGHT: u32 = 2279;
#[cfg(windows)]
const SCI_SETXOFFSET: u32 = 2397;
#[cfg(windows)]
const SCI_GETXOFFSET: u32 = 2398;
#[cfg(windows)]
const LVM_SCROLL: u32 = 0x1014;
#[cfg(windows)]
const UIA_NO_SCROLL: f64 = -1.0;
#[cfg(windows)]
const UIA_MIN_PCT_PER_PX: f64 = 0.5;

/// Chromium / Firefox / IE class names. `Intermediate D3D Window` is not a match.
#[cfg(any(windows, test))]
#[must_use]
pub fn class_looks_like_high_res_wheel(cls: &str) -> bool {
    let lower = cls.to_ascii_lowercase();
    lower.starts_with("chrome_")
        || lower.starts_with("mozilla")
        || lower == "ieframe"
        || lower == "internet explorer_server"
}

/// Drain leftover look-to pixels into high-resolution wheel units.
pub fn take_wheel_units(rem_px: &mut f64, min_abs_units: i32) -> i32 {
    let step = min_abs_units.max(1);
    let k = f64::from(WHEEL_UNITS_PER_NOTCH) / PIXELS_PER_NOTCH;
    let units = *rem_px * k;
    if units.abs() < f64::from(step) {
        return 0;
    }
    let mut v = units as i32;
    v -= v % step;
    if v == 0 {
        return 0;
    }
    *rem_px = (units - f64::from(v)) / k;
    v
}

/// Integer part toward zero. Remainder stays in `acc`.
#[cfg(any(windows, test))]
#[must_use]
pub fn take_toward_zero(acc: &mut f64) -> i32 {
    let v = *acc as i32;
    *acc -= f64::from(v);
    v
}

/// Convert logical pixels to device pixels, leaving the fractional remainder.
#[cfg(any(windows, test))]
#[must_use]
pub fn take_device_px(logical: &mut f64, scale: f64) -> i32 {
    let scale = if scale > 0.1 { scale } else { 1.0 };
    let mut device = *logical * scale;
    let px = take_toward_zero(&mut device);
    *logical = device / scale;
    px
}

/// Put unused device pixels back into the logical remainder.
#[cfg(any(windows, test))]
pub fn put_device_px(logical: &mut f64, px: i32, scale: f64) {
    let scale = if scale > 0.1 { scale } else { 1.0 };
    *logical += f64::from(px) / scale;
}

/// Pixel-like scrollbar: page is at least two-thirds of the client extent.
#[cfg(any(windows, test))]
#[must_use]
pub fn looks_like_pixel_bar(page: u32, client_extent: i32) -> bool {
    page != 0 && client_extent > 0 && page >= (client_extent as u32) * 2 / 3
}

/// Highest reachable scroll position for a `SCROLLINFO`.
#[cfg(any(windows, test))]
#[must_use]
pub fn max_scroll_pos(min: i32, max: i32, page: u32) -> i32 {
    let page = page as i32;
    let mut max_pos = max - if page > 0 { page - 1 } else { 0 };
    if max_pos < min {
        max_pos = min;
    }
    max_pos
}

/// Quantize a screen point into a probe cell.
#[cfg(any(windows, test))]
#[must_use]
pub fn cursor_cell(x: i32, y: i32) -> (i32, i32) {
    (x.div_euclid(PROBE_CELL_PX), y.div_euclid(PROBE_CELL_PX))
}

/// How the target under the cursor wants to be scrolled.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollKind {
    HighResWheel,
    Scintilla,
    ListView,
    Fallback,
}

/// Classify a window class chain. `classes` is leaf-to-root.
#[cfg(any(windows, test))]
#[must_use]
pub fn classify_classes(classes: &[&str]) -> ScrollKind {
    if classes
        .iter()
        .any(|cls| class_looks_like_high_res_wheel(cls))
    {
        return ScrollKind::HighResWheel;
    }
    for cls in classes.iter().take(8) {
        if cls.eq_ignore_ascii_case("SysListView32") {
            return ScrollKind::ListView;
        }
        if cls.len() >= 9 && cls[..9].eq_ignore_ascii_case("Scintilla") {
            return ScrollKind::Scintilla;
        }
    }
    ScrollKind::Fallback
}

/// Cached probe of the window under the cursor.
#[cfg(any(windows, test))]
#[derive(Clone, Debug)]
pub struct ProbeCache {
    hwnd: isize,
    cell: (i32, i32),
    at: Instant,
    kind: ScrollKind,
    target: isize,
}

#[cfg(any(windows, test))]
impl ProbeCache {
    #[must_use]
    pub fn new() -> Self {
        Self {
            hwnd: 0,
            cell: (i32::MIN, i32::MIN),
            at: Instant::now()
                .checked_sub(PROBE_TTL)
                .unwrap_or_else(Instant::now),
            kind: ScrollKind::Fallback,
            target: 0,
        }
    }

    /// True when `(hwnd, cursor cell)` is still the cached probe.
    #[must_use]
    pub fn hit(&self, hwnd: isize, cursor: (i32, i32), now: Instant) -> bool {
        self.hwnd != 0
            && self.hwnd == hwnd
            && self.cell == cursor_cell(cursor.0, cursor.1)
            && now.saturating_duration_since(self.at) < PROBE_TTL
    }

    pub fn store(
        &mut self,
        hwnd: isize,
        cursor: (i32, i32),
        kind: ScrollKind,
        target: isize,
        now: Instant,
    ) {
        self.hwnd = hwnd;
        self.cell = cursor_cell(cursor.0, cursor.1);
        self.kind = kind;
        self.target = target;
        self.at = now;
    }

    pub fn clear(&mut self) {
        self.hwnd = 0;
        self.target = 0;
        self.kind = ScrollKind::Fallback;
        self.cell = (i32::MIN, i32::MIN);
    }

    #[cfg(windows)]
    #[must_use]
    pub fn kind(&self) -> ScrollKind {
        self.kind
    }

    #[cfg(windows)]
    #[must_use]
    pub fn target(&self) -> isize {
        self.target
    }
}

#[cfg(any(windows, test))]
impl Default for ProbeCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Live pixel scroller. Windows talks to the HWND under the cursor; other
/// platforms keep the remainder machine and drain high-res wheel units.
pub struct PixelScroller {
    rem_x: f64,
    rem_y: f64,
    #[cfg(windows)]
    probe: ProbeCache,
    #[cfg(windows)]
    last_target: isize,
    #[cfg(windows)]
    win: win::WinState,
}

impl Default for PixelScroller {
    fn default() -> Self {
        Self::new()
    }
}

impl PixelScroller {
    #[must_use]
    pub fn new() -> Self {
        Self {
            rem_x: 0.0,
            rem_y: 0.0,
            #[cfg(windows)]
            probe: ProbeCache::new(),
            #[cfg(windows)]
            last_target: 0,
            #[cfg(windows)]
            win: win::WinState::new(),
        }
    }

    /// Positive `dy` is away from the user (up). Positive `dx` is right.
    pub fn scroll_by(&mut self, dx: f64, dy: f64) -> Result<(), String> {
        if dx == 0.0 && dy == 0.0 {
            return Ok(());
        }
        self.rem_x += dx;
        self.rem_y += dy;
        #[cfg(windows)]
        {
            self.drain_windows()
        }
        #[cfg(not(windows))]
        {
            self.drain_wheel(1)
        }
    }

    /// Release an in-progress thumb drag and drop the probe cache.
    pub fn lift(&mut self) {
        #[cfg(windows)]
        {
            self.win.lift();
            self.probe.clear();
        }
    }

    /// Lift plus drop remainder and UIA / hwnd state.
    pub fn reset(&mut self) {
        self.lift();
        #[cfg(windows)]
        {
            self.win.reset_uia();
            self.last_target = 0;
            self.probe.clear();
        }
        self.rem_x = 0.0;
        self.rem_y = 0.0;
    }

    #[cfg(test)]
    #[must_use]
    pub fn remainder(&self) -> (f64, f64) {
        (self.rem_x, self.rem_y)
    }

    fn drain_wheel(&mut self, min_abs_units: i32) -> Result<(), String> {
        let v = take_wheel_units(&mut self.rem_y, min_abs_units);
        let h = take_wheel_units(&mut self.rem_x, min_abs_units);
        if v != 0 {
            crate::inject::wheel_units(v, false)?;
        }
        if h != 0 {
            crate::inject::wheel_units(h, true)?;
        }
        Ok(())
    }

    #[cfg(windows)]
    fn drain_windows(&mut self) -> Result<(), String> {
        let probe = win::probe_target(&mut self.probe);
        if probe.target != 0 && self.last_target != 0 && probe.target != self.last_target {
            self.win.lift();
            self.win.reset_uia();
            self.rem_x = 0.0;
            self.rem_y = 0.0;
        }
        if probe.target != 0 {
            self.last_target = probe.target;
        }
        match probe.kind {
            ScrollKind::HighResWheel => self.drain_wheel(1),
            ScrollKind::Scintilla => {
                win::drain_scintilla(probe.hwnd, &mut self.rem_x, &mut self.rem_y);
                Ok(())
            }
            ScrollKind::ListView => {
                win::drain_list_view(probe.hwnd, &mut self.rem_x, &mut self.rem_y);
                Ok(())
            }
            ScrollKind::Fallback => self.drain_fallback(probe.hwnd),
        }
    }

    #[cfg(windows)]
    fn drain_fallback(&mut self, hwnd: windows::Win32::Foundation::HWND) -> Result<(), String> {
        let scale = win::dpi_scale(hwnd);
        let mut dx = take_device_px(&mut self.rem_x, scale);
        let mut dy = take_device_px(&mut self.rem_y, scale);
        if dx == 0 && dy == 0 {
            return Ok(());
        }
        if !hwnd.is_invalid() {
            self.win.drain_pixel_bars(hwnd, &mut dx, &mut dy);
            if dx == 0 && dy == 0 {
                return Ok(());
            }
            let _ = self.win.drain_uia(hwnd, &mut dx, &mut dy);
            if dx == 0 && dy == 0 {
                return Ok(());
            }
        }
        put_device_px(&mut self.rem_x, dx, scale);
        put_device_px(&mut self.rem_y, dy, scale);
        self.drain_wheel(1)
    }
}

#[cfg(windows)]
#[path = "pixel_scroll_win.rs"]
mod win;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_res_classes_match_qt() {
        assert!(class_looks_like_high_res_wheel("Chrome_WidgetWin_1"));
        assert!(class_looks_like_high_res_wheel("MozillaWindowClass"));
        assert!(class_looks_like_high_res_wheel("IEFrame"));
        assert!(!class_looks_like_high_res_wheel("Intermediate D3D Window"));
        assert_eq!(
            classify_classes(&["Chrome_RenderWidgetHostHWND", "Chrome_WidgetWin_1"]),
            ScrollKind::HighResWheel
        );
        assert_eq!(
            classify_classes(&["Scintilla", "Notepad++"]),
            ScrollKind::Scintilla
        );
        assert_eq!(
            classify_classes(&["SysListView32", "CabinetWClass"]),
            ScrollKind::ListView
        );
        assert_eq!(classify_classes(&["Notepad"]), ScrollKind::Fallback);
    }

    #[test]
    fn wheel_units_keep_the_fraction() {
        let mut rem = 40.0;
        assert_eq!(take_wheel_units(&mut rem, 1), 60);
        assert!(rem.abs() < 1e-9);
        rem = 10.0;
        assert_eq!(take_wheel_units(&mut rem, 1), 15);
        rem = 0.4;
        assert_eq!(take_wheel_units(&mut rem, 1), 0);
        assert!((rem - 0.4).abs() < 1e-9);
    }

    #[test]
    fn pixel_bar_and_scroll_range() {
        assert!(looks_like_pixel_bar(800, 900));
        assert!(!looks_like_pixel_bar(10, 900));
        assert!(!looks_like_pixel_bar(0, 900));
        assert_eq!(max_scroll_pos(0, 100, 10), 91);
        assert_eq!(max_scroll_pos(0, 5, 20), 0);
    }

    #[test]
    fn probe_cache_hits_the_same_cell_briefly() {
        let mut cache = ProbeCache::new();
        let now = Instant::now();
        cache.store(42, (17, 9), ScrollKind::Scintilla, 7, now);
        assert!(cache.hit(42, (18, 10), now));
        assert!(!cache.hit(42, (40, 10), now));
        assert!(!cache.hit(99, (17, 9), now));
        assert!(!cache.hit(42, (17, 9), now + PROBE_TTL + Duration::from_millis(1)));
        cache.clear();
        assert!(!cache.hit(42, (17, 9), now));
    }

    #[test]
    fn remainder_accumulates_until_reset() {
        let mut scroller = PixelScroller::new();
        scroller.scroll_by(0.2, 0.2).unwrap();
        let (x, y) = scroller.remainder();
        assert!(x > 0.0 && y > 0.0);
        scroller.reset();
        assert_eq!(scroller.remainder(), (0.0, 0.0));
    }

    #[test]
    fn device_px_round_trip() {
        let mut logical = 1.6;
        let px = take_device_px(&mut logical, 1.5);
        assert_eq!(px, 2);
        put_device_px(&mut logical, 1, 1.5);
        assert!(logical > 0.0);
    }
}
