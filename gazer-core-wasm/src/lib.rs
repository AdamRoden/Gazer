//! Thin wasm-bindgen exports for [`gazer_core`].
//!
//! Button plans are JSON strings. The other exports are plain objects with the
//! field names `gazer-web/js/compose.js` already uses. This crate is the only
//! place that links `wasm-bindgen`.

#![forbid(unsafe_code)]

use js_sys::{Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;

/// Next-word chips from the shared phrase bank. Each entry is display text.
#[wasm_bindgen(js_name = predictWords)]
pub fn predict_words(text: &str, caret: i32, limit: i32) -> Array {
    let limit = usize::try_from(limit).unwrap_or(0);
    let out = Array::new();
    for word in gazer_predict::suggest(text, caret, limit) {
        out.push(&JsValue::from_str(&word));
    }
    out
}

/// Remember a line this person just said. Later typing that line continues it.
#[wasm_bindgen(js_name = noteSpoken)]
pub fn note_spoken(text: &str) {
    gazer_predict::note_line(text);
}

/// The open word at `caret`, already normalized. Empty when the caret is not in a word.
#[wasm_bindgen(js_name = openPrefix)]
pub fn open_prefix(text: &str, caret: i32) -> String {
    gazer_predict::open_prefix(text, caret)
}

/// Word chips, then spelling replacements when the word list is shorter than five.
#[wasm_bindgen(js_name = mergeSpelling)]
pub fn merge_spelling(words: JsValue, spelling: JsValue, limit: i32) -> Array {
    let limit = usize::try_from(limit).unwrap_or(0);
    let merged = gazer_predict::merge_spelling(string_list(&words), &string_list(&spelling), limit);
    string_array(merged)
}

/// Phrase hits, then completions up to `limit`, then corrections while fewer than five.
#[wasm_bindgen(js_name = mergeFills)]
pub fn merge_fills(
    words: JsValue,
    completions: JsValue,
    corrections: JsValue,
    limit: i32,
) -> Array {
    let limit = usize::try_from(limit).unwrap_or(0);
    let merged = gazer_predict::merge_fills(
        string_list(&words),
        &string_list(&completions),
        &string_list(&corrections),
        limit,
    );
    string_array(merged)
}

/// True when `word` is in the shipped phrase lines, not a line this person added.
#[wasm_bindgen(js_name = isShippedWord)]
pub fn is_shipped_word(word: &str) -> bool {
    gazer_predict::is_shipped_word(word)
}

/// Remember real words from the page lexicon or the spelling dictionary.
#[wasm_bindgen(js_name = allowWords)]
pub fn allow_words(words: JsValue) {
    gazer_predict::allow_words(&string_list(&words));
}

/// Add saved utterances. One phrase per line. Blank lines and `#` comments are skipped.
#[wasm_bindgen(js_name = loadSpokenLines)]
pub fn load_spoken_lines(text: &str) {
    gazer_predict::load_user_lines(text);
}

fn string_array(words: Vec<String>) -> Array {
    let out = Array::new();
    for word in words {
        out.push(&JsValue::from_str(&word));
    }
    out
}

fn string_list(value: &JsValue) -> Vec<String> {
    let Some(array) = value.dyn_ref::<Array>() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(array.length() as usize);
    for entry in array.iter() {
        if let Some(word) = entry.as_string() {
            out.push(word);
        }
    }
    out
}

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

/// Canonical Harper dialect name. Unknown or empty input is `American`.
#[wasm_bindgen(js_name = canonicalHarperDialect)]
pub fn canonical_harper_dialect(raw: &str) -> String {
    gazer_core::canonical_harper_dialect(raw).to_owned()
}

/// True when every UTF-16 unit is a Harper word character.
#[wasm_bindgen(js_name = harperIsWordToken)]
pub fn harper_is_word_token(text: &str) -> bool {
    gazer_core::harper_is_word_token(text)
}

/// True when `ch` is one scalar and a Harper word character.
#[wasm_bindgen(js_name = harperIsWordChar)]
pub fn harper_is_word_char(ch: &str) -> bool {
    one_char(ch).is_some_and(gazer_core::harper_is_word_char)
}

/// True when `ch` is one closer scalar (space, `.`, `?`, `!`).
#[wasm_bindgen(js_name = harperIsCloser)]
pub fn harper_is_closer(ch: &str) -> bool {
    one_char(ch).is_some_and(gazer_core::harper_is_closer)
}

/// Lowercased unique dictionary words. `words` is an array of strings.
#[wasm_bindgen(js_name = normalizeHarperDictionary)]
pub fn normalize_harper_dictionary(words: JsValue) -> Vec<String> {
    gazer_core::normalize_harper_dictionary(&strings_from_js(&words))
}

/// Trimmed abbreviations. `rules` is an array of `{from, to}`.
#[wasm_bindgen(js_name = normalizeHarperReplacements)]
pub fn normalize_harper_replacements(rules: JsValue) -> JsValue {
    let normalized = gazer_core::normalize_harper_replacements(&replacements_from_js(&rules));
    let out = Array::new();
    for rule in normalized {
        out.push(&replacement_obj(&rule.from, &rule.to));
    }
    out.into()
}

/// Dictionary file lines. `words` is an array of strings.
#[wasm_bindgen(js_name = harperDictionaryLines)]
pub fn harper_dictionary_lines(words: JsValue) -> Vec<String> {
    gazer_core::harper_dictionary_lines(&strings_from_js(&words))
}

/// `{ open, start, end }`. Offsets are UTF-16 code units.
#[wasm_bindgen(js_name = harperOpenToken)]
pub fn harper_open_token(phrase: &str, caret: i32) -> JsValue {
    let token = gazer_core::harper_open_token(phrase, caret);
    let obj = Object::new();
    set(&obj, "open", JsValue::from(token.open));
    set(&obj, "start", JsValue::from(token.start));
    set(&obj, "end", JsValue::from(token.end));
    obj.into()
}

/// `{ matched, start, end, text }`. `rules` is an array of `{from, to}`.
#[wasm_bindgen(js_name = matchHarperAutoReplace)]
pub fn match_harper_auto_replace(
    phrase: &str,
    caret: i32,
    inserted: &str,
    rules: JsValue,
) -> JsValue {
    let hit = gazer_core::match_harper_auto_replace(
        phrase,
        caret,
        inserted,
        &replacements_from_js(&rules),
    );
    let obj = Object::new();
    set(&obj, "matched", JsValue::from(hit.matched));
    set(&obj, "start", JsValue::from(hit.start));
    set(&obj, "end", JsValue::from(hit.end));
    set(&obj, "text", JsValue::from_str(&hit.text));
    obj.into()
}

/// `Spelling`, `Grammar`, `Capitalization`, `Punctuation`, or `Style`.
#[wasm_bindgen(js_name = harperLintGroup)]
pub fn harper_lint_group(kind_or_rule: &str) -> String {
    gazer_core::harper_lint_group(kind_or_rule)
        .name()
        .to_owned()
}

/// Fill `action` on a board button. `hasAudio` is dropped from the result.
#[wasm_bindgen(js_name = normalizeButtonJson)]
pub fn normalize_button_json(raw: &str) -> String {
    gazer_core::normalize_button_json(raw)
}

/// Press plan for a board button. Legacy buttons are normalized first.
#[wasm_bindgen(js_name = planButtonJson)]
pub fn plan_button_json(raw: &str) -> String {
    gazer_core::plan_button_json(raw)
}

/// Whether the group is shown. Missing filter fields use the desktop defaults.
#[wasm_bindgen(js_name = harperGroupEnabled)]
pub fn harper_group_enabled(group: &str, filter: JsValue) -> bool {
    let Some(group) = parse_group(group) else {
        return false;
    };
    gazer_core::harper_group_enabled(group, &filter_from_js(&filter))
}

/// One Unicode scalar. An emoji is one scalar; two scalars are rejected.
fn one_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(ch)
}

