//! The screen-sized window, clipped to the tools panel and the dock chips.
//!
//! The swapchain is opaque, so the window region is what leaves the desktop
//! visible and clickable. The HWND is found once. The region is replaced only
//! when those rects change.

use eframe::egui;

pub struct Overlay {
    hwnd: usize,
    last: Vec<PixelRect>,
    restack_at: std::time::Instant,
}

impl Overlay {
    pub fn new() -> Self {
        Self {
            hwnd: 0,
            last: Vec::new(),
            restack_at: std::time::Instant::now(),
        }
    }

    pub fn apply(&mut self, rects: &[egui::Rect], pixels_per_point: f32) {
        if self.hwnd == 0 || unsafe { IsWindow(self.hwnd as *mut std::ffi::c_void) } == 0 {
            self.hwnd = find_hwnd() as usize;
            self.last.clear();
        }
        if self.hwnd == 0 {
            return;
        }
        if self.restack_at.elapsed() >= std::time::Duration::from_millis(300) {
            restack(self.hwnd as *mut std::ffi::c_void);
            self.restack_at = std::time::Instant::now();
        }
        let pixels: Vec<PixelRect> = rects
            .iter()
            .filter_map(|rect| PixelRect::from_points(*rect, pixels_per_point))
            .collect();
        if pixels == self.last {
            return;
        }
        if set_region(self.hwnd as *mut std::ffi::c_void, &pixels) {
            self.last = pixels;
        } else {
            self.hwnd = 0;
            self.last.clear();
        }
    }
}

/// Primary monitor size in egui points. `GetSystemMetrics` is physical pixels.
pub fn primary_points() -> (f32, f32) {
    let width = unsafe { GetSystemMetrics(0) }.max(1);
    let height = unsafe { GetSystemMetrics(1) }.max(1);
    let dpi = unsafe { GetDpiForSystem() };
    (
        points_from_pixels(width, dpi),
        points_from_pixels(height, dpi),
    )
}

/// Primary work area in screen-local egui points. Falls back to the full monitor.
pub fn work_area_points() -> gazer_core::page::BoardRect {
    let dpi = unsafe { GetDpiForSystem() };
    let screen_w = unsafe { GetSystemMetrics(0) }.max(1);
    let screen_h = unsafe { GetSystemMetrics(1) }.max(1);
    let mut work = WinRect {
        left: 0,
        top: 0,
        right: screen_w,
        bottom: screen_h,
    };
    let ok = unsafe { SystemParametersInfoW(0x0030, 0, &mut work, 0) };
    if ok == 0 || work.right <= work.left || work.bottom <= work.top {
        work = WinRect {
            left: 0,
            top: 0,
            right: screen_w,
            bottom: screen_h,
        };
    }
    let left = work.left.max(0);
    let top = work.top.max(0);
    let right = work.right.min(screen_w);
    let bottom = work.bottom.min(screen_h);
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
        return false;
    }
    unsafe { SetWindowRgn(hwnd, region, 0) != 0 }
}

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

#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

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
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut std::ffi::c_void;
    fn CombineRgn(
        dest: *mut std::ffi::c_void,
        src1: *mut std::ffi::c_void,
        src2: *mut std::ffi::c_void,
        mode: i32,
    ) -> i32;
    fn DeleteObject(object: *mut std::ffi::c_void) -> i32;
    fn SetWindowRgn(hwnd: *mut std::ffi::c_void, region: *mut std::ffi::c_void, redraw: i32)
        -> i32;
}

#[cfg(test)]
mod tests {
    use super::{points_from_pixels, PixelRect};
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
}
