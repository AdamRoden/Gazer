//! Virtual Xbox 360 pad through `ViGEmClient.dll`.
//!
//! A missing DLL or bus leaves the pad disconnected. Button steps tap. Axis
//! steps hold the last value.

use std::path::PathBuf;

const OK: u32 = 0x2000_0000;

#[repr(C)]
#[derive(Clone, Copy)]
struct Report {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    left_x: i16,
    left_y: i16,
    right_x: i16,
    right_y: i16,
}

unsafe impl Send for Pad {}

struct Pad {
    module: *mut std::ffi::c_void,
    client: *mut std::ffi::c_void,
    target: *mut std::ffi::c_void,
    report: Report,
    update: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, Report) -> u32,
    remove: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> u32,
    target_free: unsafe extern "system" fn(*mut std::ffi::c_void),
    disconnect: unsafe extern "system" fn(*mut std::ffi::c_void),
    free: unsafe extern "system" fn(*mut std::ffi::c_void),
}

impl Drop for Pad {
    fn drop(&mut self) {
        unsafe {
            (self.remove)(self.client, self.target);
            (self.target_free)(self.target);
            (self.disconnect)(self.client);
            (self.free)(self.client);
            free_library(self.module);
        }
    }
}

fn pad() -> Result<std::sync::MutexGuard<'static, Option<Pad>>, String> {
    use std::sync::OnceLock;
    static PAD: OnceLock<std::sync::Mutex<Option<Pad>>> = OnceLock::new();
    Ok(PAD
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .unwrap_or_else(|err| err.into_inner()))
}

/// Caption for Setup `vigem_status`, matching Qt `VigemDiscovery::describeInstall`.
#[must_use]
pub fn describe_install() -> String {
    #[cfg(windows)]
    {
        let bus = bus_looks_installed();
        let dll = client_dll_present();
        if bus && dll {
            return "Ready — virtual Xbox pad available".to_string();
        }
        if bus {
            return "Driver installed. ViGEmClient.dll is not next to Gazer.exe yet.".to_string();
        }
        if dll {
            return "Client found. Install the ViGEmBus driver.".to_string();
        }
        "Not installed. Dwell Install to download the official driver setup.".to_string()
    }
    #[cfg(not(windows))]
    {
        "ViGEmBus is available on Windows.".to_string()
    }
}

#[cfg(windows)]
fn bus_looks_installed() -> bool {
    std::path::Path::new(r"C:\Windows\System32\drivers\ViGEmBus.sys").is_file()
}

#[cfg(windows)]
fn client_dll_present() -> bool {
    candidates().into_iter().any(|path| path.is_file())
}

pub fn tap_button(name: &str) -> Result<(), String> {
    let bit = button_bit(name)?;
    with_pad(|pad| {
        pad.report.buttons |= bit;
        pad.push().map_err(PadError::Dead)?;
        pad.report.buttons &= !bit;
        pad.push().map_err(PadError::Dead)
    })
}

pub fn set_axis(axis: &str, value: f64) -> Result<(), String> {
    let axis = axis.trim().to_ascii_lowercase();
    #[cfg(test)]
    record_test_axis(&axis, value);
    with_pad(|pad| {
        match axis.as_str() {
            "lx" => pad.report.left_x = stick(value),
            "ly" => pad.report.left_y = stick(value),
            "rx" => pad.report.right_x = stick(value),
            "ry" => pad.report.right_y = stick(value),
            "lt" => pad.report.left_trigger = trigger(value),
            "rt" => pad.report.right_trigger = trigger(value),
            _ => return Err(PadError::Rejected(format!("Unknown gamepad axis '{axis}'"))),
        }
        pad.push().map_err(PadError::Dead)
    })
}

enum PadError {
    Dead(String),
    Rejected(String),
}

fn with_pad(body: impl FnOnce(&mut Pad) -> Result<(), PadError>) -> Result<(), String> {
    let mut slot = pad()?;
    if slot.is_none() {
        *slot = Some(connect()?);
    }
    let Some(pad) = slot.as_mut() else {
        return Err("ViGEm is not connected".to_string());
    };
    match body(pad) {
        Ok(()) => Ok(()),
        Err(PadError::Rejected(message)) => Err(message),
        Err(PadError::Dead(message)) => {
            *slot = None;
            Err(message)
        }
    }
}

pub fn button_bit(name: &str) -> Result<u16, String> {
    let key: String = name
        .chars()
        .filter(|ch| !matches!(ch, ' ' | '_' | '-'))
        .collect::<String>()
        .to_ascii_lowercase();
    let bit = match key.as_str() {
        "a" => 0x1000,
        "b" => 0x2000,
        "x" => 0x4000,
        "y" => 0x8000,
        "lb" | "leftshoulder" | "leftbumper" => 0x0100,
        "rb" | "rightshoulder" | "rightbumper" => 0x0200,
        "back" | "select" => 0x0020,
        "start" => 0x0010,
        "l3" | "ls" | "leftthumb" => 0x0040,
        "r3" | "rs" | "rightthumb" => 0x0080,
        "dpadup" | "up" => 0x0001,
        "dpaddown" | "down" => 0x0002,
        "dpadleft" | "left" => 0x0004,
        "dpadright" | "right" => 0x0008,
        "guide" | "xbox" => 0x0400,
        _ => return Err(format!("Unknown gamepad button '{name}'")),
    };
    Ok(bit)
}

fn stick(value: f64) -> i16 {
    let value = value.clamp(-1.0, 1.0);
    if value >= 0.0 {
        (value * 32767.0).round() as i16
    } else {
        (value * 32768.0).round() as i16
    }
}

