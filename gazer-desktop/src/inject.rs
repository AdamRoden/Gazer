//! Send a mapping step with `SendInput`.
//!
//! Key, mouse, and scroll steps match `InputService`. A gamepad step fails
//! until a virtual pad exists. A command the profile does not define is skipped.

use std::mem::size_of;

use gazer_core::mapping::{MappingOutput, MappingProfile};

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const KEYUP: u32 = 0x0002;
const EXTENDED: u32 = 0x0001;
const UNICODE: u32 = 0x0004;
const MOVE: u32 = 0x0001;
const LEFT_DOWN: u32 = 0x0002;
const LEFT_UP: u32 = 0x0004;
const RIGHT_DOWN: u32 = 0x0008;
const RIGHT_UP: u32 = 0x0010;
const MIDDLE_DOWN: u32 = 0x0020;
const MIDDLE_UP: u32 = 0x0040;
const WHEEL: u32 = 0x0800;
const HWHEEL: u32 = 0x1000;
const ABSOLUTE: u32 = 0x8000;
const VIRTUALDESK: u32 = 0x4000;
const WHEEL_DELTA: i32 = 120;
const VK_LBUTTON: i32 = 0x01;
const VK_RBUTTON: i32 = 0x02;
const VK_MBUTTON: i32 = 0x04;

/// Flags for a virtual-desktop absolute warp. Matches the multi-monitor `SendInput` path.
pub(crate) fn absolute_move_flags() -> u32 {
    MOVE | ABSOLUTE | VIRTUALDESK
}

#[repr(C)]
struct KeyStroke {
    kind: u32,
    _pad: u32,
    vk: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
    _tail: u64,
}

#[repr(C)]
struct MouseStroke {
    kind: u32,
    _pad: u32,
    dx: i32,
    dy: i32,
    data: u32,
    flags: u32,
    time: u32,
    _pad2: u32,
    extra: usize,
}

/// `Ok(None)` when the profile has no steps for this name. Builtins stay with the caller.
pub fn run(profile: &MappingProfile, name: &str) -> Result<Option<String>, String> {
    let steps = profile.outputs_for(name);
    if steps.is_empty() {
        return Ok(None);
    }
    for step in steps {
        send(step)?;
    }
    Ok(Some(name.to_string()))
}

fn send(step: &MappingOutput) -> Result<(), String> {
    match step {
        MappingOutput::GamepadButton { button } => crate::vigem::tap_button(button),
        MappingOutput::GamepadAxis { axis, axis_value } => {
            crate::vigem::set_axis(axis, *axis_value)
        }
        MappingOutput::KeyTap { key } => send_tap(key),
        MappingOutput::KeyCombo { keys } => send_combo(keys),
        MappingOutput::Text { value } => send_text(value),
        MappingOutput::MouseClick { button } => mouse_click(button, 1),
        MappingOutput::MouseDoubleClick { button } => mouse_click(button, 2),
        MappingOutput::MouseDown { button } => mouse_flag(button, true),
        MappingOutput::MouseUp { button } => mouse_flag(button, false),
        MappingOutput::MouseMove { dx, dy } => mouse_move(*dx, *dy, false),
        MappingOutput::MouseMoveTo { dx, dy } => mouse_move(*dx, *dy, true),
        MappingOutput::MouseScroll { notches } => mouse_wheel(*notches, false),
        MappingOutput::MouseScrollH { notches } => mouse_wheel(*notches, true),
    }
}

fn send_tap(key: &str) -> Result<(), String> {
    let stroke = named_key(key)?;
    send_keys(&[key_input(&stroke, false), key_input(&stroke, true)])
}

fn send_combo(keys: &[String]) -> Result<(), String> {
    let strokes: Result<Vec<_>, _> = keys.iter().map(|key| named_key(key)).collect();
    let strokes = strokes?;
    let mut inputs = Vec::with_capacity(strokes.len() * 2);
    for stroke in &strokes {
        inputs.push(key_input(stroke, false));
    }
    for stroke in strokes.iter().rev() {
        inputs.push(key_input(stroke, true));
    }
    send_keys(&inputs)
}

