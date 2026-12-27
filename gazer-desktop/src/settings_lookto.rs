//! Look-to map JSON, nudges, and pie edits matching Qt `LookToMapSettings`.

use gazer_core::assist::{
    clamp_look_to_map_settings, clamp_look_to_pie, nudge_look_to_speed, LookToDest,
    LookToMapSettings, LookToPartChrome, LtsMenuAction, LtsScrollMode, LOOK_TO_PIE_MAX,
    LOOK_TO_PIE_MIN,
};
use serde_json::{json, Value};

pub fn dest_from_id(dest: &str) -> LookToDest {
    match dest {
        "mouse" | "Mouse" => LookToDest::Mouse,
        "leftStick" | "left" => LookToDest::LeftStick,
        "rightStick" | "right" => LookToDest::RightStick,
        _ => LookToDest::Scroll,
    }
}

pub fn action_from_id(id: &str) -> LtsMenuAction {
    match id {
        "resume" => LtsMenuAction::Resume,
        "faster" => LtsMenuAction::Faster,
        "slower" => LtsMenuAction::Slower,
        "reset" => LtsMenuAction::Reset,
        "quit" => LtsMenuAction::Quit,
        "cycle" => LtsMenuAction::CycleMode,
        "edit" => LtsMenuAction::Edit,
        _ => LtsMenuAction::None,
    }
}

pub fn load_map(doc: &Value, dest: LookToDest) -> LookToMapSettings {
    let key = match dest {
        LookToDest::Mouse => "mouse",
        LookToDest::LeftStick => "leftStick",
        LookToDest::RightStick => "rightStick",
        LookToDest::Scroll => "scroll",
    };
    let mut settings = LookToMapSettings::for_dest(dest);
    let Some(map) = doc.get("lookToMaps").and_then(|maps| maps.get(key)) else {
        return settings;
    };
    if let Some(hub) = json_i32(map, "hubPx").or_else(|| json_i32(map, "hubRadius")) {
        settings.hub_px = hub;
    }
    if let Some(deadzone) = json_i32(map, "deadzonePx").or_else(|| json_i32(map, "deadzone")) {
        settings.deadzone_px = deadzone;
    }
    if let Some(max) = json_i32(map, "maxPx")
        .or_else(|| json_i32(map, "rampEndPx"))
        .or_else(|| json_i32(map, "maxRadius"))
    {
        settings.max_px = max;
    }
    if let Some(outer) = json_i32(map, "outerDeadzonePx") {
        settings.outer_deadzone_px = outer;
    }
    if let Some(on) = map.get("outerDeadzoneEnabled").and_then(Value::as_bool) {
        settings.outer_deadzone_enabled = on;
    }
    if let Some(on) = map.get("hubEnabled").and_then(Value::as_bool) {
        settings.hub_enabled = on;
    }
    if let Some(speed) = json_f64(map, "maxSpeed").or_else(|| json_f64(map, "speed")) {
        settings.max_speed = speed;
    }
    if let Some(accel) = json_f64(map, "accelPerSec") {
        settings.accel_per_sec = accel;
    }
    if let Some(dwell) = json_i32(map, "centerDwellMs") {
        settings.center_dwell_ms = dwell;
    }
    if let Some(mode) = json_i32(map, "axisMode") {
        settings.axis_mode = LtsScrollMode::from_int(mode);
    }
    if let Some(buttons) = map.get("pieButtons").and_then(Value::as_array) {
        settings.pie.count = buttons.len();
        for (index, item) in buttons.iter().enumerate().take(LOOK_TO_PIE_MAX) {
            settings.pie.buttons[index] = action_from_id(item.as_str().unwrap_or(""));
        }
        clamp_look_to_pie(&mut settings.pie);
    } else if let Some(count) = map.get("pieCount").and_then(Value::as_u64) {
        settings.pie.count = count as usize;
        clamp_look_to_pie(&mut settings.pie);
    }
    let chrome = |border_key: &str, fill_key: &str| LookToPartChrome {
        border: map.get(border_key).and_then(Value::as_bool).unwrap_or(true),
        fill: map.get(fill_key).and_then(Value::as_bool).unwrap_or(true),
    };
    settings.chrome_pause = chrome("borderPause", "fillPause");
    settings.chrome_inner = chrome("borderInner", "fillInner");
    settings.chrome_max = chrome("borderMax", "fillMax");
    settings.chrome_outer = chrome("borderOuter", "fillOuter");
    clamp_look_to_map_settings(dest, &mut settings);
    settings
}

