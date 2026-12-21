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

    /// Speak keys from `settings.json`. Missing keys keep `current`.
    struct SpeakSettings {
        compose_predictions: bool,
        harper_enabled: bool,
        harper_dialect: String,
        harper_spelling: bool,
        harper_grammar: bool,
        harper_capitalization: bool,
        harper_punctuation: bool,
        harper_style: bool,
        harper_dictionary: Vec<String>,
        harper_replacements: Vec<HarperReplacement>,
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

    struct HarperSuggestionEdit {
        label: String,
        replacement: String,
        start: i32,
        end: i32,
    }

    struct HarperEngineLint {
        rule: String,
        kind: String,
        group: HarperLintGroup,
        message: String,
        start: i32,
        end: i32,
        suggestions: Vec<HarperSuggestionEdit>,
    }

    struct HarperLintConfig {
        dialect: String,
        spelling: bool,
        grammar: bool,
        capitalization: bool,
        punctuation: bool,
        style: bool,
        ignored_words: Vec<String>,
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
        fn predict_words(text: &str, caret: i32, limit: i32) -> Vec<String>;
        fn open_prefix(text: &str, caret: i32) -> String;
        fn merge_spelling(words: Vec<String>, spelling: Vec<String>, limit: i32) -> Vec<String>;
        fn merge_extra(
            words: Vec<String>,
            extra: Vec<String>,
            prefix: &str,
            limit: i32,
        ) -> Vec<String>;
        fn note_spoken(text: &str);
        fn load_user_lines(text: &str);
        fn is_shipped_word(word: &str) -> bool;
        fn is_allowed_word(word: &str) -> bool;
        fn allow_words(words: Vec<String>);
        fn normalize_button_json(raw: &str) -> String;
        fn plan_button_json(raw: &str) -> String;
        fn apply_speak_settings(current: SpeakSettings, document: &str) -> SpeakSettings;

        type HarperEngine;
        fn new_harper_engine() -> Box<HarperEngine>;
        fn lint(
            self: &mut HarperEngine,
            phrase: &str,
            caret: i32,
            config: &HarperLintConfig,
        ) -> Vec<HarperEngineLint>;
        fn spell(self: &mut HarperEngine, word: &str) -> Vec<String>;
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

fn core_rule(rule: ffi::HarperReplacement) -> gazer_core::HarperReplacement {
    gazer_core::HarperReplacement {
        from: rule.from,
        to: rule.to,
    }
}

fn ffi_rule(rule: gazer_core::HarperReplacement) -> ffi::HarperReplacement {
    ffi::HarperReplacement {
        from: rule.from,
        to: rule.to,
    }
}

fn normalize_harper_replacements(
    rules: Vec<ffi::HarperReplacement>,
) -> Vec<ffi::HarperReplacement> {
    let rules: Vec<_> = rules.into_iter().map(core_rule).collect();
    gazer_core::normalize_harper_replacements(&rules)
        .into_iter()
        .map(ffi_rule)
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
    let rules: Vec<_> = rules.into_iter().map(core_rule).collect();
    let hit = gazer_core::match_harper_auto_replace(phrase, caret, inserted, &rules);
    ffi::HarperAutoReplace {
        matched: hit.matched,
        start: hit.start,
        end: hit.end,
        text: hit.text,
    }
}

/// Opaque wrapper. The curated dictionary stays inside `gazer_harper::HarperEngine`.
struct HarperEngine {
    inner: gazer_harper::HarperEngine,
}

fn new_harper_engine() -> Box<HarperEngine> {
    Box::new(HarperEngine {
        inner: gazer_harper::HarperEngine::new(),
    })
}

impl HarperEngine {
    fn lint(
        &mut self,
        phrase: &str,
        caret: i32,
        config: &ffi::HarperLintConfig,
    ) -> Vec<ffi::HarperEngineLint> {
        lint_with(self, phrase, caret, config)
    }

    fn spell(&mut self, word: &str) -> Vec<String> {
        self.inner.spelling_replacements(word)
    }
}

fn lint_with(
    engine: &mut HarperEngine,
    phrase: &str,
    caret: i32,
    config: &ffi::HarperLintConfig,
) -> Vec<ffi::HarperEngineLint> {
    let config = gazer_harper::LintConfig {
        dialect: config.dialect.clone(),
        spelling: config.spelling,
        grammar: config.grammar,
        capitalization: config.capitalization,
        punctuation: config.punctuation,
        style: config.style,
        ignored_words: config.ignored_words.clone(),
    };
    // `caret < 0` skips the open-token filter. Desktop lints the whole phrase
    // once and reapplies that filter locally when the caret moves.
    let result = if caret < 0 {
        engine.inner.lint_all(phrase, &config)
    } else {
        let caret = usize::try_from(caret).unwrap_or(usize::MAX);
        engine.inner.lint(phrase, caret, &config)
    };
    result.lints.into_iter().filter_map(engine_lint).collect()
}

fn engine_lint(lint: gazer_harper::Lint) -> Option<ffi::HarperEngineLint> {
    let start = i32::try_from(lint.start_utf16).ok()?;
    let end = i32::try_from(lint.end_utf16).ok()?;
    if end <= start {
        return None;
    }
    let suggestions = lint
        .suggestions
        .into_iter()
        .filter_map(|edit| {
            let start = i32::try_from(edit.start_utf16).ok()?;
            let end = i32::try_from(edit.end_utf16).ok()?;
            if end < start {
                return None;
            }
            Some(ffi::HarperSuggestionEdit {
                label: edit.label,
                replacement: edit.replacement,
                start,
                end,
            })
        })
        .collect();
    Some(ffi::HarperEngineLint {
        rule: lint.rule,
        kind: lint.kind,
        group: lint_group(lint.group),
        message: lint.message,
        start,
        end,
        suggestions,
    })
}

fn lint_group(group: gazer_core::HarperLintGroup) -> ffi::HarperLintGroup {
    match group {
        gazer_core::HarperLintGroup::Spelling => ffi::HarperLintGroup::Spelling,
        gazer_core::HarperLintGroup::Grammar => ffi::HarperLintGroup::Grammar,
        gazer_core::HarperLintGroup::Capitalization => ffi::HarperLintGroup::Capitalization,
        gazer_core::HarperLintGroup::Punctuation => ffi::HarperLintGroup::Punctuation,
        gazer_core::HarperLintGroup::Style => ffi::HarperLintGroup::Style,
    }
}

fn predict_words(text: &str, caret: i32, limit: i32) -> Vec<String> {
    let limit = usize::try_from(limit).unwrap_or(0);
    gazer_predict::suggest(text, caret, limit)
}

fn open_prefix(text: &str, caret: i32) -> String {
    gazer_predict::open_prefix(text, caret)
}

fn merge_spelling(words: Vec<String>, spelling: Vec<String>, limit: i32) -> Vec<String> {
    let limit = usize::try_from(limit).unwrap_or(0);
    gazer_predict::merge_spelling(words, &spelling, limit)
}

fn merge_extra(words: Vec<String>, extra: Vec<String>, prefix: &str, limit: i32) -> Vec<String> {
    let limit = usize::try_from(limit).unwrap_or(0);
    gazer_predict::merge_extra(words, &extra, prefix, limit)
}

fn note_spoken(text: &str) {
    gazer_predict::note_line(text);
}

fn load_user_lines(text: &str) {
    gazer_predict::load_user_lines(text);
}

fn is_shipped_word(word: &str) -> bool {
    gazer_predict::is_shipped_word(word)
}

fn is_allowed_word(word: &str) -> bool {
    gazer_predict::is_allowed_word(word)
}

fn allow_words(words: Vec<String>) {
    gazer_predict::allow_words(&words);
}

fn normalize_button_json(raw: &str) -> String {
    gazer_core::normalize_button_json(raw)
}

fn plan_button_json(raw: &str) -> String {
    gazer_core::plan_button_json(raw)
}

fn apply_speak_settings(current: ffi::SpeakSettings, document: &str) -> ffi::SpeakSettings {
    let current = speak_from_ffi(current);
    speak_to_ffi(gazer_core::apply_speak_settings(&current, document))
}

fn speak_from_ffi(current: ffi::SpeakSettings) -> gazer_core::SpeakSettings {
    gazer_core::SpeakSettings {
        compose_predictions: current.compose_predictions,
        harper_enabled: current.harper_enabled,
        dialect: current.harper_dialect,
        spelling: current.harper_spelling,
        grammar: current.harper_grammar,
        capitalization: current.harper_capitalization,
        punctuation: current.harper_punctuation,
        style: current.harper_style,
        dictionary: current.harper_dictionary,
        replacements: current
            .harper_replacements
            .into_iter()
            .map(core_rule)
            .collect(),
    }
}

fn speak_to_ffi(settings: gazer_core::SpeakSettings) -> ffi::SpeakSettings {
    ffi::SpeakSettings {
        compose_predictions: settings.compose_predictions,
        harper_enabled: settings.harper_enabled,
        harper_dialect: settings.dialect,
        harper_spelling: settings.spelling,
        harper_grammar: settings.grammar,
        harper_capitalization: settings.capitalization,
        harper_punctuation: settings.punctuation,
        harper_style: settings.style,
        harper_dictionary: settings.dictionary,
        harper_replacements: settings.replacements.into_iter().map(ffi_rule).collect(),
    }
}

fn harper_lint_group(kind_or_rule: &str) -> ffi::HarperLintGroup {
    lint_group(gazer_core::harper_lint_group(kind_or_rule))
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

    fn config(dialect: &str, ignored: &[&str]) -> super::ffi::HarperLintConfig {
        super::ffi::HarperLintConfig {
            dialect: dialect.to_owned(),
            spelling: true,
            grammar: true,
            capitalization: true,
            punctuation: true,
            style: true,
            ignored_words: ignored.iter().map(|word| (*word).to_owned()).collect(),
        }
    }

    fn summary(text: &str, lints: &[super::ffi::HarperEngineLint]) -> String {
        lints
            .iter()
            .map(|lint| format!("{}:{}", lint.rule, slice_utf16(text, lint.start, lint.end)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn slice_utf16(text: &str, start: i32, end: i32) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        let start = usize::try_from(start).unwrap_or(0).min(units.len());
        let end = usize::try_from(end)
            .unwrap_or(0)
            .max(start)
            .min(units.len());
        String::from_utf16(&units[start..end]).unwrap_or_default()
    }

    #[test]
    fn engine_suggests_a_spelling_fix() {
        let mut engine = super::new_harper_engine();
        let phrase = "teh.";
        let lints = engine.lint(phrase, -1, &config("American", &[]));
        let hit = lints
            .iter()
            .find(|lint| slice_utf16(phrase, lint.start, lint.end) == "teh")
            .unwrap_or_else(|| panic!("missing teh ({})", summary(phrase, &lints)));
        assert!(matches!(hit.group, super::ffi::HarperLintGroup::Spelling));
        assert!(!hit.suggestions.is_empty());
        assert!(hit.suggestions.iter().any(|edit| edit.replacement == "the"));
        let fix = hit
            .suggestions
            .iter()
            .find(|edit| edit.replacement == "the")
            .unwrap();
        assert_eq!(fix.label, "the");
        assert_eq!((fix.start, fix.end), (hit.start, hit.end));
    }

    #[test]
    fn dialect_changes_colour() {
        let mut engine = super::new_harper_engine();
        let colour = "Do you like the colour?";
        let american = engine.lint(colour, -1, &config("American", &[]));
        assert!(
            american
                .iter()
                .any(|lint| slice_utf16(colour, lint.start, lint.end) == "colour"),
            "{}",
            summary(colour, &american)
        );
        let british = engine.lint(colour, -1, &config("British", &[]));
        assert!(
            british
                .iter()
                .all(|lint| slice_utf16(colour, lint.start, lint.end) != "colour"),
            "{}",
            summary(colour, &british)
        );

        let color = "Do you like the color?";
        let american_color = engine.lint(color, -1, &config("Klingon", &[]));
        assert!(american_color
            .iter()
            .all(|lint| slice_utf16(color, lint.start, lint.end) != "color"));
        let british_color = engine.lint(color, -1, &config("British", &[]));
        assert!(british_color
            .iter()
            .any(|lint| slice_utf16(color, lint.start, lint.end) == "color"));
    }

    #[test]
    fn ignored_words_drop_that_spelling() {
        let mut engine = super::new_harper_engine();
        let phrase = "zzqxj.";
        let plain = engine.lint(phrase, -1, &config("American", &[]));
        assert!(plain
            .iter()
            .any(|lint| slice_utf16(phrase, lint.start, lint.end) == "zzqxj"));
        let hidden = engine.lint(phrase, -1, &config("American", &["ZZQXJ!"]));
        assert!(hidden
            .iter()
            .all(|lint| slice_utf16(phrase, lint.start, lint.end) != "zzqxj"));
    }

    #[test]
    fn negative_caret_keeps_the_open_token() {
        let mut engine = super::new_harper_engine();
        let bare = "zzqxj";
        let caret = i32::try_from(bare.encode_utf16().count()).unwrap();
        let hidden = engine.lint(bare, caret, &config("American", &[]));
        assert!(
            hidden
                .iter()
                .all(|lint| slice_utf16(bare, lint.start, lint.end) != "zzqxj"),
            "{}",
            summary(bare, &hidden)
        );
        let kept = engine.lint(bare, -1, &config("American", &[]));
        assert!(
            kept.iter()
                .any(|lint| slice_utf16(bare, lint.start, lint.end) == "zzqxj"),
            "{}",
            summary(bare, &kept)
        );
    }
}
