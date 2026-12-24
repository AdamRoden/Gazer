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
