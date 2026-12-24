//! The screen-sized window, clipped to the tools panel and the dock chips.
//!
//! The swapchain clears transparent, and the window region is what leaves the
//! desktop visible and clickable. The HWND is found once. The region is replaced
//! only when those shapes change. On Windows the host is a tool window that does
//! not activate, stays topmost, and can be omitted from screen capture.
//! Do not apply `DWMWA_SYSTEMBACKDROP_TYPE`: fullscreen Acrylic paints black
//! outside the live chips.

use eframe::egui;

/// What a screenshot of the desktop includes. Matches Qt `ScreenCaptureMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    All,
    Pages,
    None,
}

impl CaptureMode {
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" | "2" => Self::None,
            "pages" | "1" => Self::Pages,
            _ => Self::All,
        }
    }

    /// The page host is excluded only when capture is `none`.
    pub fn exclude_host(self) -> bool {
        matches!(self, Self::None)
    }

    /// Live magnifier, mag-pick, and frost grabs hide the host unless it is
    /// already omitted (`none`). `all` and `pages` both need the temporary hide
    /// so `BitBlt` of the desktop DC does not photograph Gazer's own chrome.
    pub fn hide_host_during_grab(self) -> bool {
        matches!(self, Self::All | Self::Pages)
    }
}

static CAPTURE_MODE: std::sync::Mutex<CaptureMode> = std::sync::Mutex::new(CaptureMode::All);
static INPUT_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Let the host accept keyboard focus, matching Qt `setInputFocusEnabled`.
pub fn set_input_focus(on: bool) {
    let previous = INPUT_FOCUS.swap(on, std::sync::atomic::Ordering::SeqCst);
    if previous == on {
        return;
    }
    apply_input_focus_chrome();
}

/// True while the host is allowed to activate for text input.
#[must_use]
pub fn input_focus_enabled() -> bool {
    INPUT_FOCUS.load(std::sync::atomic::Ordering::SeqCst)
}

fn apply_input_focus_chrome() {
    let _ = input_focus_enabled();
    #[cfg(windows)]
    {
        let hwnd = find_hwnd();
        if hwnd.is_null() {
            return;
        }
        apply_chrome(hwnd);
    }
}

/// Remember the live capture setting so grab helpers can read it.
pub fn set_live_capture(mode: CaptureMode) {
    if let Ok(mut slot) = CAPTURE_MODE.lock() {
        *slot = mode;
    }
}

/// Capture setting last applied to the host.
#[must_use]
pub fn live_capture() -> CaptureMode {
    CAPTURE_MODE
        .lock()
        .map(|slot| *slot)
        .unwrap_or(CaptureMode::All)
}

/// Temporarily apply `WDA_EXCLUDEFROMCAPTURE` to the host while a desktop grab
/// runs. Drop restores the previous affinity. A no-op when capture is already
/// `none`, or when the host HWND is missing.
pub struct CaptureExclusionGuard {
    hwnd: usize,
    previous: u32,
    applied: bool,
}

impl CaptureExclusionGuard {
    #[must_use]
    pub fn begin() -> Self {
        Self::begin_for(live_capture())
    }

    #[must_use]
    pub fn begin_for(mode: CaptureMode) -> Self {
        if !mode.hide_host_during_grab() {
            return Self {
                hwnd: 0,
                previous: 0,
                applied: false,
            };
        }
        let hwnd = find_hwnd();
        if hwnd.is_null() {
            return Self {
                hwnd: 0,
                previous: 0,
                applied: false,
            };
        }
        let previous = window_affinity(hwnd);
        apply_affinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        Self {
            hwnd: hwnd as usize,
            previous,
            applied: true,
        }
    }

    /// True when this guard changed the host affinity.
    #[cfg(test)]
    #[must_use]
    pub fn applied(&self) -> bool {
        self.applied
    }
}

impl Drop for CaptureExclusionGuard {
    fn drop(&mut self) {
        if !self.applied {
            return;
        }
        let hwnd = self.hwnd as *mut std::ffi::c_void;
        if hwnd_alive(self.hwnd) {
            apply_affinity(hwnd, self.previous);
        }
        self.applied = false;
    }
}

