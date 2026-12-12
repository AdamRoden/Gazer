//! Shared compose fixtures. Op semantics match `tests/SharedGoldenTest.cpp` `runCase`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use gazer_core::{plan_phrase_backspace, plan_phrase_insert, AutoTypeEdit};
use serde_json::{json, Value};

#[test]
fn text_rules_golden() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared-tests/text-rules.json");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    let doc: Value = serde_json::from_str(&text).expect("text-rules.json");
    let cases = doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("cases array");
    assert_eq!(cases.len(), 40, "text-rules.json case count");
    let mut seen = BTreeSet::new();
    for case in cases {
        let id = case.get("id").and_then(Value::as_str).unwrap_or("");
        assert!(!id.is_empty(), "missing id");
        assert!(seen.insert(id.to_owned()), "duplicate id {id}");
        let actual = run_case(case);
        let expect = case.get("expect").cloned().unwrap_or(Value::Null);
        assert_eq!(actual, expect, "{id}");
    }
}

#[test]
#[should_panic(expected = "unknown op nope")]
fn unknown_op_panics() {
    run_case(&json!({"id": "x", "op": "nope", "input": {}}));
}

fn run_case(entry: &Value) -> Value {
    let id = entry.get("id").and_then(Value::as_str).unwrap_or("");
    let op = entry.get("op").and_then(Value::as_str).unwrap_or("");
    let input = entry.get("input").unwrap_or(&Value::Null);
    match op {
        "tokenize" => {
            let tokens: Vec<Value> = gazer_core::tokenize(str_field(input, "text"))
                .into_iter()
                .map(|token| json!({"text": token.text, "start": token.start, "end": token.end}))
                .collect();
            json!({"tokens": tokens})
        }
        "padInsert" => json!({
            "text": gazer_core::pad_insert(
                str_field(input, "text"),
                i32_field(input, "start"),
                str_field(input, "insert"),
            )
        }),
        "removeWord" => {
            let edit = gazer_core::remove_word(str_field(input, "text"), i32_field(input, "index"));
            json!({"text": edit.text, "caret": edit.caret})
        }
        "deleteWordBefore" => {
            let edit =
                gazer_core::delete_word_before(str_field(input, "text"), i32_field(input, "caret"));
            json!({"text": edit.text, "caret": edit.caret})
        }
        "phraseInsert" => phrase_insert(id, input),
        "phraseBackspace" => phrase_backspace(input),
        other => panic!("unknown op {other}"),
    }
}

fn phrase_insert(id: &str, input: &Value) -> Value {
    let text = str_field(input, "text");
    let caret = i32_field(input, "caret");
    let chs = str_field(input, "ch");
    let ch = one_unit(id, chs);
    let names = proper_names(input);
    let edit = plan_phrase_insert(text, caret, ch, &|word| {
        names.iter().any(|name| name == word)
    });
    let (next, next_caret) = if edit.apply {
        apply_edit(text, &edit)
    } else {
        // Plain insert when the plan does not apply. Caret advances by the
        // character's UTF-16 length even when `QString::insert` rejects the index.
        let extra = encode(chs);
        let mut units = encode(text);
        if caret >= 0 && (caret as usize) <= units.len() {
            units.splice(caret as usize..caret as usize, extra.iter().copied());
        }
        (units_to_string(&units), caret + len_i32(&extra))
    };
    json!({"text": next, "caret": next_caret})
}

fn phrase_backspace(input: &Value) -> Value {
    let text = str_field(input, "text");
    let caret = i32_field(input, "caret");
    let names = proper_names(input);
    let edit = plan_phrase_backspace(text, caret, bool_field(input, "punctUndo"), &|word| {
        names.iter().any(|name| name == word)
    });
    let (next, next_caret) = if edit.apply {
        apply_edit(text, &edit)
    } else if caret > 0 {
        let mut units = encode(text);
        let pos = caret - 1;
        if pos >= 0 && (pos as usize) < units.len() {
            units.remove(pos as usize);
        }
        (units_to_string(&units), caret - 1)
    } else {
        (text.to_owned(), caret)
    };
    json!({"text": next, "caret": next_caret})
}

fn apply_edit(text: &str, edit: &AutoTypeEdit) -> (String, i32) {
    let units = encode(text);
    let with = encode(&edit.text);
    if edit.start < 0 || edit.end < edit.start || (edit.start as usize) > units.len() {
        return (text.to_owned(), edit.caret);
    }
    let from = edit.start as usize;
    let to = (edit.end as usize).min(units.len());
    let mut next = Vec::with_capacity(units.len());
    next.extend_from_slice(&units[..from]);
    next.extend_from_slice(&with);
    next.extend_from_slice(&units[to..]);
    (units_to_string(&next), edit.caret)
}

fn proper_names(input: &Value) -> Vec<String> {
    input
        .get("proper")
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn one_unit(id: &str, ch: &str) -> char {
    let mut units = ch.encode_utf16();
    let Some(unit) = units.next() else {
        panic!("{id}: phraseInsert ch must be one character");
    };
    if units.next().is_some() {
        panic!("{id}: phraseInsert ch must be one character");
    }
    char::from_u32(u32::from(unit))
        .unwrap_or_else(|| panic!("{id}: phraseInsert ch must be one character"))
}

fn str_field<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).unwrap_or("")
}

fn i32_field(input: &Value, key: &str) -> i32 {
    input
        .get(key)
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .try_into()
        .unwrap_or(0)
}

fn bool_field(input: &Value, key: &str) -> bool {
    input.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn encode(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn units_to_string(units: &[u16]) -> String {
    String::from_utf16(units).unwrap_or_else(|_| String::from_utf16_lossy(units))
}

fn len_i32(units: &[u16]) -> i32 {
    i32::try_from(units.len()).unwrap_or(i32::MAX)
}
