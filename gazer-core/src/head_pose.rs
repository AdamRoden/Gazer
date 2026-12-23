//! Head-pose curves from `settings.json`, matching `evalHeadPoseMaps`.
//!
//! The Qt app still writes the file. This module only reads `headPoseEnabled`,
//! `headPoseOrigin`, and `headPoseMaps`.

use serde_json::Value;

const WHEEL: f64 = 120.0;
const MAX_MOUSE_STEP: f64 = 80.0;
const MAX_SCROLL_DELTA: f64 = 360.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw_valid: bool,
    pub pitch_valid: bool,
    pub roll_valid: bool,
    pub position_valid: bool,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            yaw_valid: false,
            pitch_valid: false,
            roll_valid: false,
            position_valid: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Yaw,
    Pitch,
    Roll,
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dest {
    MouseX,
    MouseY,
    ScrollV,
    ScrollH,
    GazeX,
    GazeY,
    JoyLx,
    JoyLy,
    JoyRx,
    JoyRy,
    Command,
}

#[derive(Debug, Clone, PartialEq)]
struct Point {
    input: f64,
    output: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Map {
    id: String,
    enabled: bool,
    source: Axis,
    dest: Dest,
    points: Vec<Point>,
    command: String,
    command_at: f64,
    hysteresis: f64,
}

/// Maps loaded from one settings object. Missing keys leave head pose off.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeadConfig {
    pub enabled: bool,
    pub origin: Pose,
    pub origin_set: bool,
    maps: Vec<Map>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeadOutput {
    pub mouse_dx: i32,
    pub mouse_dy: i32,
    pub scroll_v: i32,
    pub scroll_h: i32,
    pub gaze_x: f64,
    pub gaze_y: f64,
    /// Stick or trigger names that this sample drives, in map order.
    pub axes: Vec<(&'static str, f64)>,
    pub commands: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct HeadState {
    armed: Vec<(String, bool)>,
    mouse_rem_x: f64,
    mouse_rem_y: f64,
    scroll_rem_v: f64,
    scroll_rem_h: f64,
}

impl HeadConfig {
    pub fn from_json(text: &str) -> Self {
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        let Some(object) = value.as_object() else {
            return Self::default();
        };
        let mut config = Self {
            enabled: object
                .get("headPoseEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            ..Self::default()
        };
        if let Some(origin) = object.get("headPoseOrigin").and_then(Value::as_object) {
            config.origin = Pose {
                yaw: number(origin.get("yaw")),
                pitch: number(origin.get("pitch")),
                roll: number(origin.get("roll")),
                x: number(origin.get("x")),
                y: number(origin.get("y")),
                z: number(origin.get("z")),
                yaw_valid: true,
                pitch_valid: true,
                roll_valid: true,
                position_valid: true,
            };
            config.origin_set = true;
        }
        let Some(list) = object.get("headPoseMaps").and_then(Value::as_array) else {
            return config;
        };
        for value in list.iter().take(12) {
            let Some(map) = parse_map(value) else {
                continue;
            };
            config.maps.push(map);
        }
        config
    }
}

pub fn eval_curve(points: &[(f64, f64)], input: f64) -> f64 {
    let points: Vec<Point> = points
        .iter()
        .map(|(input, output)| Point {
            input: *input,
            output: *output,
        })
        .collect();
    curve(&points, input)
}

pub fn eval_maps(
    config: &HeadConfig,
    pose: &Pose,
    dt_ms: i64,
    state: &mut HeadState,
) -> HeadOutput {
    let mut out = HeadOutput {
        mouse_dx: 0,
        mouse_dy: 0,
        scroll_v: 0,
        scroll_h: 0,
        gaze_x: 0.0,
        gaze_y: 0.0,
        axes: Vec::new(),
        commands: Vec::new(),
    };
    let dt = (dt_ms as f64 / 1000.0).clamp(0.0, 0.25);
    if !config.enabled {
        state.mouse_rem_x = 0.0;
        state.mouse_rem_y = 0.0;
        state.scroll_rem_v = 0.0;
        state.scroll_rem_h = 0.0;
        return out;
    }
    let mut mouse_vx = 0.0;
    let mut mouse_vy = 0.0;
    let mut scroll_v = 0.0;
    let mut scroll_h = 0.0;
    for map in &config.maps {
        if !map.enabled || map.id.is_empty() {
            continue;
        }
        let raw = relative(pose, &config.origin, config.origin_set, map.source);
        let mapped = curve(&map.points, raw);
        if map.dest == Dest::Command {
            let beyond = if map.command_at >= 0.0 {
                raw >= map.command_at
            } else {
                raw <= map.command_at
            };
            let release = if map.command_at >= 0.0 {
                raw < map.command_at - map.hysteresis
            } else {
                raw > map.command_at + map.hysteresis
            };
            let mut armed = armed_of(state, &map.id);
            if release {
                armed = false;
            }
            if beyond && !armed && !map.command.is_empty() {
                out.commands.push(map.command.clone());
                armed = true;
            }
            set_armed(state, &map.id, armed);
            continue;
        }
        match map.dest {
            Dest::MouseX => mouse_vx += mapped,
            Dest::MouseY => mouse_vy += mapped,
            Dest::ScrollV => scroll_v += mapped,
            Dest::ScrollH => scroll_h += mapped,
            Dest::GazeX => out.gaze_x += mapped,
            Dest::GazeY => out.gaze_y += mapped,
            Dest::JoyLx => out.axes.push(("lx", joy_unit(&map.points, mapped))),
            Dest::JoyLy => out.axes.push(("ly", joy_unit(&map.points, mapped))),
            Dest::JoyRx => out.axes.push(("rx", joy_unit(&map.points, mapped))),
            Dest::JoyRy => out.axes.push(("ry", joy_unit(&map.points, mapped))),
            Dest::Command => {}
        }
    }
    out.mouse_dx = integrate(mouse_vx, &mut state.mouse_rem_x, dt, MAX_MOUSE_STEP);
    out.mouse_dy = integrate(mouse_vy, &mut state.mouse_rem_y, dt, MAX_MOUSE_STEP);
    out.scroll_v = integrate(
        scroll_v * WHEEL,
        &mut state.scroll_rem_v,
        dt,
        MAX_SCROLL_DELTA,
    );
    out.scroll_h = integrate(
        scroll_h * WHEEL,
        &mut state.scroll_rem_h,
        dt,
        MAX_SCROLL_DELTA,
    );
    out
}

fn joy_unit(points: &[Point], mapped: f64) -> f64 {
    let peak = points
        .iter()
        .fold(1.0_f64, |peak, point| peak.max(point.output.abs()));
    (mapped / peak).clamp(-1.0, 1.0)
}

fn integrate(vel: f64, rem: &mut f64, dt: f64, max_step: f64) -> i32 {
    let acc = (*rem + vel * dt).clamp(-max_step, max_step);
    let step = if acc >= 0.0 { acc.floor() } else { acc.ceil() };
    *rem = acc - step;
    step as i32
}

fn curve(points: &[Point], input: f64) -> f64 {
    let Some(first) = points.first() else {
        return 0.0;
    };
    if points.len() == 1 || input <= first.input {
        return first.output;
    }
    let last = points.last().unwrap();
    if input >= last.input {
        return last.output;
    }
    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if input <= b.input {
            let span = b.input - a.input;
            if span < 1e-12 {
                return b.output;
            }
            let t = (input - a.input) / span;
            return a.output + t * (b.output - a.output);
        }
    }
    last.output
}

fn relative(pose: &Pose, origin: &Pose, origin_set: bool, axis: Axis) -> f64 {
    if !axis_valid(pose, axis) {
        return 0.0;
    }
    let mut raw = axis_value(pose, axis);
    if origin_set {
        raw -= axis_value(origin, axis);
    }
    raw
}

fn axis_valid(pose: &Pose, axis: Axis) -> bool {
    match axis {
        Axis::Yaw => pose.yaw_valid,
        Axis::Pitch => pose.pitch_valid,
        Axis::Roll => pose.roll_valid,
        Axis::X | Axis::Y | Axis::Z => pose.position_valid,
    }
}

fn axis_value(pose: &Pose, axis: Axis) -> f64 {
    match axis {
        Axis::Yaw => pose.yaw,
        Axis::Pitch => pose.pitch,
        Axis::Roll => pose.roll,
        Axis::X => pose.x,
        Axis::Y => pose.y,
        Axis::Z => pose.z,
    }
}

fn armed_of(state: &HeadState, id: &str) -> bool {
    state
        .armed
        .iter()
        .find(|(key, _)| key == id)
        .map(|(_, on)| *on)
        .unwrap_or(false)
}

fn set_armed(state: &mut HeadState, id: &str, on: bool) {
    if let Some(slot) = state.armed.iter_mut().find(|(key, _)| key == id) {
        slot.1 = on;
    } else {
        state.armed.push((id.to_string(), on));
    }
}

fn parse_map(value: &Value) -> Option<Map> {
    let object = value.as_object()?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let dest = dest_from(object.get("dest").and_then(Value::as_str).unwrap_or(""))?;
    let source =
        axis_from(object.get("source").and_then(Value::as_str).unwrap_or("")).unwrap_or(Axis::Yaw);
    let mut points = Vec::new();
    if let Some(list) = object.get("points").and_then(Value::as_array) {
        for point in list {
            let Some(pair) = point.as_array() else {
                continue;
            };
            if pair.len() < 2 {
                continue;
            }
            points.push(Point {
                input: number(Some(&pair[0])).clamp(-1000.0, 1000.0),
                output: number(Some(&pair[1])).clamp(-10000.0, 10000.0),
            });
        }
    }
    points.sort_by(|a, b| {
        a.input
            .partial_cmp(&b.input)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if points.len() < 2 {
        points = default_points();
    }
    let mut command_at = object
        .get("commandAt")
        .map(number_value)
        .unwrap_or(15.0)
        .clamp(-180.0, 180.0);
    if command_at.abs() < 0.5 {
        command_at = 15.0;
    }
    Some(Map {
        id,
        enabled: object
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        source,
        dest,
        points,
        command: object
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        command_at,
        hysteresis: object
            .get("hysteresis")
            .map(number_value)
            .unwrap_or(2.0)
            .clamp(0.1, 45.0),
    })
}

fn default_points() -> Vec<Point> {
    vec![
        Point {
            input: -25.0,
            output: -600.0,
        },
        Point {
            input: -5.0,
            output: 0.0,
        },
        Point {
            input: 5.0,
            output: 0.0,
        },
        Point {
            input: 25.0,
            output: 600.0,
        },
    ]
}

fn axis_from(text: &str) -> Option<Axis> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yaw" => Some(Axis::Yaw),
        "pitch" => Some(Axis::Pitch),
        "roll" => Some(Axis::Roll),
        "x" => Some(Axis::X),
        "y" => Some(Axis::Y),
        "z" => Some(Axis::Z),
        _ => None,
    }
}

fn dest_from(text: &str) -> Option<Dest> {
    match text.trim().to_ascii_lowercase().as_str() {
        "mousex" => Some(Dest::MouseX),
        "mousey" => Some(Dest::MouseY),
        "scrollv" => Some(Dest::ScrollV),
        "scrollh" => Some(Dest::ScrollH),
        "gazex" => Some(Dest::GazeX),
        "gazey" => Some(Dest::GazeY),
        "joylx" | "lx" => Some(Dest::JoyLx),
        "joyly" | "ly" => Some(Dest::JoyLy),
        "joyrx" | "rx" => Some(Dest::JoyRx),
        "joyry" | "ry" => Some(Dest::JoyRy),
        "command" => Some(Dest::Command),
        _ => None,
    }
}

fn number(value: Option<&Value>) -> f64 {
    value.map(number_value).unwrap_or(0.0)
}

fn number_value(value: &Value) -> f64 {
    value.as_f64().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_curve_is_flat_inside_the_deadzone() {
        let points = [(-25.0, -600.0), (-5.0, 0.0), (5.0, 0.0), (25.0, 600.0)];
        assert!((eval_curve(&points, 0.0)).abs() < 1e-9);
        assert!((eval_curve(&points, 15.0) - 300.0).abs() < 1e-6);
        assert!((eval_curve(&points, 25.0) - 600.0).abs() < 1e-6);
    }

    #[test]
    fn a_yaw_map_moves_the_mouse_after_one_second() {
        let config = HeadConfig::from_json(
            r#"{"headPoseEnabled":true,"headPoseMaps":[{"id":"yaw","source":"yaw","dest":"mouseX","points":[[-25,-600],[-5,0],[5,0],[25,600]]}]}"#,
        );
        let pose = Pose {
            yaw: 15.0,
            yaw_valid: true,
            ..Pose::default()
        };
        let mut state = HeadState::default();
        let out = eval_maps(&config, &pose, 1000, &mut state);
        assert_eq!(out.mouse_dx, 75);
    }

    #[test]
    fn a_missing_switch_leaves_head_pose_off() {
        let config = HeadConfig::from_json(r#"{"headPoseMaps":[{"id":"yaw","dest":"mouseX"}]}"#);
        assert!(!config.enabled);
        let mut state = HeadState::default();
        let out = eval_maps(
            &config,
            &Pose {
                yaw: 40.0,
                yaw_valid: true,
                ..Pose::default()
            },
            1000,
            &mut state,
        );
        assert_eq!(out.mouse_dx, 0);
    }
}