/// Run `body` with the host excluded from capture when the live mode needs it.
pub fn with_capture_excluded<T>(body: impl FnOnce() -> T) -> T {
    let _guard = CaptureExclusionGuard::begin();
    body()
}

const WDA_NONE: u32 = 0;
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

/// One painted host piece. Corner radii are in egui points: nw, ne, se, sw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintedRegion {
    pub rect: egui::Rect,
    pub corners: [f32; 4],
}

impl PaintedRegion {
    pub fn rect(rect: egui::Rect) -> Self {
        Self {
            rect,
            corners: [0.0; 4],
        }
    }

    pub fn rounded(rect: egui::Rect, corners: [f32; 4]) -> Self {
        Self { rect, corners }
    }
}

/// Temporarily make the host click-through around synthetic clicks, drags, and scrolls.
pub struct InputPassThrough {
    active: bool,
}

impl InputPassThrough {
    pub fn begin() -> Self {
        punch_host();
        Self { active: true }
    }
}

impl Drop for InputPassThrough {
    fn drop(&mut self) {
        if self.active {
            restore_host();
            self.active = false;
        }
    }
}

pub struct Overlay {
    hwnd: usize,
    last: Vec<PixelRegion>,
    restack_at: std::time::Instant,
    chrome_applied: bool,
    capture: CaptureMode,
}

impl Overlay {
    pub fn new() -> Self {
        Self {
            hwnd: 0,
            last: Vec::new(),
            restack_at: std::time::Instant::now(),
            chrome_applied: false,
            capture: CaptureMode::All,
        }
    }

    pub fn set_capture(&mut self, mode: CaptureMode) {
        if self.capture == mode {
            return;
        }
        self.capture = mode;
        set_live_capture(mode);
        if self.hwnd != 0 {
            apply_capture(self.hwnd as *mut std::ffi::c_void, mode.exclude_host());
        }
    }

    pub fn apply(&mut self, regions: &[PaintedRegion], pixels_per_point: f32) {
        if self.hwnd == 0 || !hwnd_alive(self.hwnd) {
            self.hwnd = find_hwnd() as usize;
            self.last.clear();
            self.chrome_applied = false;
        }
        if self.hwnd == 0 {
            return;
        }
        let hwnd = self.hwnd as *mut std::ffi::c_void;
        if !self.chrome_applied {
            apply_chrome(hwnd);
            apply_capture(hwnd, self.capture.exclude_host());
            self.chrome_applied = true;
        }
        if self.restack_at.elapsed() >= std::time::Duration::from_millis(300) {
            restack(hwnd);
            self.restack_at = std::time::Instant::now();
        }
        let pixels: Vec<PixelRegion> = regions
            .iter()
            .filter_map(|region| PixelRegion::from_points(*region, pixels_per_point))
            .collect();
        if pixels == self.last {
            return;
        }
        if set_region(hwnd, &pixels) {
            self.last = pixels;
        } else {
            self.hwnd = 0;
            self.last.clear();
            self.chrome_applied = false;
        }
    }
}

/// One attached display. Rects are virtual-desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo {
    pub index: usize,
    pub device: String,
    pub rect: ScreenRect,
    pub work: ScreenRect,
    pub dpi: u32,
    pub scale: f64,
    pub primary: bool,
}

/// Axis-aligned pixel rect. `right` / `bottom` are exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    #[must_use]
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    #[must_use]
    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

static SELECTED_MONITOR: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

#[cfg(test)]
static TEST_MONITORS: std::sync::Mutex<Option<Vec<MonitorInfo>>> = std::sync::Mutex::new(None);

/// Enumerate attached monitors. Tests may inject a fake list.
#[must_use]
pub fn list_monitors() -> Vec<MonitorInfo> {
    #[cfg(test)]
    if let Ok(slot) = TEST_MONITORS.lock() {
        if let Some(list) = slot.as_ref() {
            return list.clone();
        }
    }
    let live = enumerate_monitors();
    if live.is_empty() {
        vec![fallback_monitor()]
    } else {
        live
    }
}

/// Virtual desktop union of every monitor, or the Win32 virtual-screen metrics.
#[must_use]
pub fn virtual_desktop() -> ScreenRect {
    let monitors = list_monitors();
    if let Some(first) = monitors.first() {
        let mut desk = first.rect;
        for monitor in monitors.iter().skip(1) {
            desk = desk.union(monitor.rect);
        }
        if desk.width() > 0 && desk.height() > 0 {
            return desk;
        }
    }
    virtual_desktop_metrics()
}

