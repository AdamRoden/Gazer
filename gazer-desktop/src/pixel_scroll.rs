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
mod win {
    use super::{
        classify_classes, looks_like_pixel_bar, max_scroll_pos, take_device_px, ProbeCache,
        ScrollKind, LVM_SCROLL, SCI_GETXOFFSET, SCI_LINESCROLL, SCI_SETXOFFSET, SCI_TEXTHEIGHT,
        UIA_MIN_PCT_PER_PX, UIA_NO_SCROLL,
    };
    use windows::core::Interface;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{PtInRect, ScreenToClient};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement,
        IUIAutomationScrollPattern, IUIAutomationTreeWalker, UIA_ScrollPatternId,
    };
    use windows::Win32::UI::Controls::SetScrollInfo;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        ChildWindowFromPointEx, EnumWindows, GetAncestor, GetClassNameW, GetClientRect,
        GetCursorPos, GetDesktopWindow, GetScrollInfo, GetWindowRect, GetWindowThreadProcessId,
        IsWindow, IsWindowVisible, SendMessageTimeoutW, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT,
        GA_PARENT, SB_ENDSCROLL, SB_HORZ, SB_THUMBPOSITION, SB_THUMBTRACK, SB_VERT, SCROLLINFO,
        SIF_ALL, SIF_POS, SIF_TRACKPOS, SMTO_ABORTIFHUNG, SMTO_NORMAL, WM_HSCROLL, WM_VSCROLL,
    };

    const MSG_TIMEOUT_MS: u32 = 40;

    pub struct Probe {
        pub kind: ScrollKind,
        pub hwnd: HWND,
        pub target: isize,
    }

    pub struct WinState {
        uia: UiaState,
        thumb_vert: HWND,
        thumb_horz: HWND,
    }

    struct UiaState {
        automation: Option<IUIAutomation>,
        walker: Option<IUIAutomationTreeWalker>,
        element: Option<IUIAutomationElement>,
        scroll: Option<IUIAutomationScrollPattern>,
        hwnd: isize,
        no_pattern: isize,
        init_tried: bool,
        com_init: bool,
    }

    impl WinState {
        pub fn new() -> Self {
            Self {
                uia: UiaState {
                    automation: None,
                    walker: None,
                    element: None,
                    scroll: None,
                    hwnd: 0,
                    no_pattern: 0,
                    init_tried: false,
                    com_init: false,
                },
                thumb_vert: HWND::default(),
                thumb_horz: HWND::default(),
            }
        }

        pub fn lift(&mut self) {
            end_thumb(&mut self.thumb_vert, WM_VSCROLL);
            end_thumb(&mut self.thumb_horz, WM_HSCROLL);
        }

        pub fn reset_uia(&mut self) {
            self.uia.element = None;
            self.uia.scroll = None;
            self.uia.hwnd = 0;
            self.uia.no_pattern = 0;
        }

        pub fn drain_pixel_bars(&mut self, start: HWND, dx: &mut i32, dy: &mut i32) {
            let mut hwnd = skip_scrollbar(start);
            for _ in 0..8 {
                if hwnd.is_invalid() || (*dx == 0 && *dy == 0) {
                    break;
                }
                if apply_pixel_bar(hwnd, true, *dy, &mut self.thumb_vert) {
                    *dy = 0;
                }
                if apply_pixel_bar(hwnd, false, *dx, &mut self.thumb_horz) {
                    *dx = 0;
                }
                hwnd = parent_window(hwnd);
            }
        }

        pub fn drain_uia(&mut self, hwnd: HWND, dx: &mut i32, dy: &mut i32) -> bool {
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&mut pt) }.is_err() {
                return false;
            }
            if !self.cache_scroll_pattern(hwnd, pt) {
                return false;
            }
            let Some(scroll) = self.uia.scroll.clone() else {
                return false;
            };
            let mut v_pct = UIA_NO_SCROLL;
            let mut h_pct = UIA_NO_SCROLL;
            let mut did_v = false;
            let mut did_h = false;
            if *dy != 0 {
                did_v = uia_axis(&scroll, self.uia.element.as_ref(), true, *dy, &mut v_pct);
            }
            if *dx != 0 {
                did_h = uia_axis(&scroll, self.uia.element.as_ref(), false, *dx, &mut h_pct);
            }
            if !did_v && !did_h {
                return false;
            }
            if unsafe { scroll.SetScrollPercent(h_pct, v_pct) }.is_err() {
                self.uia.element = None;
                self.uia.scroll = None;
                self.uia.hwnd = 0;
                return false;
            }
            if did_v {
                *dy = 0;
            }
            if did_h {
                *dx = 0;
            }
            *dx == 0 && *dy == 0
        }

        fn cache_scroll_pattern(&mut self, hwnd: HWND, pt: POINT) -> bool {
            let key = hwnd.0 as isize;
            if self.uia.scroll.is_some() && self.uia.hwnd == key {
                return true;
            }
            self.uia.element = None;
            self.uia.scroll = None;
            self.uia.hwnd = 0;
            if self.uia.no_pattern == key {
                return false;
            }
            if !self.ensure_uia() {
                return false;
            }
            let Some(automation) = self.uia.automation.as_ref() else {
                return false;
            };
            let Ok(mut el) = (unsafe { automation.ElementFromPoint(pt) }) else {
                self.uia.no_pattern = key;
                return false;
            };
            for _ in 0..12 {
                if let Some(sp) = pattern_from_element(&el) {
                    if uia_too_coarse(&sp, &el) {
                        self.uia.no_pattern = key;
                        return false;
                    }
                    self.uia.element = Some(el);
                    self.uia.scroll = Some(sp);
                    self.uia.hwnd = key;
                    self.uia.no_pattern = 0;
                    return true;
                }
                let parent = self
                    .uia
                    .walker
                    .as_ref()
                    .and_then(|walker| unsafe { walker.GetParentElement(&el) }.ok());
                let Some(parent) = parent else {
                    break;
                };
                el = parent;
            }
            self.uia.no_pattern = key;
            false
        }

        fn ensure_uia(&mut self) -> bool {
            if self.uia.automation.is_some() {
                return true;
            }
            if self.uia.init_tried {
                return false;
            }
            self.uia.init_tried = true;
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if hr.is_ok() && hr.0 == 0 {
                self.uia.com_init = true;
            } else if hr.is_err() && hr.0 != 0x8001_0106u32 as i32 {
                return false;
            }
            let Ok(automation) = (unsafe {
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            }) else {
                return false;
            };
            if let Ok(a2) = automation.cast::<IUIAutomation2>() {
                let _ = unsafe { a2.SetAutoSetFocus(BOOL(0)) };
                let _ = unsafe { a2.SetConnectionTimeout(80) };
                let _ = unsafe { a2.SetTransactionTimeout(80) };
            }
            self.uia.walker = unsafe { automation.ControlViewWalker() }.ok();
            self.uia.automation = Some(automation);
            true
        }
    }

    impl Drop for WinState {
        fn drop(&mut self) {
            self.lift();
            if self.uia.com_init {
                unsafe {
                    windows::Win32::System::Com::CoUninitialize();
                }
                self.uia.com_init = false;
            }
        }
    }

    pub fn probe_target(cache: &mut ProbeCache) -> Probe {
        let cursor = cursor_pos().unwrap_or((0, 0));
        let under = window_under_cursor();
        let key = under.0 as isize;
        let now = std::time::Instant::now();
        if cache.hit(key, cursor, now) && unsafe { IsWindow(under) }.0 != 0 {
            return Probe {
                kind: cache.kind(),
                hwnd: HWND(cache.target() as *mut _),
                target: cache.target(),
            };
        }
        let (kind, target) = resolve_target(under);
        cache.store(key, cursor, kind, target.0 as isize, now);
        Probe {
            kind,
            hwnd: target,
            target: target.0 as isize,
        }
    }

    pub fn dpi_scale(hwnd: HWND) -> f64 {
        let mut dpi = 96u32;
        if !hwnd.is_invalid() {
            let got = unsafe { GetDpiForWindow(hwnd) };
            if got != 0 {
                dpi = got;
            }
        }
        let scale = f64::from(dpi) / 96.0;
        if scale > 0.1 {
            scale
        } else {
            1.0
        }
    }

    pub fn drain_list_view(hwnd: HWND, rem_x: &mut f64, rem_y: &mut f64) {
        let scale = dpi_scale(hwnd);
        let dx = take_device_px(rem_x, scale);
        let dy = take_device_px(rem_y, scale);
        if dx != 0 || dy != 0 {
            send_timeout(
                hwnd,
                LVM_SCROLL,
                WPARAM(dx as usize),
                LPARAM((-dy) as isize),
            );
        }
    }

    pub fn drain_scintilla(hwnd: HWND, rem_x: &mut f64, rem_y: &mut f64) {
        let scale = dpi_scale(hwnd);
        let dx = take_device_px(rem_x, scale);
        if dx != 0 {
            let x_off = send_timeout(hwnd, SCI_GETXOFFSET, WPARAM(0), LPARAM(0)) as i32;
            let next = (x_off + dx).max(0);
            send_timeout(hwnd, SCI_SETXOFFSET, WPARAM(next as usize), LPARAM(0));
        }
        let mut line_h = send_timeout(hwnd, SCI_TEXTHEIGHT, WPARAM(0), LPARAM(0)) as i32;
        if !(4..=256).contains(&line_h) {
            line_h = 16;
        }
        let line_logical = f64::from(line_h) / scale;
        if line_logical.abs() < 1e-6 {
            return;
        }
        let lines = (*rem_y / line_logical) as i32;
        *rem_y -= f64::from(lines) * line_logical;
        if lines != 0 {
            send_timeout(hwnd, SCI_LINESCROLL, WPARAM(0), LPARAM((-lines) as isize));
        }
    }

    fn resolve_target(start: HWND) -> (ScrollKind, HWND) {
        if start.is_invalid() {
            return (ScrollKind::Fallback, start);
        }
        let classes = class_chain(start);
        let refs: Vec<&str> = classes.iter().map(String::as_str).collect();
        let kind = classify_classes(&refs);
        match kind {
            ScrollKind::HighResWheel => (kind, start),
            ScrollKind::ListView | ScrollKind::Scintilla => {
                let hwnd = find_class_hwnd(start, kind).unwrap_or(start);
                (kind, hwnd)
            }
            ScrollKind::Fallback => (kind, start),
        }
    }

    fn find_class_hwnd(start: HWND, kind: ScrollKind) -> Option<HWND> {
        let mut hwnd = skip_scrollbar(start);
        for _ in 0..8 {
            if hwnd.is_invalid() {
                break;
            }
            let cls = class_name(hwnd);
            match kind {
                ScrollKind::ListView if cls.eq_ignore_ascii_case("SysListView32") => {
                    return Some(hwnd);
                }
                ScrollKind::Scintilla
                    if cls.len() >= 9 && cls[..9].eq_ignore_ascii_case("Scintilla") =>
                {
                    return Some(hwnd);
                }
                _ => {}
            }
            hwnd = parent_window(hwnd);
        }
        None
    }

    fn class_chain(start: HWND) -> Vec<String> {
        let mut out = Vec::new();
        let mut hwnd = start;
        for _ in 0..12 {
            if hwnd.is_invalid() {
                break;
            }
            out.push(class_name(hwnd));
            hwnd = parent_window(hwnd);
        }
        out
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, &mut buf) };
        if n <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize])
    }

    fn skip_scrollbar(hwnd: HWND) -> HWND {
        if class_name(hwnd).eq_ignore_ascii_case("ScrollBar") {
            let parent = parent_window(hwnd);
            if !parent.is_invalid() {
                return parent;
            }
        }
        hwnd
    }

    fn parent_window(hwnd: HWND) -> HWND {
        let parent = unsafe { GetAncestor(hwnd, GA_PARENT) };
        let desktop = unsafe { GetDesktopWindow() };
        if parent.is_invalid() || parent == desktop || parent == hwnd {
            HWND::default()
        } else {
            parent
        }
    }

    fn deepest_child(root: HWND, screen: POINT) -> HWND {
        let mut cur = root;
        for _ in 0..24 {
            let mut p = screen;
            if unsafe { ScreenToClient(cur, &mut p) }.0 == 0 {
                break;
            }
            let child =
                unsafe { ChildWindowFromPointEx(cur, p, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT) };
            if child.is_invalid() || child == cur {
                break;
            }
            cur = child;
        }
        cur
    }

    fn window_under_cursor() -> HWND {
        let Some((x, y)) = cursor_pos() else {
            return HWND::default();
        };
        let mut ctx = FindCtx {
            pt: POINT { x, y },
            exclude_pid: std::process::id(),
            result: HWND::default(),
        };
        let _ = unsafe {
            EnumWindows(
                Some(enum_top_level),
                windows::Win32::Foundation::LPARAM(&mut ctx as *mut FindCtx as isize),
            )
        };
        if !ctx.result.is_invalid() {
            return ctx.result;
        }
        let hwnd = unsafe { windows::Win32::UI::WindowsAndMessaging::WindowFromPoint(ctx.pt) };
        if hwnd.is_invalid() {
            HWND::default()
        } else {
            deepest_child(hwnd, ctx.pt)
        }
    }

    struct FindCtx {
        pt: POINT,
        exclude_pid: u32,
        result: HWND,
    }

    unsafe extern "system" fn enum_top_level(
        hwnd: HWND,
        lp: windows::Win32::Foundation::LPARAM,
    ) -> BOOL {
        let ctx = unsafe { &mut *(lp.0 as *mut FindCtx) };
        if unsafe { IsWindowVisible(hwnd) }.0 == 0 {
            return BOOL(1);
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == ctx.exclude_pid {
            return BOOL(1);
        }
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return BOOL(1);
        }
        if unsafe { PtInRect(&rect, ctx.pt) }.0 == 0 {
            return BOOL(1);
        }
        ctx.result = deepest_child(hwnd, ctx.pt);
        BOOL(0)
    }

    fn cursor_pos() -> Option<(i32, i32)> {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) }.ok()?;
        Some((pt.x, pt.y))
    }

    fn send_timeout(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
        let mut result = 0usize;
        let _ = unsafe {
            SendMessageTimeoutW(
                hwnd,
                msg,
                wparam,
                lparam,
                SMTO_ABORTIFHUNG | SMTO_NORMAL,
                MSG_TIMEOUT_MS,
                Some(&mut result),
            )
        };
        result as isize
    }

    fn end_thumb(hwnd: &mut HWND, msg: u32) {
        if hwnd.is_invalid() || unsafe { IsWindow(*hwnd) }.0 == 0 {
            *hwnd = HWND::default();
            return;
        }
        let bar = if msg == WM_VSCROLL { SB_VERT } else { SB_HORZ };
        let mut si = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_POS | SIF_TRACKPOS,
            ..SCROLLINFO::default()
        };
        let mut pos = 0;
        if unsafe { GetScrollInfo(*hwnd, bar, &mut si) }.is_ok() {
            pos = si.nPos;
        }
        send_timeout(
            *hwnd,
            msg,
            WPARAM(((SB_THUMBPOSITION.0 as u32) | ((pos as u32) << 16)) as usize),
            LPARAM(0),
        );
        send_timeout(*hwnd, msg, WPARAM(SB_ENDSCROLL.0 as usize), LPARAM(0));
        *hwnd = HWND::default();
    }

    fn apply_pixel_bar(hwnd: HWND, vertical: bool, delta: i32, thumb: &mut HWND) -> bool {
        if delta == 0 {
            return true;
        }
        let bar = if vertical { SB_VERT } else { SB_HORZ };
        let mut si = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..SCROLLINFO::default()
        };
        if unsafe { GetScrollInfo(hwnd, bar, &mut si) }.is_err() {
            return false;
        }
        let mut rc = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
            return false;
        }
        let extent = if vertical {
            rc.bottom - rc.top
        } else {
            rc.right - rc.left
        };
        if !looks_like_pixel_bar(si.nPage, extent) {
            return false;
        }
        let lo = si.nMin;
        let hi = max_scroll_pos(si.nMin, si.nMax, si.nPage);
        if hi > 0xffff {
            return false;
        }
        let mut next = if vertical {
            si.nPos - delta
        } else {
            si.nPos + delta
        };
        next = next.clamp(lo, hi);
        if next == si.nPos {
            return true;
        }
        si.nPos = next;
        si.nTrackPos = next;
        si.fMask = SIF_POS | SIF_TRACKPOS;
        unsafe {
            SetScrollInfo(hwnd, bar, &si, BOOL(1));
        }
        let msg = if vertical { WM_VSCROLL } else { WM_HSCROLL };
        send_timeout(
            hwnd,
            msg,
            WPARAM(((SB_THUMBTRACK.0 as u32) | ((next as u32) << 16)) as usize),
            LPARAM(0),
        );
        *thumb = hwnd;
        true
    }

    fn pattern_from_element(el: &IUIAutomationElement) -> Option<IUIAutomationScrollPattern> {
        let sp: IUIAutomationScrollPattern =
            unsafe { el.GetCurrentPatternAs(UIA_ScrollPatternId) }.ok()?;
        let vs = unsafe { sp.CurrentVerticallyScrollable() }.unwrap_or(BOOL(0));
        let hs = unsafe { sp.CurrentHorizontallyScrollable() }.unwrap_or(BOOL(0));
        if vs.0 == 0 && hs.0 == 0 {
            None
        } else {
            Some(sp)
        }
    }

    fn axis_metrics(
        sp: &IUIAutomationScrollPattern,
        el: Option<&IUIAutomationElement>,
        vertical: bool,
    ) -> Option<(f64, f64)> {
        let (scrollable, view, pct) = if vertical {
            (
                unsafe { sp.CurrentVerticallyScrollable() }.ok()?,
                unsafe { sp.CurrentVerticalViewSize() }.ok()?,
                unsafe { sp.CurrentVerticalScrollPercent() }.ok()?,
            )
        } else {
            (
                unsafe { sp.CurrentHorizontallyScrollable() }.ok()?,
                unsafe { sp.CurrentHorizontalViewSize() }.ok()?,
                unsafe { sp.CurrentHorizontalScrollPercent() }.ok()?,
            )
        };
        if scrollable.0 == 0 || view <= 0.5 || view >= 99.5 || pct < 0.0 {
            return None;
        }
        let bbox = el.and_then(|e| unsafe { e.CurrentBoundingRectangle() }.ok())?;
        let extent = if vertical {
            bbox.bottom - bbox.top
        } else {
            bbox.right - bbox.left
        };
        if extent < 8 {
            return None;
        }
        let range_px = f64::from(extent) * (100.0 - view) / view;
        if range_px < 1.0 {
            return None;
        }
        Some((pct, 100.0 / range_px))
    }

    fn uia_too_coarse(sp: &IUIAutomationScrollPattern, el: &IUIAutomationElement) -> bool {
        if let Some((_, pct_per_px)) = axis_metrics(sp, Some(el), true) {
            if pct_per_px < UIA_MIN_PCT_PER_PX {
                return true;
            }
        }
        if let Some((_, pct_per_px)) = axis_metrics(sp, Some(el), false) {
            if pct_per_px < UIA_MIN_PCT_PER_PX {
                return true;
            }
        }
        false
    }

    fn uia_axis(
        sp: &IUIAutomationScrollPattern,
        el: Option<&IUIAutomationElement>,
        vertical: bool,
        pixels: i32,
        percent_out: &mut f64,
    ) -> bool {
        let Some((pct, pct_per_px)) = axis_metrics(sp, el, vertical) else {
            return false;
        };
        let mut next = pct + f64::from(if vertical { -pixels } else { pixels }) * pct_per_px;
        next = next.clamp(0.0, 100.0);
        if (next - pct).abs() < f64::EPSILON {
            return false;
        }
        *percent_out = next;
        true
    }
}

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
