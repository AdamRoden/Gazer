//! Same-image watchdog. `gazer-desktop --guard` restarts a hung host.
//!
//! Pause (`VK_PAUSE`) asks the live host for `rescue.reset`. A hung host is
//! killed after stuck inputs are released. Three deaths in two minutes show
//! the crash-loop rescue overlay.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const POLL_MS: u64 = 500;
const HUNG_MS: u128 = 3_000;
const SPAWN_WAIT_MS: u128 = 8_000;
const CRASH_WINDOW_MS: u128 = 120_000;
const CRASH_DEATHS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Watch,
    WaitSpawn,
    CrashLoop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Event {
    BeatFresh,
    BeatStale,
    HostDead,
    CleanShutdown,
    HotkeyAlive,
    HotkeyHung,
    HotkeyDead,
    SpawnTimeout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    RescueReset,
    ReleaseAndRestart,
    ShowCrashLoop,
    Quit,
}

/// Hung / hotkey / crash-loop transitions. Tests drive this without a process.
pub fn step(state: State, event: Event) -> (State, Action) {
    match (state, event) {
        (_, Event::CleanShutdown) => (state, Action::Quit),
        (State::CrashLoop, Event::HotkeyAlive | Event::HotkeyHung | Event::HotkeyDead) => {
            (State::CrashLoop, Action::ShowCrashLoop)
        }
        (_, Event::HotkeyAlive) => (state, Action::RescueReset),
        (_, Event::HotkeyHung) => (State::WaitSpawn, Action::ReleaseAndRestart),
        (_, Event::HotkeyDead) => (State::CrashLoop, Action::ShowCrashLoop),
        (State::CrashLoop, _) => (State::CrashLoop, Action::None),
        (State::WaitSpawn, Event::BeatFresh) => (State::Watch, Action::None),
        (State::WaitSpawn, Event::SpawnTimeout) => (State::WaitSpawn, Action::ReleaseAndRestart),
        (State::WaitSpawn, Event::HostDead) => (State::WaitSpawn, Action::None),
        (_, Event::BeatFresh) => (State::Watch, Action::None),
        (_, Event::BeatStale) => (State::WaitSpawn, Action::ReleaseAndRestart),
        (_, Event::HostDead) => (State::WaitSpawn, Action::ReleaseAndRestart),
        (_, Event::SpawnTimeout) => (State::WaitSpawn, Action::ReleaseAndRestart),
    }
}

pub fn crash_loop_tripped(deaths: &[u128], now: u128) -> bool {
    deaths
        .iter()
        .filter(|stamp| now >= **stamp && now - **stamp <= CRASH_WINDOW_MS)
        .count()
        >= CRASH_DEATHS
}

pub fn spawn() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = std::process::Command::new(exe).arg("--guard").spawn();
}

pub fn watch() {
    if !take_mutex() {
        return;
    }
    crate::crash_dump::install();
    #[cfg(windows)]
    windows_guard::run();
    #[cfg(not(windows))]
    posix_watch();
}

#[cfg(not(windows))]
fn posix_watch() {
    let mut state = State::Watch;
    let mut deaths = Vec::new();
    let mut seen_host = false;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(POLL_MS));
        match classify_beat() {
            Beat::Fresh => {
                seen_host = true;
                state = step(state, Event::BeatFresh).0;
            }
            Beat::Stale(pid) => {
                seen_host = true;
                let (_, action) = step(state, Event::BeatStale);
                if action == Action::ReleaseAndRestart {
                    recover(pid, &mut deaths, &mut state);
                }
            }
            Beat::Missing => {
                if seen_host {
                    let _ = step(state, Event::CleanShutdown);
                    return;
                }
            }
            Beat::Dead(pid) => {
                seen_host = true;
                let (_, action) = step(state, Event::HostDead);
                if action == Action::ReleaseAndRestart {
                    recover(pid, &mut deaths, &mut state);
                }
            }
        }
    }
}