/// Selected overlay monitor. Defaults to the primary display.
#[must_use]
pub fn selected_monitor() -> MonitorInfo {
    let monitors = list_monitors();
    let want = SELECTED_MONITOR.lock().ok().and_then(|slot| *slot);
    if let Some(index) = want {
        if let Some(monitor) = monitors.iter().find(|monitor| monitor.index == index) {
            return monitor.clone();
        }
    }
    monitors
        .iter()
        .find(|monitor| monitor.primary)
        .cloned()
        .unwrap_or_else(fallback_monitor)
}

/// Place the overlay host on monitor `index`. Unknown indexes keep the current one.
pub fn select_monitor(index: usize) -> bool {
    let monitors = list_monitors();
    if monitors.iter().any(|monitor| monitor.index == index) {
        if let Ok(mut slot) = SELECTED_MONITOR.lock() {
            *slot = Some(index);
        }
        true
    } else {
        false
    }
}

/// Cycle to the next monitor. Returns the new index.
pub fn cycle_monitor(dir: i32) -> usize {
    let monitors = list_monitors();
    if monitors.is_empty() {
        return 0;
    }
    let current = selected_monitor().index;
    let pos = monitors
        .iter()
        .position(|monitor| monitor.index == current)
        .unwrap_or(0);
    let len = monitors.len() as i32;
    let next = (pos as i32 + dir).rem_euclid(len) as usize;
    let index = monitors[next].index;
    let _ = select_monitor(index);
    index
}

/// Host origin and size in virtual-desktop pixels.
#[must_use]
pub fn host_pixels() -> (i32, i32, i32, i32) {
    let monitor = selected_monitor();
    (
        monitor.rect.left,
        monitor.rect.top,
        monitor.rect.width().max(1),
        monitor.rect.height().max(1),
    )
}

/// `MoveSpace` using the virtual desktop and the selected monitor size.
#[must_use]
pub fn move_space() -> gazer_core::page::MoveSpace {
    let desk = virtual_desktop();
    let monitor = selected_monitor();
    gazer_core::page::MoveSpace {
        desk_x: desk.left,
        desk_y: desk.top,
        desk_w: desk.width().max(1),
        desk_h: desk.height().max(1),
        screen_w: monitor.rect.width().max(1),
        screen_h: monitor.rect.height().max(1),
    }
}

/// Selected monitor size in egui points.
pub fn primary_points() -> (f32, f32) {
    let monitor = selected_monitor();
    (
        points_from_pixels(monitor.rect.width().max(1), monitor.dpi),
        points_from_pixels(monitor.rect.height().max(1), monitor.dpi),
    )
}

/// Host position in egui points (virtual-desktop origin).
pub fn host_origin_points() -> (f32, f32) {
    let monitor = selected_monitor();
    (
        points_from_pixels(monitor.rect.left, monitor.dpi),
        points_from_pixels(monitor.rect.top, monitor.dpi),
    )
}

/// Selected monitor work area in host-local egui points.
pub fn work_area_points() -> gazer_core::page::BoardRect {
    let monitor = selected_monitor();
    let left = (monitor.work.left - monitor.rect.left).max(0);
    let top = (monitor.work.top - monitor.rect.top).max(0);
    let right = (monitor.work.right - monitor.rect.left).min(monitor.rect.width());
    let bottom = (monitor.work.bottom - monitor.rect.top).min(monitor.rect.height());
    gazer_core::page::BoardRect {
        x: f64::from(points_from_pixels(left, monitor.dpi)),
        y: f64::from(points_from_pixels(top, monitor.dpi)),
        w: f64::from(points_from_pixels((right - left).max(1), monitor.dpi)),
        h: f64::from(points_from_pixels((bottom - top).max(1), monitor.dpi)),
    }
}

fn fallback_monitor() -> MonitorInfo {
    MonitorInfo {
        index: 0,
        device: "DISPLAY1".to_string(),
        rect: ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        },
        work: ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        },
        dpi: 96,
        scale: 1.0,
        primary: true,
    }
}

