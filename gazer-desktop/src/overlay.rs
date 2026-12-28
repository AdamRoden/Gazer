//! The screen-sized host, clipped to boards, plus a click-through overlay HWND.
//!
//! Qt paints boards on `PageHostWindow` (capturable) and assist chrome on
//! separate `OverlaySurface` HWNDs (`WS_EX_TRANSPARENT` +
//! `WDA_EXCLUDEFROMCAPTURE`). Rust matches that split: this host keeps keys and
//! pages; [`TOOL_WINDOW_TITLE`] is the assist overlay (mag, pick, reticle, drag
//! line, pies). The overlay is omitted from grabs; the host is not, unless Setup
//! → None.
//!
//! The swapchain clears transparent. wgpu's Win32 HWND swapchain only supports
//! an opaque alpha mode, so that clear covers the monitor in black. On Windows
//! the host presents into a DirectComposition visual instead (see `main`), which
//! keeps premultiplied alpha. That visual shows the desktop when the HWND has
//! no redirection bitmap and no system backdrop. eframe cannot ask winit for
//! `WS_EX_NOREDIRECTIONBITMAP`, so [`install_transparent_window`] puts the bit
//! back on every style write for Gazer windows. winit still turns on blur-behind
//! and the auto backdrop; both are cleared once the window exists. Do not call
//! `DwmExtendFrameIntoClientArea`. The host HWND is sized to the painted
//! boards (`PageHostWindow::fitToChrome`) so the DirectComposition visual is
//! not a fullscreen plane. The overlay HWND is created only while assist
//! chrome is live, click-through, and clipped to that chrome.

use eframe::egui;

#[path = "overlay_capture.rs"]
mod capture;
#[cfg(test)]
pub use capture::CaptureExclusionGuard;
pub use capture::{
    input_focus_enabled, live_capture, set_input_focus, set_live_capture, with_capture_excluded,
    CaptureMode,
};

#[path = "overlay_monitors.rs"]
mod monitors;
pub(crate) use monitors::points_from_pixels;
#[cfg(test)]
pub use monitors::set_test_monitors;
pub use monitors::{
    cycle_monitor, host_origin_points, host_pixels, list_monitors, move_space, primary_points,
    select_monitor, selected_monitor, virtual_desktop, work_area_points,
};
#[cfg(test)]
pub use monitors::{MonitorInfo, ScreenRect};

pub(super) const WDA_NONE: u32 = 0;
pub(super) const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

/// Title of the assist overlay HWND. `CreateWindowExW` stamps this the same
/// way as the host so DirectComposition keeps alpha.
pub const TOOL_WINDOW_TITLE: &str = "Gazer Overlay";

/// Native page-editor HWND. Prefix of the window title; the file name is appended.
/// This window is a normal overlapped frame behind the Gazer TOPMOST band.
pub const EDITOR_WINDOW_TITLE: &str = "Gazer Page Editor";

/// One painted host piece. Corner radii are in egui points: nw, ne, se, sw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintedRegion {
    pub rect: egui::Rect,
    pub corners: [f32; 4],
    /// Assist chrome painted on the overlay HWND. The host region ignores
    /// these so boards stay capturable and clickable.
    pub visual: bool,
}

impl PaintedRegion {
    pub fn rect(rect: egui::Rect) -> Self {
        Self {
            rect,
            corners: [0.0; 4],
            visual: false,
        }
    }

    pub fn visual(rect: egui::Rect) -> Self {
        Self {
            rect,
            corners: [0.0; 4],
            visual: true,
        }
    }

