//! Same-image watchdog. `gazer-desktop --guard` restarts a hung host.
//!
//! The host writes its process id and a millisecond stamp. A clean exit
//! deletes that file, so closing the window does not relaunch it. The build
//! stays `uiAccess=false` so it can start from the crate directory.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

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
    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let Some((pid, stamp)) = read_beat() else {
            continue;
        };
        let age = now_ms().saturating_sub(stamp);
        if age < 8_000 {
            continue;
        }
        if alive(pid) {
            let _ = kill(pid);
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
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
