//! Phrase edits the scratch Speak field shares with the Qt app.
//!
//! Chips use `gazer-predict` word spans. Typed characters and Backspace use
//! `gazer-core`'s auto-type planner. Harper fixes and those plans all splice
//! UTF-16 code units. egui's cursor counts Unicode scalars.

use gazer_predict::{query_at, sentences, Token};

/// Replace the open predict-word at `caret_utf16` with `word`.
///
/// A caret that is not inside a word inserts at the caret. A space is added
/// only when the edit reaches the end of the phrase. A space is prepended when
/// the character before the edit is not whitespace.
pub fn apply_chip(text: &str, caret_utf16: i32, word: &str) -> (String, i32) {
    let query = query_at(text, caret_utf16);
    let (start, end) = match open_span(text, query.caret) {
        Some(span) => span,
        None => (query.caret, query.caret),
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = i32::try_from(units.len()).unwrap_or(i32::MAX);
    let start = start.clamp(0, len);
    let end = end.clamp(start, len);

    let mut piece: Vec<u16> = word.encode_utf16().collect();
    if end >= len {
        piece.push(u16::from(b' '));
    }
    if start > 0
        && !is_qt_space(units[(start as usize) - 1])
        && !piece.first().is_some_and(|unit| is_qt_space(*unit))
    {
        piece.insert(0, u16::from(b' '));
    }

    let new_caret = i32::try_from(start as usize + piece.len()).unwrap_or(i32::MAX);
    let mut next = units;
    next.splice((start as usize)..(end as usize), piece);
    (String::from_utf16_lossy(&next), new_caret)
}

/// UTF-16 range of the predict word that owns `caret_utf16`.
///
/// `None` when the caret is not inside a word, matching `query_at`'s empty prefix.
pub fn open_span(text: &str, caret_utf16: i32) -> Option<(i32, i32)> {
    let caret = query_at(text, caret_utf16).caret;
    sentences(text)
        .into_iter()
        .flatten()
        .find(|token| owns(token, caret))
        .map(|token| (token.start, token.end))
}

fn owns(token: &Token, caret: i32) -> bool {
    (caret > token.start && caret < token.end) || caret == token.end
}

/// `QChar::isSpace` on one UTF-16 unit. A surrogate is not a space.
fn is_qt_space(unit: u16) -> bool {
    matches!(
        unit,
        0x0009..=0x000D
            | 0x001C..=0x001F
            | 0x0020
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// UTF-16 offset of the scalar at `char_index`.
pub fn utf16_index_at_char(text: &str, char_index: usize) -> i32 {
    text.chars()
        .take(char_index)
        .map(|ch| i32::try_from(ch.len_utf16()).unwrap_or(0))
        .sum()
}

/// Replace UTF-16 `[start, end)` the way `ComposeBuffer::replaceRange` does.
///
/// The caret lands at the end of `replacement`. Out-of-range ends are clamped.
pub fn replace_utf16(text: &str, start: i32, end: i32, replacement: &str) -> (String, i32) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = i32::try_from(units.len()).unwrap_or(i32::MAX);
    let start = start.clamp(0, len);
    let end = end.clamp(start, len);
    let piece: Vec<u16> = replacement.encode_utf16().collect();
    let caret = i32::try_from(start as usize + piece.len()).unwrap_or(i32::MAX);
    let mut next = units;
    next.splice((start as usize)..(end as usize), piece);
    (String::from_utf16_lossy(&next), caret)
}

/// Phrase plus the punctuation-undo flag desktop keeps beside the caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhraseState {
    pub text: String,
    pub caret_utf16: i32,
    pub punct_undo: bool,
}

/// A key the phrase field can hand to the auto-type planner.
///
/// Anything else (a selection, a paste, a modified Backspace) stays with egui.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveKey {
    Char(char),
    Backspace,
}

