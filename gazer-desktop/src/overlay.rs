//! The screen-sized window, clipped to the tools panel and the dock chips.
//!
//! The swapchain is opaque, so the window region is what leaves the desktop
//! visible and clickable. The HWND is found once. The region is replaced only
//! when those rects change. On Windows the host is a tool window that does not
//! activate, stays topmost, and can be omitted from screen capture.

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
}

pub struct Overlay {
    hwnd: usize,
    last: Vec<PixelRect>,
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
        if self.hwnd != 0 {
            apply_capture(self.hwnd as *mut std::ffi::c_void, mode.exclude_host());
        }
    }

    pub fn apply(&mut self, rects: &[egui::Rect], pixels_per_point: f32) {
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
        let pixels: Vec<PixelRect> = rects
            .iter()
            .filter_map(|rect| PixelRect::from_points(*rect, pixels_per_point))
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

/// Primary monitor size in egui points. `GetSystemMetrics` is physical pixels.
pub fn primary_points() -> (f32, f32) {
    let (width, height, dpi) = primary_metrics();
    (
        points_from_pixels(width, dpi),
        points_from_pixels(height, dpi),
    )
}

/// Primary work area in screen-local egui points. Falls back to the full monitor.
pub fn work_area_points() -> gazer_core::page::BoardRect {
    let (screen_w, screen_h, dpi) = primary_metrics();
    let (left, top, right, bottom) = work_area_pixels(screen_w, screen_h);
    gazer_core::page::BoardRect {
        x: f64::from(points_from_pixels(left, dpi)),
        y: f64::from(points_from_pixels(top, dpi)),
        w: f64::from(points_from_pixels((right - left).max(1), dpi)),
        h: f64::from(points_from_pixels((bottom - top).max(1), dpi)),
    }
}

fn points_from_pixels(pixels: i32, dpi: u32) -> f32 {
    pixels as f32 * 96.0 / (dpi.max(96) as f32)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PixelRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl PixelRect {
    fn from_points(rect: egui::Rect, pixels_per_point: f32) -> Option<Self> {
        let left = (rect.min.x * pixels_per_point).floor() as i32;
        let top = (rect.min.y * pixels_per_point).floor() as i32;
        let right = (rect.max.x * pixels_per_point).ceil() as i32;
        let bottom = (rect.max.y * pixels_per_point).ceil() as i32;
        if right <= left || bottom <= top {
            None
        } else {
            Some(Self {
                left,
                top,
                right,
                bottom,
            })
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
fn primary_metrics() -> (i32, i32, u32) {
    let width = unsafe { GetSystemMetrics(0) }.max(1);
    let height = unsafe { GetSystemMetrics(1) }.max(1);
    let dpi = unsafe { GetDpiForSystem() };
    (width, height, dpi)
}

#[cfg(not(windows))]
fn primary_metrics() -> (i32, i32, u32) {
    (1920, 1080, 96)
}

#[cfg(windows)]
fn work_area_pixels(screen_w: i32, screen_h: i32) -> (i32, i32, i32, i32) {
    let mut work = WinRect {
        left: 0,
        top: 0,
        right: screen_w,
        bottom: screen_h,
    };
    let ok = unsafe { SystemParametersInfoW(0x0030, 0, &mut work, 0) };
    if ok == 0 || work.right <= work.left || work.bottom <= work.top {
        return (0, 0, screen_w, screen_h);
    }
    (
        work.left.max(0),
        work.top.max(0),
        work.right.min(screen_w),
        work.bottom.min(screen_h),
    )
}

#[cfg(not(windows))]
fn work_area_pixels(screen_w: i32, screen_h: i32) -> (i32, i32, i32, i32) {
    (0, 0, screen_w, screen_h)
}

#[cfg(windows)]
fn set_region(hwnd: *mut std::ffi::c_void, rects: &[PixelRect]) -> bool {
    let mut region: *mut std::ffi::c_void = std::ptr::null_mut();
    for rect in rects {
        let piece = unsafe { CreateRectRgn(rect.left, rect.top, rect.right, rect.bottom) };
        if piece.is_null() {
            continue;
        }
        if region.is_null() {
            region = piece;
        } else {
            unsafe {
                CombineRgn(region, region, piece, 2);
                DeleteObject(piece);
            }
        }
    }
    if region.is_null() {
        region = unsafe { CreateRectRgn(0, 0, 0, 0) };
        if region.is_null() {
            return false;
        }
    }
    unsafe { SetWindowRgn(hwnd, region, 0) != 0 }
}

#[cfg(not(windows))]
fn set_region(_hwnd: *mut std::ffi::c_void, _rects: &[PixelRect]) -> bool {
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
        ex |= WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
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
    const WDA_NONE: u32 = 0;
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;
    unsafe {
        SetWindowDisplayAffinity(
            hwnd,
            if exclude {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            },
        );
    }
}

#[cfg(not(windows))]
fn apply_capture(_hwnd: *mut std::ffi::c_void, _exclude: bool) {}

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
#[link(name = "user32")]
extern "system" {
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetDpiForSystem() -> u32;
    fn SystemParametersInfoW(action: u32, param: u32, out: *mut WinRect, flags: u32) -> i32;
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
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut std::ffi::c_void;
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
    use super::{points_from_pixels, CaptureMode, PixelRect};
    use eframe::egui;

    #[test]
    fn points_shrink_on_a_scaled_display() {
        assert!((points_from_pixels(1920, 96) - 1920.0).abs() < 1e-3);
        assert!((points_from_pixels(1920, 144) - 1280.0).abs() < 1e-3);
    }

    #[test]
    fn a_rect_scales_into_client_pixels() {
        let rect = egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 70.0));
        let pixels = PixelRect::from_points(rect, 1.5).unwrap();
        assert_eq!(
            (pixels.left, pixels.top, pixels.right, pixels.bottom),
            (15, 30, 165, 105)
        );
    }

    #[test]
    fn capture_none_excludes_the_host() {
        assert!(!CaptureMode::from_setting("all").exclude_host());
        assert!(!CaptureMode::from_setting("pages").exclude_host());
        assert!(CaptureMode::from_setting("none").exclude_host());
        assert!(CaptureMode::from_setting("2").exclude_host());
    }
}
