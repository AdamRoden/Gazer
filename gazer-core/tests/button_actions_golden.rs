//! Board-button fixtures. Desktop and web call the same JSON functions.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use gazer_core::{normalize_button_json, plan_button_json};
use serde_json::Value;

#[test]
fn button_actions_golden() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared-tests/button-actions.json");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    let doc: Value = serde_json::from_str(&text).expect("button-actions.json");
    let cases = doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("cases array");
    assert_eq!(cases.len(), 54, "button-actions.json case count");
    let mut seen = BTreeSet::new();
    for case in cases {
        let id = case.get("id").and_then(Value::as_str).unwrap_or("");
        assert!(!id.is_empty(), "missing id");
        assert!(seen.insert(id.to_owned()), "duplicate id {id}");
        let op = case.get("op").and_then(Value::as_str).unwrap_or("");
        let input = case.get("input").cloned().unwrap_or(Value::Null);
        let raw = case_raw(&input);
        let actual_text = match op {
            "normalizeButton" => normalize_button_json(&raw),
            "planButton" => plan_button_json(&raw),
            other => panic!("{id}: unknown op {other}"),
        };
        let actual: Value = serde_json::from_str(&actual_text).expect(id);
        let expect = case.get("expect").cloned().unwrap_or(Value::Null);
        assert_eq!(actual, expect, "{id}");
        if op == "normalizeButton" && actual.get("action").is_some() {
            let again: Value = serde_json::from_str(&normalize_button_json(&actual.to_string()))
                .expect(id);
            assert_eq!(again, actual, "{id} normalize twice");
        }
    }
}

/// `{"raw":"..."}` is the exact string. Any other object is the button JSON.
fn case_raw(input: &Value) -> String {
    if let Some(obj) = input.as_object() {
        if obj.len() == 1 {
            if let Some(raw) = obj.get("raw").and_then(Value::as_str) {
                return raw.to_owned();
            }
        }
    }
    input.to_string()
}
