//! What a board button does when it is pressed.
//!
//! Desktop and web both call [`normalize_button_json`] and [`plan_button_json`].
//! The host still speaks, plays a clip, and runs the command. This module only
//! decides which of those happens.

use serde_json::{Map, Value};

/// Command ids a button may run. The host maps each one onto its compose command.
pub const BUTTON_COMMANDS: &[&str] = &[
    "selectAll",
    "deselect",
    "cut",
    "copy",
    "paste",
    "undo",
    "redo",
    "openVoices",
    "openStyles",
    "openTags",
    "openHistory",
    "import",
    "export",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Speak,
    PlaySound,
    Assign {
        voice_id: String,
        style: String,
        tag: String,
    },
    /// `command` empty means the id was missing or not in [`BUTTON_COMMANDS`].
    Command {
        command: String,
    },
}

/// Fill `action` from the legacy phrase and clip fields. Other fields stay.
///
/// `hasAudio` is an input hint for a data-URL clip that the caller left out of
/// the JSON. It is removed so a saved button does not keep the hint.
/// Invalid JSON returns `{"ok":false,"error":"Invalid button"}`.
pub fn normalize_button_json(raw: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return error_button();
    };
    let Value::Object(mut map) = value else {
        return error_button();
    };
    normalize_map(&mut map);
    Value::Object(map).to_string()
}

/// Press plan for a button. Legacy buttons are normalized first.
///
/// `insert` is true only for speak. `text` is what speak says. `insertText` is
/// what the insert chip writes. Assign fields and `command` are empty when unset.
pub fn plan_button_json(raw: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return Plan::invalid("Invalid button").into_value().to_string();
    };
    let Value::Object(mut map) = value else {
        return Plan::invalid("Invalid button").into_value().to_string();
    };
    normalize_map(&mut map);
    plan_map(&map).to_string()
}

fn error_button() -> String {
    "{\"ok\":false,\"error\":\"Invalid button\"}".to_owned()
}

fn normalize_map(map: &mut Map<String, Value>) {
    let action = explicit_action(map).unwrap_or_else(|| infer_action(map));
    map.insert("action".to_owned(), action_value(&action));
    map.remove("hasAudio");
}

fn explicit_action(map: &Map<String, Value>) -> Option<Action> {
    match map.get("action")? {
        Value::String(kind) => action_from_type(kind, &Map::new()),
        Value::Object(obj) => {
            action_from_type(obj.get("type").and_then(Value::as_str).unwrap_or(""), obj)
        }
        _ => None,
    }
}

fn action_from_type(kind: &str, obj: &Map<String, Value>) -> Option<Action> {
    match kind {
        "speak" => Some(Action::Speak),
        "playSound" => Some(Action::PlaySound),
        "assign" => Some(Action::Assign {
            voice_id: trimmed(obj, "voiceId"),
            style: trimmed(obj, "style"),
            tag: trimmed(obj, "tag"),
        }),
        "command" => Some(Action::Command {
            command: known_command(&trimmed(obj, "command")),
        }),
        _ => None,
    }
}

fn infer_action(map: &Map<String, Value>) -> Action {
    if has_clip(map) && trimmed(map, "utteranceText").is_empty() {
        Action::PlaySound
    } else {
        Action::Speak
    }
}

fn has_clip(map: &Map<String, Value>) -> bool {
    if !trimmed(map, "clipId").is_empty() {
        return true;
    }
    if matches!(map.get("hasAudio"), Some(Value::Bool(true))) {
        return true;
    }
    match map.get("audioData") {
        Some(Value::String(data)) => data.trim_start().starts_with("data:"),
        _ => false,
    }
}

fn known_command(command: &str) -> String {
    if BUTTON_COMMANDS.contains(&command) {
        command.to_owned()
    } else {
        String::new()
    }
}