#[cfg(windows)]
fn enumerate_monitors() -> Vec<MonitorInfo> {
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    struct Acc {
        monitors: Vec<MonitorInfo>,
    }
    unsafe extern "system" fn each(
        monitor: HMONITOR,
        _hdc: HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let acc = unsafe { &mut *(data.0 as *mut Acc) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let ok = unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo as *mut MONITORINFO) };
        if ok.0 == 0 {
            return BOOL(1);
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        if dpi_x == 0 {
            dpi_x = 96;
        }
        let name_len = info
            .szDevice
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(info.szDevice.len());
        let device = String::from_utf16_lossy(&info.szDevice[..name_len]);
        let rect = ScreenRect {
            left: info.monitorInfo.rcMonitor.left,
            top: info.monitorInfo.rcMonitor.top,
            right: info.monitorInfo.rcMonitor.right,
            bottom: info.monitorInfo.rcMonitor.bottom,
        };
        let work = ScreenRect {
            left: info.monitorInfo.rcWork.left,
            top: info.monitorInfo.rcWork.top,
            right: info.monitorInfo.rcWork.right,
            bottom: info.monitorInfo.rcWork.bottom,
        };
        acc.monitors.push(MonitorInfo {
            index: acc.monitors.len(),
            device,
            rect,
            work,
            dpi: dpi_x,
            scale: f64::from(dpi_x) / 96.0,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
        BOOL(1)
    }

    let mut acc = Acc {
        monitors: Vec::new(),
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(each),
            LPARAM(&mut acc as *mut Acc as isize),
        );
    }
    acc.monitors
}

#[cfg(not(windows))]
fn enumerate_monitors() -> Vec<MonitorInfo> {
    vec![fallback_monitor()]
}

#[cfg(windows)]
fn virtual_desktop_metrics() -> ScreenRect {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };
    let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
    let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);
    ScreenRect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

#[cfg(not(windows))]
fn virtual_desktop_metrics() -> ScreenRect {
    ScreenRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    }
}

#[cfg(test)]
pub fn set_test_monitors(monitors: Option<Vec<MonitorInfo>>) {
    if let Ok(mut slot) = TEST_MONITORS.lock() {
        *slot = monitors;
    }
    if let Ok(mut slot) = SELECTED_MONITOR.lock() {
        *slot = None;
    }
}

fn points_from_pixels(pixels: i32, dpi: u32) -> f32 {
    pixels as f32 * 96.0 / (dpi.max(96) as f32)
}

