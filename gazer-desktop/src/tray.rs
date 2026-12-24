//! System tray and the global Pause hotkey.
//!
//! Windows uses a message-only window, `Shell_NotifyIconW`, and `RegisterHotKey`
//! with `VK_PAUSE`. Other platforms keep a no-op stub.

#[cfg(not(windows))]
use std::sync::mpsc;
use std::sync::mpsc::Receiver;

/// Menu and hotkey events delivered to the overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    ToggleSuspend,
    ToggleTools,
    OpenEditor,
    OpenSettings,
    OpenPreview,
    OpenLogFolder,
    RetryTracker,
    UseMouseTracker,
    Quit,
}

pub struct Tray {
    events: Receiver<TrayEvent>,
    #[cfg(windows)]
    inner: windows_tray::Inner,
}

impl Tray {
    pub fn start() -> Self {
        start_impl()
    }

    pub fn try_recv(&self) -> Option<TrayEvent> {
        #[cfg(windows)]
        let _ = &self.inner;
        self.events.try_recv().ok()
    }
}

#[cfg(not(windows))]
fn start_impl() -> Tray {
    let (_tx, events) = mpsc::channel();
    let _ = [
        TrayEvent::ToggleSuspend,
        TrayEvent::ToggleTools,
        TrayEvent::OpenEditor,
        TrayEvent::OpenSettings,
        TrayEvent::OpenPreview,
        TrayEvent::OpenLogFolder,
        TrayEvent::RetryTracker,
        TrayEvent::UseMouseTracker,
        TrayEvent::Quit,
    ];
    Tray { events }
}

#[cfg(windows)]
fn start_impl() -> Tray {
    windows_tray::start()
}

#[cfg(windows)]
mod windows_tray {
    use super::{Tray, TrayEvent};
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::thread::{self, JoinHandle};

    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_HOTKEY: u32 = 0x0312;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_APP: u32 = 0x8000;
    const TRAY_MSG: u32 = WM_APP + 1;
    const NIM_ADD: u32 = 0;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 0x0001;
    const NIF_ICON: u32 = 0x0002;
    const NIF_TIP: u32 = 0x0004;
    const VK_PAUSE: u32 = 0x13;
    const HOTKEY_ID: i32 = 1;
    const HWND_MESSAGE: isize = -3;
    const IDI_APPLICATION: usize = 32512;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_RETURNCMD: u32 = 0x0100;
    const MF_STRING: u32 = 0;

    const ID_SUSPEND: usize = 1;
    const ID_TOOLS: usize = 2;
    const ID_EDITOR: usize = 3;
    const ID_SETTINGS: usize = 4;
    const ID_QUIT: usize = 5;
    const ID_PREVIEW: usize = 6;
    const ID_LOGS: usize = 7;
    const ID_RETRY: usize = 8;
    const ID_MOUSE: usize = 9;

    static SENDER: OnceLock<Mutex<Option<Sender<TrayEvent>>>> = OnceLock::new();

    pub struct Inner {
        hwnd: usize,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            if self.hwnd != 0 {
                unsafe {
                    UnregisterHotKey(self.hwnd as *mut std::ffi::c_void, HOTKEY_ID);
                    let mut data = NotifyIconDataW::new(self.hwnd as *mut std::ffi::c_void);
                    Shell_NotifyIconW(NIM_DELETE, &mut data);
                    PostMessageW(self.hwnd as *mut std::ffi::c_void, WM_DESTROY, 0, 0);
                }
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
            if let Some(slot) = SENDER.get() {
                *slot.lock().unwrap_or_else(|err| err.into_inner()) = None;
            }
        }
    }

    pub fn start() -> Tray {
        let (tx, events) = mpsc::channel();
        let slot = SENDER.get_or_init(|| Mutex::new(None));
        *slot.lock().unwrap_or_else(|err| err.into_inner()) = Some(tx);
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("gazer-tray".to_string())
            .spawn(move || message_loop(ready_tx))
            .ok();
        let hwnd = ready_rx.recv().unwrap_or(0);
        Tray {
            events,
            inner: Inner { hwnd, thread },
        }
    }

