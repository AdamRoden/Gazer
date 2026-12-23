//! One live overlay. A second launch sends a wake command and exits.
//!
//! Frames are a little-endian `u32` length plus UTF-8, matching the Qt action
//! pipe. Commands are `show`, `editor`, `settings`, and `toggle-suspend`.

#[cfg(not(windows))]
use std::sync::mpsc;
use std::sync::mpsc::Receiver;

const MAX_PAYLOAD: u32 = 1024 * 1024;
pub const ACK: &[u8] = b"ok\n";

/// Wake request from a second process or from the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Show,
    Tools,
    Editor,
    Settings,
    ToggleSuspend,
}

impl Command {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Tools => "tools",
            Self::Editor => "editor",
            Self::Settings => "settings",
            Self::ToggleSuspend => "toggle-suspend",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "" | "show" | "raise" => Some(Self::Show),
            "tools" => Some(Self::Tools),
            "editor" | "open_editor" | "open-editor" => Some(Self::Editor),
            "settings" => Some(Self::Settings),
            "toggle-suspend" | "toggle_suspend" | "pause" => Some(Self::ToggleSuspend),
            _ => None,
        }
    }
}

/// Command implied by CLI flags. A bare launch is `show`.
pub fn command_from_args<I, S>(args: I) -> Command
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut command = Command::Show;
    for arg in args {
        match arg.as_ref() {
            "--editor" => command = Command::Editor,
            "--settings" => command = Command::Settings,
            "--tools" => command = Command::Tools,
            "--toggle-suspend" => command = Command::ToggleSuspend,
            _ => {}
        }
    }
    command
}

pub fn encode_frame(payload: &str) -> Vec<u8> {
    let bytes = payload.as_bytes();
    let n = bytes.len() as u32;
    let mut out = Vec::with_capacity(4 + bytes.len());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(bytes);
    out
}

pub fn decode_frames(buffer: &mut Vec<u8>) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    loop {
        if buffer.len() < 4 {
            return Ok(out);
        }
        let n = u32::from_le_bytes(buffer[0..4].try_into().unwrap());
        if n > MAX_PAYLOAD {
            return Err("Inbound payload too large".to_string());
        }
        if buffer.len() < 4 + n as usize {
            return Ok(out);
        }
        let body = String::from_utf8(buffer[4..4 + n as usize].to_vec())
            .map_err(|_| "Inbound payload is not UTF-8".to_string())?;
        buffer.drain(..4 + n as usize);
        out.push(body);
    }
}

pub fn ack_bytes() -> &'static [u8] {
    ACK
}

/// Owns the instance mutex and the inbound command pump.
pub struct Host {
    commands: Receiver<Command>,
    #[cfg(windows)]
    inner: windows_host::Inner,
}

impl Host {
    pub fn try_recv(&self) -> Option<Command> {
        #[cfg(windows)]
        let _ = &self.inner;
        self.commands.try_recv().ok()
    }
}

/// Become the live instance, or forward `command` to the one already running.
pub fn claim(command: Command) -> Result<Host, String> {
    claim_impl(command)
}

#[cfg(not(windows))]
fn claim_impl(command: Command) -> Result<Host, String> {
    let mut frame = encode_frame(command.as_str());
    let _ = decode_frames(&mut frame);
    let _ = ack_bytes();
    let _ = Command::parse(command.as_str());
    let _ = MAX_PAYLOAD;
    let (_tx, commands) = mpsc::channel();
    Ok(Host { commands })
}

#[cfg(windows)]
fn claim_impl(command: Command) -> Result<Host, String> {
    windows_host::claim(command)
}

#[cfg(windows)]
mod windows_host {
    use super::{ack_bytes, decode_frames, encode_frame, Command, Host};
    use std::sync::mpsc::{self, Sender};
    use std::thread;
    use std::time::Duration;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ERROR_PIPE_CONNECTED: u32 = 535;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_WAIT: u32 = 0;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const INVALID: isize = -1;

    pub struct Inner {
        mutex: *mut std::ffi::c_void,
        stop: *mut std::ffi::c_void,
    }

    unsafe impl Send for Inner {}

    impl Drop for Inner {
        fn drop(&mut self) {
            unsafe {
                if !self.stop.is_null() {
                    SetEvent(self.stop);
                    CloseHandle(self.stop);
                    self.stop = std::ptr::null_mut();
                }
                if !self.mutex.is_null() {
                    CloseHandle(self.mutex);
                    self.mutex = std::ptr::null_mut();
                }
            }
        }
    }

