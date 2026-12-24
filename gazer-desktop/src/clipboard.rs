//! OS clipboard on Windows, with an in-memory fallback for tests and other hosts.

use std::sync::Mutex;

static MEMORY: Mutex<String> = Mutex::new(String::new());

/// Replace the clipboard contents.
pub fn set_text(text: &str) {
    if let Ok(mut slot) = MEMORY.lock() {
        *slot = text.to_string();
    }
    #[cfg(windows)]
    {
        let _ = windows_clip::write(text);
    }
}

/// Current clipboard text. Windows reads the OS clipboard when it can.
#[must_use]
pub fn text() -> String {
    #[cfg(windows)]
    {
        if let Some(value) = windows_clip::read() {
            if let Ok(mut slot) = MEMORY.lock() {
                *slot = value.clone();
            }
            return value;
        }
    }
    MEMORY.lock().map(|slot| slot.clone()).unwrap_or_default()
}

/// Empty the clipboard. Used before the ElevenLabs create-key handoff.
pub fn clear() {
    set_text("");
}

#[cfg(windows)]
mod windows_clip {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    pub fn write(text: &str) -> windows::core::Result<()> {
        unsafe {
            OpenClipboard(HWND::default())?;
            let result = write_open(text);
            let _ = CloseClipboard();
            result
        }
    }

    unsafe fn write_open(text: &str) -> windows::core::Result<()> {
        EmptyClipboard()?;
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let bytes = wide.len() * 2;
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
        let locked = GlobalLock(handle);
        if locked.is_null() {
            let _ = GlobalFree(handle);
            return Err(windows::core::Error::from_win32());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), locked as *mut u16, wide.len());
        let _ = GlobalUnlock(handle);
        if SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(handle.0)).is_err() {
            let err = windows::core::Error::from_win32();
            let _ = GlobalFree(handle);
            return Err(err);
        }
        Ok(())
    }

    pub fn read() -> Option<String> {
        unsafe {
            if OpenClipboard(HWND::default()).is_err() {
                return None;
            }
            let value = read_open();
            let _ = CloseClipboard();
            value
        }
    }

    unsafe fn read_open() -> Option<String> {
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        if handle.is_invalid() {
            return None;
        }
        let locked = GlobalLock(windows::Win32::Foundation::HGLOBAL(handle.0));
        if locked.is_null() {
            return None;
        }
        let mut len = 0usize;
        let ptr = locked as *const u16;
        while *ptr.add(len) != 0 {
            len += 1;
            if len > 1_000_000 {
                break;
            }
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let text = String::from_utf16_lossy(slice);
        let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(handle.0));
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_clipboard_round_trip() {
        set_text("gazer-clip");
        assert_eq!(text(), "gazer-clip");
        clear();
        assert!(text().is_empty());
    }
}
