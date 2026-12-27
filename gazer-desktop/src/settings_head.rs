//! Head-pose chart and map editor active-state lighting.

use serde_json::Value;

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
        let want = gazer_core::decode_cmd(raw);
        return Some(
            edit_field(doc, "dest").eq_ignore_ascii_case("command")
                && edit_field(doc, "command") == want,
        );
    }
    if let Some(source) = key.strip_prefix("headPose.map.source.") {
        return Some(edit_field(doc, "source").eq_ignore_ascii_case(source));
    }
    if let Some(dest) = key.strip_prefix("headPose.map.dest.") {
        return Some(edit_field(doc, "dest").eq_ignore_ascii_case(dest));
    }
    if key == "headPose.map.enabled" {
        return Some(edit_enabled(doc));
    }
    if key == "command" {
        return Some(edit_field(doc, "dest").eq_ignore_ascii_case("command"));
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

fn find_map<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)?
        .iter()
        .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
}

fn json_str<'a>(doc: &'a Value, key: &str) -> &'a str {
    doc.get(key).and_then(Value::as_str).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::lit;
    use serde_json::json;

    #[test]
    fn dest_command_lighting_decodes_percent_encoding() {
        let doc = json!({
            "headPoseEditId": "yaw1",
            "headPoseMaps": [{
                "id": "yaw1",
                "dest": "command",
                "command": "mouse left"
            }]
        });
        assert_eq!(lit(&doc, "headPose.map.command.mouse%20left"), Some(true));
        assert_eq!(lit(&doc, "headPose.map.command.compose.speak"), Some(false));
    }
}
