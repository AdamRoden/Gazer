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

    struct HarperReplacement {
        from: String,
        to: String,
    }

    /// `matched` is false when no abbreviation expands. `start` and `end` are UTF-16 offsets.
    struct HarperAutoReplace {
        matched: bool,
        start: i32,
        end: i32,
        text: String,
    }

    /// `open` is false when the caret is not inside an unfinished token.
    struct HarperOpenToken {
        open: bool,
        start: i32,
        end: i32,
    }

    enum HarperLintGroup {
        Spelling,
        Grammar,
        Capitalization,
        Punctuation,
        Style,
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
        fn canonical_harper_dialect(raw: &str) -> String;
        fn harper_is_word_token(text: &str) -> bool;
        fn normalize_harper_dictionary(words: Vec<String>) -> Vec<String>;
        fn normalize_harper_replacements(rules: Vec<HarperReplacement>) -> Vec<HarperReplacement>;
        fn harper_dictionary_lines(words: Vec<String>) -> Vec<String>;
        fn harper_open_token(phrase: &str, caret: i32) -> HarperOpenToken;
        fn match_harper_auto_replace(
            phrase: &str,
            caret: i32,
            inserted: &str,
            rules: Vec<HarperReplacement>,
        ) -> HarperAutoReplace;
        fn harper_lint_group(kind_or_rule: &str) -> HarperLintGroup;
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

fn canonical_harper_dialect(raw: &str) -> String {
    gazer_core::canonical_harper_dialect(raw).to_owned()
}

fn harper_is_word_token(text: &str) -> bool {
    gazer_core::harper_is_word_token(text)
}

fn normalize_harper_dictionary(words: Vec<String>) -> Vec<String> {
    gazer_core::normalize_harper_dictionary(&words)
}

fn normalize_harper_replacements(
    rules: Vec<ffi::HarperReplacement>,
) -> Vec<ffi::HarperReplacement> {
    let rules = rules
        .into_iter()
        .map(|rule| gazer_core::HarperReplacement {
            from: rule.from,
            to: rule.to,
        })
        .collect::<Vec<_>>();
    gazer_core::normalize_harper_replacements(&rules)
        .into_iter()
        .map(|rule| ffi::HarperReplacement {
            from: rule.from,
            to: rule.to,
        })
        .collect()
}

fn harper_dictionary_lines(words: Vec<String>) -> Vec<String> {
    gazer_core::harper_dictionary_lines(&words)
}

fn harper_open_token(phrase: &str, caret: i32) -> ffi::HarperOpenToken {
    let token = gazer_core::harper_open_token(phrase, caret);
    ffi::HarperOpenToken {
        open: token.open,
        start: token.start,
        end: token.end,
    }
}

fn match_harper_auto_replace(
    phrase: &str,
    caret: i32,
    inserted: &str,
    rules: Vec<ffi::HarperReplacement>,
) -> ffi::HarperAutoReplace {
    let rules = rules
        .into_iter()
        .map(|rule| gazer_core::HarperReplacement {
            from: rule.from,
            to: rule.to,
        })
        .collect::<Vec<_>>();
    let hit = gazer_core::match_harper_auto_replace(phrase, caret, inserted, &rules);
    ffi::HarperAutoReplace {
        matched: hit.matched,
        start: hit.start,
        end: hit.end,
        text: hit.text,
    }
}

fn harper_lint_group(kind_or_rule: &str) -> ffi::HarperLintGroup {
    match gazer_core::harper_lint_group(kind_or_rule) {
        gazer_core::HarperLintGroup::Spelling => ffi::HarperLintGroup::Spelling,
        gazer_core::HarperLintGroup::Grammar => ffi::HarperLintGroup::Grammar,
        gazer_core::HarperLintGroup::Capitalization => ffi::HarperLintGroup::Capitalization,
        gazer_core::HarperLintGroup::Punctuation => ffi::HarperLintGroup::Punctuation,
        gazer_core::HarperLintGroup::Style => ffi::HarperLintGroup::Style,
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

    #[test]
    fn dialect_and_auto_replace_round_trip() {
        assert_eq!(super::canonical_harper_dialect("  bRiTiSh "), "British");
        assert!(super::harper_is_word_token("don't"));
        let lines = super::harper_dictionary_lines(vec![
            "Yes please".to_owned(),
            "yes".to_owned(),
            "don't".to_owned(),
        ]);
        assert_eq!(lines, vec!["yes", "please", "don't"]);
        let rules = vec![
            super::ffi::HarperReplacement {
                from: "bt".to_owned(),
                to: "but".to_owned(),
            },
            super::ffi::HarperReplacement {
                from: "btw".to_owned(),
                to: "by the way".to_owned(),
            },
        ];
        let hit = super::match_harper_auto_replace("see btw", 7, " ", rules);
        assert!(hit.matched);
        assert_eq!(hit.start, 4);
        assert_eq!(hit.end, 7);
        assert_eq!(hit.text, "by the way ");
        assert!(matches!(
            super::harper_lint_group("SpellCheck"),
            super::ffi::HarperLintGroup::Spelling
        ));
        assert!(matches!(
            super::harper_lint_group("The"),
            super::ffi::HarperLintGroup::Grammar
        ));
    }
}