fn action_value(action: &Action) -> Value {
    let mut obj = Map::new();
    match action {
        Action::Speak => {
            obj.insert("type".to_owned(), Value::String("speak".to_owned()));
        }
        Action::PlaySound => {
            obj.insert("type".to_owned(), Value::String("playSound".to_owned()));
        }
        Action::Assign {
            voice_id,
            style,
            tag,
        } => {
            obj.insert("type".to_owned(), Value::String("assign".to_owned()));
            push_some(&mut obj, "voiceId", voice_id);
            push_some(&mut obj, "style", style);
            push_some(&mut obj, "tag", tag);
        }
        Action::Command { command } => {
            obj.insert("type".to_owned(), Value::String("command".to_owned()));
            push_some(&mut obj, "command", command);
        }
    }
    Value::Object(obj)
}

fn push_some(obj: &mut Map<String, Value>, key: &str, value: &str) {
    if !value.is_empty() {
        obj.insert(key.to_owned(), Value::String(value.to_owned()));
    }
}

fn plan_map(map: &Map<String, Value>) -> Value {
    let action = explicit_action(map).unwrap_or(Action::Speak);
    match action {
        Action::Speak => {
            let text = speak_text(map);
            Plan {
                text: &text,
                insert: true,
                insert_text: &text,
                ..Plan::ok("speak")
            }
            .into_value()
        }
        Action::PlaySound => Plan::ok("playSound").into_value(),
        Action::Assign {
            voice_id,
            style,
            tag,
        } => Plan {
            voice_id: &voice_id,
            style: &style,
            tag: &tag,
            ..Plan::ok("assign")
        }
        .into_value(),
        Action::Command { command } => {
            if command.is_empty() {
                Plan::reject("Unknown command", "command").into_value()
            } else {
                Plan {
                    command: &command,
                    ..Plan::ok("command")
                }
                .into_value()
            }
        }
    }
}

/// Utterance, then source, then the label.
fn speak_text(map: &Map<String, Value>) -> String {
    for key in ["utteranceText", "sourceText", "label"] {
        let text = trimmed(map, key);
        if !text.is_empty() {
            return text;
        }
    }
    String::new()
}

fn trimmed(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(Value::String(text)) => text.trim().to_owned(),
        _ => String::new(),
    }
}

/// Press plan written as JSON. Empty strings stay empty in the object.
struct Plan<'a> {
    ok: bool,
    error: &'a str,
    kind: &'a str,
    text: &'a str,
    insert: bool,
    insert_text: &'a str,
    voice_id: &'a str,
    style: &'a str,
    tag: &'a str,
    command: &'a str,
}

impl<'a> Plan<'a> {
    fn invalid(error: &'a str) -> Self {
        Self::reject(error, "")
    }

    fn reject(error: &'a str, kind: &'a str) -> Self {
        Self {
            ok: false,
            error,
            kind,
            text: "",
            insert: false,
            insert_text: "",
            voice_id: "",
            style: "",
            tag: "",
            command: "",
        }
    }

    fn ok(kind: &'a str) -> Self {
        Self {
            ok: true,
            error: "",
            kind,
            text: "",
            insert: false,
            insert_text: "",
            voice_id: "",
            style: "",
            tag: "",
            command: "",
        }
    }

    fn into_value(self) -> Value {
        let mut obj = Map::new();
        obj.insert("ok".to_owned(), Value::Bool(self.ok));
        if !self.error.is_empty() {
            obj.insert("error".to_owned(), Value::String(self.error.to_owned()));
        }
        obj.insert("type".to_owned(), Value::String(self.kind.to_owned()));
        obj.insert("text".to_owned(), Value::String(self.text.to_owned()));
        obj.insert("insert".to_owned(), Value::Bool(self.insert));
        obj.insert(
            "insertText".to_owned(),
            Value::String(self.insert_text.to_owned()),
        );
        obj.insert(
            "voiceId".to_owned(),
            Value::String(self.voice_id.to_owned()),
        );
        obj.insert("style".to_owned(), Value::String(self.style.to_owned()));
        obj.insert("tag".to_owned(), Value::String(self.tag.to_owned()));
        obj.insert("command".to_owned(), Value::String(self.command.to_owned()));
        Value::Object(obj)
    }
}