fn trigger(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Pad {
    fn push(&self) -> Result<(), String> {
        let err = unsafe { (self.update)(self.client, self.target, self.report) };
        if err == OK {
            Ok(())
        } else {
            Err(format!("ViGEm update failed ({err:#x})"))
        }
    }
}

struct Api {
    alloc: unsafe extern "system" fn() -> *mut std::ffi::c_void,
    free: unsafe extern "system" fn(*mut std::ffi::c_void),
    connect: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    disconnect: unsafe extern "system" fn(*mut std::ffi::c_void),
    target_alloc: unsafe extern "system" fn() -> *mut std::ffi::c_void,
    target_free: unsafe extern "system" fn(*mut std::ffi::c_void),
    add: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> u32,
    remove: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> u32,
    update: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, Report) -> u32,
}

fn connect() -> Result<Pad, String> {
    let module = load_dll()?;
    let Some(api) = load_api(module) else {
        unsafe { free_library(module) };
        return Err("ViGEm symbol is missing".to_string());
    };
    let client = unsafe { (api.alloc)() };
    if client.is_null() {
        unsafe { free_library(module) };
        return Err("ViGEm alloc failed".to_string());
    }
    let connected = unsafe { (api.connect)(client) };
    if connected != OK {
        unsafe {
            (api.free)(client);
            free_library(module);
        }
        return Err(format!("ViGEm is not connected ({connected:#x})"));
    }
    let target = unsafe { (api.target_alloc)() };
    if target.is_null() || unsafe { (api.add)(client, target) } != OK {
        unsafe {
            if !target.is_null() {
                (api.target_free)(target);
            }
            (api.disconnect)(client);
            (api.free)(client);
            free_library(module);
        }
        return Err("ViGEm is not connected".to_string());
    }
    Ok(Pad {
        module,
        client,
        target,
        report: Report {
            buttons: 0,
            left_trigger: 0,
            right_trigger: 0,
            left_x: 0,
            left_y: 0,
            right_x: 0,
            right_y: 0,
        },
        update: api.update,
        remove: api.remove,
        target_free: api.target_free,
        disconnect: api.disconnect,
        free: api.free,
    })
}

fn load_api(module: *mut std::ffi::c_void) -> Option<Api> {
    Some(Api {
        alloc: crate::dll::symbol(module, "vigem_alloc")?,
        free: crate::dll::symbol(module, "vigem_free")?,
        connect: crate::dll::symbol(module, "vigem_connect")?,
        disconnect: crate::dll::symbol(module, "vigem_disconnect")?,
        target_alloc: crate::dll::symbol(module, "vigem_target_x360_alloc")?,
        target_free: crate::dll::symbol(module, "vigem_target_free")?,
        add: crate::dll::symbol(module, "vigem_target_add")?,
        remove: crate::dll::symbol(module, "vigem_target_remove")?,
        update: crate::dll::symbol(module, "vigem_target_x360_update")?,
    })
}

fn load_dll() -> Result<*mut std::ffi::c_void, String> {
    for path in candidates() {
        if !path.is_file() {
            continue;
        }
        let module = load_library(&path);
        if !module.is_null() {
            return Ok(module);
        }
    }
    let name: Vec<u16> = "ViGEmClient.dll"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let module = unsafe { load_library_w(name.as_ptr()) };
    if module.is_null() {
        Err("ViGEm is not connected (ViGEmClient.dll not found)".to_string())
    } else {
        Ok(module)
    }
}

fn candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(path) = std::env::var_os("GAZER_VIGEM_DLL") {
        paths.push(PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("ViGEmClient.dll"));
        }
    }
    for key in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        let Some(root) = std::env::var_os(key) else {
            continue;
        };
        paths.push(
            PathBuf::from(root)
                .join("Nefarius Software Solutions")
                .join("ViGEm Client")
                .join("ViGEmClient.dll"),
        );
    }
    paths
}

fn load_library(path: &std::path::Path) -> *mut std::ffi::c_void {
    load_library_impl(path)
}

#[cfg(windows)]
fn load_library_impl(path: &std::path::Path) -> *mut std::ffi::c_void {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe { load_library_w(wide.as_ptr()) }
}

#[cfg(not(windows))]
fn load_library_impl(_path: &std::path::Path) -> *mut std::ffi::c_void {
    std::ptr::null_mut()
}

#[cfg(windows)]
unsafe fn load_library_w(name: *const u16) -> *mut std::ffi::c_void {
    win_load::LoadLibraryW(name)
}

#[cfg(not(windows))]
unsafe fn load_library_w(_name: *const u16) -> *mut std::ffi::c_void {
    std::ptr::null_mut()
}

#[cfg(windows)]
unsafe fn free_library(module: *mut std::ffi::c_void) -> i32 {
    win_load::FreeLibrary(module)
}

#[cfg(not(windows))]
unsafe fn free_library(_module: *mut std::ffi::c_void) -> i32 {
    1
}

#[cfg(windows)]
mod win_load {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
        pub fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    }
}

#[cfg(test)]
fn test_axes() -> &'static std::sync::Mutex<std::collections::HashMap<String, f64>> {
    static AXES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, f64>>> =
        std::sync::OnceLock::new();
    AXES.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(test)]
fn record_test_axis(axis: &str, value: f64) {
    if let Ok(mut slot) = test_axes().lock() {
        slot.insert(axis.to_string(), value);
    }
}

/// Last value written to `axis` during this test process.
#[cfg(test)]
pub fn test_axis(axis: &str) -> Option<f64> {
    test_axes()
        .lock()
        .ok()
        .and_then(|slot| slot.get(&axis.trim().to_ascii_lowercase()).copied())
}

/// Clear recorded test axes.
#[cfg(test)]
pub fn reset_test_axes() {
    if let Ok(mut slot) = test_axes().lock() {
        slot.clear();
    }
}
