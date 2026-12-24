//! Lock screen, session switch, and sleep/wake.
//!
//! While the user cannot see Gazer, inject pauses and held keys, buttons, and
//! sticks are released. Unlock or resume asks the Tobii worker to rebind.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

static PAUSED: AtomicBool = AtomicBool::new(false);

/// Session or power event from the hidden Windows probe, or from a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Event {
    Lock,
    Unlock,
    Suspend,
    Resume,
}

/// What the board should do after a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    PauseInject,
    ResumeAndRebind,
}

/// True while inject should stay idle.
pub fn inject_paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

/// Apply `event` to the paused flag. Duplicate lock/unlock events are ignored.
pub fn apply(paused: bool, event: Event) -> (bool, Action) {
    match event {
        Event::Lock | Event::Suspend => {
            if paused {
                (true, Action::None)
            } else {
                (true, Action::PauseInject)
            }
        }
        Event::Unlock | Event::Resume => {
            if paused {
                (false, Action::ResumeAndRebind)
            } else {
                (false, Action::None)
            }
        }
    }
}

fn set_paused(on: bool) {
    PAUSED.store(on, Ordering::Relaxed);
}

/// Live watcher. The UI loop polls [`Watch::try_recv`].
pub struct Watch {
    events: Receiver<Event>,
    paused: bool,
    #[cfg(windows)]
    stop: Option<windows_watch::Stop>,
}

impl Watch {
    pub fn start() -> Self {
        let (tx, events) = mpsc::channel();
        #[cfg(windows)]
        let stop = windows_watch::spawn(tx);
        #[cfg(not(windows))]
        {
            let _ = tx;
        }
        Self {
            events,
            paused: false,
            #[cfg(windows)]
            stop,
        }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn try_recv(&mut self) -> Option<(Event, Action)> {
        let event = self.events.try_recv().ok()?;
        Some((event, self.note(event)))
    }

    /// Drive the state machine from a polled event or a test.
    pub fn note(&mut self, event: Event) -> Action {
        let (paused, action) = apply(self.paused, event);
        self.paused = paused;
        set_paused(paused);
        action
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        set_paused(false);
        #[cfg(windows)]
        if let Some(stop) = self.stop.take() {
            stop.signal();
        }
    }
}

/// Queue used by the Windows probe thread.
#[allow(dead_code)]
fn emit(tx: &Sender<Event>, event: Event) {
    let _ = tx.send(event);
}

#[cfg(windows)]
mod windows_watch {
    use super::{emit, Event};
    use std::sync::mpsc::Sender;
    use std::thread;

    const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
    const WM_POWERBROADCAST: u32 = 0x0218;
    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WTS_CONSOLE_CONNECT: usize = 0x1;
    const WTS_CONSOLE_DISCONNECT: usize = 0x2;
    const WTS_REMOTE_CONNECT: usize = 0x3;
    const WTS_REMOTE_DISCONNECT: usize = 0x4;
    const WTS_SESSION_LOCK: usize = 0x7;
    const WTS_SESSION_UNLOCK: usize = 0x8;
    const PBT_APMSUSPEND: usize = 0x0004;
    const PBT_APMRESUMESUSPEND: usize = 0x0007;
    const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
    const NOTIFY_FOR_THIS_SESSION: u32 = 0;
    const HWND_MESSAGE: isize = -3;
    const EVENT_SYSTEM_DESKTOPSWITCH: u32 = 0x0020;
    const WINEVENT_OUTOFCONTEXT: u32 = 0;
    const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
    const DESKTOP_READOBJECTS: u32 = 0x0001;
    const UOI_NAME: i32 = 2;