enum Beat {
    Fresh,
    Stale(u32),
    Dead(u32),
    Missing,
}

fn classify_beat() -> Beat {
    let Some((pid, stamp)) = read_beat() else {
        return Beat::Missing;
    };
    if !alive(pid) {
        return Beat::Dead(pid);
    }
    if now_ms().saturating_sub(stamp) >= HUNG_MS {
        Beat::Stale(pid)
    } else {
        Beat::Fresh
    }
}

fn recover(pid: u32, deaths: &mut Vec<u128>, state: &mut State) {
    release_stuck_inputs();
    if pid != 0 && alive(pid) {
        let _ = kill(pid);
    }
    deaths.push(now_ms());
    if crash_loop_tripped(deaths, now_ms()) {
        *state = State::CrashLoop;
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    *state = State::WaitSpawn;
    let _ = SPAWN_WAIT_MS;
}

/// Release modifiers, mouse buttons, and ViGEm sticks from the guard process.
pub fn release_stuck_inputs() {
    for key in [
        "Shift", "RShift", "Control", "RControl", "Alt", "RAlt", "LWin", "RWin",
    ] {
        let _ = crate::inject::key_up(key);
    }
    let _ = crate::inject::button("left", false);
    let _ = crate::inject::button("right", false);
    let _ = crate::inject::button("middle", false);
    for axis in ["lx", "ly", "rx", "ry", "lt", "rt"] {
        let _ = crate::vigem::set_axis(axis, 0.0);
    }
}

pub fn beat() {
    let pid = std::process::id();
    let _ = fs::write(beat_path(), format!("{pid} {}", now_ms()));
}

pub fn clear() {
    let _ = fs::remove_file(beat_path());
}

fn beat_path() -> PathBuf {
    crate::paths::guard_beat()
}

fn read_beat() -> Option<(u32, u128)> {
    let text = fs::read_to_string(beat_path()).ok()?;
    let mut parts = text.split_whitespace();
    let pid = parts.next()?.parse().ok()?;
    let stamp = parts.next()?.parse().ok()?;
    Some((pid, stamp))
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis())
        .unwrap_or(0)
}

#[cfg(windows)]
fn take_mutex() -> bool {
    let name: Vec<u16> = "Local\\GazerDesktopGuard"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    !handle.is_null() && unsafe { GetLastError() } != 183
}

#[cfg(not(windows))]
fn take_mutex() -> bool {
    true
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let handle = unsafe { OpenProcess(0x1000, 0, pid) };
    if handle.is_null() {
        return false;
    }
    unsafe { CloseHandle(handle) };
    true
}

#[cfg(not(windows))]
fn alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(windows)]
fn kill(pid: u32) -> bool {
    let handle = unsafe { OpenProcess(0x0001, 0, pid) };
    if handle.is_null() {
        return false;
    }
    let ok = unsafe { TerminateProcess(handle, 1) } != 0;
    unsafe { CloseHandle(handle) };
    ok
}

