//! Minidumps under `%LOCALAPPDATA%\Gazer\crashes`.
//!
//! `MiniDumpWriteDump` is loaded from `DbgHelp.dll` on the first crash. Old
//! dumps rotate so the folder cannot fill the disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const KEEP: usize = 10;

/// `%LOCALAPPDATA%\Gazer\crashes`, matching Qt `AppDirs::crashDir`.
pub fn crash_dir() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(crate::paths::user_root);
    let dir = root.join("Gazer").join("crashes");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// `gazer-<pid>-<yyyymmdd-hhmmss>.dmp`.
pub fn dump_file_name(
    pid: u32,
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    min: u32,
    sec: u32,
) -> String {
    format!("gazer-{pid}-{year:04}{month:02}{day:02}-{hour:02}{min:02}{sec:02}.dmp")
}

/// Keep the newest `keep` `*.dmp` files. Extra files are removed oldest first.
pub fn cap_dir(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut dumps: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            if !name.to_ascii_lowercase().ends_with(".dmp") {
                return None;
            }
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    dumps.sort_by_key(|item| std::cmp::Reverse(item.0));
    for (_, path) in dumps.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
}

pub fn cap_crash_dir() {
    cap_dir(&crash_dir(), KEEP);
}

/// Install the unhandled-exception filter. Safe to call more than once.
pub fn install() {
    let _ = dump_file_name(0, 1970, 1, 1, 0, 0, 0);
    cap_crash_dir();
    #[cfg(windows)]
    windows_dump::install();
}

#[cfg(windows)]
mod windows_dump {
    use super::{cap_crash_dir, crash_dir, dump_file_name};
    use std::sync::atomic::{AtomicBool, Ordering};

    static DUMPING: AtomicBool = AtomicBool::new(false);
    static INSTALLED: AtomicBool = AtomicBool::new(false);

    type MiniDumpWriteDumpFn = unsafe extern "system" fn(
        process: *mut std::ffi::c_void,
        pid: u32,
        file: *mut std::ffi::c_void,
        dump_type: u32,
        exception: *mut ExceptionInfo,
        user: *mut std::ffi::c_void,
        callback: *mut std::ffi::c_void,
    ) -> i32;

    #[repr(C)]
    struct ExceptionInfo {
        thread_id: u32,
        exception_pointers: *mut std::ffi::c_void,
        client_pointers: i32,
    }

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }

    pub fn install() {
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return;
        }
        unsafe {
            SetUnhandledExceptionFilter(Some(seh_filter));
        }
    }

    unsafe extern "system" fn seh_filter(info: *mut std::ffi::c_void) -> i32 {
        const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
        if DUMPING.swap(true, Ordering::SeqCst) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let _ = write_dump(info);
        DUMPING.store(false, Ordering::SeqCst);
        EXCEPTION_CONTINUE_SEARCH
    }

    fn write_dump(exception: *mut std::ffi::c_void) -> bool {
        let Some(dump) = load_dumper() else {
            return false;
        };
        let dir = crash_dir();
        let mut stamp = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            millis: 0,
        };
        unsafe { GetLocalTime(&mut stamp) };
        let pid = unsafe { GetCurrentProcessId() };
        let name = dump_file_name(
            pid,
            i32::from(stamp.year),
            u32::from(stamp.month),
            u32::from(stamp.day),
            u32::from(stamp.hour),
            u32::from(stamp.minute),
            u32::from(stamp.second),
        );
        let path = dir.join(name);
        let wide: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let file = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0x4000_0000,
                0,
                std::ptr::null(),
                2,
                0x80,
                std::ptr::null_mut(),
            )
        };
        if file as isize == -1 {
            return false;
        }
        let mut ex = ExceptionInfo {
            thread_id: unsafe { GetCurrentThreadId() },
            exception_pointers: exception,
            client_pointers: 0,
        };
        let ex_ptr = if exception.is_null() {
            std::ptr::null_mut()
        } else {
            &mut ex
        };
        let process = unsafe { GetCurrentProcess() };
        let ok = unsafe {
            dump(
                process,
                pid,
                file,
                0x0040,
                ex_ptr,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        unsafe { CloseHandle(file) };
        cap_crash_dir();
        ok != 0
    }

    fn load_dumper() -> Option<MiniDumpWriteDumpFn> {
        let name: Vec<u16> = "dbghelp.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let lib = unsafe { LoadLibraryW(name.as_ptr()) };
        if lib.is_null() {
            return None;
        }
        let proc = unsafe { GetProcAddress(lib, c"MiniDumpWriteDump".as_ptr().cast()) };
        if proc.is_null() {
            return None;
        }
        Some(unsafe { std::mem::transmute::<*mut std::ffi::c_void, MiniDumpWriteDumpFn>(proc) })
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetUnhandledExceptionFilter(
            filter: Option<unsafe extern "system" fn(*mut std::ffi::c_void) -> i32>,
        ) -> *mut std::ffi::c_void;
        fn GetLocalTime(time: *mut SystemTime);
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentThreadId() -> u32;
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const std::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
        fn GetProcAddress(module: *mut std::ffi::c_void, name: *const i8) -> *mut std::ffi::c_void;
    }
}

#[cfg(test)]
mod tests {
    use super::{cap_dir, crash_dir, dump_file_name};
    use std::fs;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn dump_name_and_crash_dir_match_qt() {
        let name = dump_file_name(42, 2026, 12, 24, 4, 5, 6);
        assert_eq!(name, "gazer-42-20261224-040506.dmp");
        let dir = crash_dir();
        assert!(dir.ends_with("crashes"));
        assert!(dir.to_string_lossy().contains("Gazer"));
    }

    #[test]
    fn rotation_keeps_the_newest_dumps() {
        let dir = std::env::temp_dir().join(format!("gazer-crash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            fs::write(dir.join(format!("gazer-{i}.dmp")), b"dump").unwrap();
            thread::sleep(Duration::from_millis(15));
        }
        fs::write(dir.join("notes.txt"), b"keep").unwrap();
        cap_dir(&dir, 2);
        let dumps: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("dmp"))
            .collect();
        assert_eq!(dumps.len(), 2);
        assert!(dir.join("notes.txt").is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
