//! cxx bridge from [`gazer_core`] to the desktop app.
//!
//! Corrosion compiles the generated C++. This crate does not run `cxx-build`,
//! so a plain `cargo check` does not need the C++ helper linked in.

use gazer_core::AutoTypeEdit as CorePhrase;

#[cxx::bridge(namespace = "gazer::core_ffi")]
mod ffi {
    struct Token {
        text: String,
        start: i32,
        end: i32,
    }

    struct WordEdit {
        text: String,
        caret: i32,
    }

    /// `present` is false when `token_index` is out of range.
    struct MaybeWordEdit {
        present: bool,
        text: String,
        caret: i32,
    }

    struct PhraseEdit {
        apply: bool,
        start: i32,
        end: i32,
        text: String,
        caret: i32,
        punct_undo: bool,
    }

    extern "Rust" {
        fn tokenize(text: &str) -> Vec<Token>;
        fn pad_insert(text: &str, start: i32, insert: &str) -> String;
        fn remove_word(text: &str, index: i32) -> WordEdit;
        fn remove_token(text: &str, token_index: i32) -> MaybeWordEdit;
        fn delete_word_before(text: &str, caret: i32) -> WordEdit;
        fn plan_phrase_insert(text: &str, caret: i32, ch: u32, known: &IsKnownWord) -> PhraseEdit;
        fn plan_phrase_backspace(
            text: &str,
            caret: i32,
            punct_undo: bool,
            known: &IsKnownWord,
        ) -> PhraseEdit;
    }

    unsafe extern "C++" {
        include!("gazer_core_ffi/is_known_word.h");
        type IsKnownWord;
        fn is_known_word(self: &IsKnownWord, word: &str) -> bool;
    }
}

fn tokenize(text: &str) -> Vec<ffi::Token> {
    gazer_core::tokenize(text)
        .into_iter()
        .map(|token| ffi::Token {
            text: token.text,
            start: token.start,
            end: token.end,
        })
        .collect()
}

fn pad_insert(text: &str, start: i32, insert: &str) -> String {
    gazer_core::pad_insert(text, start, insert)
}

fn remove_word(text: &str, index: i32) -> ffi::WordEdit {
    let edit = gazer_core::remove_word(text, index);
    ffi::WordEdit {
        text: edit.text,
        caret: edit.caret,
    }
}

fn remove_token(text: &str, token_index: i32) -> ffi::MaybeWordEdit {
    match gazer_core::remove_token(text, token_index) {
        Some(edit) => ffi::MaybeWordEdit {
            present: true,
            text: edit.text,
            caret: edit.caret,
        },
        None => ffi::MaybeWordEdit {
            present: false,
            text: String::new(),
            caret: 0,
        },
    }
}

fn delete_word_before(text: &str, caret: i32) -> ffi::WordEdit {
    let edit = gazer_core::delete_word_before(text, caret);
    ffi::WordEdit {
        text: edit.text,
        caret: edit.caret,
    }
}

fn plan_phrase_insert(
    text: &str,
    caret: i32,
    ch: u32,
    known: &ffi::IsKnownWord,
) -> ffi::PhraseEdit {
    let Some(ch) = char::from_u32(ch) else {
        return phrase_miss(caret);
    };
    phrase_edit(gazer_core::plan_phrase_insert(text, caret, ch, &|word| {
        known.is_known_word(word)
    }))
}

fn plan_phrase_backspace(
    text: &str,
    caret: i32,
    punct_undo: bool,
    known: &ffi::IsKnownWord,
) -> ffi::PhraseEdit {
    phrase_edit(gazer_core::plan_phrase_backspace(
        text,
        caret,
        punct_undo,
        &|word| known.is_known_word(word),
    ))
}

fn phrase_edit(edit: CorePhrase) -> ffi::PhraseEdit {
    ffi::PhraseEdit {
        apply: edit.apply,
        start: edit.start,
        end: edit.end,
        text: edit.text,
        caret: edit.caret,
        punct_undo: edit.punct_undo,
    }
}

fn phrase_miss(caret: i32) -> ffi::PhraseEdit {
    ffi::PhraseEdit {
        apply: false,
        start: 0,
        end: 0,
        text: String::new(),
        caret,
        punct_undo: false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tokenize_counts_emoji_as_two_units() {
        let tokens = super::tokenize("😀 hi");
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].text, "😀");
        assert_eq!(tokens[0].start, 0);
        assert_eq!(tokens[0].end, 2);
        assert_eq!(tokens[1].text, "hi");
        assert_eq!(tokens[1].start, 3);
        assert_eq!(tokens[1].end, 5);
    }

    #[test]
    fn pad_insert_adds_a_leading_space() {
        assert_eq!(super::pad_insert("hello", 5, "there"), " there");
    }

    #[test]
    fn remove_token_reports_a_missing_index() {
        let missing = super::remove_token("hello", 3);
        assert!(!missing.present);
        let hit = super::remove_token("hello there", 0);
        assert!(hit.present);
        assert_eq!(hit.text, "there");
        assert_eq!(hit.caret, 0);
    }

    #[test]
    fn remove_word_ignores_a_pager_slot() {
        let words = (0..13)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let edit = super::remove_word(&words, 0);
        assert_eq!(edit.text, words);
    }

    #[test]
    fn delete_word_before_drops_the_previous_word() {
        let edit = super::delete_word_before("see hello", 9);
        assert_eq!(edit.text, "see ");
        assert_eq!(edit.caret, 4);
    }
}
