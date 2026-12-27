//! Head-pose curves from `settings.json`, matching `evalHeadPoseMaps`.
//!
//! Reads and writes `headPoseEnabled`, `headPoseOrigin`, `headPoseOriginSet`,
//! and `headPoseMaps`. Unknown fields on a map stay in place when the maps
//! are patched back into a settings object.

use serde_json::{Map, Value};

const WHEEL: f64 = 120.0;
const MAX_MOUSE_STEP: f64 = 80.0;
const MAX_SCROLL_DELTA: f64 = 360.0;
/// Cap matching `kMaxHeadPoseMaps`.
pub const MAX_HEAD_POSE_MAPS: usize = 12;
/// Cap matching `kMaxHeadPoseCurvePoints`.
pub const MAX_HEAD_POSE_POINTS: usize = 12;
const MAX_MAPS: usize = MAX_HEAD_POSE_MAPS;
const MAX_POINTS: usize = MAX_HEAD_POSE_POINTS;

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

/// One `headPoseMaps` row. Extra JSON keys from the file stay in `extra`.
#[derive(Debug, Clone, PartialEq)]
pub struct HeadPoseMap {
    pub id: String,
    pub enabled: bool,
    pub source: String,
    pub dest: String,
    pub points: Vec<(f64, f64)>,
    pub command: String,
    pub command_at: f64,
    pub hysteresis: f64,
    extra: Map<String, Value>,
}

impl HeadPoseMap {
    /// Peak absolute curve output. The factory mouse map is 600.
    #[must_use]
    pub fn speed(&self) -> f64 {
        self.points
            .iter()
            .fold(0.0_f64, |peak, (_, output)| peak.max(output.abs()))
    }

    /// Scale every output so the peak matches `speed`.
    pub fn set_speed(&mut self, speed: f64) {
        let speed = speed.clamp(0.0, 10_000.0);
        let peak = self.speed();
        if peak < 1e-9 {
            if let Some(last) = self.points.last_mut() {
                last.1 = speed;
            }
            if let Some(first) = self.points.first_mut() {
                first.1 = -speed;
            }
            return;
        }
        let scale = speed / peak;
        for (_, output) in &mut self.points {
            *output *= scale;
        }
    }

    /// Largest `|input|` among points whose output is ~0. Factory maps use 5.
    #[must_use]
    pub fn deadzone(&self) -> f64 {
        self.points
            .iter()
            .filter(|(_, output)| output.abs() < 1e-9)
            .fold(0.0_f64, |zone, (input, _)| zone.max(input.abs()))
    }

    /// Move the zero-output handles to `±deadzone`, keeping each handle's sign.
    pub fn set_deadzone(&mut self, deadzone: f64) {
        let deadzone = deadzone.clamp(0.0, 180.0);
        let mut moved = false;
        for (input, output) in &mut self.points {
            if output.abs() < 1e-9 {
                *input = if *input < 0.0 { -deadzone } else { deadzone };
                moved = true;
            }
        }
        if !moved && self.points.len() >= 4 {
            self.points[1].0 = -deadzone;
            self.points[2].0 = deadzone;
        }
        self.points
            .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }
}

/// Maps loaded from one settings object. Missing keys leave head pose off.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeadConfig {
    pub enabled: bool,
    pub origin: Pose,
    pub origin_set: bool,
    pub maps: Vec<HeadPoseMap>,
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

impl HeadState {
    /// Zero mouse and scroll remainders. Command latches stay.
    pub fn clear_motion(&mut self) {
        self.mouse_rem_x = 0.0;
        self.mouse_rem_y = 0.0;
        self.scroll_rem_v = 0.0;
        self.scroll_rem_h = 0.0;
    }

    #[cfg(test)]
    fn command_armed(&self, id: &str) -> bool {
        armed_of(self, id)
    }
}

impl HeadConfig {
    pub fn from_json(text: &str) -> Self {
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        let Some(object) = value.as_object() else {
            return Self::default();
        };
        Self::from_object(object)
    }

    pub fn from_object(object: &Map<String, Value>) -> Self {
        Self::default().apply_object(object)
    }

