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

pub(crate) fn points_from_pixels(pixels: i32, dpi: u32) -> f32 {
    pixels as f32 * 96.0 / (dpi.max(96) as f32)
}