pub fn store_map(doc: &mut Value, dest: LookToDest, settings: &LookToMapSettings) {
    let key = match dest {
        LookToDest::Mouse => "mouse",
        LookToDest::LeftStick => "leftStick",
        LookToDest::RightStick => "rightStick",
        LookToDest::Scroll => "scroll",
    };
    if !doc.get("lookToMaps").is_some_and(Value::is_object) {
        doc["lookToMaps"] = json!({});
    }
    let pie: Vec<Value> = settings
        .pie
        .buttons
        .iter()
        .take(settings.pie.count)
        .map(|action| json!(action.id()))
        .collect();
    doc["lookToMaps"][key] = json!({
        "hubPx": settings.hub_px,
        "deadzonePx": settings.deadzone_px,
        "maxPx": settings.max_px,
        "outerDeadzonePx": settings.outer_deadzone_px,
        "outerDeadzoneEnabled": settings.outer_deadzone_enabled,
        "hubEnabled": settings.hub_enabled,
        "maxSpeed": settings.max_speed,
        "accelPerSec": settings.accel_per_sec,
        "centerDwellMs": settings.center_dwell_ms,
        "axisMode": settings.axis_mode as i32,
        "pieButtons": pie,
        "pieCount": settings.pie.count,
        "borderPause": settings.chrome_pause.border,
        "fillPause": settings.chrome_pause.fill,
        "borderInner": settings.chrome_inner.border,
        "fillInner": settings.chrome_inner.fill,
        "borderMax": settings.chrome_max.border,
        "fillMax": settings.chrome_max.fill,
        "borderOuter": settings.chrome_outer.border,
        "fillOuter": settings.chrome_outer.fill,
    });
}

pub fn nudge(doc: &mut Value, dest: &str, field: &str) {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    let (name, dir) = if let Some(name) = field.strip_suffix(".inc") {
        (name, 1)
    } else if let Some(name) = field.strip_suffix(".dec") {
        (name, -1)
    } else {
        return;
    };
    match name {
        "hub" => settings.hub_px += dir * 10,
        "deadzone" => settings.deadzone_px += dir * 10,
        "max" => settings.max_px += dir * 10,
        "outer" => settings.outer_deadzone_px += dir * 10,
        "speed" => settings.max_speed = nudge_look_to_speed(dest, settings.max_speed, dir),
        "accel" => settings.accel_per_sec += f64::from(dir) * 0.5,
        "centerDwell" => settings.center_dwell_ms += dir * 50,
        _ => return,
    }
    clamp_look_to_map_settings(dest, &mut settings);
    store_map(doc, dest, &settings);
}

pub fn set_field(doc: &mut Value, dest: &str, field: &str, raw: &str) -> Result<String, String> {
    let dest_id = dest_from_id(dest);
    let mut settings = load_map(doc, dest_id);
    let value = raw
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("{field} is not a number"))?;
    match field {
        "hub" => settings.hub_px = value.round() as i32,
        "deadzone" => settings.deadzone_px = value.round() as i32,
        "max" => settings.max_px = value.round() as i32,
        "outer" => settings.outer_deadzone_px = value.round() as i32,
        "centerDwell" => settings.center_dwell_ms = value.round() as i32,
        "accel" => settings.accel_per_sec = value,
        "speed" => settings.max_speed = value,
        _ => return Err("Unknown field".to_string()),
    }
    clamp_look_to_map_settings(dest_id, &mut settings);
    store_map(doc, dest_id, &settings);
    Ok(field_label(&settings, field))
}