fn send_text(value: &str) -> Result<(), String> {
    let mut inputs = Vec::new();
    for unit in value.encode_utf16() {
        inputs.push(unicode_input(unit, false));
        inputs.push(unicode_input(unit, true));
    }
    send_keys(&inputs)
}

fn key_input(stroke: &Stroke, up: bool) -> KeyStroke {
    let scan = map_virtual_key(u32::from(stroke.vk)) as u16;
    let mut flags = if up { KEYUP } else { 0 };
    if stroke.extended {
        flags |= EXTENDED;
    }
    KeyStroke {
        kind: INPUT_KEYBOARD,
        _pad: 0,
        vk: stroke.vk,
        scan,
        flags,
        time: 0,
        extra: 0,
        _tail: 0,
    }
}

fn unicode_input(unit: u16, up: bool) -> KeyStroke {
    KeyStroke {
        kind: INPUT_KEYBOARD,
        _pad: 0,
        vk: 0,
        scan: unit,
        flags: UNICODE | if up { KEYUP } else { 0 },
        time: 0,
        extra: 0,
        _tail: 0,
    }
}

fn send_keys(inputs: &[KeyStroke]) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = send_input(
        inputs.len() as u32,
        inputs.as_ptr().cast(),
        size_of::<KeyStroke>() as i32,
    );
    if sent == inputs.len() as u32 {
        Ok(())
    } else {
        Err("SendInput failed".to_string())
    }
}

struct Stroke {
    vk: u16,
    extended: bool,
}

fn named_key(name: &str) -> Result<Stroke, String> {
    let trimmed = name.trim();
    if trimmed.chars().count() == 1 {
        let ch = trimmed.chars().next().unwrap().to_ascii_uppercase();
        if ch.is_ascii_alphanumeric() {
            return Ok(Stroke {
                vk: ch as u16,
                extended: false,
            });
        }
    }
    let (vk, extended) = match trimmed.to_ascii_uppercase().as_str() {
        "BACK" | "BACKSPACE" => (0x08, false),
        "TAB" => (0x09, false),
        "RETURN" | "ENTER" => (0x0D, false),
        "ESCAPE" | "ESC" => (0x1B, false),
        "SPACE" => (0x20, false),
        "DELETE" | "DEL" => (0x2E, true),
        "INSERT" => (0x2D, true),
        "HOME" => (0x24, true),
        "END" => (0x23, true),
        "PRIOR" | "PAGEUP" | "PAGE_UP" | "UP" => key_or_page(trimmed),
        "NEXT" | "PAGEDOWN" | "PAGE_DOWN" | "DOWN" => key_or_page_down(trimmed),
        "LEFT" => (0x25, true),
        "RIGHT" => (0x27, true),
        "CONTROL" | "CTRL" | "LCONTROL" => (0x11, false),
        "RCONTROL" => (0xA3, true),
        "SHIFT" | "LSHIFT" => (0x10, false),
        "RSHIFT" => (0xA1, false),
        "ALT" | "MENU" | "LMENU" | "LALT" => (0x12, false),
        "RMENU" | "RALT" => (0xA5, true),
        "LWIN" | "WIN" => (0x5B, true),
        "RWIN" => (0x5C, true),
        "F1" => (0x70, false),
        "F2" => (0x71, false),
        "F3" => (0x72, false),
        "F4" => (0x73, false),
        "F5" => (0x74, false),
        "F6" => (0x75, false),
        "F7" => (0x76, false),
        "F8" => (0x77, false),
        "F9" => (0x78, false),
        "F10" => (0x79, false),
        "F11" => (0x7A, false),
        "F12" => (0x7B, false),
        _ => return Err(format!("Unknown key: {trimmed}")),
    };
    Ok(Stroke { vk, extended })
}

fn key_or_page(name: &str) -> (u16, bool) {
    if name.eq_ignore_ascii_case("up") {
        (0x26, true)
    } else {
        (0x21, true)
    }
}

fn key_or_page_down(name: &str) -> (u16, bool) {
    if name.eq_ignore_ascii_case("down") {
        (0x28, true)
    } else {
        (0x22, true)
    }
}