/// Expand an abbreviation, or else apply the auto-type plan.
///
/// A character tries the abbreviation list first. A hit includes the closer and
/// clears punctuation undo. `None` means the caller should insert or delete
/// the character itself.
pub fn apply_live_key(
    state: &PhraseState,
    key: LiveKey,
    rules: &[gazer_core::HarperReplacement],
) -> Option<PhraseState> {
    if let LiveKey::Char(ch) = key {
        if let Some((text, caret_utf16)) =
            apply_abbreviation(&state.text, state.caret_utf16, ch, rules)
        {
            return Some(PhraseState {
                text,
                caret_utf16,
                punct_undo: false,
            });
        }
    }
    live_key(state, key)
}

fn apply_abbreviation(
    text: &str,
    caret_utf16: i32,
    ch: char,
    rules: &[gazer_core::HarperReplacement],
) -> Option<(String, i32)> {
    let hit = gazer_core::match_harper_auto_replace(text, caret_utf16, &ch.to_string(), rules);
    if !hit.matched {
        return None;
    }
    Some(replace_utf16(text, hit.start, hit.end, &hit.text))
}

/// Auto-type only. Abbreviations go through [`apply_live_key`].
fn live_key(state: &PhraseState, key: LiveKey) -> Option<PhraseState> {
    let edit = match key {
        LiveKey::Char(ch) => gazer_core::plan_phrase_insert(
            &state.text,
            state.caret_utf16,
            ch,
            &gazer_core::is_proper_name,
        ),
        LiveKey::Backspace => gazer_core::plan_phrase_backspace(
            &state.text,
            state.caret_utf16,
            state.punct_undo,
            &gazer_core::is_proper_name,
        ),
    };
    if !edit.apply {
        return None;
    }
    let (text, _) = replace_utf16(&state.text, edit.start, edit.end, &edit.text);
    let len = i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX);
    Some(PhraseState {
        text,
        caret_utf16: edit.caret.clamp(0, len),
        punct_undo: edit.punct_undo,
    })
}

/// True while the caret still sits on a pulled punctuation mark plus its space.
///
/// Desktop clears `punctUndo` in `syncPunctUndo` once the caret leaves that spot.
pub fn punct_mark_holds(text: &str, caret_utf16: i32) -> bool {
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = i32::try_from(units.len()).unwrap_or(i32::MAX);
    if caret_utf16 < 2 || caret_utf16 > len {
        return false;
    }
    let caret = caret_utf16 as usize;
    is_qt_space(units[caret - 1])
        && stuck_punct_unit(units[caret - 2])
        && (caret < 3 || word_char(units[caret - 3]))
}

fn stuck_punct_unit(unit: u16) -> bool {
    matches!(
        char::from_u32(u32::from(unit)),
        Some('.' | ',' | ';' | ':' | '?' | '!')
    )
}

fn word_char(unit: u16) -> bool {
    unit == u16::from(b'\'')
        || unit == 0x2019
        || char::from_u32(u32::from(unit)).is_some_and(|ch| ch.is_alphabetic() || ch.is_numeric())
}

/// Move the caret with a Speak arrow / Home / End key.
pub fn move_phrase_caret(text: &str, caret_utf16: i32, command: &str) -> Option<i32> {
    let dir = match command {
        "arrowLeft" => gazer_core::CaretMove::Left,
        "arrowRight" => gazer_core::CaretMove::Right,
        "home" => gazer_core::CaretMove::Home,
        "end" => gazer_core::CaretMove::End,
        _ => return None,
    };
    Some(gazer_core::move_caret(text, caret_utf16, dir))
}

/// Place the caret from a 0–1 gaze position on the phrase display.
#[cfg(test)]
pub fn caret_from_ratio(text: &str, ratio: f32) -> i32 {
    gazer_core::caret_at_ratio(text, ratio)
}

/// Per-UTF-16 advances. Tests can pass a fixed width; the board measures glyphs.
pub fn uniform_advances(text: &str, width: f32) -> Vec<f32> {
    text.encode_utf16().map(|_| width).collect()
}