    pub struct Stop {
        hwnd: isize,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Stop {
        pub fn signal(mut self) {
            if self.hwnd != 0 {
                unsafe {
                    PostMessageW(self.hwnd as *mut std::ffi::c_void, WM_CLOSE, 0, 0);
                }
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    pub fn spawn(tx: Sender<Event>) -> Option<Stop> {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = thread::Builder::new()
            .name("gazer-session".to_string())
            .spawn(move || run(tx, ready_tx))
            .ok()?;
        let hwnd = ready_rx.recv().unwrap_or(0);
        Some(Stop {
            hwnd,
            thread: Some(thread),
        })
    }

    fn run(tx: Sender<Event>, ready: Sender<isize>) {
        TX.with(|slot| *slot.borrow_mut() = Some(tx.clone()));
        let class = wide("GazerSessionWatch");
        let wnd = WndClassW {
            style: 0,
            wnd_proc: Some(wnd_proc),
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
        }
        let hwnd = unsafe {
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
        };
        let _ = ready.send(hwnd as isize);
        if hwnd.is_null() {
            return;
        }
        unsafe {
            WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        }
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_DESKTOPSWITCH,
                EVENT_SYSTEM_DESKTOPSWITCH,
                std::ptr::null_mut(),
                Some(desktop_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        let mut msg = Msg::default();
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        unsafe {
            if !hook.is_null() {
                UnhookWinEvent(hook);
            }
            WTSUnRegisterSessionNotification(hwnd);
            DestroyWindow(hwnd);
        }
        TX.with(|slot| *slot.borrow_mut() = None);
    }

    thread_local! {
        static TX: std::cell::RefCell<Option<Sender<Event>>> = const { std::cell::RefCell::new(None) };
    }

    fn send(event: Event) {
        TX.with(|slot| {
            if let Some(tx) = slot.borrow().as_ref() {
                emit(tx, event);
            }
        });
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: *mut std::ffi::c_void,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_WTSSESSION_CHANGE => {
                match wparam {
                    WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => {
                        send(Event::Lock);
                    }
                    WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => {
                        send(Event::Unlock);
                    }
                    _ => {}
                }
                0
            }
            WM_POWERBROADCAST => {
                match wparam {
                    PBT_APMSUSPEND => send(Event::Suspend),
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => send(Event::Resume),
                    _ => {}
                }
                1
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe extern "system" fn desktop_hook(
        _hook: *mut std::ffi::c_void,
        event: u32,
        _hwnd: *mut std::ffi::c_void,
        _object: i32,
        _child: i32,
        _thread: u32,
        _time: u32,
    ) {
        if event != EVENT_SYSTEM_DESKTOPSWITCH {
            return;
        }
        let desk = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if desk.is_null() {
            send(Event::Lock);
            return;
        }
        let mut name = [0u16; 64];
        let mut needed = 0u32;
        let ok = GetUserObjectInformationW(
            desk,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            (name.len() * 2) as u32,
            &mut needed,
        );
        CloseDesktop(desk);
        if ok == 0 {
            send(Event::Lock);
            return;
        }
        let label = String::from_utf16_lossy(&name)
            .trim_end_matches('\0')
            .to_string();
        if label.eq_ignore_ascii_case("Default") {
            send(Event::Unlock);
        } else {
            send(Event::Lock);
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
        fn GetMessageW(msg: *mut Msg, hwnd: *mut std::ffi::c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn DestroyWindow(hwnd: *mut std::ffi::c_void) -> i32;
        fn PostQuitMessage(code: i32);
        fn PostMessageW(hwnd: *mut std::ffi::c_void, msg: u32, wparam: usize, lparam: isize)
            -> i32;
        fn SetWinEventHook(
            min: u32,
            max: u32,
            module: *mut std::ffi::c_void,
            proc: Option<
                unsafe extern "system" fn(
                    *mut std::ffi::c_void,
                    u32,
                    *mut std::ffi::c_void,
                    i32,
                    i32,
                    u32,
                    u32,
                ),
            >,
            pid: u32,
            thread: u32,
            flags: u32,
        ) -> *mut std::ffi::c_void;
        fn UnhookWinEvent(hook: *mut std::ffi::c_void) -> i32;
        fn OpenInputDesktop(flags: u32, inherit: i32, access: u32) -> *mut std::ffi::c_void;
        fn CloseDesktop(desk: *mut std::ffi::c_void) -> i32;
        fn GetUserObjectInformationW(
            obj: *mut std::ffi::c_void,
            index: i32,
            info: *mut std::ffi::c_void,
            len: u32,
            needed: *mut u32,
        ) -> i32;
    }

    #[link(name = "wtsapi32")]
    extern "system" {
        fn WTSRegisterSessionNotification(hwnd: *mut std::ffi::c_void, flags: u32) -> i32;
        fn WTSUnRegisterSessionNotification(hwnd: *mut std::ffi::c_void) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    }
}

#[cfg(test)]
mod tests {
    use super::{apply, Action, Event, Watch};

    #[test]
    fn lock_then_unlock_pauses_and_rebinds() {
        let (paused, action) = apply(false, Event::Lock);
        assert!(paused);
        assert_eq!(action, Action::PauseInject);
        let (paused, action) = apply(paused, Event::Lock);
        assert!(paused);
        assert_eq!(action, Action::None);
        let (paused, action) = apply(paused, Event::Unlock);
        assert!(!paused);
        assert_eq!(action, Action::ResumeAndRebind);
        let (paused, action) = apply(paused, Event::Resume);
        assert!(!paused);
        assert_eq!(action, Action::None);
    }

    #[test]
    fn suspend_and_resume_match_lock_and_unlock() {
        let mut watch = Watch {
            events: std::sync::mpsc::channel().1,
            paused: false,
            #[cfg(windows)]
            stop: None,
        };
        assert_eq!(watch.note(Event::Suspend), Action::PauseInject);
        assert!(watch.paused());
        assert_eq!(watch.note(Event::Resume), Action::ResumeAndRebind);
        assert!(!watch.paused());
        assert_eq!(watch.note(Event::Unlock), Action::None);
    }
}