fn mouse_buttons(button: &str) -> Result<(u32, u32), String> {
    match button.trim().to_ascii_lowercase().as_str() {
        "" | "left" => Ok((LEFT_DOWN, LEFT_UP)),
        "right" => Ok((RIGHT_DOWN, RIGHT_UP)),
        "middle" => Ok((MIDDLE_DOWN, MIDDLE_UP)),
        other => Err(format!("Unknown mouse button: {other}")),
    }
}

fn mouse_click(button: &str, times: u32) -> Result<(), String> {
    let (down, up) = mouse_buttons(button)?;
    let _pass = crate::overlay::InputPassThrough::begin();
    let mut inputs = Vec::new();
    if button_is_down(button) {
        inputs.push(mouse_input(0, 0, 0, up));
    }
    for _ in 0..times {
        inputs.push(mouse_input(0, 0, 0, down));
        inputs.push(mouse_input(0, 0, 0, up));
    }
    send_mouse(&inputs)
}

fn mouse_flag(button: &str, down: bool) -> Result<(), String> {
    let (press, release) = mouse_buttons(button)?;
    let _pass = crate::overlay::InputPassThrough::begin();
    send_mouse(&[mouse_input(0, 0, 0, if down { press } else { release })])
}

fn mouse_move(dx: i32, dy: i32, absolute: bool) -> Result<(), String> {
    if !absolute {
        return send_mouse(&[mouse_input(dx, dy, 0, MOVE)]);
    }
    let (origin_x, origin_y, width, height) = virtual_desktop();
    let x = (dx - origin_x) * 65535 / (width - 1).max(1);
    let y = (dy - origin_y) * 65535 / (height - 1).max(1);
    send_mouse(&[mouse_input(x, y, 0, absolute_move_flags())])
}

fn mouse_wheel(notches: i32, horizontal: bool) -> Result<(), String> {
    let flag = if horizontal { HWHEEL } else { WHEEL };
    let _pass = crate::overlay::InputPassThrough::begin();
    send_mouse(&[mouse_input(0, 0, (notches * WHEEL_DELTA) as u32, flag)])
}

fn button_is_down(button: &str) -> bool {
    let vk = match button.trim().to_ascii_lowercase().as_str() {
        "" | "left" => VK_LBUTTON,
        "right" => VK_RBUTTON,
        "middle" => VK_MBUTTON,
        _ => return false,
    };
    async_key_down(vk)
}

fn mouse_input(dx: i32, dy: i32, data: u32, flags: u32) -> MouseStroke {
    MouseStroke {
        kind: INPUT_MOUSE,
        _pad: 0,
        dx,
        dy,
        data,
        flags,
        time: 0,
        _pad2: 0,
        extra: 0,
    }
}

pub(crate) fn click(button: &str, times: u32) -> Result<(), String> {
    mouse_click(button, times)
}

pub(crate) fn button(button: &str, down: bool) -> Result<(), String> {
    mouse_flag(button, down)
}

pub(crate) fn move_by(dx: i32, dy: i32) -> Result<(), String> {
    mouse_move(dx, dy, false)
}

pub(crate) fn move_to(x: i32, y: i32) -> Result<(), String> {
    mouse_move(x, y, true)
}

pub(crate) fn wheel(notches: i32, horizontal: bool) -> Result<(), String> {
    mouse_wheel(notches, horizontal)
}

pub(crate) fn wheel_units(delta: i32, horizontal: bool) -> Result<(), String> {
    let flag = if horizontal { HWHEEL } else { WHEEL };
    let _pass = crate::overlay::InputPassThrough::begin();
    send_mouse(&[mouse_input(0, 0, delta as u32, flag)])
}

pub(crate) fn key_down(name: &str) -> Result<(), String> {
    let stroke = named_key(name)?;
    send_keys(&[key_input(&stroke, false)])
}

pub(crate) fn key_up(name: &str) -> Result<(), String> {
    let stroke = named_key(name)?;
    send_keys(&[key_input(&stroke, true)])
}

pub(crate) fn tap_key(name: &str) -> Result<(), String> {
    send_tap(name)
}

pub(crate) fn type_text(value: &str) -> Result<(), String> {
    send_text(value)
}