pub fn field_seed(settings: &LookToMapSettings, field: &str) -> String {
    match field {
        "hub" => settings.hub_px.to_string(),
        "deadzone" => settings.deadzone_px.to_string(),
        "max" => settings.max_px.to_string(),
        "outer" => settings.outer_deadzone_px.to_string(),
        "centerDwell" => settings.center_dwell_ms.to_string(),
        "accel" => format!("{:.1}", settings.accel_per_sec),
        "speed" => format!("{:.2}", settings.max_speed),
        _ => String::new(),
    }
}

fn field_label(settings: &LookToMapSettings, field: &str) -> String {
    match field {
        "hub" => format!("{} px", settings.hub_px),
        "deadzone" => format!("{} px", settings.deadzone_px),
        "max" => format!("{} px", settings.max_px),
        "outer" => format!("{} px", settings.outer_deadzone_px),
        "centerDwell" => format!("{} ms", settings.center_dwell_ms),
        "accel" => format!("{:.1}", settings.accel_per_sec),
        "speed" => format!("{:.2}", settings.max_speed),
        _ => field.to_string(),
    }
}

pub fn toggle_hub(doc: &mut Value, dest: &str) {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    settings.hub_enabled = !settings.hub_enabled;
    store_map(doc, dest, &settings);
}

pub fn toggle_outer(doc: &mut Value, dest: &str) {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    settings.outer_deadzone_enabled = !settings.outer_deadzone_enabled;
    store_map(doc, dest, &settings);
}

pub fn set_mode(doc: &mut Value, dest: &str, mode: LtsScrollMode) {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    settings.axis_mode = mode;
    store_map(doc, dest, &settings);
}

pub fn toggle_part(doc: &mut Value, dest: &str, part: &str, border: bool) {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    let chrome = match part {
        "pause" => &mut settings.chrome_pause,
        "inner" => &mut settings.chrome_inner,
        "max" => &mut settings.chrome_max,
        "outer" => &mut settings.chrome_outer,
        _ => return,
    };
    if border {
        chrome.border = !chrome.border;
    } else {
        chrome.fill = !chrome.fill;
    }
    store_map(doc, dest, &settings);
}

pub fn set_pie_count(doc: &mut Value, dest: &str, count: usize) {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    settings.pie.count = count.clamp(LOOK_TO_PIE_MIN, LOOK_TO_PIE_MAX);
    clamp_look_to_pie(&mut settings.pie);
    store_map(doc, dest, &settings);
}

pub fn assign_pie_action(doc: &mut Value, dest: &str, slot: i32, action: LtsMenuAction) {
    if action == LtsMenuAction::None || slot < 0 {
        return;
    }
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    let slot = (slot as usize).min(settings.pie.count.saturating_sub(1));
    let found = settings.pie.buttons[..settings.pie.count]
        .iter()
        .position(|item| *item == action);
    if found == Some(slot) {
        return;
    }
    if let Some(found) = found {
        settings.pie.buttons.swap(slot, found);
    } else {
        settings.pie.buttons[slot] = action;
    }
    clamp_look_to_pie(&mut settings.pie);
    store_map(doc, dest, &settings);
}

pub fn move_pie_slot(doc: &mut Value, dest: &str, slot: i32, dir: i32) -> i32 {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    if settings.pie.count < 2 || slot < 0 {
        return slot;
    }
    let slot = (slot as usize).min(settings.pie.count - 1);
    let dest_slot = slot as i32 + if dir > 0 { 1 } else { -1 };
    if dest_slot < 0 || dest_slot as usize >= settings.pie.count {
        return slot as i32;
    }
    settings.pie.buttons.swap(slot, dest_slot as usize);
    clamp_look_to_pie(&mut settings.pie);
    store_map(doc, dest, &settings);
    dest_slot
}