    fn message_loop(ready: Sender<usize>) {
        let class = wide("GazerDesktopTray");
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
        unsafe { RegisterClassW(&wnd) };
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
        if hwnd.is_null() {
            let _ = ready.send(0);
            return;
        }
        unsafe {
            RegisterHotKey(hwnd, HOTKEY_ID, 0, VK_PAUSE);
            let mut data = NotifyIconDataW::new(hwnd);
            data.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            data.callback_message = TRAY_MSG;
            data.icon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION as *const u16);
            write_tip(&mut data.tip, "Gazer");
            Shell_NotifyIconW(NIM_ADD, &mut data);
        }
        let _ = ready.send(hwnd as usize);
        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
        };
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        unsafe {
            UnregisterHotKey(hwnd, HOTKEY_ID);
            let mut data = NotifyIconDataW::new(hwnd);
            Shell_NotifyIconW(NIM_DELETE, &mut data);
            DestroyWindow(hwnd);
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: *mut std::ffi::c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match message {
            TRAY_MSG => {
                let mouse = lparam as u32;
                if mouse == WM_LBUTTONUP {
                    send(TrayEvent::ToggleTools);
                } else if mouse == WM_RBUTTONUP {
                    popup_menu(hwnd);
                }
                0
            }
            WM_HOTKEY if wparam as i32 == HOTKEY_ID => {
                send(TrayEvent::ToggleSuspend);
                0
            }
            WM_COMMAND => {
                dispatch_menu(wparam & 0xffff);
                0
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    fn popup_menu(hwnd: *mut std::ffi::c_void) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            append(menu, ID_SUSPEND, "Toggle Suspend/Resume Dwell");
            append(menu, ID_TOOLS, "Show/Hide Tools Drawer (Speak)");
            append(menu, ID_PREVIEW, "Head-pose preview");
            append(menu, ID_EDITOR, "Open Layout Editor");
            append(menu, ID_SETTINGS, "Open Settings");
            append(menu, ID_LOGS, "Open log folder");
            append(menu, ID_RETRY, "Retry eye tracker");
            append(menu, ID_MOUSE, "Use mouse tracker");
            append(menu, ID_QUIT, "Quit");
            let mut point = Point { x: 0, y: 0 };
            GetCursorPos(&mut point);
            SetForegroundWindow(hwnd);
            let picked = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD,
                point.x,
                point.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            if picked > 0 {
                dispatch_menu(picked as usize);
            }
        }
    }

    fn append(menu: *mut std::ffi::c_void, id: usize, label: &str) {
        let text = wide(label);
        unsafe {
            AppendMenuW(menu, MF_STRING, id, text.as_ptr());
        }
    }

    fn dispatch_menu(id: usize) {
        let event = match id {
            ID_SUSPEND => TrayEvent::ToggleSuspend,
            ID_TOOLS => TrayEvent::ToggleTools,
            ID_EDITOR => TrayEvent::OpenEditor,
            ID_SETTINGS => TrayEvent::OpenSettings,
            ID_PREVIEW => TrayEvent::OpenPreview,
            ID_LOGS => TrayEvent::OpenLogFolder,
            ID_RETRY => TrayEvent::RetryTracker,
            ID_MOUSE => TrayEvent::UseMouseTracker,
            ID_QUIT => TrayEvent::Quit,
            _ => return,
        };
        send(event);
    }

    fn send(event: TrayEvent) {
        if let Some(slot) = SENDER.get() {
            if let Some(tx) = slot.lock().unwrap_or_else(|err| err.into_inner()).as_ref() {
                let _ = tx.send(event);
            }
        }
    }

    fn write_tip(tip: &mut [u16; 128], text: &str) {
        for (slot, unit) in tip.iter_mut().zip(text.encode_utf16()) {
            *slot = unit;
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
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
    struct NotifyIconDataW {
        cb_size: u32,
        hwnd: *mut std::ffi::c_void,
        id: u32,
        flags: u32,
        callback_message: u32,
        icon: *mut std::ffi::c_void,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        timeout_or_version: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid: [u8; 16],
        balloon_icon: *mut std::ffi::c_void,
    }

    impl NotifyIconDataW {
        fn new(hwnd: *mut std::ffi::c_void) -> Self {
            Self {
                cb_size: std::mem::size_of::<Self>() as u32,
                hwnd,
                id: 1,
                flags: 0,
                callback_message: 0,
                icon: std::ptr::null_mut(),
                tip: [0; 128],
                state: 0,
                state_mask: 0,
                info: [0; 256],
                timeout_or_version: 0,
                info_title: [0; 64],
                info_flags: 0,
                guid: [0; 16],
                balloon_icon: std::ptr::null_mut(),
            }
        }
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
            message: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: *mut std::ffi::c_void, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostQuitMessage(code: i32);
        fn PostMessageW(
            hwnd: *mut std::ffi::c_void,
            message: u32,
            wparam: usize,
            lparam: isize,
        ) -> i32;
        fn DestroyWindow(hwnd: *mut std::ffi::c_void) -> i32;
        fn RegisterHotKey(hwnd: *mut std::ffi::c_void, id: i32, modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut std::ffi::c_void, id: i32) -> i32;
        fn LoadIconW(instance: *mut std::ffi::c_void, name: *const u16) -> *mut std::ffi::c_void;
        fn CreatePopupMenu() -> *mut std::ffi::c_void;
        fn AppendMenuW(menu: *mut std::ffi::c_void, flags: u32, id: usize, text: *const u16)
            -> i32;
        fn TrackPopupMenu(
            menu: *mut std::ffi::c_void,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: *mut std::ffi::c_void,
            rect: *const std::ffi::c_void,
        ) -> i32;
        fn DestroyMenu(menu: *mut std::ffi::c_void) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: *mut std::ffi::c_void) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(message: u32, data: *mut NotifyIconDataW) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    }
}

#[cfg(test)]
mod tests {
    use super::TrayEvent;

    #[test]
    fn tray_events_are_copyable() {
        let event = TrayEvent::ToggleSuspend;
        assert_eq!(event, TrayEvent::ToggleSuspend);
        assert_ne!(TrayEvent::Quit, TrayEvent::OpenEditor);
        let _ = [
            TrayEvent::ToggleTools,
            TrayEvent::OpenSettings,
            TrayEvent::OpenPreview,
            TrayEvent::OpenLogFolder,
            TrayEvent::RetryTracker,
            TrayEvent::UseMouseTracker,
            TrayEvent::ToggleTools,
        ];
    }
}