/// Launch a page `Run` action. Python uses `python` / `py`; AHK reuses the AHK launcher.
pub fn run_script(
    kind: gazer_core::page::RunKind,
    file: &str,
    args: &str,
) -> Result<String, String> {
    let file = file.trim();
    if file.is_empty() {
        return Ok(String::new());
    }
    match kind {
        gazer_core::page::RunKind::Ahk => {
            let exe_args = if args.trim().is_empty() {
                file.to_string()
            } else {
                format!("{file} {args}")
            };
            ahk_launch_file(&exe_args)
        }
        gazer_core::page::RunKind::Python => python_launch(file, args),
    }
}

fn python_launch(file: &str, args: &str) -> Result<String, String> {
    let mut command = std::process::Command::new(if cfg!(windows) { "py" } else { "python3" });
    if cfg!(windows) {
        command.arg("-3");
    }
    command.arg(file);
    for arg in args.split_whitespace() {
        command.arg(arg);
    }
    command.spawn().map_err(|error| error.to_string())?;
    Ok("Run".to_string())
}

#[cfg(windows)]
fn ahk_launch_file(file_and_args: &str) -> Result<String, String> {
    let exe = find_ahk().ok_or_else(|| "AutoHotkey is not installed".to_string())?;
    let mut command = std::process::Command::new(exe);
    for part in file_and_args.split_whitespace() {
        command.arg(part);
    }
    command.spawn().map_err(|error| error.to_string())?;
    Ok("AHK".to_string())
}

#[cfg(not(windows))]
fn ahk_launch_file(_file_and_args: &str) -> Result<String, String> {
    Err("AutoHotkey is not installed".to_string())
}

/// Launch an AutoHotkey snippet. Empty source is a no-op success.
pub fn run_ahk(source: &str) -> Result<String, String> {
    let source = source.trim();
    if source.is_empty() {
        return Ok(String::new());
    }
    ahk_launch(source)
}

