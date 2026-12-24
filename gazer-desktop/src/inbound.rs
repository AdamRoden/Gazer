//! Inbound `--action` payloads and the Qt `ActionChannel` named pipe.
//!
//! Frames are a little-endian `u32` length plus UTF-8. The host ACKs `ok\n`.
//! The pipe name is `Gazer` (`\\.\pipe\Gazer`), or `GAZER_ACTION_PIPE`.

use std::sync::mpsc::{self, Receiver};

use gazer_core::page::{load_page_xml, PageAction};

const MAX_PAYLOAD: u32 = 1024 * 1024;
pub const ACK: &[u8] = b"ok\n";

/// Concatenate every `--action` / `--action=` argument, newline-separated.
pub fn payload_from_args<I, S>(args: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut parts = Vec::new();
    let mut iter = args.into_iter();
    let _ = iter.next();
    while let Some(arg) = iter.next() {
        let arg = arg.as_ref();
        if arg == "--action" {
            if let Some(value) = iter.next() {
                parts.push(value.as_ref().to_string());
            }
            continue;
        }
        if let Some(value) = arg.strip_prefix("--action=") {
            parts.push(value.to_string());
        }
    }
    parts.join("\n")
}

/// Payload a second process sends: `--action` lines, plus `command=openPageEditor`
/// when `--editor` is set. A bare launch is the `raise` token.
pub fn forward_payload<I, S>(args: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect();
    let mut parts = Vec::new();
    let actions = payload_from_args(args.iter().map(String::as_str));
    if !actions.is_empty() {
        parts.push(actions);
    }
    if args.iter().any(|arg| arg == "--editor") {
        parts.push("command=openPageEditor".to_string());
    }
    if parts.is_empty() {
        return "raise".to_string();
    }
    parts.join("\n")
}

pub fn is_raise(text: &str) -> bool {
    strip_bom(text).trim().eq_ignore_ascii_case("raise")
}

pub fn is_ping(text: &str) -> bool {
    strip_bom(text).trim().eq_ignore_ascii_case("ping")
}

