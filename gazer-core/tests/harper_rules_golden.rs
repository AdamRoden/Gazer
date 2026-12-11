//! Shared Language Control fixtures. Op semantics match `gazer-web/tests/harper-rules.test.js`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use gazer_core::{
    canonical_harper_dialect, harper_dictionary_lines, harper_group_enabled, harper_is_closer,
    harper_is_word_char, harper_is_word_token, harper_lint_group, harper_open_token,
    match_harper_auto_replace, normalize_harper_dictionary, normalize_harper_replacements,
    HarperLintFilter, HarperLintGroup, HarperReplacement,
};
use serde_json::{json, Value};

#[test]
fn harper_rules_golden() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared-tests/harper-rules.json");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    let doc: Value = serde_json::from_str(&text).expect("harper-rules.json");
    let cases = doc
        .get("cases")
        .and_then(Value::as_array)
        .expect("cases array");
    assert_eq!(cases.len(), 145, "harper-rules.json case count");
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

fn run_case(entry: &Value) -> Value {
    let op = entry.get("op").and_then(Value::as_str).unwrap_or("");
    let input = entry.get("input").unwrap_or(&Value::Null);
    match op {
        "canonicalDialect" => json!(canonical_harper_dialect(str_field(input, "raw"))),
        "isWordChar" => json!(one_char(str_field(input, "ch")).is_some_and(harper_is_word_char)),
        "isCloser" => json!(one_char(str_field(input, "ch")).is_some_and(harper_is_closer)),
        "isWordToken" => json!(harper_is_word_token(str_field(input, "text"))),
        "normalizeDictionary" => {
            if input.get("count").is_some() {
                let out = normalize_harper_dictionary(&generated(input));
                summary(&out)
            } else {
                json!(normalize_harper_dictionary(&string_list(input, "words")))
            }
        }
        "normalizeReplacements" => {
            let rules = if input.get("count").is_some() {
                generated_rules(input)
            } else {
                replacements(input)
            };
            let out = normalize_harper_replacements(&rules);
            if input.get("count").is_some() {
                replacement_summary(&out)
            } else {
                rules_json(&out)
            }
        }
        "dictionaryLines" => {
            let words = if input.get("count").is_some() {
                generated(input)
            } else {
                string_list(input, "words")
            };
            let out = harper_dictionary_lines(&words);
            if input.get("count").is_some() {
                summary(&out)
            } else {
                json!(out)
            }
        }
        "openToken" => {
            let token = harper_open_token(str_field(input, "phrase"), i32_field(input, "caret"));
            json!({"open": token.open, "start": token.start, "end": token.end})
        }
        "autoReplace" => {
            let hit = match_harper_auto_replace(
                str_field(input, "phrase"),
                i32_field(input, "caret"),
                str_field(input, "inserted"),
                &replacements(input),
            );
            json!({"matched": hit.matched, "start": hit.start, "end": hit.end, "text": hit.text})
        }
        "lintGroup" => json!(harper_lint_group(str_field(input, "kind")).name()),
        "groupEnabled" => {
            let Some(group) = HarperLintGroup::from_name(str_field(input, "group")) else {
                return json!(false);
            };
            json!(harper_group_enabled(
                group,
                &filter_from(input.get("filter"))
            ))
        }
        other => panic!("unknown op {other}"),
    }
}

fn summary(words: &[String]) -> Value {
    json!({
        "len": words.len(),
        "first": words.first().cloned().unwrap_or_default(),
        "last": words.last().cloned().unwrap_or_default(),
    })
}

fn replacement_summary(rules: &[HarperReplacement]) -> Value {
    json!({
        "len": rules.len(),
        "firstFrom": rules.first().map(|rule| rule.from.clone()).unwrap_or_default(),
        "firstTo": rules.first().map(|rule| rule.to.clone()).unwrap_or_default(),
        "lastFrom": rules.last().map(|rule| rule.from.clone()).unwrap_or_default(),
        "lastTo": rules.last().map(|rule| rule.to.clone()).unwrap_or_default(),
    })
}

fn rules_json(rules: &[HarperReplacement]) -> Value {
    let rows: Vec<Value> = rules
        .iter()
        .map(|rule| json!({"from": rule.from, "to": rule.to}))
        .collect();
    Value::Array(rows)
}

fn generated(input: &Value) -> Vec<String> {
    let prefix = str_field(input, "prefix");
    (0..i32_field(input, "count"))
        .map(|i| format!("{prefix}{i}"))
        .collect()
}

fn generated_rules(input: &Value) -> Vec<HarperReplacement> {
    let prefix = str_field(input, "prefix");
    let to_prefix = str_field(input, "toPrefix");
    (0..i32_field(input, "count"))
        .map(|i| HarperReplacement {
            from: format!("{prefix}{i}"),
            to: format!("{to_prefix}{i}"),
        })
        .collect()
}

fn replacements(input: &Value) -> Vec<HarperReplacement> {
    input
        .get("rules")
        .and_then(Value::as_array)
        .map(|rules| {
            rules
                .iter()
                .map(|rule| HarperReplacement {
                    from: str_field(rule, "from").to_owned(),
                    to: str_field(rule, "to").to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn string_list(input: &Value, key: &str) -> Vec<String> {
    input
        .get(key)
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn filter_from(value: Option<&Value>) -> HarperLintFilter {
    let mut filter = HarperLintFilter::default();
    let Some(value) = value else {
        return filter;
    };
    if let Some(flag) = value.get("spelling").and_then(Value::as_bool) {
        filter.spelling = flag;
    }
    if let Some(flag) = value.get("grammar").and_then(Value::as_bool) {
        filter.grammar = flag;
    }
    if let Some(flag) = value.get("capitalization").and_then(Value::as_bool) {
        filter.capitalization = flag;
    }
    if let Some(flag) = value.get("punctuation").and_then(Value::as_bool) {
        filter.punctuation = flag;
    }
    if let Some(flag) = value.get("style").and_then(Value::as_bool) {
        filter.style = flag;
    }
    filter
}

fn one_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(ch)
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
