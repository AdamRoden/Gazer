//! Tobii gaze, in the same normalized display space `TrackerTobii` uses.
//!
//! The DLL is loaded at runtime from the Tobii install. No device means the
//! overlay keeps using the pointer. Head pose is not subscribed.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const NO_ERROR: i32 = 0;
const CONNECTION_FAILED: i32 = 5;
const TIMED_OUT: i32 = 6;
const FIELD_INTERACTIVE: i32 = 1;
const VALID: i32 = 1;
const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;

#[repr(C)]
struct GazePointC {
    _timestamp_us: i64,
    validity: i32,
    position_xy: [f32; 2],
}

struct Shared {
    stop: AtomicBool,
    running: AtomicBool,
    latest: Mutex<Option<(f64, f64)>>,
    label: Mutex<String>,
}

pub struct Tracker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Tracker {
    pub fn start() -> Self {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            running: AtomicBool::new(false),
            latest: Mutex::new(None),
            label: Mutex::new("Pointer".to_string()),
        });
        let worker = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("tobii".to_string())
            .spawn(move || run(worker))
            .ok();
        Self { shared, thread }
    }

    /// Latest valid gaze in normalized display coordinates. Values outside 0..1 are kept.
    pub fn normalized(&self) -> Option<(f64, f64)> {
        *self
            .shared
            .latest
            .lock()
            .unwrap_or_else(|err| err.into_inner())
    }

    pub fn using_eyes(&self) -> bool {
        self.shared.running.load(Ordering::Relaxed)
    }

    pub fn label(&self) -> String {
        self.shared
            .label
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Map a normalized Tobii sample onto the viewport. The origin is the viewport's top left.
pub fn viewport_point(nx: f64, ny: f64, width: f64, height: f64) -> (f64, f64) {
    (nx * width, ny * height)
}

fn run(shared: Arc<Shared>) {
    let Some(mut session) = Session::open(&shared) else {
        return;
    };
    shared.running.store(true, Ordering::Relaxed);
    set_label(&shared, "Tobii");
    let user = Arc::as_ptr(&shared) as *mut c_void;
    let subscribed = unsafe { (session.fns.subscribe)(session.device, on_gaze, user) };
    if subscribed != NO_ERROR {
        set_label(&shared, "Pointer");
        shared.running.store(false, Ordering::Relaxed);
        return;
    }
    session.subscribed = true;
    while !shared.stop.load(Ordering::Relaxed) {
        let device = session.device;
        let wait = unsafe { (session.fns.wait)(1, &device) };
        if shared.stop.load(Ordering::Relaxed) {
            break;
        }
        if wait == TIMED_OUT {
            continue;
        }
        if wait == CONNECTION_FAILED {
            if !reconnect(&session, &shared) {
                break;
            }
            continue;
        }
        if wait != NO_ERROR {
            break;
        }
        let processed = unsafe { (session.fns.process)(session.device) };
        if processed == CONNECTION_FAILED && !reconnect(&session, &shared) {
            break;
        }
    }
    shared.running.store(false, Ordering::Relaxed);
    *shared.latest.lock().unwrap_or_else(|err| err.into_inner()) = None;
}

fn reconnect(session: &Session, shared: &Shared) -> bool {
    for _ in 0..30 {
        if shared.stop.load(Ordering::Relaxed) {
            return false;
        }
        let err = unsafe { (session.fns.reconnect)(session.device) };
        if err == NO_ERROR {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    set_label(shared, "Pointer");
    false
}

extern "C" fn on_gaze(point: *const GazePointC, user: *mut c_void) {
    if point.is_null() || user.is_null() {
        return;
    }
    // SAFETY: `user` is the Arc allocation passed to subscribe, and the worker
    // joins before that allocation is dropped.
    let shared = unsafe { &*(user as *const Shared) };
    let point = unsafe { &*point };
    let mut latest = shared.latest.lock().unwrap_or_else(|err| err.into_inner());
    if point.validity == VALID {
        *latest = Some((
            f64::from(point.position_xy[0]),
            f64::from(point.position_xy[1]),
        ));
    } else {
        *latest = None;
    }
}

extern "C" fn on_url(url: *const c_char, user: *mut c_void) {
    if url.is_null() || user.is_null() {
        return;
    }
    // SAFETY: `user` is the Vec the enumerate call still owns.
    let list = unsafe { &mut *(user as *mut Vec<String>) };
    if let Ok(text) = unsafe { CStr::from_ptr(url) }.to_str() {
        list.push(text.to_string());
    }
}

struct Fns {
    api_create: unsafe extern "C" fn(*mut *mut c_void, *const c_void, *const c_void) -> i32,
    api_destroy: unsafe extern "C" fn(*mut c_void) -> i32,
    enumerate: unsafe extern "C" fn(
        *mut c_void,
        extern "C" fn(*const c_char, *mut c_void),
        *mut c_void,
    ) -> i32,
    device_create: unsafe extern "C" fn(*mut c_void, *const c_char, i32, *mut *mut c_void) -> i32,
    device_destroy: unsafe extern "C" fn(*mut c_void) -> i32,
    wait: unsafe extern "C" fn(i32, *const *mut c_void) -> i32,
    process: unsafe extern "C" fn(*mut c_void) -> i32,
    reconnect: unsafe extern "C" fn(*mut c_void) -> i32,
    subscribe: unsafe extern "C" fn(
        *mut c_void,
        extern "C" fn(*const GazePointC, *mut c_void),
        *mut c_void,
    ) -> i32,
    unsubscribe: unsafe extern "C" fn(*mut c_void) -> i32,
}

struct Session {
    module: *mut c_void,
    api: *mut c_void,
    device: *mut c_void,
    subscribed: bool,
    fns: Fns,
}

impl Session {
    fn open(shared: &Shared) -> Option<Self> {
        let path = find_dll()?;
        let module = load_library(&path)?;
        let fns = match load_fns(module) {
            Some(fns) => fns,
            None => {
                unsafe { FreeLibrary(module) };
                return None;
            }
        };
        let mut api = std::ptr::null_mut();
        let created = unsafe { (fns.api_create)(&mut api, std::ptr::null(), std::ptr::null()) };
        if created != NO_ERROR || api.is_null() {
            unsafe { FreeLibrary(module) };
            return None;
        }
        let mut urls: Vec<String> = Vec::new();
        let listed =
            unsafe { (fns.enumerate)(api, on_url, &mut urls as *mut Vec<String> as *mut c_void) };
        let Some(url) = urls.first() else {
            let _ = listed;
            unsafe { (fns.api_destroy)(api) };
            unsafe { FreeLibrary(module) };
            set_label(shared, "Pointer");
            return None;
        };
        let url = match CString::new(url.clone()) {
            Ok(url) => url,
            Err(_) => {
                unsafe { (fns.api_destroy)(api) };
                unsafe { FreeLibrary(module) };
                return None;
            }
        };
        let mut device = std::ptr::null_mut();
        let opened =
            unsafe { (fns.device_create)(api, url.as_ptr(), FIELD_INTERACTIVE, &mut device) };
        if opened != NO_ERROR || device.is_null() {
            unsafe { (fns.api_destroy)(api) };
            unsafe { FreeLibrary(module) };
            set_label(shared, "Pointer");
            return None;
        }
        Some(Self {
            module,
            api,
            device,
            subscribed: false,
            fns,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            if self.subscribed && !self.device.is_null() {
                (self.fns.unsubscribe)(self.device);
            }
            if !self.device.is_null() {
                (self.fns.device_destroy)(self.device);
            }
            if !self.api.is_null() {
                (self.fns.api_destroy)(self.api);
            }
            if !self.module.is_null() {
                FreeLibrary(self.module);
            }
        }
    }
}

fn load_fns(module: *mut c_void) -> Option<Fns> {
    Some(Fns {
        api_create: proc(module, "tobii_api_create")?,
        api_destroy: proc(module, "tobii_api_destroy")?,
        enumerate: proc(module, "tobii_enumerate_local_device_urls")?,
        device_create: proc(module, "tobii_device_create")?,
        device_destroy: proc(module, "tobii_device_destroy")?,
        wait: proc(module, "tobii_wait_for_callbacks")?,
        process: proc(module, "tobii_device_process_callbacks")?,
        reconnect: proc(module, "tobii_device_reconnect")?,
        subscribe: proc(module, "tobii_gaze_point_subscribe")?,
        unsubscribe: proc(module, "tobii_gaze_point_unsubscribe")?,
    })
}

/// `T` is one Stream Engine function pointer, the same width as the address
/// `GetProcAddress` returns.
fn proc<T: Copy>(module: *mut c_void, name: &str) -> Option<T> {
    let c_name = CString::new(name).ok()?;
    let ptr = unsafe { GetProcAddress(module, c_name.as_ptr()) };
    if ptr.is_null() {
        return None;
    }
    assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
    let mut out = std::mem::MaybeUninit::<T>::uninit();
    unsafe {
        std::ptr::copy_nonoverlapping(&ptr, out.as_mut_ptr().cast(), 1);
        Some(out.assume_init())
    }
}

fn find_dll() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("TOBII_STREAM_ENGINE_DLL") {
        candidates.push(PathBuf::from(path));
    }
    if let Some(dir) = std::env::var_os("TOBII_STREAM_ENGINE_DIR") {
        let dir = PathBuf::from(dir);
        candidates.push(dir.join("tobii_stream_engine.dll"));
        candidates.push(
            dir.join("lib")
                .join("tobii")
                .join("tobii_stream_engine.dll"),
        );
    }
    let programs = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    candidates.push(
        programs
            .join("Tobii")
            .join("Tobii EyeX")
            .join("tobii_stream_engine.dll"),
    );
    candidates.push(
        programs
            .join("Tobii")
            .join("web_host")
            .join("tobii_stream_engine.dll"),
    );
    candidates.into_iter().find(|path| path.is_file())
}

fn load_library(path: &std::path::Path) -> Option<*mut c_void> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let module = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_WITH_ALTERED_SEARCH_PATH,
        )
    };
    if module.is_null() {
        None
    } else {
        Some(module)
    }
}

fn set_label(shared: &Shared, label: &str) {
    *shared.label.lock().unwrap_or_else(|err| err.into_inner()) = label.to_string();
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

#[cfg(test)]
mod tests {
    use super::viewport_point;

    #[test]
    fn a_gaze_past_the_bottom_stays_past_the_bottom() {
        let (x, y) = viewport_point(0.5, 1.2, 1920.0, 1080.0);
        assert!((x - 960.0).abs() < 1e-6);
        assert!((y - 1296.0).abs() < 1e-6);
    }
}
