//! Command profiles (`resources/mappings/default.json`).
//!
//! This is the shared reader. The shipped app still loads profiles with
//! `MappingLoader` and runs them through `MappingEngine`. Head-pose curves
//! live in `head_pose`. The scratch app injects gamepad steps through ViGEm.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

/// One inject step. Each variant carries the fields `InputService` reads for that type.
/// An empty mouse `button` stays empty; the injector treats that as the left button.
#[derive(Debug, Clone, PartialEq)]
pub enum MappingOutput {
    KeyTap { key: String },
    KeyCombo { keys: Vec<String> },
    Text { value: String },
    MouseClick { button: String },
    MouseDoubleClick { button: String },
    MouseDown { button: String },
    MouseUp { button: String },
    MouseMove { dx: i32, dy: i32 },
    MouseMoveTo { dx: i32, dy: i32 },
    MouseScroll { notches: i32 },
    MouseScrollH { notches: i32 },
    GamepadButton { button: String },
    GamepadAxis { axis: String, axis_value: f64 },
}

/// `schemaVersion`, `id`, `name`, and command name → ordered steps.
#[derive(Debug, Clone, PartialEq)]
pub struct MappingProfile {
    pub schema_version: i32,
    pub id: String,
    pub name: String,
    pub commands: HashMap<String, Vec<MappingOutput>>,
}

impl MappingProfile {
    /// Steps for `command`, or an empty slice when the name is absent.
    pub fn outputs_for(&self, command: &str) -> &[MappingOutput] {
        self.commands.get(command).map(Vec::as_slice).unwrap_or(&[])
    }
}

