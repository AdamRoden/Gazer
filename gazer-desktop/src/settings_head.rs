//! Head-pose chart and map editor commands that sit on top of the JSON document.

use serde_json::{json, Value};

pub fn apply(doc: &mut Value, command: &str, point_index: &mut usize) -> Option<String> {
    let rest = command.strip_prefix("headPose.")?;
    if let Some(axis) = rest.strip_prefix("chart.axis.") {
        set_str(doc, "headPoseChartAxis", axis);
        set_str(doc, "headPoseChartMap", "");
        return Some(format!("Chart {axis}"));
    }
    if let Some(id) = rest.strip_prefix("chart.map.") {
        if let Some(source) = find_map(doc, id).and_then(|map| {
            map.get("source")
                .and_then(Value::as_str)
                .map(str::to_string)
        }) {
            set_str(doc, "headPoseChartAxis", &source);
        }
        set_str(doc, "headPoseChartMap", id);
        return Some(format!("Chart map {id}"));
    }
    if let Some(id) = rest.strip_prefix("edit.") {
        if find_map(doc, id).is_none() {
            return Some("Unknown map".to_string());
        }
        set_str(doc, "headPoseEditId", id);
        set_str(doc, "headPoseColumn", "edit");
        set_str(doc, "headPoseChartMap", id);
        if let Some(source) = find_map(doc, id).and_then(|map| {
            map.get("source")
                .and_then(Value::as_str)
                .map(str::to_string)
        }) {
            set_str(doc, "headPoseChartAxis", &source);
        }
        *point_index = 0;
        return Some(format!("Edit {id}"));
    }
    if rest == "map.point.prev" {
        let last = point_count(doc).saturating_sub(1);
        *point_index = point_index.saturating_sub(1).min(last);
        return Some("Previous point".to_string());
    }
    if rest == "map.point.next" {
        let last = point_count(doc).saturating_sub(1);
        *point_index = (*point_index + 1).min(last);
        return Some("Next point".to_string());
    }
    if rest == "cmdList.cancel" {
        let column = if json_str(doc, "headPoseEditId").is_empty() {
            "axes"
        } else {
            "outputs"
        };
        set_str(doc, "headPoseColumn", column);
        return Some("Back".to_string());
    }
    if let Some(axis) = rest.strip_prefix("map.source.") {
        let id = json_str(doc, "headPoseEditId").to_string();
        if id.is_empty() {
            return Some(command.to_string());
        }
        if let Some(map) = find_map_mut(doc, &id) {
            map["source"] = json!(axis);
        }
        set_str(doc, "headPoseChartAxis", axis);
        set_str(doc, "headPoseChartMap", &id);
        set_str(doc, "headPoseColumn", "edit");
        return Some(format!("Source {axis}"));
    }
    if rest == "map.curve.scrub" {
        return Some("Curve".to_string());
    }
    None
}

/// Active-state lighting for the head chart and the map being edited.
/// Borrows `headPoseMaps`. The head editor also lights the bare token `command`.
pub fn lit(doc: &Value, key: &str) -> Option<bool> {
    if let Some(id) = key.strip_prefix("headPose.chart.axis.") {
        return Some(chart_axis_lit(doc, id));
    }
    if let Some(id) = key.strip_prefix("headPose.chart.map.") {
        return Some(chart_map_lit(doc, id));
    }
    if let Some(raw) = key.strip_prefix("headPose.map.command.") {
        let want = percent_decode(raw);
        return Some(edit_field(doc, "dest") == "command" && edit_field(doc, "command") == want);
    }
    if let Some(source) = key.strip_prefix("headPose.map.source.") {
        return Some(edit_field(doc, "source") == source);
    }
    if let Some(dest) = key.strip_prefix("headPose.map.dest.") {
        return Some(edit_field(doc, "dest") == dest);
    }
    if key == "headPose.map.enabled" {
        return Some(edit_enabled(doc));
    }
    if key == "command" {
        return Some(edit_field(doc, "dest") == "command");
    }
    None
}

fn chart_axis_lit(doc: &Value, id: &str) -> bool {
    let current = json_str(doc, "headPoseChartAxis");
    let axis = if current.is_empty() { "yaw" } else { current };
    if axis != id {
        return false;
    }
    !maps(doc)
        .iter()
        .any(|map| map.get("source").and_then(Value::as_str) == Some(axis))
}

fn chart_map_lit(doc: &Value, id: &str) -> bool {
    let selected = json_str(doc, "headPoseChartMap");
    if !selected.is_empty() {
        return selected == id;
    }
    let current = json_str(doc, "headPoseChartAxis");
    let axis = if current.is_empty() { "yaw" } else { current };
    maps(doc).iter().any(|map| {
        map.get("source").and_then(Value::as_str) == Some(axis)
            && map.get("id").and_then(Value::as_str) == Some(id)
    })
}

fn maps(doc: &Value) -> &[Value] {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn edit_map(doc: &Value) -> Option<&Value> {
    let id = json_str(doc, "headPoseEditId");
    if id.is_empty() {
        None
    } else {
        find_map(doc, id)
    }
}

fn edit_field(doc: &Value, key: &str) -> String {
    edit_map(doc)
        .and_then(|map| map.get(key).and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
}

fn edit_enabled(doc: &Value) -> bool {
    edit_map(doc)
        .and_then(|map| map.get("enabled").and_then(Value::as_bool))
        .unwrap_or(false)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &text[index + 1..index + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn point_count(doc: &Value) -> usize {
    let id = json_str(doc, "headPoseEditId");
    find_map(doc, id)
        .and_then(|map| map.get("points").and_then(Value::as_array).map(Vec::len))
        .unwrap_or(0)
}

fn find_map<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)?
        .iter()
        .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
}

fn find_map_mut<'a>(doc: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    doc.get_mut("headPoseMaps")
        .and_then(Value::as_array_mut)?
        .iter_mut()
        .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
}

fn json_str<'a>(doc: &'a Value, key: &str) -> &'a str {
    doc.get(key).and_then(Value::as_str).unwrap_or("")
}

fn set_str(doc: &mut Value, key: &str, value: &str) {
    doc[key] = json!(value);
}