    /// Overlay head-pose keys onto `self`. Missing keys keep the current values.
    #[must_use]
    pub fn apply_object(mut self, object: &Map<String, Value>) -> Self {
        if let Some(Value::Bool(enabled)) = object.get("headPoseEnabled") {
            self.enabled = *enabled;
        }
        if let Some(origin) = object.get("headPoseOrigin").and_then(Value::as_object) {
            self.origin = Pose {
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
            self.origin_set = true;
        }
        if let Some(Value::Bool(origin_set)) = object.get("headPoseOriginSet") {
            self.origin_set = *origin_set;
        }
        if let Some(list) = object.get("headPoseMaps").and_then(Value::as_array) {
            self.maps.clear();
            for value in list.iter().take(MAX_MAPS) {
                let Some(map) = parse_map(value) else {
                    continue;
                };
                self.maps.push(map);
            }
        }
        self
    }

    /// Snapshot every axis as the Recenter origin.
    pub fn recenter(&mut self, pose: &Pose) {
        self.origin = Pose {
            yaw: pose.yaw,
            pitch: pose.pitch,
            roll: pose.roll,
            x: pose.x,
            y: pose.y,
            z: pose.z,
            yaw_valid: true,
            pitch_valid: true,
            roll_valid: true,
            position_valid: true,
        };
        self.origin_set = true;
    }

    pub fn clear_origin(&mut self) {
        self.origin = Pose::default();
        self.origin_set = false;
    }

    /// Write the head-pose keys into `object`, keeping unknown map fields.
    pub fn write_into(&self, object: &mut Map<String, Value>) {
        object.insert("headPoseEnabled".to_owned(), Value::Bool(self.enabled));
        object.insert("headPoseOriginSet".to_owned(), Value::Bool(self.origin_set));
        if self.origin_set {
            let mut origin = Map::new();
            origin.insert("yaw".to_owned(), json_number(self.origin.yaw));
            origin.insert("pitch".to_owned(), json_number(self.origin.pitch));
            origin.insert("roll".to_owned(), json_number(self.origin.roll));
            origin.insert("x".to_owned(), json_number(self.origin.x));
            origin.insert("y".to_owned(), json_number(self.origin.y));
            origin.insert("z".to_owned(), json_number(self.origin.z));
            object.insert("headPoseOrigin".to_owned(), Value::Object(origin));
        } else {
            object.remove("headPoseOrigin");
        }
        let existing = object
            .get("headPoseMaps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let maps = self
            .maps
            .iter()
            .take(MAX_MAPS)
            .map(|map| write_map(map, &existing))
            .collect();
        object.insert("headPoseMaps".to_owned(), Value::Array(maps));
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
    paused: bool,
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
        state.clear_motion();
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
        let Some(dest) = dest_from(&map.dest) else {
            continue;
        };
        let source = axis_from(&map.source).unwrap_or(Axis::Yaw);
        let raw = relative(pose, &config.origin, config.origin_set, source);
        let points = point_list(&map.points);
        let mapped = curve(&points, raw);
        if dest == Dest::Command {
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
            if paused {
                if beyond {
                    armed = true;
                }
            } else if beyond && !armed && !map.command.is_empty() {
                out.commands.push(map.command.clone());
                armed = true;
            }
            set_armed(state, &map.id, armed);
            continue;
        }
        if paused {
            continue;
        }
        match dest {
            Dest::MouseX => mouse_vx += mapped,
            Dest::MouseY => mouse_vy += mapped,
            Dest::ScrollV => scroll_v += mapped,
            Dest::ScrollH => scroll_h += mapped,
            Dest::GazeX => out.gaze_x += mapped,
            Dest::GazeY => out.gaze_y += mapped,
            Dest::JoyLx => out.axes.push(("lx", joy_unit(&points, mapped))),
            Dest::JoyLy => out.axes.push(("ly", joy_unit(&points, mapped))),
            Dest::JoyRx => out.axes.push(("rx", joy_unit(&points, mapped))),
            Dest::JoyRy => out.axes.push(("ry", joy_unit(&points, mapped))),
            Dest::Command => {}
        }
    }
    if paused {
        state.clear_motion();
        return out;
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

/// True when every enabled map can be evaluated without substituting zero for a
/// missing axis. A zero stand-in would release a command latch.
#[must_use]
pub fn mapped_axes_ready(config: &HeadConfig, pose: &Pose) -> bool {
    let mut any = false;
    for map in &config.maps {
        if !map.enabled || map.id.is_empty() {
            continue;
        }
        any = true;
        let source = axis_from(&map.source).unwrap_or(Axis::Yaw);
        if !axis_valid(pose, source) {
            return false;
        }
    }
    if any {
        true
    } else {
        pose.yaw_valid || pose.pitch_valid || pose.roll_valid || pose.position_valid
    }
}

fn point_list(points: &[(f64, f64)]) -> Vec<Point> {
    points
        .iter()
        .map(|(input, output)| Point {
            input: *input,
            output: *output,
        })
        .collect()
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

fn parse_map(value: &Value) -> Option<HeadPoseMap> {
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
    dest_from(object.get("dest").and_then(Value::as_str).unwrap_or(""))?;
    let source = object
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("yaw")
        .trim()
        .to_string();
    let source = if axis_from(&source).is_some() {
        source
    } else {
        "yaw".to_string()
    };
    let dest = object
        .get("dest")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let mut points = Vec::new();
    if let Some(list) = object.get("points").and_then(Value::as_array) {
        for point in list {
            let Some(pair) = point.as_array() else {
                continue;
            };
            if pair.len() < 2 {
                continue;
            }
            points.push((
                number(Some(&pair[0])).clamp(-1000.0, 1000.0),
                number(Some(&pair[1])).clamp(-10000.0, 10000.0),
            ));
        }
    }
    points.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if points.len() < 2 {
        points = default_points();
    }
    if points.len() > MAX_POINTS {
        points.truncate(MAX_POINTS);
    }
    let mut command_at = object
        .get("commandAt")
        .map(number_value)
        .unwrap_or(15.0)
        .clamp(-180.0, 180.0);
    if command_at.abs() < 0.5 {
        command_at = 15.0;
    }
    let mut extra = object.clone();
    for key in [
        "id",
        "enabled",
        "source",
        "dest",
        "points",
        "command",
        "commandAt",
        "hysteresis",
    ] {
        extra.remove(key);
    }
    Some(HeadPoseMap {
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
        extra,
    })
}

fn write_map(map: &HeadPoseMap, existing: &[Value]) -> Value {
    let mut object = existing
        .iter()
        .find(|value| {
            value
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| id.trim() == map.id)
        })
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(|| map.extra.clone());
    for (key, value) in &map.extra {
        object.entry(key.clone()).or_insert_with(|| value.clone());
    }
    object.insert("id".to_owned(), Value::String(map.id.clone()));
    object.insert("enabled".to_owned(), Value::Bool(map.enabled));
    object.insert("source".to_owned(), Value::String(map.source.clone()));
    object.insert("dest".to_owned(), Value::String(map.dest.clone()));
    object.insert("command".to_owned(), Value::String(map.command.clone()));
    object.insert("commandAt".to_owned(), json_number(map.command_at));
    object.insert("hysteresis".to_owned(), json_number(map.hysteresis));
    object.insert(
        "points".to_owned(),
        Value::Array(
            map.points
                .iter()
                .map(|(input, output)| {
                    Value::Array(vec![json_number(*input), json_number(*output)])
                })
                .collect(),
        ),
    );
    Value::Object(object)
}

/// Factory curve: (−25,−600), (−5,0), (5,0), (25,600).
#[must_use]
pub fn default_head_pose_points() -> Vec<(f64, f64)> {
    vec![(-25.0, -600.0), (-5.0, 0.0), (5.0, 0.0), (25.0, 600.0)]
}

fn default_points() -> Vec<(f64, f64)> {
    default_head_pose_points()
}

pub use crate::head_pose_edit::{
    axis_label, clamp_head_pose_command_at, clamp_head_pose_points, curve_bounds, curve_caption,
    curve_plot_rect, curve_value_at, curve_view, decode_cmd, dest_chip_icon, dest_chip_label,
    dest_summary, dest_unit, encode_cmd, format_axis_value, parse_curve_caption,
    point_index_for_input, source_unit, step_head_pose_command_at, unique_head_map_id, CurveView,
    CURVE_PLOT_INSET,
};

/// Axis value relative to the Recenter origin.
#[must_use]
pub fn relative_axis(pose: &Pose, origin: &Pose, origin_set: bool, source: &str) -> f64 {
    let axis = axis_from(source).unwrap_or(Axis::Yaw);
    relative(pose, origin, origin_set, axis)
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

fn json_number(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::from(0))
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
        let out = eval_maps(&config, &pose, 1000, false, &mut state);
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
            false,
            &mut state,
        );
        assert_eq!(out.mouse_dx, 0);
    }

    #[test]
    fn a_patch_keeps_curve_points_and_unknown_map_fields() {
        let mut config = HeadConfig::from_json(
            r#"{"headPoseEnabled":true,"headPoseOriginSet":true,"headPoseOrigin":{"yaw":1,"pitch":2,"roll":3,"x":4,"y":5,"z":6},"headPoseMaps":[{"id":"yaw","source":"yaw","dest":"mouseX","note":"keep","points":[[-25,-600],[-5,0],[5,0],[25,600]]}]}"#,
        );
        config.maps[0].enabled = false;
        config.maps[0].set_speed(300.0);
        config.maps[0].set_deadzone(8.0);
        let mut object = serde_json::from_str::<Value>(
            r#"{"headPoseMaps":[{"id":"yaw","note":"keep","points":[[-25,-600],[-5,0],[5,0],[25,600]]}]}"#,
        )
        .unwrap()
        .as_object()
        .unwrap()
        .clone();
        config.write_into(&mut object);
        assert_eq!(object["headPoseEnabled"], true);
        assert_eq!(object["headPoseOrigin"]["yaw"], 1.0);
        assert_eq!(object["headPoseMaps"][0]["note"], "keep");
        assert_eq!(object["headPoseMaps"][0]["enabled"], false);
        assert_eq!(object["headPoseMaps"][0]["points"][0][1], -300.0);
        assert_eq!(object["headPoseMaps"][0]["points"][1][0], -8.0);
        let again = HeadConfig::from_object(&object);
        assert!((again.maps[0].speed() - 300.0).abs() < 1e-9);
        assert!((again.maps[0].deadzone() - 8.0).abs() < 1e-9);
    }

    fn command_map_json() -> &'static str {
        r#"{"headPoseEnabled":true,"headPoseMaps":[{"id":"c","source":"yaw","dest":"command","command":"mouseLeftClick","commandAt":10,"hysteresis":2,"points":[[0,0],[1,1]]}]}"#
    }

    #[test]
    fn pause_zeros_mouse_and_gaze() {
        let config = HeadConfig::from_json(
            r#"{"headPoseEnabled":true,"headPoseMaps":[{"id":"m","source":"yaw","dest":"mouseX","points":[[-25,-600],[-5,0],[5,0],[25,600]]}]}"#,
        );
        let pose = Pose {
            yaw: 25.0,
            yaw_valid: true,
            ..Pose::default()
        };
        let mut state = HeadState::default();
        let out = eval_maps(&config, &pose, 50, true, &mut state);
        assert_eq!(out.mouse_dx, 0);
        assert_eq!(out.gaze_x, 0.0);
        assert_eq!(out.gaze_y, 0.0);
    }

    #[test]
    fn a_paused_command_arms_and_does_not_fire_on_unpause() {
        let config = HeadConfig::from_json(command_map_json());
        let pose = Pose {
            yaw: 12.0,
            yaw_valid: true,
            ..Pose::default()
        };
        let mut state = HeadState::default();
        let held = eval_maps(&config, &pose, 16, true, &mut state);
        assert!(held.commands.is_empty());
        assert!(state.command_armed("c"));
        let resume = eval_maps(&config, &pose, 16, false, &mut state);
        assert!(resume.commands.is_empty());
    }
}