fn strings_from_js(value: &JsValue) -> Vec<String> {
    let Some(arr) = value.dyn_ref::<Array>() else {
        return Vec::new();
    };
    arr.iter().filter_map(|entry| entry.as_string()).collect()
}

fn replacements_from_js(value: &JsValue) -> Vec<gazer_core::HarperReplacement> {
    let Some(arr) = value.dyn_ref::<Array>() else {
        return Vec::new();
    };
    arr.iter()
        .map(|entry| gazer_core::HarperReplacement {
            from: own_str(&entry, "from"),
            to: own_str(&entry, "to"),
        })
        .collect()
}

fn filter_from_js(value: &JsValue) -> gazer_core::HarperLintFilter {
    let mut filter = gazer_core::HarperLintFilter::default();
    if !value.is_object() {
        return filter;
    }
    if let Some(flag) = flag(value, "spelling") {
        filter.spelling = flag;
    }
    if let Some(flag) = flag(value, "grammar") {
        filter.grammar = flag;
    }
    if let Some(flag) = flag(value, "capitalization") {
        filter.capitalization = flag;
    }
    if let Some(flag) = flag(value, "punctuation") {
        filter.punctuation = flag;
    }
    if let Some(flag) = flag(value, "style") {
        filter.style = flag;
    }
    filter
}

fn flag(value: &JsValue, key: &str) -> Option<bool> {
    let got = Reflect::get(value, &JsValue::from_str(key)).ok()?;
    if got.is_undefined() || got.is_null() {
        return None;
    }
    Some(got.is_truthy())
}

fn own_str(value: &JsValue, key: &str) -> String {
    Reflect::get(value, &JsValue::from_str(key))
        .ok()
        .and_then(|got| got.as_string())
        .unwrap_or_default()
}

fn parse_group(name: &str) -> Option<gazer_core::HarperLintGroup> {
    gazer_core::HarperLintGroup::from_name(name)
}

fn replacement_obj(from: &str, to: &str) -> JsValue {
    let obj = Object::new();
    set(&obj, "from", JsValue::from_str(from));
    set(&obj, "to", JsValue::from_str(to));
    obj.into()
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
