//! JSON exports for [`gazer_harper`].
//!
//! `gazer-core-wasm` stays free of Harper. This crate is the one that links
//! `harper-core` through `gazer-harper`. The return value is a JSON string so
//! the module does not need `serde-wasm-bindgen`.

#![forbid(unsafe_code)]

use std::cell::RefCell;

use gazer_harper::{HarperEngine, Lint, LintConfig, LintResult, SentencePreview, SuggestionEdit};
use serde::Serialize;
use wasm_bindgen::prelude::*;

thread_local! {
    static ENGINE: RefCell<HarperEngine> = RefCell::new(HarperEngine::new());
}

/// True once the curated dictionary is loaded on this thread.
#[wasm_bindgen]
pub fn harper_wasm_ready() -> bool {
    ENGINE.with(|engine| {
        let _ = engine.borrow();
        true
    })
}

/// Spelling replacements for one word, from the same engine as [`lint_phrase`].
#[wasm_bindgen]
pub fn spell_word(word: &str) -> String {
    ENGINE.with(|engine| {
        let words = engine.borrow_mut().spelling_replacements(word);
        serde_json::to_string(&words).unwrap_or_else(|_| "[]".to_string())
    })
}

/// `{ lints, preview }` for `phrase`. `config_json` is a `LintConfig` object.
/// A bad config returns `{ error, lints, preview }` and does not lint.
#[wasm_bindgen]
pub fn lint_phrase(phrase: &str, caret_utf16: u32, config_json: &str) -> String {
    let config = match parse_config(config_json) {
        Ok(config) => config,
        Err(error) => return error_json(&error),
    };
    ENGINE.with(|engine| {
        let result = engine
            .borrow_mut()
            .lint(phrase, caret_utf16 as usize, &config);
        serde_json::to_string(&JsonResult::from(&result)).unwrap_or_else(|_| error_json("encode"))
    })
}

fn parse_config(raw: &str) -> Result<LintConfig, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|err| format!("config JSON: {err}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "config JSON must be an object".to_owned())?;
    let dialect = if let Some(dialect) = obj.get("dialect") {
        json_string(dialect, "dialect")?
    } else {
        LintConfig::default().dialect
    };
    let ignored_words = if let Some(words) = obj.get("ignored_words") {
        let list = words
            .as_array()
            .ok_or_else(|| "ignored_words must be an array".to_owned())?;
        list.iter()
            .map(|word| json_string(word, "ignored_words"))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    Ok(LintConfig {
        dialect,
        spelling: json_bool(obj.get("spelling"), "spelling")?.unwrap_or(true),
        grammar: json_bool(obj.get("grammar"), "grammar")?.unwrap_or(true),
        capitalization: json_bool(obj.get("capitalization"), "capitalization")?.unwrap_or(true),
        punctuation: json_bool(obj.get("punctuation"), "punctuation")?.unwrap_or(true),
        style: json_bool(obj.get("style"), "style")?.unwrap_or(false),
        ignored_words,
    })
}

fn json_string(value: &serde_json::Value, field: &str) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{field} must be a string"))
}

fn json_bool(value: Option<&serde_json::Value>, field: &str) -> Result<Option<bool>, String> {
    match value {
        None => Ok(None),
        Some(serde_json::Value::Bool(bit)) => Ok(Some(*bit)),
        Some(_) => Err(format!("{field} must be a boolean")),
    }
}

fn error_json(error: &str) -> String {
    serde_json::json!({
        "error": error,
        "lints": [],
        "preview": JsonPreview::from(&LintResult {
            lints: Vec::new(),
            preview: SentencePreview {
                available: false,
                phrase: String::new(),
                pieces: Vec::new(),
                applied_count: 0,
            },
        }.preview),
    })
    .to_string()
}

#[derive(Serialize)]
struct JsonResult<'a> {
    lints: Vec<JsonLint<'a>>,
    preview: JsonPreview<'a>,
}

#[derive(Serialize)]
struct JsonLint<'a> {
    rule: &'a str,
    kind: &'a str,
    group: &'a str,
    message: &'a str,
    start_utf16: usize,
    end_utf16: usize,
    suggestions: Vec<JsonEdit<'a>>,
}

#[derive(Serialize)]
struct JsonEdit<'a> {
    label: &'a str,
    replacement: &'a str,
    start_utf16: usize,
    end_utf16: usize,
}

#[derive(Serialize)]
struct JsonPreview<'a> {
    available: bool,
    phrase: &'a str,
    pieces: Vec<JsonPiece<'a>>,
    applied_count: usize,
}

#[derive(Serialize)]
struct JsonPiece<'a> {
    text: &'a str,
    marked: bool,
    active: bool,
}

impl<'a> From<&'a LintResult> for JsonResult<'a> {
    fn from(result: &'a LintResult) -> Self {
        Self {
            lints: result.lints.iter().map(JsonLint::from).collect(),
            preview: JsonPreview::from(&result.preview),
        }
    }
}

impl<'a> From<&'a Lint> for JsonLint<'a> {
    fn from(lint: &'a Lint) -> Self {
        Self {
            rule: &lint.rule,
            kind: &lint.kind,
            group: lint.group.name(),
            message: &lint.message,
            start_utf16: lint.start_utf16,
            end_utf16: lint.end_utf16,
            suggestions: lint.suggestions.iter().map(JsonEdit::from).collect(),
        }
    }
}

impl<'a> From<&'a SuggestionEdit> for JsonEdit<'a> {
    fn from(edit: &'a SuggestionEdit) -> Self {
        Self {
            label: &edit.label,
            replacement: &edit.replacement,
            start_utf16: edit.start_utf16,
            end_utf16: edit.end_utf16,
        }
    }
}

impl<'a> From<&'a SentencePreview> for JsonPreview<'a> {
    fn from(preview: &'a SentencePreview) -> Self {
        Self {
            available: preview.available,
            phrase: &preview.phrase,
            pieces: preview.pieces.iter().map(JsonPiece::from).collect(),
            applied_count: preview.applied_count,
        }
    }
}

impl<'a> From<&'a gazer_harper::SentencePiece> for JsonPiece<'a> {
    fn from(piece: &'a gazer_harper::SentencePiece) -> Self {
        Self {
            text: &piece.text,
            marked: piece.marked,
            active: piece.active,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{harper_wasm_ready, lint_phrase};

    #[test]
    fn ready_and_json_round_trip() {
        assert!(harper_wasm_ready());
        let raw = lint_phrase("teh.", 4, "{}");
        let value: serde_json::Value = serde_json::from_str(&raw).expect(&raw);
        assert!(!value.get("lints").unwrap().as_array().unwrap().is_empty());
        assert!(value.get("preview").is_some());
        let bad = lint_phrase("teh.", 4, "nope");
        let err: serde_json::Value = serde_json::from_str(&bad).expect(&bad);
        assert!(err.get("error").is_some());
        assert!(err["lints"].as_array().unwrap().is_empty());
    }
}
