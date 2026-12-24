//! JSON soundboard matching Qt `SoundboardStore`.
//!
//! `boards.json` uses `format: gazer-soundboard` version 1. A missing or empty
//! file falls back to the three starter topics.

use serde_json::{json, Map, Value};

use crate::button_action::plan_button_json;

pub const MAX_TOPICS: usize = 8;
pub const MAX_COLS: i32 = 12;
pub const MAX_ROWS: i32 = 8;

/// One phrase or command cell on a topic grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundboardButton {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub color: String,
    pub border_color: String,
    pub source_text: String,
    pub utterance_text: String,
    pub clip_id: String,
    pub action_type: String,
    pub action_voice_id: String,
    pub action_style: String,
    pub action_tag: String,
    pub action_command: String,
    pub col: i32,
    pub row: i32,
    pub col_span: i32,
    pub row_span: i32,
}

impl Default for SoundboardButton {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            icon: String::new(),
            color: String::new(),
            border_color: String::new(),
            source_text: String::new(),
            utterance_text: String::new(),
            clip_id: String::new(),
            action_type: String::new(),
            action_voice_id: String::new(),
            action_style: String::new(),
            action_tag: String::new(),
            action_command: String::new(),
            col: 0,
            row: 0,
            col_span: 1,
            row_span: 1,
        }
    }
}

/// One sidebar topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundboardTopic {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub border_color: String,
    pub grid_cols: i32,
    pub grid_rows: i32,
    pub buttons: Vec<SoundboardButton>,
}

impl Default for SoundboardTopic {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            icon: String::new(),
            color: String::new(),
            border_color: String::new(),
            grid_cols: 4,
            grid_rows: 3,
            buttons: Vec::new(),
        }
    }
}

/// Loaded board. `active_topic_id` is always a live topic when topics exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Soundboard {
    pub active_topic_id: String,
    pub topics: Vec<SoundboardTopic>,
}

impl Default for Soundboard {
    fn default() -> Self {
        Self::starters()
    }
}

/// Press plan for one button, matching `planButton`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonPlan {
    pub ok: bool,
    pub kind: String,
    pub text: String,
    pub insert: bool,
    pub insert_text: String,
    pub command: String,
    pub voice_id: String,
    pub style: String,
    pub tag: String,
}

impl Soundboard {
    #[must_use]
    pub fn starters() -> Self {
        let topics = starter_topics();
        let active = topics
            .first()
            .map(|topic| topic.id.clone())
            .unwrap_or_default();
        Self {
            active_topic_id: active,
            topics,
        }
    }