/// Wrapped layout for caret, selection, and word hits.
#[cfg_attr(not(test), allow(dead_code))]
pub fn layout_wrapped(
    text: &str,
    advances: &[f32],
    width: f32,
    line_height: f32,
) -> Vec<gazer_core::PhraseLine> {
    gazer_core::layout_phrase(text, advances, width, line_height)
}

/// Caret at a pad-relative point on the wrapped phrase.
#[cfg_attr(not(test), allow(dead_code))]
pub fn caret_from_point(
    text: &str,
    advances: &[f32],
    width: f32,
    line_height: f32,
    x: f32,
    y: f32,
) -> i32 {
    let lines = layout_wrapped(text, advances, width, line_height);
    gazer_core::caret_at_point(&lines, x, y)
}

/// Word under a pad-relative point, if any.
#[cfg_attr(not(test), allow(dead_code))]
pub fn word_at_point(
    text: &str,
    advances: &[f32],
    width: f32,
    line_height: f32,
    x: f32,
    y: f32,
) -> Option<(i32, i32)> {
    let lines = layout_wrapped(text, advances, width, line_height);
    let words = gazer_core::word_spans(&lines, &gazer_core::word_tokens(text));
    let index = gazer_core::word_index_at(&words, x, y);
    words.get(index as usize).map(|word| (word.start, word.end))
}