/// Adjacent corner pairs scale together when they overflow a side.
pub(crate) fn fit_corner_radii(width: f32, height: f32, radii: [f32; 4]) -> [f32; 4] {
    let mut tl = radii[0].max(0.0);
    let mut tr = radii[1].max(0.0);
    let mut br = radii[2].max(0.0);
    let mut bl = radii[3].max(0.0);
    if tl + tr > width {
        let s = width / (tl + tr).max(1.0);
        tl *= s;
        tr *= s;
    }
    if bl + br > width {
        let s = width / (bl + br).max(1.0);
        bl *= s;
        br *= s;
    }
    if tl + bl > height {
        let s = height / (tl + bl).max(1.0);
        tl *= s;
        bl *= s;
    }
    if tr + br > height {
        let s = height / (tr + br).max(1.0);
        tr *= s;
        br *= s;
    }
    [tl, tr, br, bl]
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PixelRegion {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    corners: [i32; 4],
}

impl PixelRegion {
    fn from_points(region: PaintedRegion, pixels_per_point: f32) -> Option<Self> {
        let rect = region.rect;
        let left = (rect.min.x * pixels_per_point).floor() as i32;
        let top = (rect.min.y * pixels_per_point).floor() as i32;
        let right = (rect.max.x * pixels_per_point).ceil() as i32;
        let bottom = (rect.max.y * pixels_per_point).ceil() as i32;
        if right <= left || bottom <= top {
            return None;
        }
        let width = (right - left) as f32;
        let height = (bottom - top) as f32;
        let fitted = fit_corner_radii(
            width,
            height,
            [
                region.corners[0] * pixels_per_point,
                region.corners[1] * pixels_per_point,
                region.corners[2] * pixels_per_point,
                region.corners[3] * pixels_per_point,
            ],
        );
        Some(Self {
            left,
            top,
            right,
            bottom,
            corners: [
                fitted[0].round() as i32,
                fitted[1].round() as i32,
                fitted[2].round() as i32,
                fitted[3].round() as i32,
            ],
        })
    }

    #[cfg(windows)]
    fn is_square(self) -> bool {
        self.corners.iter().all(|corner| *corner <= 0)
    }

    #[cfg(windows)]
    fn uniform_radius(self) -> Option<i32> {
        let first = self.corners[0];
        if first > 0 && self.corners.iter().all(|corner| *corner == first) {
            Some(first)
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn hwnd_alive(hwnd: usize) -> bool {
    unsafe { IsWindow(hwnd as *mut std::ffi::c_void) != 0 }
}

#[cfg(not(windows))]
fn hwnd_alive(_hwnd: usize) -> bool {
    false
}

#[cfg(windows)]
fn set_region(hwnd: *mut std::ffi::c_void, regions: &[PixelRegion]) -> bool {
    let mut region: *mut std::ffi::c_void = std::ptr::null_mut();
    for piece in regions {
        let Some(next) = region_for(*piece) else {
            continue;
        };
        if region.is_null() {
            region = next;
        } else {
            unsafe {
                CombineRgn(region, region, next, 2);
                DeleteObject(next);
            }
        }
    }
    if region.is_null() {
        region = unsafe { CreateRectRgn(0, 0, 0, 0) };
        if region.is_null() {
            return false;
        }
    }
    let ok = unsafe { SetWindowRgn(hwnd, region, 0) != 0 };
    if !ok {
        unsafe {
            DeleteObject(region);
        }
    }
    ok
}

#[cfg(windows)]
fn region_for(piece: PixelRegion) -> Option<*mut std::ffi::c_void> {
    if piece.is_square() {
        let region = unsafe { CreateRectRgn(piece.left, piece.top, piece.right, piece.bottom) };
        return (!region.is_null()).then_some(region);
    }
    if let Some(radius) = piece.uniform_radius() {
        let diameter = radius.saturating_mul(2).max(1);
        let region = unsafe {
            CreateRoundRectRgn(
                piece.left,
                piece.top,
                piece.right,
                piece.bottom,
                diameter,
                diameter,
            )
        };
        if !region.is_null() {
            return Some(region);
        }
    }
    polygon_region(piece)
}

#[cfg(windows)]
fn polygon_region(piece: PixelRegion) -> Option<*mut std::ffi::c_void> {
    let points = rounded_polygon(piece);
    if points.len() < 3 {
        let region = unsafe { CreateRectRgn(piece.left, piece.top, piece.right, piece.bottom) };
        return (!region.is_null()).then_some(region);
    }
    let region = unsafe { CreatePolygonRgn(points.as_ptr(), points.len() as i32, 2) };
    (!region.is_null()).then_some(region)
}

#[cfg(windows)]
fn rounded_polygon(piece: PixelRegion) -> Vec<WinPoint> {
    let [nw, ne, se, sw] = piece.corners;
    let mut points = Vec::new();
    push_corner(
        &mut points,
        piece.left + nw,
        piece.top + nw,
        nw,
        180.0,
        270.0,
    );
    push_corner(
        &mut points,
        piece.right - ne,
        piece.top + ne,
        ne,
        270.0,
        360.0,
    );
    push_corner(
        &mut points,
        piece.right - se,
        piece.bottom - se,
        se,
        0.0,
        90.0,
    );
    push_corner(
        &mut points,
        piece.left + sw,
        piece.bottom - sw,
        sw,
        90.0,
        180.0,
    );
    points
}

#[cfg(windows)]
fn push_corner(points: &mut Vec<WinPoint>, cx: i32, cy: i32, radius: i32, start: f32, end: f32) {
    if radius <= 0 {
        points.push(WinPoint { x: cx, y: cy });
        return;
    }
    const STEPS: i32 = 8;
    for step in 0..=STEPS {
        let t = start + (end - start) * (step as f32) / (STEPS as f32);
        let rad = t.to_radians();
        points.push(WinPoint {
            x: cx + (rad.cos() * radius as f32).round() as i32,
            y: cy + (rad.sin() * radius as f32).round() as i32,
        });
    }
}

#[cfg(not(windows))]
fn set_region(_hwnd: *mut std::ffi::c_void, _regions: &[PixelRegion]) -> bool {
    true
}

#[cfg(windows)]
fn restack(hwnd: *mut std::ffi::c_void) {
    unsafe {
        SetWindowPos(
            hwnd,
            (-1isize) as *mut std::ffi::c_void,
            0,
            0,
            0,
            0,
            0x0001 | 0x0002 | 0x0010,
        );
    }
}

#[cfg(not(windows))]
fn restack(_hwnd: *mut std::ffi::c_void) {}

#[cfg(windows)]
fn apply_chrome(hwnd: *mut std::ffi::c_void) {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    unsafe {
        let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if input_focus_enabled() {
            ex &= !WS_EX_NOACTIVATE;
        } else {
            ex |= WS_EX_NOACTIVATE;
        }
        ex |= WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        ex &= !WS_EX_APPWINDOW;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        SetWindowPos(
            hwnd,
            (-1isize) as *mut std::ffi::c_void,
            0,
            0,
            0,
            0,
            0x0001 | 0x0002 | 0x0010 | 0x0020,
        );
        // Glass the client area so wgpu transparent clears stay see-through.
        // This is not the Windows 11 Acrylic backdrop.
        let margins = Margins {
            left: -1,
            right: -1,
            top: -1,
            bottom: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

#[cfg(not(windows))]
fn apply_chrome(_hwnd: *mut std::ffi::c_void) {}

#[cfg(windows)]
fn apply_capture(hwnd: *mut std::ffi::c_void, exclude: bool) {
    apply_affinity(
        hwnd,
        if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        },
    );
}

#[cfg(not(windows))]
fn apply_capture(_hwnd: *mut std::ffi::c_void, _exclude: bool) {}

#[cfg(windows)]
fn apply_affinity(hwnd: *mut std::ffi::c_void, affinity: u32) {
    unsafe {
        SetWindowDisplayAffinity(hwnd, affinity);
    }
}

#[cfg(not(windows))]
fn apply_affinity(_hwnd: *mut std::ffi::c_void, _affinity: u32) {}

#[cfg(windows)]
fn window_affinity(hwnd: *mut std::ffi::c_void) -> u32 {
    let mut affinity = WDA_NONE;
    unsafe {
        GetWindowDisplayAffinity(hwnd, &mut affinity);
    }
    affinity
}

#[cfg(not(windows))]
fn window_affinity(_hwnd: *mut std::ffi::c_void) -> u32 {
    WDA_NONE
}

#[cfg(windows)]
static PASS_DEPTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[cfg(windows)]
static PUNCHED: std::sync::Mutex<Option<(usize, isize)>> = std::sync::Mutex::new(None);

fn punch_host() {
    #[cfg(windows)]
    {
        let depth = PASS_DEPTH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if depth > 0 {
            return;
        }
        let hwnd = find_hwnd();
        if hwnd.is_null() || unsafe { IsWindowVisible(hwnd) } == 0 {
            return;
        }
        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TRANSPARENT: isize = 0x0000_0020;
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        if (ex & WS_EX_TRANSPARENT) != 0 {
            return;
        }
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TRANSPARENT);
        }
        if let Ok(mut slot) = PUNCHED.lock() {
            *slot = Some((hwnd as usize, ex));
        }
        flush_hit_test();
    }
}

fn restore_host() {
    #[cfg(windows)]
    {
        let prev = PASS_DEPTH.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        if prev != 1 {
            return;
        }
        let saved = PUNCHED.lock().ok().and_then(|mut slot| slot.take());
        if let Some((hwnd, ex)) = saved {
            let hwnd = hwnd as *mut std::ffi::c_void;
            if unsafe { IsWindow(hwnd) } != 0 {
                const GWL_EXSTYLE: i32 = -20;
                unsafe {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                }
            }
        }
        flush_hit_test();
    }
}

#[cfg(windows)]
fn flush_hit_test() {
    #[repr(C)]
    struct MouseStroke {
        kind: u32,
        _pad: u32,
        dx: i32,
        dy: i32,
        data: u32,
        flags: u32,
        time: u32,
        _pad2: u32,
        extra: usize,
    }
    let input = MouseStroke {
        kind: 0,
        _pad: 0,
        dx: 0,
        dy: 0,
        data: 0,
        flags: 0x0001,
        time: 0,
        _pad2: 0,
        extra: 0,
    };
    unsafe {
        SendInput(1, (&input as *const MouseStroke).cast(), 40);
    }
}

#[cfg(windows)]
fn find_hwnd() -> *mut std::ffi::c_void {
    struct Search {
        pid: u32,
        hwnd: *mut std::ffi::c_void,
        area: i32,
    }
    unsafe extern "system" fn each(hwnd: *mut std::ffi::c_void, param: isize) -> i32 {
        let search = unsafe { &mut *(param as *mut Search) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != search.pid {
            return 1;
        }
        let mut rect = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe { GetWindowRect(hwnd, &mut rect) };
        let area = (rect.right - rect.left).max(0) * (rect.bottom - rect.top).max(0);
        if area > search.area {
            search.area = area;
            search.hwnd = hwnd;
        }
        1
    }
    let mut search = Search {
        pid: std::process::id(),
        hwnd: std::ptr::null_mut(),
        area: 0,
    };
    unsafe { EnumWindows(Some(each), &mut search as *mut Search as isize) };
    search.hwnd
}

#[cfg(not(windows))]
fn find_hwnd() -> *mut std::ffi::c_void {
    std::ptr::null_mut()
}

#[cfg(windows)]
#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
#[repr(C)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[repr(C)]
struct Margins {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn IsWindow(hwnd: *mut std::ffi::c_void) -> i32;
    fn EnumWindows(
        callback: Option<unsafe extern "system" fn(*mut std::ffi::c_void, isize) -> i32>,
        param: isize,
    ) -> i32;
    fn SetWindowPos(
        hwnd: *mut std::ffi::c_void,
        after: *mut std::ffi::c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn GetWindowThreadProcessId(hwnd: *mut std::ffi::c_void, pid: *mut u32) -> u32;
    fn GetWindowRect(hwnd: *mut std::ffi::c_void, rect: *mut WinRect) -> i32;
    fn SetWindowRgn(hwnd: *mut std::ffi::c_void, region: *mut std::ffi::c_void, redraw: i32)
        -> i32;
    fn GetWindowLongPtrW(hwnd: *mut std::ffi::c_void, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: *mut std::ffi::c_void, index: i32, value: isize) -> isize;
    fn SetWindowDisplayAffinity(hwnd: *mut std::ffi::c_void, affinity: u32) -> i32;
    fn GetWindowDisplayAffinity(hwnd: *mut std::ffi::c_void, affinity: *mut u32) -> i32;
    fn IsWindowVisible(hwnd: *mut std::ffi::c_void) -> i32;
    fn SendInput(count: u32, inputs: *const std::ffi::c_void, size: i32) -> u32;
}

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmExtendFrameIntoClientArea(hwnd: *mut std::ffi::c_void, margins: *const Margins) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut std::ffi::c_void;
    fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> *mut std::ffi::c_void;
    fn CreatePolygonRgn(
        points: *const WinPoint,
        count: i32,
        fill_mode: i32,
    ) -> *mut std::ffi::c_void;
    fn CombineRgn(
        dest: *mut std::ffi::c_void,
        src1: *mut std::ffi::c_void,
        src2: *mut std::ffi::c_void,
        mode: i32,
    ) -> i32;
    fn DeleteObject(object: *mut std::ffi::c_void) -> i32;
}

#[cfg(test)]
mod tests {
    use super::{
        cycle_monitor, fit_corner_radii, host_pixels, input_focus_enabled, move_space,
        points_from_pixels, select_monitor, set_input_focus, set_test_monitors, virtual_desktop,
        work_area_points, CaptureMode, MonitorInfo, PaintedRegion, PixelRegion, ScreenRect,
    };
    use eframe::egui;

    #[test]
    fn points_shrink_on_a_scaled_display() {
        assert!((points_from_pixels(1920, 96) - 1920.0).abs() < 1e-3);
        assert!((points_from_pixels(1920, 144) - 1280.0).abs() < 1e-3);
    }

    #[test]
    fn a_rect_scales_into_client_pixels() {
        let rect = egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 70.0));
        let pixels = PixelRegion::from_points(PaintedRegion::rect(rect), 1.5).unwrap();
        assert_eq!(
            (pixels.left, pixels.top, pixels.right, pixels.bottom),
            (15, 30, 165, 105)
        );
        assert_eq!(pixels.corners, [0, 0, 0, 0]);
    }

    #[test]
    fn dock_chip_radii_scale_and_clamp_to_the_half_size() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 100.0));
        let pixels =
            PixelRegion::from_points(PaintedRegion::rounded(rect, [900.0, 900.0, 0.0, 0.0]), 1.0)
                .unwrap();
        assert_eq!(pixels.corners, [100, 100, 0, 0]);
    }

    #[test]
    fn asymmetric_corners_scale_per_side() {
        let fitted = fit_corner_radii(100.0, 80.0, [80.0, 40.0, 10.0, 90.0]);
        // Top pair scales first (120 -> 100), then the left pair (tl+bl -> 80).
        assert!((fitted[0] - 34.04255).abs() < 0.01);
        assert!((fitted[1] - 33.33333).abs() < 0.01);
        assert!((fitted[2] - 10.0).abs() < 0.01);
        assert!((fitted[3] - 45.95745).abs() < 0.01);
        assert!(fitted[0] + fitted[1] <= 100.01);
        assert!(fitted[0] + fitted[3] <= 80.01);
        let chip = fit_corner_radii(200.0, 100.0, [900.0, 900.0, 0.0, 0.0]);
        assert_eq!(chip, [100.0, 100.0, 0.0, 0.0]);
    }

    #[test]
    fn input_focus_flag_toggles_without_a_window() {
        set_input_focus(true);
        assert!(input_focus_enabled());
        set_input_focus(false);
        assert!(!input_focus_enabled());
    }

    #[test]
    fn capture_none_excludes_the_host() {
        assert!(!CaptureMode::from_setting("all").exclude_host());
        assert!(!CaptureMode::from_setting("pages").exclude_host());
        assert!(CaptureMode::from_setting("none").exclude_host());
        assert!(CaptureMode::from_setting("2").exclude_host());
    }

    #[test]
    fn monitors_union_and_work_area_stay_on_the_selected_display() {
        let left = MonitorInfo {
            index: 0,
            device: "\\\\.\\DISPLAY1".to_string(),
            rect: ScreenRect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            work: ScreenRect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
            dpi: 96,
            scale: 1.0,
            primary: true,
        };
        let right = MonitorInfo {
            index: 1,
            device: "\\\\.\\DISPLAY2".to_string(),
            rect: ScreenRect {
                left: 1920,
                top: 0,
                right: 3200,
                bottom: 1080,
            },
            work: ScreenRect {
                left: 1920,
                top: 0,
                right: 3200,
                bottom: 1080,
            },
            dpi: 144,
            scale: 1.5,
            primary: false,
        };
        set_test_monitors(Some(vec![left, right]));
        let desk = virtual_desktop();
        assert_eq!(
            (desk.left, desk.top, desk.width(), desk.height()),
            (0, 0, 3200, 1080)
        );
        assert!(select_monitor(1));
        let host = host_pixels();
        assert_eq!(host, (1920, 0, 1280, 1080));
        let space = move_space();
        assert_eq!(space.desk_w, 3200);
        assert_eq!(space.screen_w, 1280);
        let work = work_area_points();
        assert!((work.w - 1280.0 * 96.0 / 144.0).abs() < 0.1);
        assert_eq!(cycle_monitor(1), 0);
        set_test_monitors(None);
    }

    #[test]
    fn grab_exclusion_skips_the_already_hidden_host() {
        assert!(CaptureMode::All.hide_host_during_grab());
        assert!(CaptureMode::Pages.hide_host_during_grab());
        assert!(!CaptureMode::None.hide_host_during_grab());
        let skipped = super::CaptureExclusionGuard::begin_for(CaptureMode::None);
        assert!(!skipped.applied());
        super::set_live_capture(CaptureMode::Pages);
        assert_eq!(super::live_capture(), CaptureMode::Pages);
        super::set_live_capture(CaptureMode::All);
    }
}