    pub fn claim(command: Command) -> Result<Host, String> {
        let mutex_name = wide("Local\\GazerDesktopInstance");
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr()) };
        if mutex.is_null() {
            return Err("Could not create the Gazer instance mutex".to_string());
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe { CloseHandle(mutex) };
            send_to_peer(command.as_str())?;
            return Err("already-running".to_string());
        }
        let (tx, commands) = mpsc::channel();
        let stop = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        let stop_bits = stop as usize;
        thread::Builder::new()
            .name("gazer-instance".to_string())
            .spawn(move || listen_loop(tx, stop_bits as *mut std::ffi::c_void))
            .map_err(|err| err.to_string())?;
        Ok(Host {
            commands,
            inner: Inner { mutex, stop },
        })
    }

    fn send_to_peer(payload: &str) -> Result<(), String> {
        let name = wide(r"\\.\pipe\GazerDesktopInstance");
        for _ in 0..20 {
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if handle as isize != INVALID {
                let result = write_and_ack(handle, payload);
                unsafe { CloseHandle(handle) };
                return result;
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err("Gazer is not running".to_string())
    }

    fn write_and_ack(handle: *mut std::ffi::c_void, payload: &str) -> Result<(), String> {
        let frame = encode_frame(payload);
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                handle,
                frame.as_ptr(),
                frame.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || written != frame.len() as u32 {
            return Err("Could not write inbound action".to_string());
        }
        let mut ack = [0u8; 8];
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                handle,
                ack.as_mut_ptr(),
                ack.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        };
        if ok == 0
            || !ack[..read as usize]
                .windows(3)
                .any(|chunk| chunk == ack_bytes())
        {
            return Err("Gazer did not acknowledge (hung?)".to_string());
        }
        Ok(())
    }

    fn listen_loop(tx: Sender<Command>, stop: *mut std::ffi::c_void) {
        let name = wide(r"\\.\pipe\GazerDesktopInstance");
        loop {
            if unsafe { WaitForSingleObject(stop, 0) } == 0 {
                return;
            }
            let pipe = unsafe {
                CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_WAIT,
                    1,
                    4096,
                    4096,
                    0,
                    std::ptr::null(),
                )
            };
            if pipe as isize == INVALID {
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
            if connected == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
                unsafe { CloseHandle(pipe) };
                continue;
            }
            if unsafe { WaitForSingleObject(stop, 0) } == 0 {
                unsafe {
                    DisconnectNamedPipe(pipe);
                    CloseHandle(pipe);
                }
                return;
            }
            let _ = serve_one(pipe, &tx);
            unsafe {
                DisconnectNamedPipe(pipe);
                CloseHandle(pipe);
            }
        }
    }

    fn serve_one(pipe: *mut std::ffi::c_void, tx: &Sender<Command>) -> Result<(), String> {
        let mut buffer = Vec::new();
        loop {
            let mut chunk = [0u8; 512];
            let mut read = 0u32;
            let ok = unsafe {
                ReadFile(
                    pipe,
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    &mut read,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read as usize]);
            let frames = decode_frames(&mut buffer)?;
            if frames.is_empty() {
                continue;
            }
            let mut written = 0u32;
            unsafe {
                WriteFile(
                    pipe,
                    ack_bytes().as_ptr(),
                    ack_bytes().len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                );
            }
            for frame in frames {
                if let Some(command) = Command::parse(&frame) {
                    let _ = tx.send(command);
                }
            }
            break;
        }
        Ok(())
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            attrs: *const std::ffi::c_void,
            initial: i32,
            name: *const u16,
        ) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn CreateEventW(
            attrs: *const std::ffi::c_void,
            manual: i32,
            initial: i32,
            name: *const u16,
        ) -> *mut std::ffi::c_void;
        fn SetEvent(handle: *mut std::ffi::c_void) -> i32;
        fn WaitForSingleObject(handle: *mut std::ffi::c_void, ms: u32) -> u32;
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_buffer: u32,
            in_buffer: u32,
            timeout: u32,
            attrs: *const std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn ConnectNamedPipe(pipe: *mut std::ffi::c_void, overlapped: *mut std::ffi::c_void) -> i32;
        fn DisconnectNamedPipe(pipe: *mut std::ffi::c_void) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const std::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn ReadFile(
            handle: *mut std::ffi::c_void,
            buffer: *mut u8,
            len: u32,
            read: *mut u32,
            overlapped: *mut std::ffi::c_void,
        ) -> i32;
        fn WriteFile(
            handle: *mut std::ffi::c_void,
            buffer: *const u8,
            len: u32,
            written: *mut u32,
            overlapped: *mut std::ffi::c_void,
        ) -> i32;
    }
}

/// `claim` uses this error text when a second process forwarded its command.
pub fn is_already_running(error: &str) -> bool {
    error == "already-running"
}

#[cfg(test)]
mod tests {
    use super::{ack_bytes, command_from_args, decode_frames, encode_frame, Command, ACK};

    #[test]
    fn frames_round_trip_utf8_commands() {
        let mut buffer = encode_frame("toggle-suspend");
        buffer.extend(encode_frame("editor"));
        let frames = decode_frames(&mut buffer).unwrap();
        assert_eq!(frames, ["toggle-suspend", "editor"]);
        assert!(buffer.is_empty());
        assert_eq!(Command::parse(&frames[0]), Some(Command::ToggleSuspend));
        assert_eq!(Command::parse("raise"), Some(Command::Show));
        assert_eq!(Command::parse("nope"), None);
        assert_eq!(Command::Tools.as_str(), "tools");
        assert_eq!(ack_bytes(), ACK);
    }

    #[test]
    fn a_partial_frame_stays_in_the_buffer() {
        let mut buffer = encode_frame("settings");
        buffer.pop();
        let frames = decode_frames(&mut buffer).unwrap();
        assert!(frames.is_empty());
        assert_eq!(buffer.len(), encode_frame("settings").len() - 1);
    }

    #[test]
    fn cli_flags_pick_the_wake_command() {
        assert_eq!(command_from_args(["gazer-desktop"]), Command::Show);
        assert_eq!(
            command_from_args(["gazer-desktop", "--editor"]),
            Command::Editor
        );
        assert_eq!(
            command_from_args(["gazer-desktop", "--settings"]),
            Command::Settings
        );
        assert_eq!(
            command_from_args(["gazer-desktop", "--toggle-suspend"]),
            Command::ToggleSuspend
        );
        assert_eq!(
            command_from_args(["gazer-desktop", "--tools"]),
            Command::Tools
        );
    }
}