/// Scalar index at a UTF-16 offset. A mid-character offset snaps to the next scalar.
pub fn char_index_at_utf16(text: &str, utf16: i32) -> usize {
    let target = usize::try_from(utf16.max(0)).unwrap_or(0);
    let mut units = 0usize;
    for (index, ch) in text.chars().enumerate() {
        if units >= target {
            return index;
        }
        units += ch.len_utf16();
    }
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::{
        apply_chip, apply_live_key, caret_from_point, caret_from_ratio, char_index_at_utf16,
        live_key, move_phrase_caret, open_span, punct_mark_holds, replace_utf16, uniform_advances,
        utf16_index_at_char, word_at_point, LiveKey, PhraseState,
    };

    fn at_end(text: &str) -> PhraseState {
        PhraseState {
            caret_utf16: utf16_index_at_char(text, text.chars().count()),
            text: text.to_owned(),
            punct_undo: false,
        }
    }

    #[test]
    fn chip_replaces_the_open_word() {
        let (text, caret) = apply_chip("I wan", 5, "want");
        assert_eq!(text, "I want ");
        assert_eq!(caret, 7);
    }

    #[test]
    fn chip_inserts_when_the_caret_is_between_words() {
        let (text, caret) = apply_chip("I ", 2, "want");
        assert_eq!(text, "I want ");
        assert_eq!(caret, 7);
    }

    #[test]
    fn chip_keeps_the_space_before_the_next_word() {
        let (text, caret) = apply_chip("I wan to", 5, "want");
        assert_eq!(text, "I want to");
        assert_eq!(caret, 6);
    }

    #[test]
    fn chip_replaces_the_whole_word_when_the_caret_is_inside_it() {
        let (text, caret) = apply_chip("wonderful", 3, "great");
        assert_eq!(text, "great ");
        assert_eq!(caret, 6);
    }

    #[test]
    fn chip_after_a_period_starts_a_new_word() {
        let (text, caret) = apply_chip("I want.", 7, "I");
        assert_eq!(text, "I want. I ");
        assert_eq!(caret, 10);
        assert_eq!(open_span("I want.", 7), None);
    }

    #[test]
    fn chip_leaves_an_emoji_that_splits_the_word() {
        let phrase = "hi 😀you";
        let end = utf16_index_at_char(phrase, phrase.chars().count());
        let (text, _) = apply_chip(phrase, end, "your");
        assert_eq!(text, "hi 😀 your ");
    }

    #[test]
    fn emoji_caret_is_utf16() {
        let text = "hi 😀";
        let utf16 = utf16_index_at_char(text, text.chars().count());
        assert_eq!(utf16, 5);
        assert_eq!(char_index_at_utf16(text, utf16), 4);
        assert_eq!(char_index_at_utf16(text, 3), 3);
        assert_eq!(char_index_at_utf16(text, 4), 4);
    }

    #[test]
    fn brb_and_a_space_expands_the_abbreviation() {
        let rules = [gazer_core::HarperReplacement {
            from: "brb".to_owned(),
            to: "be right back".to_owned(),
        }];
        let next = apply_live_key(&at_end("brb"), LiveKey::Char(' '), &rules).expect("hit");
        assert_eq!(next.text, "be right back ");
        assert_eq!(next.caret_utf16, 14);
        assert!(!next.punct_undo);
        assert!(apply_live_key(&at_end("brb"), LiveKey::Char('x'), &rules).is_none());
    }

    #[test]
    fn a_harper_fix_replaces_the_utf16_span() {
        let phrase = "😀 colour.";
        let (text, caret) = replace_utf16(phrase, 3, 9, "color");
        assert_eq!(text, "😀 color.");
        assert_eq!(caret, 8);
    }

    #[test]
    fn space_after_im_expands_the_contraction() {
        let next = live_key(&at_end("im"), LiveKey::Char(' ')).expect("plan hit");
        assert_eq!(next.text, "I'm ");
        assert_eq!(next.caret_utf16, 4);
        assert!(!next.punct_undo);
    }

    #[test]
    fn a_proper_name_is_capitalized_on_space() {
        let next = live_key(&at_end("see john"), LiveKey::Char(' ')).expect("plan hit");
        assert_eq!(next.text, "see John ");
        assert_eq!(next.caret_utf16, 9);
    }

    #[test]
    fn a_plain_letter_stays_with_the_text_field() {
        assert_eq!(live_key(&at_end("hello"), LiveKey::Char('a')), None);
    }

    #[test]
    fn a_period_after_a_space_pulls_back_and_backspace_undoes_it() {
        let marked = live_key(&at_end("hello "), LiveKey::Char('.')).expect("plan hit");
        assert_eq!(marked.text, "Hello. ");
        assert!(marked.punct_undo);
        assert!(punct_mark_holds(&marked.text, marked.caret_utf16));

        let undone = live_key(&marked, LiveKey::Backspace).expect("punct undo");
        assert_eq!(undone.text, "Hello ");
        assert!(!undone.punct_undo);
        assert!(!punct_mark_holds(&undone.text, undone.caret_utf16));

        let lower = live_key(&undone, LiveKey::Backspace).expect("capital undo");
        assert_eq!(lower.text, "hello");
        assert_eq!(lower.caret_utf16, 5);
    }

    #[test]
    fn compose_caret_keys_and_gaze_ratio() {
        assert_eq!(move_phrase_caret("abcd", 2, "arrowLeft"), Some(1));
        assert_eq!(move_phrase_caret("abcd", 2, "arrowRight"), Some(3));
        assert_eq!(move_phrase_caret("abcd", 2, "home"), Some(0));
        assert_eq!(move_phrase_caret("abcd", 2, "end"), Some(4));
        assert_eq!(caret_from_ratio("abcd", 0.5), 2);
        assert_eq!(move_phrase_caret("abcd", 2, "tab"), None);
    }

    #[test]
    fn wrapped_caret_uses_line_and_glyph_advances() {
        let text = "hello world";
        let advances = uniform_advances(text, 10.0);
        let caret = caret_from_point(text, &advances, 50.0, 20.0, 15.0, 25.0);
        assert!(caret >= 6, "{caret}");
        let word = word_at_point(
            "Hi there",
            &uniform_advances("Hi there", 10.0),
            200.0,
            16.0,
            5.0,
            8.0,
        );
        assert_eq!(word, Some((0, 2)));
    }
}