/// Read a profile. `Cannot open mapping: {path}` when the file cannot be read.
pub fn load_mapping_file(path: &Path) -> Result<MappingProfile, String> {
    let bytes = fs::read(path).map_err(|_| format!("Cannot open mapping: {}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("JSON parse error: mapping is not UTF-8: {}", path.display()))?;
    load_mapping_json(&text)
}

/// Parse a profile. A root that is not an object uses Qt's no-error parse string.
pub fn load_mapping_json(json: &str) -> Result<MappingProfile, String> {
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("JSON parse error: {error}"))?;
    let Some(root) = value.as_object() else {
        return Err("JSON parse error: no error occurred".to_string());
    };

    let id = json_string(root.get("id"));
    if id.is_empty() {
        return Err("Mapping missing id".to_string());
    }
    let mut profile = MappingProfile {
        schema_version: json_int(root.get("schemaVersion"), 1),
        id,
        name: json_string(root.get("name")),
        commands: HashMap::new(),
    };

    if let Some(commands) = root.get("commands").and_then(Value::as_object) {
        for (name, steps) in commands {
            let Some(steps) = steps.as_array() else {
                continue;
            };
            let mut list = Vec::new();
            for step in steps {
                let Some(step) = step.as_object() else {
                    continue;
                };
                list.push(parse_output(step)?);
            }
            profile.commands.insert(name.clone(), list);
        }
    }
    Ok(profile)
}

fn parse_output(obj: &serde_json::Map<String, Value>) -> Result<MappingOutput, String> {
    let type_text = json_string(obj.get("type"));
    match type_text.as_str() {
        "keyTap" => {
            let key = json_string(obj.get("key"));
            if key.is_empty() {
                return Err("keyTap requires key".to_string());
            }
            Ok(MappingOutput::KeyTap { key })
        }
        "keyCombo" => {
            let keys = match obj.get("keys").and_then(Value::as_array) {
                Some(keys) => keys.iter().map(|key| json_string(Some(key))).collect(),
                None => Vec::new(),
            };
            if keys.is_empty() {
                return Err("keyCombo requires keys[]".to_string());
            }
            Ok(MappingOutput::KeyCombo { keys })
        }
        "text" => {
            let value = json_string(obj.get("value"));
            if value.is_empty() {
                return Err("text requires value".to_string());
            }
            Ok(MappingOutput::Text { value })
        }
        "mouseClick" => Ok(MappingOutput::MouseClick {
            button: json_string(obj.get("button")),
        }),
        "mouseDoubleClick" => Ok(MappingOutput::MouseDoubleClick {
            button: json_string(obj.get("button")),
        }),
        "mouseDown" => Ok(MappingOutput::MouseDown {
            button: json_string(obj.get("button")),
        }),
        "mouseUp" => Ok(MappingOutput::MouseUp {
            button: json_string(obj.get("button")),
        }),
        "mouseMove" => Ok(MappingOutput::MouseMove {
            dx: json_int(obj.get("dx"), 0),
            dy: json_int(obj.get("dy"), 0),
        }),
        "mouseMoveTo" => Ok(MappingOutput::MouseMoveTo {
            dx: json_int(obj.get("dx"), 0),
            dy: json_int(obj.get("dy"), 0),
        }),
        "mouseScroll" => Ok(MappingOutput::MouseScroll {
            notches: json_int(obj.get("notches"), 0),
        }),
        "mouseScrollH" => Ok(MappingOutput::MouseScrollH {
            notches: json_int(obj.get("notches"), 0),
        }),
        "gamepadButton" => Ok(MappingOutput::GamepadButton {
            button: json_string(obj.get("button")),
        }),
        "gamepadAxis" => Ok(MappingOutput::GamepadAxis {
            axis: json_string(obj.get("axis")),
            axis_value: json_float(obj.get("axisValue"), json_float(obj.get("value"), 0.0)),
        }),
        _ => Err(format!("Unknown output type: {type_text}")),
    }
}

/// `QJsonValue::toString`: only a JSON string, otherwise empty.
fn json_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

/// `QJsonValue::toInt`: a finite number inside `i32`, truncated toward zero.
fn json_int(value: Option<&Value>, default: i32) -> i32 {
    let Some(Value::Number(number)) = value else {
        return default;
    };
    let Some(parsed) = number.as_f64() else {
        return default;
    };
    if !parsed.is_finite() || parsed < i32::MIN as f64 || parsed > i32::MAX as f64 {
        return default;
    }
    parsed as i32
}

/// `QJsonValue::toDouble`: a JSON number, otherwise `default`.
fn json_float(value: Option<&Value>, default: f64) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(default),
        _ => default,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::*;
    use crate::page::{load_page_file, ActionType, PageGrid};

    fn repo_path(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)
    }

    fn load_default() -> MappingProfile {
        load_mapping_file(&repo_path("../resources/mappings/default.json")).unwrap()
    }

    #[test]
    fn default_profile_matches_the_shipped_commands() {
        let profile = load_default();
        assert_eq!(profile.schema_version, 1);
        assert_eq!(profile.id, "default");
        assert_eq!(profile.name, "Default Windows");
        assert!(profile.outputs_for("missing").is_empty());

        assert_eq!(
            profile.outputs_for("backspace"),
            [MappingOutput::KeyTap {
                key: "Backspace".to_string(),
            }]
        );
        assert_eq!(
            profile.outputs_for("clearPhrase"),
            [
                MappingOutput::KeyCombo {
                    keys: vec!["Control".to_string(), "A".to_string()],
                },
                MappingOutput::KeyTap {
                    key: "Backspace".to_string(),
                },
            ]
        );
        assert_eq!(
            profile.outputs_for("speakPhrase"),
            [MappingOutput::KeyCombo {
                keys: vec!["Control".to_string(), "Enter".to_string()],
            }]
        );
        assert_eq!(
            profile.outputs_for("gamepad.a"),
            [MappingOutput::GamepadButton {
                button: "a".to_string(),
            }]
        );
        assert_eq!(
            profile.outputs_for("gamepad.lt"),
            [MappingOutput::GamepadAxis {
                axis: "lt".to_string(),
                axis_value: 1.0,
            }]
        );

        let diagonal = profile.outputs_for("gamepad.ls.ne");
        assert_eq!(diagonal.len(), 2);
        assert!(matches!(
            &diagonal[0],
            MappingOutput::GamepadAxis { axis, axis_value }
                if axis == "lx" && (*axis_value - 0.707).abs() < 1e-9
        ));
        assert!(matches!(
            &diagonal[1],
            MappingOutput::GamepadAxis { axis, axis_value }
                if axis == "ly" && (*axis_value - 0.707).abs() < 1e-9
        ));

        let center = profile.outputs_for("gamepad.analog.center");
        assert_eq!(center.len(), 6);
        assert!(center.iter().all(|step| matches!(
            step,
            MappingOutput::GamepadAxis { axis_value, .. } if *axis_value == 0.0
        )));
    }

    #[test]
    fn gamepad_board_commands_are_in_the_default_profile() {
        let page = load_page_file(&repo_path("../resources/layouts/example_gamepad.xml")).unwrap();
        let mut names = BTreeSet::new();
        gamepad_commands(&page.grids, &mut names);
        assert!(names.len() >= 20);
        let profile = load_default();
        for name in names {
            assert!(
                profile.commands.contains_key(&name),
                "{name} missing from default.json"
            );
        }
    }

    fn gamepad_commands(grids: &[PageGrid], names: &mut BTreeSet<String>) {
        for grid in grids {
            for cell in &grid.cells {
                for action in &cell.leaf.actions {
                    if action.ty == ActionType::Command && action.command.starts_with("gamepad.") {
                        names.insert(action.command.clone());
                    }
                }
            }
            gamepad_commands(&grid.sub_grids, names);
        }
    }

    #[test]
    fn numbers_follow_qjsonvalue_and_bad_steps_fail() {
        let moved = load_mapping_json(
            r#"{"id":"p","commands":{"m":[{"type":"mouseMove","dx":1.9,"dy":-2.2}]}}"#,
        )
        .unwrap();
        assert_eq!(moved.schema_version, 1);
        assert_eq!(
            moved.outputs_for("m"),
            [MappingOutput::MouseMove { dx: 1, dy: -2 }]
        );
        let click =
            load_mapping_json(r#"{"id":"p","commands":{"c":[{"type":"mouseClick"}]}}"#).unwrap();
        assert_eq!(
            click.outputs_for("c"),
            [MappingOutput::MouseClick {
                button: String::new(),
            }]
        );

        let axis = load_mapping_json(
            r#"{"schemaVersion":"2","id":"p","commands":{"a":[
                {"type":"gamepadAxis","axis":"lx","value":0.25},
                {"type":"gamepadAxis","axis":"ly","value":0.2,"axisValue":0.9}
            ]}}"#,
        )
        .unwrap();
        assert_eq!(axis.schema_version, 1);
        assert_eq!(
            axis.outputs_for("a"),
            [
                MappingOutput::GamepadAxis {
                    axis: "lx".to_string(),
                    axis_value: 0.25,
                },
                MappingOutput::GamepadAxis {
                    axis: "ly".to_string(),
                    axis_value: 0.9,
                },
            ]
        );

        let mixed = load_mapping_json(
            r#"{"id":"p","commands":{"k":[1,{"type":"keyCombo","keys":[1,"A"]}],"skip":"nope"}}"#,
        )
        .unwrap();
        assert!(!mixed.commands.contains_key("skip"));
        assert_eq!(
            mixed.outputs_for("k"),
            [MappingOutput::KeyCombo {
                keys: vec![String::new(), "A".to_string()],
            }]
        );

        assert_eq!(
            load_mapping_json(r#"{"name":"x"}"#).unwrap_err(),
            "Mapping missing id"
        );
        assert_eq!(
            load_mapping_json(r#"{"id":1}"#).unwrap_err(),
            "Mapping missing id"
        );
        assert_eq!(
            load_mapping_json("[]").unwrap_err(),
            "JSON parse error: no error occurred"
        );
        assert!(load_mapping_json("{")
            .unwrap_err()
            .starts_with("JSON parse error:"));
        assert_eq!(
            load_mapping_json(r#"{"id":"p","commands":{"k":[{"type":"KeyTap","key":"A"}]}}"#)
                .unwrap_err(),
            "Unknown output type: KeyTap"
        );
        assert_eq!(
            load_mapping_json(r#"{"id":"p","commands":{"k":[{"type":"keyTap"}]}}"#).unwrap_err(),
            "keyTap requires key"
        );
        assert_eq!(
            load_mapping_json(r#"{"id":"p","commands":{"k":[{"type":"keyCombo","keys":[]}]}}"#)
                .unwrap_err(),
            "keyCombo requires keys[]"
        );
        assert_eq!(
            load_mapping_json(r#"{"id":"p","commands":{"k":[{"type":"text","value":1}]}}"#)
                .unwrap_err(),
            "text requires value"
        );
        let missing = repo_path("../resources/mappings/no-such-profile.json");
        assert_eq!(
            load_mapping_file(&missing).unwrap_err(),
            format!("Cannot open mapping: {}", missing.display())
        );
    }
}