#[cfg(not(windows))]
fn kill(pid: u32) -> bool {
    std::process::Command::new("kill")
        .arg(pid.to_string())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
mod windows_guard {
    use super::{
        alive, classify_beat, crash_loop_tripped, kill, now_ms, recover, release_stuck_inputs,
        step, Action, Beat, Event, State, HUNG_MS, POLL_MS,
    };

    const WM_HOTKEY: u32 = 0x0312;
    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_PAINT: u32 = 0x000F;
    const WM_LBUTTONUP: u32 = 0x0202;
    const HWND_MESSAGE: isize = -3;
    const HOTKEY_ID: i32 = 1;
    const VK_PAUSE: u32 = 0x13;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Overlay {
        Hidden,
        Yield,
        CrashLoop,
    }

    pub fn run() {
        let probe = create_probe();
        if !probe.is_null() {
            unsafe {
                RegisterHotKey(probe, HOTKEY_ID, 0, VK_PAUSE);
            }
        }
        let mut overlay = OverlayHwnd::new();
        let mut state = State::Watch;
        let mut deaths = Vec::new();
        let mut seen_host = false;
        let mut mode = Overlay::Hidden;
        loop {
            pump(probe, &mut overlay, &mut mode, &mut state, &mut deaths);
            match classify_beat() {
                Beat::Fresh => {
                    seen_host = true;
                    if state != State::CrashLoop {
                        state = step(state, Event::BeatFresh).0;
                    }
                    if mode != Overlay::Hidden && state != State::CrashLoop {
                        overlay.hide();
                        mode = Overlay::Hidden;
                    }
                }
                Beat::Stale(pid) => {
                    seen_host = true;
                    let (_, action) = step(state, Event::BeatStale);
                    if action == Action::ReleaseAndRestart {
                        recover_win(pid, &mut deaths, &mut state, &mut overlay, &mut mode);
                    }
                }
                Beat::Dead(_) | Beat::Missing => {
                    if matches!(classify_beat(), Beat::Missing) && seen_host {
                        break;
                    }
                    if matches!(classify_beat(), Beat::Dead(pid) if { seen_host = true; true }) {
                        if let Beat::Dead(pid) = classify_beat() {
                            recover_win(pid, &mut deaths, &mut state, &mut overlay, &mut mode);
                        }
                    }
                }
            }
            if state == State::CrashLoop && mode != Overlay::CrashLoop {
                overlay.show(Overlay::CrashLoop);
                mode = Overlay::CrashLoop;
            }
            std::thread::sleep(std::time::Duration::from_millis(POLL_MS));
        }
        if !probe.is_null() {
            unsafe {
                UnregisterHotKey(probe, HOTKEY_ID);
                DestroyWindow(probe);
            }
        }
        let _ = HUNG_MS;
    }

    fn recover_win(
        pid: u32,
        deaths: &mut Vec<u128>,
        state: &mut State,
        overlay: &mut OverlayHwnd,
        mode: &mut Overlay,
    ) {
        recover(pid, deaths, state);
        if *state == State::CrashLoop {
            overlay.show(Overlay::CrashLoop);
            *mode = Overlay::CrashLoop;
            return;
        }
        overlay.hide();
        *mode = Overlay::Hidden;
    }

    fn on_hotkey(
        state: &mut State,
        deaths: &mut Vec<u128>,
        overlay: &mut OverlayHwnd,
        mode: &mut Overlay,
    ) {
        match classify_beat() {
            Beat::Fresh => {
                let (_, action) = step(*state, Event::HotkeyAlive);
                if action == Action::RescueReset
                    && crate::inbound::send_to_peer("command=rescue.reset").is_err()
                {
                    if let Beat::Fresh = classify_beat() {
                        // Host is alive but the pipe missed; still try a rescue restart if hung next tick.
                    }
                }
            }
            Beat::Stale(pid) => {
                let (_, action) = step(*state, Event::HotkeyHung);
                if action == Action::ReleaseAndRestart {
                    recover_win(pid, deaths, state, overlay, mode);
                }
            }
            Beat::Dead(_) | Beat::Missing => {
                let (_, action) = step(*state, Event::HotkeyDead);
                if action == Action::ShowCrashLoop {
                    *state = State::CrashLoop;
                    overlay.show(Overlay::CrashLoop);
                    *mode = Overlay::CrashLoop;
                }
            }
        }
    }

    fn pump(
        probe: *mut std::ffi::c_void,
        overlay: &mut OverlayHwnd,
        mode: &mut Overlay,
        state: &mut State,
        deaths: &mut Vec<u128>,
    ) {
        let mut msg = Msg::default();
        while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 1) } != 0 {
            if msg.message == WM_HOTKEY && msg.wparam as i32 == HOTKEY_ID {
                on_hotkey(state, deaths, overlay, mode);
                continue;
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let _ = probe;
    }

    fn create_probe() -> *mut std::ffi::c_void {
        let class = wide("GazerGuardProbe");
        let wnd = WndClassW {
            style: 0,
            wnd_proc: Some(probe_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance: unsafe { GetModuleHandleW(std::ptr::null()) },
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: class.as_ptr(),
        };
        unsafe {
            RegisterClassW(&wnd);
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE as *mut std::ffi::c_void,
                std::ptr::null_mut(),
                wnd.instance,
                std::ptr::null_mut(),
            )
        }
    }

    unsafe extern "system" fn probe_proc(
        hwnd: *mut std::ffi::c_void,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    struct OverlayHwnd {
        hwnd: *mut std::ffi::c_void,
        mode: Overlay,
    }

    impl OverlayHwnd {
        fn new() -> Self {
            Self {
                hwnd: std::ptr::null_mut(),
                mode: Overlay::Hidden,
            }
        }

        fn show(&mut self, mode: Overlay) {
            self.mode = mode;
            if self.hwnd.is_null() {
                self.hwnd = create_overlay();
            }
            if !self.hwnd.is_null() {
                unsafe {
                    ShowWindow(self.hwnd, 8);
                    InvalidateRect(self.hwnd, std::ptr::null(), 1);
                }
            }
            OVERLAY_MODE.store(mode as u8, std::sync::atomic::Ordering::Relaxed);
        }

        fn hide(&mut self) {
            self.mode = Overlay::Hidden;
            OVERLAY_MODE.store(0, std::sync::atomic::Ordering::Relaxed);
            if !self.hwnd.is_null() {
                unsafe {
                    ShowWindow(self.hwnd, 0);
                }
            }
        }
    }

    static OVERLAY_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

    fn create_overlay() -> *mut std::ffi::c_void {
        let class = wide("GazerGuardRescue");
        let wnd = WndClassW {
            style: 0,
            wnd_proc: Some(overlay_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance: unsafe { GetModuleHandleW(std::ptr::null()) },
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: unsafe { GetStockObject(0) },
            menu_name: std::ptr::null(),
            class_name: class.as_ptr(),
        };
        unsafe {
            RegisterClassW(&wnd);
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                wide("Gazer rescue").as_ptr(),
                WS_POPUP | WS_VISIBLE,
                200,
                200,
                760,
                140,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                wnd.instance,
                std::ptr::null_mut(),
            )
        }
    }

    unsafe extern "system" fn overlay_proc(
        hwnd: *mut std::ffi::c_void,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_PAINT => {
                paint_overlay(hwnd);
                0
            }
            WM_LBUTTONUP => {
                let x = (lparam as u32 & 0xffff) as i32;
                fire_overlay(x);
                0
            }
            WM_CLOSE => {
                ShowWindow(hwnd, 0);
                0
            }
            WM_DESTROY => 0,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn paint_overlay(hwnd: *mut std::ffi::c_void) {
        let mut paint = PaintStruct {
            hdc: std::ptr::null_mut(),
            erase: 0,
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
            restore: 0,
            inc_update: 0,
            reserved: [0; 32],
        };
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        let mode = OVERLAY_MODE.load(std::sync::atomic::Ordering::Relaxed);
        let labels: &[&str] = if mode == Overlay::CrashLoop as u8 {
            &["Restart", "Mouse pointer", "Quit"]
        } else {
            &["Show desktop"]
        };
        for (i, label) in labels.iter().enumerate() {
            let left = 16 + i as i32 * 248;
            let rect = Rect {
                left,
                top: 16,
                right: left + 232,
                bottom: 120,
            };
            let wide = wide(label);
            unsafe {
                FillRect(hdc, &rect, GetStockObject(0));
                DrawTextW(hdc, wide.as_ptr(), -1, &rect, 0x0001 | 0x0004 | 0x0020);
            }
        }
        unsafe {
            EndPaint(hwnd, &paint);
        }
    }

    fn fire_overlay(x: i32) {
        let mode = OVERLAY_MODE.load(std::sync::atomic::Ordering::Relaxed);
        let index = ((x - 16) / 248).max(0) as usize;
        if mode == Overlay::CrashLoop as u8 {
            match index {
                0 => {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).spawn();
                    }
                }
                1 => {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).arg("--safe").spawn();
                    }
                }
                _ => unsafe { PostQuitMessage(0) },
            }
        } else {
            let _ = crate::inject::key_down("LWin");
            let _ = crate::inject::key_down("D");
            let _ = crate::inject::key_up("D");
            let _ = crate::inject::key_up("LWin");
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        wnd_proc:
            Option<unsafe extern "system" fn(*mut std::ffi::c_void, u32, usize, isize) -> isize>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut std::ffi::c_void,
        icon: *mut std::ffi::c_void,
        cursor: *mut std::ffi::c_void,
        background: *mut std::ffi::c_void,
        menu_name: *const u16,
        class_name: *const u16,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Msg {
        hwnd: *mut std::ffi::c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: *mut std::ffi::c_void,
        erase: i32,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        restore: i32,
        inc_update: i32,
        reserved: [u8; 32],
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut std::ffi::c_void,
            menu: *mut std::ffi::c_void,
            instance: *mut std::ffi::c_void,
            param: *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn DefWindowProcW(
            hwnd: *mut std::ffi::c_void,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
        fn PeekMessageW(
            msg: *mut Msg,
            hwnd: *mut std::ffi::c_void,
            min: u32,
            max: u32,
            remove: u32,
        ) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn DestroyWindow(hwnd: *mut std::ffi::c_void) -> i32;
        fn RegisterHotKey(hwnd: *mut std::ffi::c_void, id: i32, modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut std::ffi::c_void, id: i32) -> i32;
        fn ShowWindow(hwnd: *mut std::ffi::c_void, cmd: i32) -> i32;
        fn InvalidateRect(hwnd: *mut std::ffi::c_void, rect: *const Rect, erase: i32) -> i32;
        fn BeginPaint(
            hwnd: *mut std::ffi::c_void,
            paint: *mut PaintStruct,
        ) -> *mut std::ffi::c_void;
        fn EndPaint(hwnd: *mut std::ffi::c_void, paint: *const PaintStruct) -> i32;
        fn FillRect(
            hdc: *mut std::ffi::c_void,
            rect: *const Rect,
            brush: *mut std::ffi::c_void,
        ) -> i32;
        fn DrawTextW(
            hdc: *mut std::ffi::c_void,
            text: *const u16,
            len: i32,
            rect: *const Rect,
            format: u32,
        ) -> i32;
        fn PostQuitMessage(code: i32);
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn GetStockObject(index: i32) -> *mut std::ffi::c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        attrs: *const std::ffi::c_void,
        initial: i32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn TerminateProcess(handle: *mut std::ffi::c_void, code: u32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::{crash_loop_tripped, step, Action, Event, State};

    #[test]
    fn hotkey_and_freeze_drive_the_guard_state_machine() {
        assert_eq!(
            step(State::Watch, Event::HotkeyAlive),
            (State::Watch, Action::RescueReset)
        );
        assert_eq!(
            step(State::Watch, Event::HotkeyHung),
            (State::WaitSpawn, Action::ReleaseAndRestart)
        );
        assert_eq!(
            step(State::Watch, Event::BeatStale),
            (State::WaitSpawn, Action::ReleaseAndRestart)
        );
        assert_eq!(
            step(State::WaitSpawn, Event::BeatFresh),
            (State::Watch, Action::None)
        );
        assert_eq!(
            step(State::Watch, Event::CleanShutdown),
            (State::Watch, Action::Quit)
        );
        assert_eq!(
            step(State::Watch, Event::HotkeyDead),
            (State::CrashLoop, Action::ShowCrashLoop)
        );
        assert!(!crash_loop_tripped(&[1, 2], 3));
        assert!(crash_loop_tripped(&[10, 20, 30], 40));
        assert!(!crash_loop_tripped(&[10, 20, 30], 200_000));
    }
}