    /// Parse `boards.json`. Invalid or empty documents become starters.
    #[must_use]
    pub fn from_json(raw: &str) -> Self {
        let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
            return Self::starters();
        };
        if root.get("format").and_then(Value::as_str) != Some("gazer-soundboard")
            || root.get("version").and_then(Value::as_i64) != Some(1)
        {
            return Self::starters();
        }
        let mut topics = Vec::new();
        if let Some(Value::Array(rows)) = root.get("topics") {
            for row in rows {
                if let Some(topic) = topic_from_value(row) {
                    topics.push(topic);
                }
            }
        }
        if topics.is_empty() {
            return Self::starters();
        }
        let mut active = root
            .get("activeTopicId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !topics.iter().any(|topic| topic.id == active) {
            active = topics[0].id.clone();
        }
        Self {
            active_topic_id: active,
            topics,
        }
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        let topics: Vec<Value> = self.topics.iter().map(topic_to_value).collect();
        json!({
            "format": "gazer-soundboard",
            "version": 1,
            "activeTopicId": self.active_topic_id,
            "topics": topics,
        })
        .to_string()
    }

    #[must_use]
    pub fn active_topic(&self) -> Option<&SoundboardTopic> {
        self.topics
            .iter()
            .find(|topic| topic.id == self.active_topic_id)
            .or_else(|| self.topics.first())
    }

    pub fn set_active_topic(&mut self, id: &str) -> bool {
        if self.topics.iter().any(|topic| topic.id == id) {
            self.active_topic_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn new_topic(&mut self) -> Result<String, String> {
        if self.topics.len() >= MAX_TOPICS {
            return Err("Topic row is full".to_string());
        }
        let id = make_id("topic");
        self.topics.push(SoundboardTopic {
            id: id.clone(),
            name: "New topic".to_string(),
            icon: "chat".to_string(),
            color: "#8AB4F8".to_string(),
            grid_cols: 4,
            grid_rows: 3,
            ..SoundboardTopic::default()
        });
        self.active_topic_id = id.clone();
        Ok(id)
    }

    pub fn find_topic(&self, id: &str) -> Option<&SoundboardTopic> {
        self.topics.iter().find(|topic| topic.id == id)
    }

    pub fn find_topic_mut(&mut self, id: &str) -> Option<&mut SoundboardTopic> {
        self.topics.iter_mut().find(|topic| topic.id == id)
    }

    pub fn find_button(&self, id: &str) -> Option<&SoundboardButton> {
        self.topics
            .iter()
            .flat_map(|topic| topic.buttons.iter())
            .find(|button| button.id == id)
    }

    pub fn find_button_mut(&mut self, id: &str) -> Option<&mut SoundboardButton> {
        self.topics
            .iter_mut()
            .flat_map(|topic| topic.buttons.iter_mut())
            .find(|button| button.id == id)
    }

    #[must_use]
    pub fn button_at(topic: &SoundboardTopic, row: i32, col: i32) -> Option<&SoundboardButton> {
        topic
            .buttons
            .iter()
            .find(|button| button.row == row && button.col == col)
    }

    pub fn rename_topic(&mut self, id: &str, name: &str) -> Result<(), String> {
        let topic = self
            .find_topic_mut(id)
            .ok_or_else(|| "Unknown topic".to_string())?;
        topic.name = name.trim().to_string();
        Ok(())
    }

    pub fn set_topic_icon(&mut self, id: &str, icon: &str) -> Result<(), String> {
        let topic = self
            .find_topic_mut(id)
            .ok_or_else(|| "Unknown topic".to_string())?;
        topic.icon = icon.trim().to_string();
        Ok(())
    }

    pub fn set_topic_color(&mut self, id: &str, color: &str) -> Result<(), String> {
        let topic = self
            .find_topic_mut(id)
            .ok_or_else(|| "Unknown topic".to_string())?;
        topic.color = color.trim().to_string();
        Ok(())
    }

    pub fn set_topic_border(&mut self, id: &str, color: &str) -> Result<(), String> {
        let topic = self
            .find_topic_mut(id)
            .ok_or_else(|| "Unknown topic".to_string())?;
        topic.border_color = color.trim().to_string();
        Ok(())
    }

    pub fn set_topic_grid_size(&mut self, id: &str, cols: i32, rows: i32) -> Result<(), String> {
        let topic = self
            .find_topic_mut(id)
            .ok_or_else(|| "Unknown topic".to_string())?;
        let cols = cols.clamp(1, MAX_COLS);
        let rows = rows.clamp(1, MAX_ROWS);
        if topic
            .buttons
            .iter()
            .any(|button| button.col + button.col_span.max(1) > cols || button.row >= rows)
        {
            return Err("A phrase sits outside that grid".to_string());
        }
        topic.grid_cols = cols;
        topic.grid_rows = rows;
        Ok(())
    }

    pub fn remove_topic(&mut self, id: &str) -> Result<(), String> {
        if self.topics.len() <= 1 {
            return Err("Keep at least one topic".to_string());
        }
        let Some(index) = self.topics.iter().position(|topic| topic.id == id) else {
            return Err("Unknown topic".to_string());
        };
        self.topics.remove(index);
        if self.active_topic_id == id {
            self.active_topic_id = self.topics[0].id.clone();
        }
        Ok(())
    }

    pub fn assign_cell(
        &mut self,
        row: i32,
        col: i32,
        seed: SoundboardButton,
    ) -> Result<String, String> {
        let topic_id = self.active_topic_id.clone();
        let topic = self
            .find_topic_mut(&topic_id)
            .ok_or_else(|| "Unknown topic".to_string())?;
        if row < 0 || col < 0 || col >= topic.grid_cols {
            return Err("Unknown cell".to_string());
        }
        if row >= topic.grid_rows {
            if topic.grid_rows >= MAX_ROWS {
                return Err("Board is full".to_string());
            }
            topic.grid_rows = row + 1;
        }
        if let Some(existing) = topic
            .buttons
            .iter_mut()
            .find(|button| button.row == row && button.col == col)
        {
            let id = existing.id.clone();
            *existing = seed;
            existing.id = id.clone();
            existing.row = row;
            existing.col = col;
            return Ok(id);
        }
        let mut button = seed;
        if button.id.is_empty() {
            button.id = make_id("btn");
        }
        button.row = row;
        button.col = col;
        let id = button.id.clone();
        topic.buttons.push(button);
        Ok(id)
    }

    /// First empty cell on the active topic, growing one row when the grid is full.
    #[must_use]
    pub fn first_empty_cell(&self) -> Option<(i32, i32)> {
        let topic = self.active_topic()?;
        let cols = topic.grid_cols.max(1);
        for row in 0..topic.grid_rows.max(1) {
            for col in 0..cols {
                if Self::button_at(topic, row, col).is_none() {
                    return Some((row, col));
                }
            }
        }
        if topic.grid_rows < MAX_ROWS {
            Some((topic.grid_rows.max(0), 0))
        } else {
            None
        }
    }

    pub fn remove_button(&mut self, id: &str) -> Result<(), String> {
        for topic in &mut self.topics {
            if let Some(index) = topic.buttons.iter().position(|button| button.id == id) {
                topic.buttons.remove(index);
                return Ok(());
            }
        }
        Err("Unknown button".to_string())
    }

    pub fn set_button_label(&mut self, id: &str, label: &str) -> Result<(), String> {
        let button = self
            .find_button_mut(id)
            .ok_or_else(|| "Unknown button".to_string())?;
        button.label = label.trim().to_string();
        Ok(())
    }

    pub fn set_button_utterance(&mut self, id: &str, text: &str) -> Result<(), String> {
        let button = self
            .find_button_mut(id)
            .ok_or_else(|| "Unknown button".to_string())?;
        button.utterance_text = text.trim().to_string();
        if button.source_text.is_empty() {
            button.source_text = button.utterance_text.clone();
        }
        Ok(())
    }

    pub fn set_button_icon(&mut self, id: &str, icon: &str) -> Result<(), String> {
        let button = self
            .find_button_mut(id)
            .ok_or_else(|| "Unknown button".to_string())?;
        button.icon = icon.trim().to_string();
        Ok(())
    }

    pub fn set_button_color(&mut self, id: &str, color: &str) -> Result<(), String> {
        let button = self
            .find_button_mut(id)
            .ok_or_else(|| "Unknown button".to_string())?;
        button.color = color.trim().to_string();
        Ok(())
    }

    pub fn set_button_border(&mut self, id: &str, color: &str) -> Result<(), String> {
        let button = self
            .find_button_mut(id)
            .ok_or_else(|| "Unknown button".to_string())?;
        button.border_color = color.trim().to_string();
        Ok(())
    }
}

/// Plan a stored button the way Qt `planButton` does.
#[must_use]
pub fn plan_button(button: &SoundboardButton) -> ButtonPlan {
    let raw = button_to_value(button).to_string();
    let Ok(Value::Object(plan)) = serde_json::from_str::<Value>(&plan_button_json(&raw)) else {
        return ButtonPlan {
            ok: false,
            kind: String::new(),
            text: String::new(),
            insert: false,
            insert_text: String::new(),
            command: String::new(),
            voice_id: String::new(),
            style: String::new(),
            tag: String::new(),
        };
    };
    ButtonPlan {
        ok: plan.get("ok").and_then(Value::as_bool).unwrap_or(false),
        kind: plan
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        text: plan
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        insert: plan.get("insert").and_then(Value::as_bool).unwrap_or(false),
        insert_text: plan
            .get("insertText")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        command: plan
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        voice_id: plan
            .get("voiceId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        style: plan
            .get("style")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        tag: plan
            .get("tag")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

/// Phrase a starter cell speaks. `cell_id` is `sb_row_col` or a button id.
#[must_use]
pub fn starter_phrase(topic_id: &str, cell_id: &str) -> Option<String> {
    let board = Soundboard::starters();
    let topic = board
        .topics
        .iter()
        .find(|topic| topic.id == topic_id)
        .unwrap_or(&board.topics[0]);
    if let Some(button) = topic.buttons.iter().find(|button| button.id == cell_id) {
        return Some(speak_text(button));
    }
    let rest = cell_id.strip_prefix("sb_")?;
    let mut parts = rest.split('_');
    let row: i32 = parts.next()?.parse().ok()?;
    let col: i32 = parts.next()?.parse().ok()?;
    Soundboard::button_at(topic, row, col).map(speak_text)
}

fn speak_text(button: &SoundboardButton) -> String {
    if !button.utterance_text.is_empty() {
        button.utterance_text.clone()
    } else if !button.source_text.is_empty() {
        button.source_text.clone()
    } else {
        button.label.clone()
    }
}

/// Everyday / Needs / Feelings, matching `SoundboardStore::starterTopics`.
#[must_use]
pub fn starter_topics() -> Vec<SoundboardTopic> {
    let mut everyday = topic(
        "starter-everyday",
        "Everyday",
        "chat",
        "#8AB4F8",
        &[
            ("e1", "Hello"),
            ("e2", "Yes"),
            ("e3", "No"),
            ("e4", "Please"),
            ("e5", "Thank you"),
            ("e6", "I need help"),
        ],
    );
    let mut needs = topic(
        "starter-needs",
        "Needs",
        "ideas",
        "#81C995",
        &[
            ("n1", "Water"),
            ("n2", "Bathroom"),
            ("n3", "Hungry"),
            ("n4", "Pain"),
            ("n5", "Tired"),
            ("n6", "Break"),
        ],
    );
    let mut feelings = topic(
        "starter-feelings",
        "Feelings",
        "palette",
        "#FDD663",
        &[
            ("f1", "Happy"),
            ("f2", "Sad"),
            ("f3", "Okay"),
            ("f4", "Frustrated"),
            ("f5", "Love you"),
            ("f6", "Wait"),
        ],
    );
    for topic in [&mut everyday, &mut needs, &mut feelings] {
        repack_sequential(topic);
    }
    vec![everyday, needs, feelings]
}

fn topic(
    id: &str,
    name: &str,
    icon: &str,
    color: &str,
    phrases: &[(&str, &str)],
) -> SoundboardTopic {
    SoundboardTopic {
        id: id.to_string(),
        name: name.to_string(),
        icon: icon.to_string(),
        color: color.to_string(),
        grid_cols: 4,
        grid_rows: 3,
        buttons: phrases
            .iter()
            .map(|(id, label)| text_button(id, label, color))
            .collect(),
        ..SoundboardTopic::default()
    }
}

fn text_button(id: &str, label: &str, color: &str) -> SoundboardButton {
    SoundboardButton {
        id: id.to_string(),
        label: label.to_string(),
        source_text: label.to_string(),
        utterance_text: label.to_string(),
        color: color.to_string(),
        action_type: "speak".to_string(),
        ..SoundboardButton::default()
    }
}

fn repack_sequential(topic: &mut SoundboardTopic) {
    let cols = topic.grid_cols.max(1);
    for (index, button) in topic.buttons.iter_mut().enumerate() {
        button.col = (index as i32) % cols;
        button.row = (index as i32) / cols;
        button.col_span = 1;
        button.row_span = 1;
    }
    let used_rows = topic
        .buttons
        .iter()
        .map(|button| button.row + 1)
        .max()
        .unwrap_or(1);
    topic.grid_rows = topic.grid_rows.max(used_rows).clamp(1, MAX_ROWS);
}

fn topic_from_value(value: &Value) -> Option<SoundboardTopic> {
    let Value::Object(map) = value else {
        return None;
    };
    let id = read_string(map, "id").trim().to_string();
    if id.is_empty() {
        return None;
    }
    let mut topic = SoundboardTopic {
        id,
        name: read_string(map, "name"),
        icon: read_string(map, "icon"),
        color: read_string(map, "color"),
        border_color: read_string(map, "borderColor"),
        grid_cols: read_int(map, "gridCols", 4).clamp(1, MAX_COLS),
        grid_rows: read_int(map, "gridRows", 3).clamp(1, MAX_ROWS),
        buttons: Vec::new(),
    };
    if let Some(Value::Array(rows)) = map.get("buttons") {
        for row in rows {
            if let Some(button) = button_from_value(row) {
                topic.buttons.push(button);
            }
        }
    }
    Some(topic)
}

fn button_from_value(value: &Value) -> Option<SoundboardButton> {
    let Value::Object(map) = value else {
        return None;
    };
    let mut button = SoundboardButton {
        id: read_string(map, "id").trim().to_string(),
        label: read_string(map, "label"),
        icon: {
            let icon = read_string(map, "icon");
            if icon.is_empty() {
                read_string(map, "symbol")
            } else {
                icon
            }
        },
        color: read_string(map, "color"),
        border_color: read_string(map, "borderColor"),
        source_text: read_string(map, "sourceText"),
        utterance_text: read_string(map, "utteranceText"),
        clip_id: read_string(map, "clipId").trim().to_string(),
        col: read_int(map, "col", 0).max(0),
        row: read_int(map, "row", 0).max(0),
        col_span: read_int(map, "colSpan", 1).max(1),
        row_span: read_int(map, "rowSpan", 1).max(1),
        ..SoundboardButton::default()
    };
    if button.source_text.is_empty() && button.utterance_text.is_empty() {
        let text = read_string(map, "text");
        if !text.is_empty() {
            button.source_text = text.clone();
            button.utterance_text = text;
        }
    }
    if let Some(action) = map.get("action") {
        match action {
            Value::String(kind) => button.action_type = kind.clone(),
            Value::Object(obj) => {
                button.action_type = obj
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                button.action_voice_id = read_string(obj, "voiceId");
                button.action_style = read_string(obj, "style");
                button.action_tag = read_string(obj, "tag");
                button.action_command = read_string(obj, "command");
            }
            _ => {}
        }
    }
    if button.id.is_empty() {
        button.id = make_id("btn");
    }
    Some(button)
}

fn topic_to_value(topic: &SoundboardTopic) -> Value {
    json!({
        "id": topic.id,
        "name": topic.name,
        "icon": topic.icon,
        "color": topic.color,
        "borderColor": topic.border_color,
        "gridCols": topic.grid_cols,
        "gridRows": topic.grid_rows,
        "buttons": topic.buttons.iter().map(button_to_value).collect::<Vec<_>>(),
    })
}

fn button_to_value(button: &SoundboardButton) -> Value {
    let mut map = Map::new();
    map.insert("id".into(), json!(button.id));
    map.insert("label".into(), json!(button.label));
    map.insert("icon".into(), json!(button.icon));
    map.insert("color".into(), json!(button.color));
    map.insert("borderColor".into(), json!(button.border_color));
    map.insert("sourceText".into(), json!(button.source_text));
    if button.utterance_text.is_empty() {
        map.insert("utteranceText".into(), Value::Null);
    } else {
        map.insert("utteranceText".into(), json!(button.utterance_text));
    }
    map.insert("clipId".into(), json!(button.clip_id));
    if !button.action_type.is_empty() {
        let mut action = Map::new();
        action.insert("type".into(), json!(button.action_type));
        if !button.action_voice_id.is_empty() {
            action.insert("voiceId".into(), json!(button.action_voice_id));
        }
        if !button.action_style.is_empty() {
            action.insert("style".into(), json!(button.action_style));
        }
        if !button.action_tag.is_empty() {
            action.insert("tag".into(), json!(button.action_tag));
        }
        if !button.action_command.is_empty() {
            action.insert("command".into(), json!(button.action_command));
        }
        map.insert("action".into(), Value::Object(action));
    }
    map.insert("col".into(), json!(button.col));
    map.insert("row".into(), json!(button.row));
    map.insert("colSpan".into(), json!(button.col_span));
    map.insert("rowSpan".into(), json!(button.row_span));
    Value::Object(map)
}

fn read_string(map: &Map<String, Value>, key: &str) -> String {
    map.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn read_int(map: &Map<String, Value>, key: &str, fallback: i32) -> i32 {
    match map.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(i64::from(fallback)) as i32,
        Some(Value::String(text)) => text.parse().unwrap_or(fallback),
        _ => fallback,
    }
}

fn make_id(prefix: &str) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{nanos:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_json_loads_starters_with_insertable_phrases() {
        let board = Soundboard::from_json("");
        assert_eq!(board.topics.len(), 3);
        assert_eq!(board.active_topic_id, "starter-everyday");
        let hello = board.find_button("e1").unwrap();
        let plan = plan_button(hello);
        assert!(plan.insert);
        assert_eq!(plan.insert_text, "Hello");
        assert_eq!(
            starter_phrase("starter-needs", "sb_0_0").as_deref(),
            Some("Water")
        );
    }

    #[test]
    fn boards_json_round_trip_keeps_topic_color_and_cell() {
        let raw = r##"{
            "format":"gazer-soundboard",
            "version":1,
            "activeTopicId":"custom",
            "topics":[{
                "id":"custom",
                "name":"Clinic",
                "icon":"medicalServices",
                "color":"#112233",
                "gridCols":3,
                "gridRows":2,
                "buttons":[{
                    "id":"p1",
                    "label":"Nurse",
                    "color":"#445566",
                    "utteranceText":"Call the nurse",
                    "row":1,
                    "col":2
                }]
            }]
        }"##;
        let board = Soundboard::from_json(raw);
        assert_eq!(board.active_topic_id, "custom");
        let topic = board.active_topic().unwrap();
        assert_eq!(topic.name, "Clinic");
        assert_eq!(topic.icon, "medicalServices");
        let button = Soundboard::button_at(topic, 1, 2).unwrap();
        assert_eq!(button.color, "#445566");
        let again = Soundboard::from_json(&board.to_json());
        assert_eq!(
            again.find_button("p1").unwrap().utterance_text,
            "Call the nurse"
        );
        assert_eq!(board.first_empty_cell(), Some((0, 0)));
    }
}