    pub fn rounded(rect: egui::Rect, corners: [f32; 4]) -> Self {
        Self {
            rect,
            corners,
            visual: false,
        }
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
    last_fit: Option<(egui::Pos2, egui::Vec2)>,
}

impl Overlay {
    pub fn new() -> Self {
        Self {
            hwnd: 0,
            last: Vec::new(),
            restack_at: std::time::Instant::now(),
            chrome_applied: false,
            capture: CaptureMode::All,
            last_fit: None,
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
            restack_band();
            self.restack_at = std::time::Instant::now();
        }
        let pixels: Vec<PixelRegion> = regions
            .iter()
            .filter(|region| !region.visual)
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

    /// Size the host to the painted boards, matching Qt `fitToChrome`.
    pub fn fit_host_window(&mut self, ctx: &egui::Context, regions: &[PaintedRegion]) {
        let Some(local) = fitted_host_rect(regions, HOST_FIT_PAD) else {
            return;
        };
        let (wx, wy) = window_origin_points().unwrap_or_else(host_origin_points);
        self.send_fit(
            ctx,
            egui::pos2(wx + local.min.x, wy + local.min.y),
            local.size().max(egui::vec2(1.0, 1.0)),
        );
    }

    /// Restore the host to the selected monitor. Used while the tools window is open.
    pub fn fit_host_to_monitor(&mut self, ctx: &egui::Context) {
        let (width, height) = primary_points();
        let (x, y) = host_origin_points();
        self.send_fit(ctx, egui::pos2(x, y), egui::vec2(width, height));
    }

    pub fn clear_fit(&mut self) {
        self.last_fit = None;
    }

    fn send_fit(&mut self, ctx: &egui::Context, pos: egui::Pos2, size: egui::Vec2) {
        if let Some((last_pos, last_size)) = self.last_fit {
            if (last_pos - pos).length() < FIT_EPS && (last_size - size).length() < FIT_EPS {
                return;
            }
        }
        self.last_fit = Some((pos, size));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }
}

const HOST_FIT_PAD: f32 = 16.0;
const FIT_EPS: f32 = 0.5;

/// Union of host (non-visual) painted rects plus pad, in painter points.
#[must_use]
pub fn fitted_host_rect(regions: &[PaintedRegion], pad: f32) -> Option<egui::Rect> {
    let mut union: Option<egui::Rect> = None;
    for region in regions.iter().filter(|region| !region.visual) {
        if region.rect.width() < 0.5 || region.rect.height() < 0.5 {
            continue;
        }
        union = Some(match union {
            Some(current) => current.union(region.rect),
            None => region.rect,
        });
    }
    Some(union?.expand(pad.max(0.0)))
}

/// Layout space for boards: the selected monitor, even when the host HWND is
/// smaller. Without a live host, `content` is used unchanged (tests).
#[must_use]
pub fn layout_viewport(content: egui::Rect) -> egui::Rect {
    let Some((wx, wy)) = window_origin_points() else {
        return content;
    };
    let (mw, mh) = primary_points();
    let (mx, my) = host_origin_points();
    egui::Rect::from_min_size(
        egui::pos2(content.min.x - (wx - mx), content.min.y - (wy - my)),
        egui::vec2(mw, mh),
    )
}

/// Clip the assist overlay HWND to its painted chrome.
pub fn apply_tool_region(regions: &[PaintedRegion], pixels_per_point: f32) {
    #[cfg(windows)]
    {
        let hwnd = tool_hwnd();
        if hwnd.is_null() {
            return;
        }
        let pixels: Vec<PixelRegion> = regions
            .iter()
            .filter_map(|region| PixelRegion::from_points(*region, pixels_per_point))
            .collect();
        let id = hwnd as usize;
        if let Ok(last) = TOOL_LAST.lock() {
            if last.0 == id && last.1 == pixels {
                return;
            }
        }
        if set_region(hwnd, &pixels) {
            if let Ok(mut last) = TOOL_LAST.lock() {
                *last = (id, pixels);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (regions, pixels_per_point);
    }
}

#[cfg(windows)]
static TOOL_LAST: std::sync::Mutex<(usize, Vec<PixelRegion>)> =
    std::sync::Mutex::new((0, Vec::new()));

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
pub(super) fn hwnd_alive(hwnd: usize) -> bool {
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

/// Host then overlay, matching Qt `restackGazerBand` (overlays in front).
#[cfg(windows)]
fn restack_band() {
    let host = host_hwnd();
    let overlay = tool_hwnd();
    if !host.is_null() {
        restack(host);
    }
    if !overlay.is_null() {
        restack(overlay);
    }
}

#[cfg(not(windows))]
fn restack_band() {}

fn title_has_prefix(got: &[u16], prefix: &[u16]) -> bool {
    got.len() >= prefix.len() && got[..prefix.len()] == prefix[..]
}

/// True when `title` is the page-editor window (exact or with the file suffix).
#[cfg(test)]
pub fn is_editor_title(title: &str) -> bool {
    title == EDITOR_WINDOW_TITLE || title.starts_with(&format!("{EDITOR_WINDOW_TITLE} "))
}

/// Keep the page editor a normal overlapped HWND behind host and overlay.
pub fn place_editor_behind_band() {
    #[cfg(windows)]
    {
        let hwnd = editor_hwnd();
        if hwnd.is_null() {
            return;
        }
        let id = hwnd as usize;
        let needs = EDITOR_CHROME.load(std::sync::atomic::Ordering::SeqCst) != id
            || is_topmost(hwnd)
            || has_owner(hwnd);
        if needs {
            demote_editor(hwnd);
            restack_band();
            EDITOR_CHROME.store(id, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// Drop the cached editor HWND when that window closes.
pub fn release_editor_hwnd() {
    #[cfg(windows)]
    {
        EDITOR.store(0, std::sync::atomic::Ordering::SeqCst);
        EDITOR_CHROME.store(0, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(windows)]
fn editor_hwnd() -> *mut std::ffi::c_void {
    let stored = EDITOR.load(std::sync::atomic::Ordering::SeqCst) as *mut std::ffi::c_void;
    if !stored.is_null() && hwnd_alive(stored as usize) {
        return stored;
    }
    let found = find_hwnd_title_prefix(EDITOR_WINDOW_TITLE);
    EDITOR.store(found as usize, std::sync::atomic::Ordering::SeqCst);
    found
}

#[cfg(windows)]
fn is_topmost(hwnd: *mut std::ffi::c_void) -> bool {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST != 0 }
}

#[cfg(windows)]
fn has_owner(hwnd: *mut std::ffi::c_void) -> bool {
    const GWLP_HWNDPARENT: i32 = -8;
    unsafe { GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != 0 }
}

#[cfg(windows)]
fn demote_editor(hwnd: *mut std::ffi::c_void) {
    const GWL_EXSTYLE: i32 = -20;
    const GWLP_HWNDPARENT: i32 = -8;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const HWND_NOTOPMOST: isize = -2;
    unsafe {
        if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != 0 {
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0);
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & !WS_EX_TOPMOST;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST as *mut std::ffi::c_void,
            0,
            0,
            0,
            0,
            0x0001 | 0x0002 | 0x0010 | 0x0020,
        );
    }
}

#[cfg(windows)]
fn find_hwnd_title_prefix(prefix: &str) -> *mut std::ffi::c_void {
    struct Search {
        pid: u32,
        want: Vec<u16>,
        hwnd: *mut std::ffi::c_void,
    }
    unsafe extern "system" fn each(hwnd: *mut std::ffi::c_void, param: isize) -> i32 {
        let search = unsafe { &mut *(param as *mut Search) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != search.pid {
            return 1;
        }
        let mut buf = [0u16; 64];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 0 {
            return 1;
        }
        if title_has_prefix(&buf[..n as usize], &search.want) {
            search.hwnd = hwnd;
            return 0;
        }
        1
    }
    let mut search = Search {
        pid: std::process::id(),
        want: prefix.encode_utf16().collect(),
        hwnd: std::ptr::null_mut(),
    };
    unsafe { EnumWindows(Some(each), &mut search as *mut Search as isize) };
    search.hwnd
}

#[cfg(windows)]
fn is_click_through(hwnd: *mut std::ffi::c_void) -> bool {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TRANSPARENT: isize = 0x0000_0020;
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT != 0 }
}

#[cfg(windows)]
fn apply_click_through(hwnd: *mut std::ffi::c_void) {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TRANSPARENT: isize = 0x0000_0020;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    unsafe {
        let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        ex |= WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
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
    }
}

#[cfg(windows)]
static TOOL_CHROME_HWND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Apply OverlaySurface chrome once per HWND. Restack only when the overlay
/// HWND is new; the host already restacks the band on its 300 ms timer.
/// Re-apply `WS_EX_TRANSPARENT` if winit cleared it (fullscreen hit-test).
pub fn sync_tool_window() {
    #[cfg(windows)]
    {
        let hwnd = tool_hwnd();
        if hwnd.is_null() {
            TOOL_CHROME_HWND.store(0, std::sync::atomic::Ordering::SeqCst);
            return;
        }
        let id = hwnd as usize;
        if TOOL_CHROME_HWND.load(std::sync::atomic::Ordering::SeqCst) != id {
            apply_chrome(hwnd);
            apply_click_through(hwnd);
            TOOL_CHROME_HWND.store(id, std::sync::atomic::Ordering::SeqCst);
            restack_band();
        } else if !is_click_through(hwnd) {
            apply_click_through(hwnd);
        }
        apply_capture(hwnd, live_capture().exclude_overlay());
    }
}

#[cfg(not(windows))]
fn restack(_hwnd: *mut std::ffi::c_void) {}

#[cfg(windows)]
pub(super) fn apply_chrome(hwnd: *mut std::ffi::c_void) {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_APPWINDOW: isize = 0x0004_0000;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    finish_transparent_host(hwnd);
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
pub(super) fn apply_affinity(hwnd: *mut std::ffi::c_void, affinity: u32) {
    unsafe {
        SetWindowDisplayAffinity(hwnd, affinity);
    }
}

#[cfg(not(windows))]
fn apply_affinity(_hwnd: *mut std::ffi::c_void, _affinity: u32) {}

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

#[must_use]
pub fn window_origin_points() -> Option<(f32, f32)> {
    #[cfg(windows)]
    {
        let hwnd = find_hwnd();
        if hwnd.is_null() {
            return None;
        }
        let mut rect = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return None;
        }
        let dpi = selected_monitor().dpi;
        Some((
            points_from_pixels(rect.left, dpi),
            points_from_pixels(rect.top, dpi),
        ))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn host_hwnd() -> *mut std::ffi::c_void {
    find_hwnd()
}

#[cfg(not(windows))]
fn host_hwnd() -> *mut std::ffi::c_void {
    std::ptr::null_mut()
}

#[cfg(windows)]
pub(super) fn tool_hwnd() -> *mut std::ffi::c_void {
    let stored = OVERLAY.load(std::sync::atomic::Ordering::SeqCst) as *mut std::ffi::c_void;
    if !stored.is_null() && hwnd_alive(stored as usize) {
        return stored;
    }
    let found = find_hwnd_titled(TOOL_WINDOW_TITLE);
    OVERLAY.store(found as usize, std::sync::atomic::Ordering::SeqCst);
    found
}

/// Drop the cached overlay HWND when assist chrome is gone so a recycled
/// handle cannot be treated as the host, and so the next show restamps chrome.
pub fn release_tool_hwnd() {
    #[cfg(windows)]
    {
        OVERLAY.store(0, std::sync::atomic::Ordering::SeqCst);
        TOOL_CHROME_HWND.store(0, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut last) = TOOL_LAST.lock() {
            *last = (0, Vec::new());
        }
    }
}

#[cfg(not(windows))]
pub(super) fn tool_hwnd() -> *mut std::ffi::c_void {
    std::ptr::null_mut()
}

#[cfg(windows)]
pub(super) fn find_hwnd() -> *mut std::ffi::c_void {
    let stored = HOST.load(std::sync::atomic::Ordering::SeqCst) as *mut std::ffi::c_void;
    if !stored.is_null() && hwnd_alive(stored as usize) {
        return stored;
    }
    struct Search {
        pid: u32,
        skip: usize,
        skip_editor: usize,
        skip_title: Vec<u16>,
        skip_editor_prefix: Vec<u16>,
        hwnd: *mut std::ffi::c_void,
        area: i32,
    }
    unsafe extern "system" fn each(hwnd: *mut std::ffi::c_void, param: isize) -> i32 {
        let search = unsafe { &mut *(param as *mut Search) };
        if search.skip != 0 && hwnd as usize == search.skip {
            return 1;
        }
        if search.skip_editor != 0 && hwnd as usize == search.skip_editor {
            return 1;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != search.pid {
            return 1;
        }
        let mut buf = [0u16; 64];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if n > 0 {
            let got = &buf[..n as usize];
            if got == search.skip_title.as_slice()
                || title_has_prefix(got, &search.skip_editor_prefix)
            {
                return 1;
            }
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
        skip: OVERLAY.load(std::sync::atomic::Ordering::SeqCst),
        skip_editor: EDITOR.load(std::sync::atomic::Ordering::SeqCst),
        skip_title: TOOL_WINDOW_TITLE.encode_utf16().collect(),
        skip_editor_prefix: EDITOR_WINDOW_TITLE.encode_utf16().collect(),
        hwnd: std::ptr::null_mut(),
        area: 0,
    };
    unsafe { EnumWindows(Some(each), &mut search as *mut Search as isize) };
    if !search.hwnd.is_null() {
        HOST.store(search.hwnd as usize, std::sync::atomic::Ordering::SeqCst);
    }
    search.hwnd
}

#[cfg(windows)]
fn find_hwnd_titled(title: &str) -> *mut std::ffi::c_void {
    struct Search {
        pid: u32,
        want: Vec<u16>,
        hwnd: *mut std::ffi::c_void,
    }
    unsafe extern "system" fn each(hwnd: *mut std::ffi::c_void, param: isize) -> i32 {
        let search = unsafe { &mut *(param as *mut Search) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != search.pid {
            return 1;
        }
        let mut buf = [0u16; 64];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 0 {
            return 1;
        }
        let got = &buf[..n as usize];
        if got == search.want.as_slice() {
            search.hwnd = hwnd;
            return 0;
        }
        1
    }
    let mut search = Search {
        pid: std::process::id(),
        want: title.encode_utf16().collect(),
        hwnd: std::ptr::null_mut(),
    };
    unsafe { EnumWindows(Some(each), &mut search as *mut Search as isize) };
    search.hwnd
}

#[cfg(not(windows))]
pub(super) fn find_hwnd() -> *mut std::ffi::c_void {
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
    fn GetWindowTextW(hwnd: *mut std::ffi::c_void, text: *mut u16, max: i32) -> i32;
    fn SetWindowRgn(hwnd: *mut std::ffi::c_void, region: *mut std::ffi::c_void, redraw: i32)
        -> i32;
    fn GetWindowLongPtrW(hwnd: *mut std::ffi::c_void, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: *mut std::ffi::c_void, index: i32, value: isize) -> isize;
    fn SetWindowDisplayAffinity(hwnd: *mut std::ffi::c_void, affinity: u32) -> i32;
    fn IsWindowVisible(hwnd: *mut std::ffi::c_void) -> i32;
    fn SendInput(count: u32, inputs: *const std::ffi::c_void, size: i32) -> u32;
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

/// `WS_EX_NOREDIRECTIONBITMAP`. The swapchain can keep its alpha only when this
/// is set before the surface exists, and still set when winit rewrites the style.
#[cfg(windows)]
const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    fn VirtualProtect(
        address: *mut std::ffi::c_void,
        size: usize,
        protect: u32,
        old: *mut u32,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmEnableBlurBehindWindow(hwnd: *mut std::ffi::c_void, blur: *const DwmBlurBehind) -> i32;
    fn DwmSetWindowAttribute(
        hwnd: *mut std::ffi::c_void,
        attribute: u32,
        value: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
#[repr(C)]
struct DwmBlurBehind {
    flags: u32,
    enable: i32,
    region: *mut std::ffi::c_void,
    transition: i32,
}

/// Ask user32 to keep [`WS_EX_NOREDIRECTIONBITMAP`] on the host window.
///
/// eframe's viewport builder cannot set winit's `no_redirection_bitmap`
/// attribute. Without that attribute, winit's style rewrite clears the bit
/// before the swapchain is created and the client presents black. This patches
/// the process import table so the bit is on at `CreateWindowExW` and stays on
/// through later `SetWindowLong` calls. winit also enables blur-behind for a
/// transparent window that lacked the attribute; that sheet is turned off once
/// the host exists.
pub fn install_transparent_window() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(install_swapchain_imports);
    }
}

#[cfg(windows)]
fn install_swapchain_imports() {
    unsafe {
        patch_user32_imports();
    }
}

#[cfg(windows)]
thread_local! {
    static CREATING_HOST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(windows)]
static HOST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(windows)]
static OVERLAY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(windows)]
static EDITOR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(windows)]
static EDITOR_CHROME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(windows)]
static ORIG_CREATE: std::sync::atomic::AtomicPtr<()> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

#[cfg(windows)]
static ORIG_SET_LONG: std::sync::atomic::AtomicPtr<()> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

#[cfg(windows)]
static ORIG_SET_LONG_PTR: std::sync::atomic::AtomicPtr<()> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

#[cfg(windows)]
fn creating_host() -> bool {
    CREATING_HOST.with(std::cell::Cell::get)
}

#[cfg(windows)]
fn is_host_hwnd(hwnd: *mut std::ffi::c_void) -> bool {
    let host = HOST.load(std::sync::atomic::Ordering::Relaxed);
    host != 0 && hwnd as usize == host
}

#[cfg(windows)]
fn is_overlay_hwnd(hwnd: *mut std::ffi::c_void) -> bool {
    let overlay = OVERLAY.load(std::sync::atomic::Ordering::Relaxed);
    overlay != 0 && hwnd as usize == overlay
}

#[cfg(windows)]
fn is_stamped_hwnd(hwnd: *mut std::ffi::c_void) -> bool {
    is_host_hwnd(hwnd) || is_overlay_hwnd(hwnd)
}

#[cfg(windows)]
fn wide_eq(ptr: *const u16, title: &str) -> bool {
    if ptr.is_null() || (ptr as usize) < 0x1_0000 {
        return false;
    }
    let mut expected = title.encode_utf16();
    let mut index = 0usize;
    loop {
        let actual = unsafe { *ptr.add(index) };
        match expected.next() {
            Some(unit) if actual == unit => {}
            Some(_) => return false,
            None => return actual == 0,
        }
        index += 1;
        if index > 64 {
            return false;
        }
    }
}

#[cfg(windows)]
fn keep_no_redirection(ex_style: u32) -> u32 {
    ex_style | WS_EX_NOREDIRECTIONBITMAP
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn create_host(
    ex_style: u32,
    class_name: *const u16,
    window_name: *const u16,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: *mut std::ffi::c_void,
    menu: *mut std::ffi::c_void,
    instance: *mut std::ffi::c_void,
    param: *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    let is_host = wide_eq(window_name, "Gazer");
    let is_overlay = wide_eq(window_name, TOOL_WINDOW_TITLE);
    let stamp = is_host || is_overlay;
    let ex_style = if stamp {
        keep_no_redirection(ex_style)
    } else {
        ex_style
    };
    if stamp {
        CREATING_HOST.with(|flag| flag.set(true));
    }
    let orig: unsafe extern "system" fn(
        u32,
        *const u16,
        *const u16,
        u32,
        i32,
        i32,
        i32,
        i32,
        *mut std::ffi::c_void,
        *mut std::ffi::c_void,
        *mut std::ffi::c_void,
        *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void =
        unsafe { std::mem::transmute(ORIG_CREATE.load(std::sync::atomic::Ordering::SeqCst)) };
    let hwnd = unsafe {
        orig(
            ex_style,
            class_name,
            window_name,
            style,
            x,
            y,
            width,
            height,
            parent,
            menu,
            instance,
            param,
        )
    };
    if stamp {
        CREATING_HOST.with(|flag| flag.set(false));
        if !hwnd.is_null() {
            if is_host {
                HOST.store(hwnd as usize, std::sync::atomic::Ordering::SeqCst);
            }
            if is_overlay {
                OVERLAY.store(hwnd as usize, std::sync::atomic::Ordering::SeqCst);
            }
            finish_transparent_host(hwnd);
        }
    }
    hwnd
}

#[cfg(windows)]
fn finish_transparent_host(hwnd: *mut std::ffi::c_void) {
    // winit turns these on because it does not know the no-redirection bit is
    // set. Blur-behind and the auto backdrop both fill this client black.
    // DWMSBT_NONE is 1. Attribute 38 is DWMWA_SYSTEMBACKDROP_TYPE.
    let blur = DwmBlurBehind {
        flags: 0x0000_0001,
        enable: 0,
        region: std::ptr::null_mut(),
        transition: 0,
    };
    let backdrop_none: i32 = 1;
    unsafe {
        let _ = DwmEnableBlurBehindWindow(hwnd, &blur);
        let _ = DwmSetWindowAttribute(
            hwnd,
            38,
            (&backdrop_none as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

#[cfg(windows)]
unsafe extern "system" fn set_long_host(
    hwnd: *mut std::ffi::c_void,
    index: i32,
    mut value: i32,
) -> i32 {
    if index == -20 && (creating_host() || is_stamped_hwnd(hwnd)) {
        value = keep_no_redirection(value as u32) as i32;
    }
    let orig: unsafe extern "system" fn(*mut std::ffi::c_void, i32, i32) -> i32 =
        unsafe { std::mem::transmute(ORIG_SET_LONG.load(std::sync::atomic::Ordering::SeqCst)) };
    unsafe { orig(hwnd, index, value) }
}

#[cfg(windows)]
unsafe extern "system" fn set_long_ptr_host(
    hwnd: *mut std::ffi::c_void,
    index: i32,
    mut value: isize,
) -> isize {
    if index == -20 && (creating_host() || is_stamped_hwnd(hwnd)) {
        value |= WS_EX_NOREDIRECTIONBITMAP as isize;
    }
    let orig: unsafe extern "system" fn(*mut std::ffi::c_void, i32, isize) -> isize =
        unsafe { std::mem::transmute(ORIG_SET_LONG_PTR.load(std::sync::atomic::Ordering::SeqCst)) };
    unsafe { orig(hwnd, index, value) }
}

#[cfg(windows)]
unsafe fn patch_user32_imports() {
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as *const u8;
    if base.is_null() {
        return;
    }
    let dos = base as *const ImageDosHeader;
    if unsafe { (*dos).e_magic } != 0x5A4D {
        return;
    }
    let nt = unsafe { base.add((*dos).e_lfanew as usize) } as *const ImageNtHeaders64;
    if unsafe { (*nt).signature } != 0x0000_4550 {
        return;
    }
    let import = unsafe { (*nt).optional.data_directory[1] };
    if import.virtual_address == 0 {
        return;
    }
    let mut desc =
        unsafe { base.add(import.virtual_address as usize) } as *const ImageImportDescriptor;
    let mut dirs = 0u32;
    while unsafe { (*desc).name } != 0 && dirs < 64 {
        let name = unsafe { base.add((*desc).name as usize) };
        if import_name_is(name, b"user32.dll") {
            patch_descriptor(base, desc);
        }
        desc = unsafe { desc.add(1) };
        dirs += 1;
    }
}

#[cfg(windows)]
fn import_name_is(name: *const u8, expected: &[u8]) -> bool {
    let mut index = 0usize;
    loop {
        let byte = unsafe { *name.add(index) };
        if byte == 0 {
            return index == expected.len();
        }
        if index >= expected.len() || !byte.eq_ignore_ascii_case(&expected[index]) {
            return false;
        }
        index += 1;
    }
}

#[cfg(windows)]
unsafe fn patch_descriptor(base: *const u8, desc: *const ImageImportDescriptor) {
    let mut name_thunk = unsafe { base.add((*desc).original_first_thunk as usize) } as *const u64;
    let mut iat = unsafe { base.add((*desc).first_thunk as usize) } as *mut u64;
    if unsafe { (*desc).original_first_thunk } == 0 {
        name_thunk = iat as *const u64;
    }
    while unsafe { *name_thunk } != 0 {
        let entry = unsafe { *name_thunk };
        if entry & (1 << 63) == 0 {
            let import_name = unsafe { base.add(entry as usize).add(2) };
            let Some(slot) = import_symbol(import_name) else {
                name_thunk = unsafe { name_thunk.add(1) };
                iat = unsafe { iat.add(1) };
                continue;
            };
            let hook: *mut () = match slot {
                ImportSlot::Create => create_host as *mut (),
                ImportSlot::SetLong => set_long_host as *mut (),
                ImportSlot::SetLongPtr => set_long_ptr_host as *mut (),
            };
            let original = unsafe { *iat } as *mut ();
            match slot {
                ImportSlot::Create => {
                    ORIG_CREATE.store(original, std::sync::atomic::Ordering::SeqCst)
                }
                ImportSlot::SetLong => {
                    ORIG_SET_LONG.store(original, std::sync::atomic::Ordering::SeqCst)
                }
                ImportSlot::SetLongPtr => {
                    ORIG_SET_LONG_PTR.store(original, std::sync::atomic::Ordering::SeqCst)
                }
            }
            write_iat(iat, hook as u64);
        }
        name_thunk = unsafe { name_thunk.add(1) };
        iat = unsafe { iat.add(1) };
    }
}

#[cfg(windows)]
enum ImportSlot {
    Create,
    SetLong,
    SetLongPtr,
}

#[cfg(windows)]
fn import_symbol(name: *const u8) -> Option<ImportSlot> {
    if import_name_is(name, b"CreateWindowExW") {
        Some(ImportSlot::Create)
    } else if import_name_is(name, b"SetWindowLongW") {
        Some(ImportSlot::SetLong)
    } else if import_name_is(name, b"SetWindowLongPtrW") {
        Some(ImportSlot::SetLongPtr)
    } else {
        None
    }
}

#[cfg(windows)]
fn write_iat(slot: *mut u64, value: u64) {
    let mut old = 0u32;
    let ok = unsafe { VirtualProtect(slot.cast(), std::mem::size_of::<u64>(), 0x04, &mut old) };
    if ok == 0 {
        return;
    }
    unsafe { slot.write(value) };
    unsafe {
        let _ = VirtualProtect(slot.cast(), std::mem::size_of::<u64>(), old, &mut old);
    }
}

#[cfg(windows)]
#[derive(Clone, Copy)]
#[repr(C)]
struct ImageDosHeader {
    e_magic: u16,
    _pad: [u16; 29],
    e_lfanew: i32,
}

#[cfg(windows)]
#[derive(Clone, Copy)]
#[repr(C)]
struct ImageFileHeader {
    machine: u16,
    number_of_sections: u16,
    time_date_stamp: u32,
    pointer_to_symbol_table: u32,
    number_of_symbols: u32,
    size_of_optional_header: u16,
    characteristics: u16,
}

#[cfg(windows)]
#[derive(Clone, Copy)]
#[repr(C)]
struct ImageDataDirectory {
    virtual_address: u32,
    size: u32,
}

#[cfg(windows)]
#[derive(Clone, Copy)]
#[repr(C)]
struct ImageOptionalHeader64 {
    magic: u16,
    major_linker: u8,
    minor_linker: u8,
    size_of_code: u32,
    size_of_initialized_data: u32,
    size_of_uninitialized_data: u32,
    address_of_entry_point: u32,
    base_of_code: u32,
    image_base: u64,
    section_alignment: u32,
    file_alignment: u32,
    major_os: u16,
    minor_os: u16,
    major_image: u16,
    minor_image: u16,
    major_subsystem: u16,
    minor_subsystem: u16,
    win32_version: u32,
    size_of_image: u32,
    size_of_headers: u32,
    checksum: u32,
    subsystem: u16,
    dll_characteristics: u16,
    size_of_stack_reserve: u64,
    size_of_stack_commit: u64,
    size_of_heap_reserve: u64,
    size_of_heap_commit: u64,
    loader_flags: u32,
    number_of_rva_and_sizes: u32,
    data_directory: [ImageDataDirectory; 16],
}

#[cfg(windows)]
#[derive(Clone, Copy)]
#[repr(C)]
struct ImageNtHeaders64 {
    signature: u32,
    file_header: ImageFileHeader,
    optional: ImageOptionalHeader64,
}

#[cfg(windows)]
const _: () = assert!(std::mem::offset_of!(ImageDosHeader, e_lfanew) == 60);
#[cfg(windows)]
const _: () = assert!(std::mem::size_of::<ImageFileHeader>() == 20);
#[cfg(windows)]
const _: () = assert!(std::mem::offset_of!(ImageOptionalHeader64, data_directory) == 112);
#[cfg(windows)]
const _: () = assert!(std::mem::size_of::<ImageImportDescriptor>() == 20);

#[cfg(windows)]
#[derive(Clone, Copy)]
#[repr(C)]
struct ImageImportDescriptor {
    original_first_thunk: u32,
    time_date_stamp: u32,
    forwarder_chain: u32,
    name: u32,
    first_thunk: u32,
}

#[cfg(test)]
mod tests {
    use super::{
        cycle_monitor, fit_corner_radii, fitted_host_rect, host_pixels, input_focus_enabled,
        move_space, points_from_pixels, select_monitor, set_input_focus, set_test_monitors,
        virtual_desktop, work_area_points, CaptureMode, MonitorInfo, PaintedRegion, PixelRegion,
        ScreenRect,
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

    #[cfg(windows)]
    #[test]
    fn an_atom_is_not_a_window_title() {
        assert!(!super::wide_eq(std::ptr::null(), "Gazer"));
        assert!(!super::wide_eq(0x20 as *const u16, "Gazer"));
        let mut titled: Vec<u16> = "Gazer".encode_utf16().collect();
        titled.push(0);
        assert!(super::wide_eq(titled.as_ptr(), "Gazer"));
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
    fn fitted_host_rect_unions_boards_and_skips_visuals() {
        let board = PaintedRegion::rect(egui::Rect::from_min_max(
            egui::pos2(100.0, 200.0),
            egui::pos2(400.0, 500.0),
        ));
        let visual = PaintedRegion::visual(egui::Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2(1920.0, 1080.0),
        ));
        let fitted = fitted_host_rect(&[board, visual], 16.0).unwrap();
        assert!((fitted.min.x - 84.0).abs() < 0.01);
        assert!((fitted.min.y - 184.0).abs() < 0.01);
        assert!((fitted.max.x - 416.0).abs() < 0.01);
        assert!((fitted.max.y - 516.0).abs() < 0.01);
        assert!(fitted_host_rect(&[], 16.0).is_none());
        assert!(fitted_host_rect(&[visual], 16.0).is_none());
    }

    #[test]
    fn grab_exclusion_follows_overlay_policy() {
        assert!(!CaptureMode::All.exclude_overlay());
        assert!(CaptureMode::Pages.exclude_overlay());
        assert!(CaptureMode::None.exclude_overlay());
        let skipped = super::CaptureExclusionGuard::begin_for(CaptureMode::None);
        assert!(!skipped.applied());
        super::set_live_capture(CaptureMode::Pages);
        assert_eq!(super::live_capture(), CaptureMode::Pages);
        super::set_live_capture(CaptureMode::All);
    }

    #[test]
    fn editor_title_matches_exact_and_file_suffix() {
        assert!(super::is_editor_title("Gazer Page Editor"));
        assert!(super::is_editor_title(
            "Gazer Page Editor \u{2014} main [C:\\layouts\\main.xml] * user"
        ));
        assert!(!super::is_editor_title("Gazer"));
        assert!(!super::is_editor_title("Gazer Overlay"));
    }
}