#[cfg(windows)]
fn ahk_launch(source: &str) -> Result<String, String> {
    let exe = find_ahk().ok_or_else(|| "AutoHotkey is not installed".to_string())?;
    let dir = std::env::temp_dir().join("Gazer").join("ahk");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join(format!(
        "gazer-ahk-{}-{}.ahk",
        std::process::id(),
        AHK_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut body = Vec::from([0xEF, 0xBB, 0xBF]);
    body.extend_from_slice(source.as_bytes());
    if !source.ends_with('\n') {
        body.push(b'\n');
    }
    std::fs::write(&path, body).map_err(|error| error.to_string())?;
    std::process::Command::new(&exe)
        .arg(&path)
        .current_dir(&dir)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok("AHK".to_string())
}

#[cfg(not(windows))]
fn ahk_launch(_source: &str) -> Result<String, String> {
    Err("AutoHotkey is not installed".to_string())
}

#[cfg(windows)]
static AHK_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[cfg(windows)]
fn find_ahk() -> Option<std::path::PathBuf> {
    if let Ok(path) = std::env::var("GAZER_AHK") {
        let path = std::path::PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let names = [
        "AutoHotkey64.exe",
        "AutoHotkey.exe",
        "AutoHotkeyU64.exe",
        "AutoHotkeyU32.exe",
    ];
    let roots = [
        std::env::var_os("ProgramFiles"),
        std::env::var_os("ProgramFiles(x86)"),
        std::env::var_os("LocalAppData"),
    ];
    for root in roots.into_iter().flatten() {
        let base = std::path::PathBuf::from(root).join("AutoHotkey");
        for name in names {
            let candidate = base.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
            let v2 = base.join("v2").join(name);
            if v2.is_file() {
                return Some(v2);
            }
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub(crate) fn cursor() -> Option<(i32, i32)> {
    cursor_pos()
}

pub(crate) fn primary_pixels() -> (i32, i32) {
    let (_, _, width, height) = crate::overlay::host_pixels();
    (width, height)
}

/// Virtual desktop origin and size in pixels.
pub(crate) fn virtual_desktop() -> (i32, i32, i32, i32) {
    let desk = crate::overlay::virtual_desktop();
    (
        desk.left,
        desk.top,
        desk.width().max(1),
        desk.height().max(1),
    )
}

/// Host origin in virtual-desktop pixels.
pub(crate) fn host_origin() -> (i32, i32) {
    let (x, y, _, _) = crate::overlay::host_pixels();
    (x, y)
}

thread_local! {
    static PIXEL_SCROLL: std::cell::RefCell<crate::pixel_scroll::PixelScroller> =
        std::cell::RefCell::new(crate::pixel_scroll::PixelScroller::new());
}

/// Pixel-level look-to-scroll. Discrete `<Scroll>` notches still use [`wheel`].
pub(crate) fn pixel_scroll(dx: f64, dy: f64) -> Result<(), String> {
    PIXEL_SCROLL.with(|slot| slot.borrow_mut().scroll_by(dx, dy))
}

/// Drop look-to-scroll remainder and probe state.
pub(crate) fn pixel_scroll_reset() {
    PIXEL_SCROLL.with(|slot| slot.borrow_mut().reset());
}

/// Release an in-progress pixel-scroll thumb drag.
pub(crate) fn pixel_scroll_lift() {
    PIXEL_SCROLL.with(|slot| slot.borrow_mut().lift());
}

#[cfg(windows)]
#[repr(C)]
struct WinPoint {
    x: i32,
    y: i32,
}

fn send_mouse(inputs: &[MouseStroke]) -> Result<(), String> {
    let sent = send_input(
        inputs.len() as u32,
        inputs.as_ptr().cast(),
        size_of::<MouseStroke>() as i32,
    );
    if sent == inputs.len() as u32 {
        Ok(())
    } else {
        Err("SendInput failed".to_string())
    }
}

#[cfg(windows)]
fn send_input(count: u32, inputs: *const std::ffi::c_void, size: i32) -> u32 {
    unsafe { SendInput(count, inputs, size) }
}

#[cfg(not(windows))]
fn send_input(_count: u32, _inputs: *const std::ffi::c_void, _size: i32) -> u32 {
    _count
}

#[cfg(windows)]
fn map_virtual_key(code: u32) -> u32 {
    unsafe { MapVirtualKeyW(code, 0) }
}

#[cfg(not(windows))]
fn map_virtual_key(_code: u32) -> u32 {
    0
}

#[cfg(windows)]
fn async_key_down(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn async_key_down(_vk: i32) -> bool {
    false
}

#[cfg(windows)]
fn cursor_pos() -> Option<(i32, i32)> {
    let mut point = WinPoint { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut point) } == 0 {
        None
    } else {
        Some((point.x, point.y))
    }
}

#[cfg(not(windows))]
fn cursor_pos() -> Option<(i32, i32)> {
    None
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn SendInput(count: u32, inputs: *const std::ffi::c_void, size: i32) -> u32;
    fn MapVirtualKeyW(code: u32, map: u32) -> u32;
    fn GetCursorPos(point: *mut WinPoint) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_structs_match_the_win32_size() {
        assert_eq!(size_of::<KeyStroke>(), 40);
        assert_eq!(size_of::<MouseStroke>(), 40);
    }

    #[test]
    fn backspace_and_an_arrow_use_the_shipped_names() {
        assert_eq!(named_key("Backspace").unwrap().vk, 0x08);
        assert!(named_key("Up").unwrap().extended);
        assert_eq!(named_key("A").unwrap().vk, b'A' as u16);
        assert!(named_key("nope").is_err());
    }

    #[test]
    fn an_empty_mouse_button_is_left() {
        assert_eq!(mouse_buttons("").unwrap(), (LEFT_DOWN, LEFT_UP));
    }

    #[test]
    fn absolute_moves_include_the_virtual_desktop_flag() {
        assert_eq!(absolute_move_flags() & VIRTUALDESK, VIRTUALDESK);
        assert_eq!(absolute_move_flags() & ABSOLUTE, ABSOLUTE);
        assert_eq!(absolute_move_flags() & MOVE, MOVE);
    }

    #[test]
    fn a_gamepad_button_uses_the_x360_bit() {
        assert_eq!(crate::vigem::button_bit("A").unwrap(), 0x1000);
        assert!(crate::vigem::button_bit("nope").is_err());
    }
}
