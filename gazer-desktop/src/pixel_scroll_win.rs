
use super::{
    classify_classes, looks_like_pixel_bar, max_scroll_pos, take_device_px, ProbeCache, ScrollKind,
    LVM_SCROLL, SCI_GETXOFFSET, SCI_LINESCROLL, SCI_SETXOFFSET, SCI_TEXTHEIGHT, UIA_MIN_PCT_PER_PX,
    UIA_NO_SCROLL,
};
use windows::core::Interface;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{PtInRect, ScreenToClient};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationScrollPattern,
    IUIAutomationTreeWalker, UIA_ScrollPatternId,
};
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    ChildWindowFromPointEx, EnumWindows, GetAncestor, GetClassNameW, GetClientRect, GetCursorPos,
    GetDesktopWindow, GetScrollInfo, GetWindowRect, GetWindowThreadProcessId, IsWindow,
    IsWindowVisible, SendMessageTimeoutW, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, GA_PARENT,
    SB_ENDSCROLL, SB_HORZ, SB_THUMBPOSITION, SB_THUMBTRACK, SB_VERT, SCROLLINFO, SIF_ALL, SIF_POS,
    SIF_TRACKPOS, SMTO_ABORTIFHUNG, SMTO_NORMAL, WM_HSCROLL, WM_VSCROLL,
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