/// Page XML action language: attribute lines and/or action elements.
pub fn parse_actions(text: &str) -> Result<Vec<PageAction>, String> {
    let trimmed = strip_bom(text).trim();
    if trimmed.is_empty() || is_raise(trimmed) || is_ping(trimmed) {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('<') {
        return parse_xml(trimmed);
    }
    let mut out = Vec::new();
    for raw in trimmed.split('\n') {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('<') {
            out.extend(parse_xml(line)?);
            continue;
        }
        out.extend(parse_xml(&line_to_xml(line)?)?);
    }
    Ok(out)
}

fn parse_xml(fragment: &str) -> Result<Vec<PageAction>, String> {
    let mut body = fragment.trim();
    if body.len() >= 5 && body[..5].eq_ignore_ascii_case("<?xml") {
        if let Some(end) = body.find('>') {
            body = body[end + 1..].trim();
        }
    }
    if body.to_ascii_lowercase().contains("<phase") {
        return Err("Unknown action 'Phase'".to_string());
    }
    let xml = format!(
        "<Page id=\"inbound\"><Grid id=\"inbound\"><Cell id=\"inbound\">{body}</Cell></Grid></Page>"
    );
    let doc = load_page_xml(&xml).map_err(|error| {
        if error.contains("Unknown") {
            error
        } else {
            format!("Invalid inbound XML: {error}")
        }
    })?;
    let Some(cell) = doc.find_cell("inbound") else {
        return Err("Invalid inbound XML".to_string());
    };
    if !cell.leaf.phases.is_empty() {
        return Err("Unknown action 'Phase'".to_string());
    }
    Ok(cell.leaf.actions.clone())
}

fn line_to_xml(line: &str) -> Result<String, String> {
    let eq = line.find('=');
    let sp = line.find([' ', '\t']);
    let (name, value) = if let (Some(eq), _) = (eq, ()) {
        if sp.is_none() || eq < sp.unwrap() {
            (line[..eq].trim(), line[eq + 1..].to_string())
        } else if let Some(sp) = sp {
            (line[..sp].trim(), line[sp + 1..].trim().to_string())
        } else {
            (line.trim(), String::new())
        }
    } else if let Some(sp) = sp {
        (line[..sp].trim(), line[sp + 1..].trim().to_string())
    } else {
        (line.trim(), String::new())
    };
    if name.is_empty() {
        return Err("Empty action name".to_string());
    }
    if value.is_empty() {
        Ok(format!("<{name}/>"))
    } else {
        Ok(format!("<{name}>{}</{name}>", xml_escape(&value)))
    }
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn encode_frame(payload: &str) -> Vec<u8> {
    crate::instance::encode_frame(payload)
}

pub fn decode_frames(buffer: &mut Vec<u8>) -> Result<Vec<String>, String> {
    crate::instance::decode_frames(buffer)
}

pub fn pipe_name() -> String {
    std::env::var("GAZER_ACTION_PIPE")
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Gazer".to_string())
}

/// Listen on the action pipe. Payloads arrive on [`Channel::try_recv`].
pub struct Channel {
    payloads: Receiver<String>,
    #[cfg(windows)]
    stop: Option<windows_pipe::Stop>,
}

impl Channel {
    pub fn listen() -> Result<Self, String> {
        let (tx, payloads) = mpsc::channel();
        #[cfg(windows)]
        {
            let stop = windows_pipe::listen(tx)?;
            Ok(Self {
                payloads,
                stop: Some(stop),
            })
        }
        #[cfg(not(windows))]
        {
            let _ = tx;
            let _ = MAX_PAYLOAD;
            let _ = pipe_name();
            let _ = ACK;
            let mut frame = encode_frame("ping");
            let _ = decode_frames(&mut frame);
            Ok(Self { payloads })
        }
    }

    pub fn try_recv(&self) -> Option<String> {
        self.payloads.try_recv().ok()
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(stop) = self.stop.take() {
            stop.signal();
        }
    }
}

/// Write a framed payload to the live host and wait for ACK.
pub fn send_to_peer(payload: &str) -> Result<(), String> {
    if payload.len() > MAX_PAYLOAD as usize {
        return Err("Inbound action is too large".to_string());
    }
    #[cfg(windows)]
    {
        windows_pipe::send_to_peer(payload)
    }
    #[cfg(not(windows))]
    {
        let _ = (payload, pipe_name(), ACK);
        let mut frame = encode_frame(payload);
        let _ = decode_frames(&mut frame);
        Err("Gazer is not running".to_string())
    }
}

#[cfg(windows)]
mod windows_pipe {
    use super::{decode_frames, encode_frame, is_ping, pipe_name, ACK};
    use std::sync::mpsc::Sender;
    use std::thread;
    use std::time::Duration;

    const ERROR_PIPE_CONNECTED: u32 = 535;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_WAIT: u32 = 0;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const INVALID: isize = -1;

    pub struct Stop {
        event: *mut std::ffi::c_void,
    }

    unsafe impl Send for Stop {}

    impl Stop {
        pub fn signal(self) {
            unsafe {
                if !self.event.is_null() {
                    SetEvent(self.event);
                    CloseHandle(self.event);
                }
            }
        }
    }

    pub fn listen(tx: Sender<String>) -> Result<Stop, String> {
        let stop = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if stop.is_null() {
            return Err("Could not create the action-pipe stop event".to_string());
        }
        let stop_bits = stop as usize;
        thread::Builder::new()
            .name("gazer-action".to_string())
            .spawn(move || listen_loop(tx, stop_bits as *mut std::ffi::c_void))
            .map_err(|err| err.to_string())?;
        Ok(Stop { event: stop })
    }

    pub fn send_to_peer(payload: &str) -> Result<(), String> {
        let name = wide(&format!(r"\\.\pipe\{}", pipe_name()));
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
        if ok == 0 || !ack[..read as usize].windows(3).any(|chunk| chunk == ACK) {
            return Err("Gazer did not acknowledge (hung?)".to_string());
        }
        Ok(())
    }

    fn listen_loop(tx: Sender<String>, stop: *mut std::ffi::c_void) {
        let name = wide(&format!(r"\\.\pipe\{}", pipe_name()));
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

    fn serve_one(pipe: *mut std::ffi::c_void, tx: &Sender<String>) -> Result<(), String> {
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
                    ACK.as_ptr(),
                    ACK.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                );
            }
            for frame in frames {
                if !is_ping(&frame) && !frame.is_empty() {
                    let _ = tx.send(frame);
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

#[cfg(test)]
mod tests {
    use super::{
        decode_frames, encode_frame, forward_payload, is_ping, is_raise, parse_actions,
        payload_from_args, ACK,
    };
    use gazer_core::page::ActionType;

    #[test]
    fn frames_round_trip_action_payloads() {
        let mut buffer = encode_frame("command=toggleLookToScroll");
        buffer.extend(encode_frame("ping"));
        let frames = decode_frames(&mut buffer).unwrap();
        assert_eq!(frames, ["command=toggleLookToScroll", "ping"]);
        assert!(buffer.is_empty());
        assert_eq!(ACK, b"ok\n");
        let mut partial = encode_frame("raise");
        partial.pop();
        assert!(decode_frames(&mut partial).unwrap().is_empty());
    }

    #[test]
    fn cli_collects_action_flags_and_forward_payload() {
        assert_eq!(
            payload_from_args([
                "gazer-desktop",
                "--action",
                "openPage=qwerty_main",
                "--action=showLayers=2"
            ]),
            "openPage=qwerty_main\nshowLayers=2"
        );
        assert_eq!(forward_payload(["gazer-desktop"]), "raise");
        assert_eq!(
            forward_payload(["gazer-desktop", "--editor"]),
            "command=openPageEditor"
        );
        assert_eq!(
            forward_payload([
                "gazer-desktop",
                "--editor",
                "--action",
                "command=toggleLookToScroll"
            ]),
            "command=toggleLookToScroll\ncommand=openPageEditor"
        );
        assert!(payload_from_args(["gazer-desktop"]).is_empty());
    }

    #[test]
    fn parse_raise_ping_lines_and_xml() {
        assert!(parse_actions("").unwrap().is_empty());
        assert!(parse_actions("  \n# comment\n").unwrap().is_empty());
        assert!(parse_actions("raise").unwrap().is_empty());
        assert!(is_raise(" raise "));
        assert!(is_ping("ping"));
        assert!(parse_actions("ping").unwrap().is_empty());

        let command = parse_actions("command=toggleLookToScroll").unwrap();
        assert_eq!(command.len(), 1);
        assert_eq!(command[0].ty, ActionType::Command);
        assert_eq!(command[0].command, "toggleLookToScroll");

        let lines = parse_actions("openPage=qwerty_main\nshowLayers=2").unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].target_id, "qwerty_main");
        assert_eq!(lines[1].layers, vec![2]);

        let xml =
            parse_actions("<OpenPage value=\"qwerty_main\"/><ShowLayers value=\"2\"/>").unwrap();
        assert_eq!(xml.len(), 2);
        assert_eq!(xml[0].target_id, "qwerty_main");

        let speak = parse_actions("speak Hello there").unwrap();
        assert_eq!(speak[0].ty, ActionType::Speak);
        assert_eq!(speak[0].speak_text, "Hello there");

        assert!(parse_actions("notAnAction=x").is_err());
        assert!(parse_actions("<Phase command=\"quitApp\"/>").is_err());
    }
}
