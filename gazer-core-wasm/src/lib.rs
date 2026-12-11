//! Thin wasm-bindgen exports for [`gazer_core`].
//!
//! `gazer-core` stays dependency-free. This crate is the only place that
//! links `wasm-bindgen`. Returned values are plain objects with the field
//! names `gazer-web/js/compose.js` already uses.

#![forbid(unsafe_code)]

use js_sys::{Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;

/// `{ apply, start, end, text, caret, punctUndo }`.
#[wasm_bindgen(js_name = planPhraseInsert)]
pub fn plan_phrase_insert(text: &str, caret: i32, ch: &str, is_proper: JsValue) -> JsValue {
    let Some(ch) = one_scalar(ch) else {
        return phrase_edit(false, 0, 0, "", caret, false);
    };
    let edit = gazer_core::plan_phrase_insert(text, caret, ch, &|word| consult(&is_proper, word));
    phrase_edit(
        edit.apply,
        edit.start,
        edit.end,
        &edit.text,
        edit.caret,
        edit.punct_undo,
    )
}

/// `{ apply, start, end, text, caret, punctUndo }`.
#[wasm_bindgen(js_name = planPhraseBackspace)]
pub fn plan_phrase_backspace(
    text: &str,
    caret: i32,
    punct_undo: bool,
    is_proper: JsValue,
) -> JsValue {
    let edit = gazer_core::plan_phrase_backspace(text, caret, punct_undo, &|word| {
        consult(&is_proper, word)
    });
    phrase_edit(
        edit.apply,
        edit.start,
        edit.end,
        &edit.text,
        edit.caret,
        edit.punct_undo,
    )
}

/// `[{ text, start, end }]`, UTF-16 offsets.
#[wasm_bindgen(js_name = tokenizeDisplayWords)]
pub fn tokenize_display_words(text: &str) -> JsValue {
    let out = Array::new();
    for token in gazer_core::tokenize(text) {
        let obj = Object::new();
        set(&obj, "text", JsValue::from_str(&token.text));
        set(&obj, "start", JsValue::from(token.start));
        set(&obj, "end", JsValue::from(token.end));
        out.push(&obj);
    }
    out.into()
}

/// Padded insert piece. Same string `gazer_core::pad_insert` returns.
#[wasm_bindgen(js_name = padInsert)]
pub fn pad_insert(text: &str, start: i32, insert: &str) -> String {
    gazer_core::pad_insert(text, start, insert)
}

/// `{ text, caret }` after a chip-slot removal. Desktop window, not a raw token index.
#[wasm_bindgen(js_name = removeWord)]
pub fn remove_word(text: &str, index: i32) -> JsValue {
    let edit = gazer_core::remove_word(text, index);
    word_edit(&edit.text, edit.caret)
}

/// `{ text, caret }` after removing a plain token, or `null` when the index is out of range.
#[wasm_bindgen(js_name = removeToken)]
pub fn remove_token(text: &str, token_index: i32) -> JsValue {
    match gazer_core::remove_token(text, token_index) {
        Some(edit) => word_edit(&edit.text, edit.caret),
        None => JsValue::NULL,
    }
}

/// `{ text, caret }` after deleting the word before `caret`.
#[wasm_bindgen(js_name = deleteWordBefore)]
pub fn delete_word_before(text: &str, caret: i32) -> JsValue {
    let edit = gazer_core::delete_word_before(text, caret);
    word_edit(&edit.text, edit.caret)
}

/// Shared proper-name list. ASCII lowercase; empty and non-ASCII words are false.
#[wasm_bindgen(js_name = isProperName)]
pub fn is_proper_name(word: &str) -> bool {
    gazer_core::is_proper_name(word)
}

/// One UTF-16 code unit, matching `String(ch).length === 1` in compose.js.
fn one_scalar(ch: &str) -> Option<char> {
    let mut units = ch.encode_utf16();
    let unit = units.next()?;
    if units.next().is_some() {
        return None;
    }
    char::from_u32(u32::from(unit))
}

/// A throwing or non-function callback is "not a proper name".
/// A trap would kill the instance, so the error stays on this call.
fn consult(is_proper: &JsValue, word: &str) -> bool {
    let Some(fun) = is_proper.dyn_ref::<Function>() else {
        return false;
    };
    fun.call1(&JsValue::NULL, &JsValue::from_str(word))
        .map(|value| value.is_truthy())
        .unwrap_or(false)
}

fn phrase_edit(
    apply: bool,
    start: i32,
    end: i32,
    text: &str,
    caret: i32,
    punct_undo: bool,
) -> JsValue {
    let obj = Object::new();
    set(&obj, "apply", JsValue::from(apply));
    set(&obj, "start", JsValue::from(start));
    set(&obj, "end", JsValue::from(end));
    set(&obj, "text", JsValue::from_str(text));
    set(&obj, "caret", JsValue::from(caret));
    set(&obj, "punctUndo", JsValue::from(punct_undo));
    obj.into()
}

fn word_edit(text: &str, caret: i32) -> JsValue {
    let obj = Object::new();
    set(&obj, "text", JsValue::from_str(text));
    set(&obj, "caret", JsValue::from(caret));
    obj.into()
}

fn set(obj: &Object, key: &str, value: JsValue) {
    let _ = Reflect::set(obj, &JsValue::from_str(key), &value);
}

#[cfg(test)]
mod tests {
    use super::is_proper_name;

    #[test]
    fn proper_name_export() {
        assert!(is_proper_name("london"));
        assert!(is_proper_name("Monday"));
        assert!(!is_proper_name("hello"));
        assert!(!is_proper_name(""));
    }
}