pub fn reset_pie(doc: &mut Value, dest: &str) {
    let dest = dest_from_id(dest);
    let mut settings = load_map(doc, dest);
    settings.pie = gazer_core::assist::LookToPie::default();
    store_map(doc, dest, &settings);
}

/// Active-state lighting for the open look-to map editor.
pub fn map_lit(doc: &Value, dest_id: &str, preview: bool, key: &str) -> bool {
    let draft = load_map(doc, dest_from_id(dest_id));
    match key {
        "lookTo.map.preview" => preview,
        "lookTo.map.hub" => draft.hub_enabled,
        "lookTo.map.outerDeadzone" => draft.outer_deadzone_enabled,
        "lookTo.map.mode.vertical" => draft.axis_mode == LtsScrollMode::Vertical,
        "lookTo.map.mode.horizontal" => draft.axis_mode == LtsScrollMode::Horizontal,
        "lookTo.map.mode.both" => draft.axis_mode == LtsScrollMode::Both,
        other if other.starts_with("lookTo.map.pie.count.") => other
            .rsplit('.')
            .next()
            .and_then(|n| n.parse::<usize>().ok())
            .is_some_and(|n| draft.pie.count == n),
        other if other.starts_with("lookTo.map.pie.place.") => {
            let place = json_str(doc, "lookToPiePlace");
            place == other.trim_start_matches("lookTo.map.pie.place.")
                || (place.is_empty() && other.ends_with(".c"))
        }
        other if other.starts_with("lookTo.map.pie.slot.") => other
            .rsplit('.')
            .next()
            .and_then(|n| n.parse::<i64>().ok())
            .is_some_and(|n| json_i64(doc, "lookToPieSlot").unwrap_or(-1) == n),
        other if other.starts_with("lookTo.map.pie.action.") => {
            let want = other.trim_start_matches("lookTo.map.pie.action.");
            let slot = json_i64(doc, "lookToPieSlot").unwrap_or(-1);
            slot >= 0
                && (slot as usize) < draft.pie.count
                && draft.pie.buttons[slot as usize].id() == want
        }
        other if other.starts_with("lookTo.map.border.") => {
            part_chrome(&draft, other.trim_start_matches("lookTo.map.border.")).border
        }
        other if other.starts_with("lookTo.map.fill.") => {
            part_chrome(&draft, other.trim_start_matches("lookTo.map.fill.")).fill
        }
        _ => false,
    }
}

fn part_chrome(draft: &LookToMapSettings, part: &str) -> LookToPartChrome {
    match part {
        "pause" => draft.chrome_pause,
        "inner" => draft.chrome_inner,
        "max" => draft.chrome_max,
        "outer" => draft.chrome_outer,
        _ => LookToPartChrome {
            border: false,
            fill: false,
        },
    }
}

fn json_str<'a>(doc: &'a Value, key: &str) -> &'a str {
    doc.get(key).and_then(Value::as_str).unwrap_or("")
}

fn json_i64(doc: &Value, key: &str) -> Option<i64> {
    doc.get(key).and_then(Value::as_i64)
}

pub fn preview_caption(place: &str, selected: i32, settings: &LookToMapSettings) -> String {
    let icons = settings.pie.buttons[..settings.pie.count]
        .iter()
        .map(|action| action.icon(settings.axis_mode))
        .collect::<Vec<_>>()
        .join(",");
    let place = if place.is_empty() { "c" } else { place };
    format!("{place}|{selected}|{icons}")
}

fn json_i32(map: &Value, key: &str) -> Option<i32> {
    map.get(key)
        .and_then(Value::as_i64)
        .map(|value| value as i32)
        .or_else(|| {
            map.get(key)
                .and_then(Value::as_f64)
                .map(|value| value.round() as i32)
        })
}

fn json_f64(map: &Value, key: &str) -> Option<f64> {
    map.get(key).and_then(Value::as_f64).or_else(|| {
        map.get(key)
            .and_then(Value::as_i64)
            .map(|value| value as f64)
    })
}
