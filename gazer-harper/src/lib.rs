//! Harper lint engine for Gazer.
//!
//! This crate is MIT and links `harper-core` (Apache-2.0). Indexes on the
//! results are UTF-16 code units, matching `QString` and JavaScript strings.
//! Grouping, dialect names, ignored-word lines, and the open-token window come
//! from [`gazer_core`].

#![forbid(unsafe_code)]

mod preview;
mod suggest;

use std::collections::HashSet;
use std::sync::Arc;

use gazer_core::{HarperLintFilter, HarperLintGroup};
use harper_core::linting::LintGroup;
use harper_core::spell::{FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect, DictWordMetadata, Document};

use preview::sentence_preview;
use suggest::map_suggestions;

/// One Harper fix, already expressed as a UTF-16 replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionEdit {
    pub label: String,
    pub replacement: String,
    pub start_utf16: usize,
    pub end_utf16: usize,
}

/// One visible lint. `start_utf16` is inclusive and `end_utf16` is exclusive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lint {
    pub rule: String,
    pub kind: String,
    pub group: HarperLintGroup,
    pub message: String,
    pub start_utf16: usize,
    pub end_utf16: usize,
    pub suggestions: Vec<SuggestionEdit>,
}

/// A slice of the fix-all sentence. `marked` is an applied fix. `active` is
/// the fix for the latest lint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentencePiece {
    pub text: String,
    pub marked: bool,
    pub active: bool,
}

/// The sentence after the first suggestion of each non-overlapping lint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentencePreview {
    pub available: bool,
    pub phrase: String,
    pub pieces: Vec<SentencePiece>,
    pub applied_count: usize,
}

impl SentencePreview {
    fn unavailable() -> Self {
        Self {
            available: false,
            phrase: String::new(),
            pieces: Vec::new(),
            applied_count: 0,
        }
    }
}

/// What [`HarperEngine::lint`] returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintResult {
    pub lints: Vec<Lint>,
    pub preview: SentencePreview,
}

/// Dialect and category switches. Categories match desktop `HarperLintFilter`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintConfig {
    pub dialect: String,
    pub spelling: bool,
    pub grammar: bool,
    pub capitalization: bool,
    pub punctuation: bool,
    pub style: bool,
    pub ignored_words: Vec<String>,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            dialect: "American".to_owned(),
            spelling: true,
            grammar: true,
            capitalization: true,
            punctuation: true,
            style: false,
            ignored_words: Vec::new(),
        }
    }
}

/// Curated dictionary, cached, plus a lint group rebuilt only when the dialect
/// or the normalized ignored-word list changes.
pub struct HarperEngine {
    curated: Arc<FstDictionary>,
    dialect_name: String,
    ignored: Vec<String>,
    dict: Arc<MergedDictionary>,
    group: LintGroup,
    #[cfg(test)]
    generation: u64,
}

impl Default for HarperEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl HarperEngine {
    /// Loads the curated dictionary once and builds an American lint group.
    #[must_use]
    pub fn new() -> Self {
        let curated = FstDictionary::curated();
        let dialect_name = "American".to_owned();
        let ignored = Vec::new();
        let (dict, group) = build_group(&curated, &dialect_name, &ignored);
        Self {
            curated,
            dialect_name,
            ignored,
            dict,
            group,
            #[cfg(test)]
            generation: 1,
        }
    }

    /// How many times the merged dictionary and lint group have been built.
    #[cfg(test)]
    fn generation(&self) -> u64 {
        self.generation
    }

    /// Lint `phrase`. `caret_utf16` is a UTF-16 offset. Lints that overlap the
    /// unfinished token at that caret are dropped, matching desktop.
    #[must_use]
    pub fn lint(&mut self, phrase: &str, caret_utf16: usize, config: &LintConfig) -> LintResult {
        self.lint_at(phrase, Some(caret_utf16), config)
    }

    /// Spelling replacements for one word the person is still typing.
    ///
    /// Uses the American dialect and an empty dictionary. Empty when Harper
    /// does not treat `word` as a misspelling. Removals and copies of `word`
    /// itself are left out.
    #[must_use]
    pub fn spelling_replacements(&mut self, word: &str) -> Vec<String> {
        self.spelling_replacements_in(word, &LintConfig::default())
    }

    /// [`spelling_replacements`] with `base`'s dialect and ignored words.
    ///
    /// Category switches on `base` are ignored. Only spelling hits are kept.
    #[must_use]
    pub fn spelling_replacements_in(&mut self, word: &str, base: &LintConfig) -> Vec<String> {
        let word = word.trim();
        if word.is_empty() {
            return Vec::new();
        }
        let config = LintConfig {
            dialect: base.dialect.clone(),
            spelling: true,
            grammar: false,
            capitalization: false,
            punctuation: false,
            style: false,
            ignored_words: base.ignored_words.clone(),
        };
        let result = self.lint_all(word, &config);
        let mut out: Vec<String> = Vec::new();
        for lint in result.lints {
            if lint.group != HarperLintGroup::Spelling {
                continue;
            }
            for edit in lint.suggestions {
                let replacement = edit.replacement.trim().to_string();
                if replacement.is_empty() || replacement.eq_ignore_ascii_case(word) {
                    continue;
                }
                if out
                    .iter()
                    .any(|seen| seen.eq_ignore_ascii_case(&replacement))
                {
                    continue;
                }
                out.push(replacement);
                if out.len() == 5 {
                    return out;
                }
            }
        }
        out
    }

    /// Lint `phrase` without hiding the unfinished token.
    ///
    /// Desktop lints once this way, then `visibleHarperLints` drops that token
    /// again when the caret or the category switches change.
    #[must_use]
    pub fn lint_all(&mut self, phrase: &str, config: &LintConfig) -> LintResult {
        self.lint_at(phrase, None, config)
    }

    fn lint_at(
        &mut self,
        phrase: &str,
        caret_utf16: Option<usize>,
        config: &LintConfig,
    ) -> LintResult {
        self.sync(config);
        let filter = filter_of(config);
        let offsets = utf16_offsets(phrase);
        let open = match caret_utf16 {
            Some(caret) => {
                let caret = i32::try_from(caret).unwrap_or(i32::MAX);
                gazer_core::harper_open_token(phrase, caret)
            }
            None => gazer_core::HarperOpenToken {
                open: false,
                start: 0,
                end: 0,
            },
        };
        let ignored: HashSet<&str> = self.ignored.iter().map(String::as_str).collect();
        let doc = Document::new_plain_english(phrase, self.dict.as_ref());
        // `LintGroup::lint` flattens this map and drops the rule name. Walking
        // the map is the same curated run, with the rule kept.
        let organized = self.group.organized_lints(&doc);

        let mut lints = Vec::new();
        for (rule, found) in organized {
            for lint in found {
                let kind = lint.lint_kind.to_string_key();
                let group = gazer_core::harper_lint_group(&kind);
                if !gazer_core::harper_group_enabled(group, &filter) {
                    continue;
                }
                let start_utf16 = char_to_utf16(&offsets, lint.span.start);
                let end_utf16 = char_to_utf16(&offsets, lint.span.end);
                if end_utf16 <= start_utf16 {
                    continue;
                }
                if open.open && spans_overlap(start_utf16, end_utf16, open.start, open.end) {
                    continue;
                }
                if group == HarperLintGroup::Spelling {
                    let matched = utf16_slice(phrase, start_utf16, end_utf16);
                    if spelling_ignored(&matched, &ignored) {
                        continue;
                    }
                }
                lints.push(Lint {
                    rule: rule.clone(),
                    kind,
                    group,
                    message: lint.message,
                    start_utf16,
                    end_utf16,
                    suggestions: map_suggestions(start_utf16, end_utf16, &lint.suggestions),
                });
            }
        }
        lints.sort_by(|a, b| {
            a.start_utf16
                .cmp(&b.start_utf16)
                .then(a.end_utf16.cmp(&b.end_utf16))
                .then(a.rule.cmp(&b.rule))
        });
        let preview = sentence_preview(phrase, &lints);
        LintResult { lints, preview }
    }

    fn sync(&mut self, config: &LintConfig) {
        let dialect_name = gazer_core::canonical_harper_dialect(&config.dialect).to_owned();
        let ignored = gazer_core::harper_dictionary_lines(&config.ignored_words);
        if dialect_name == self.dialect_name && ignored == self.ignored {
            return;
        }
        self.dialect_name = dialect_name;
        self.ignored = ignored;
        let (dict, group) = build_group(&self.curated, &self.dialect_name, &self.ignored);
        self.dict = dict;
        self.group = group;
        #[cfg(test)]
        {
            self.generation = self.generation.saturating_add(1);
        }
    }
}

fn build_group(
    curated: &Arc<FstDictionary>,
    dialect_name: &str,
    ignored: &[String],
) -> (Arc<MergedDictionary>, LintGroup) {
    let mut personal = MutableDictionary::new();
    for word in ignored {
        personal.append_word_str(word, DictWordMetadata::default());
    }
    let mut merged = MergedDictionary::new();
    // `Arc::clone` will not coerce. Name the concrete `Arc` first.
    let curated: Arc<FstDictionary> = Arc::clone(curated);
    let personal: Arc<MutableDictionary> = Arc::new(personal);
    merged.add_dictionary(curated);
    merged.add_dictionary(personal);
    let merged = Arc::new(merged);
    let group = LintGroup::new_curated(Arc::clone(&merged), map_dialect(dialect_name));
    (merged, group)
}

fn map_dialect(name: &str) -> Dialect {
    match name {
        "British" => Dialect::British,
        "Canadian" => Dialect::Canadian,
        "Australian" => Dialect::Australian,
        "Indian" => Dialect::Indian,
        _ => Dialect::American,
    }
}

fn filter_of(config: &LintConfig) -> HarperLintFilter {
    HarperLintFilter {
        spelling: config.spelling,
        grammar: config.grammar,
        capitalization: config.capitalization,
        punctuation: config.punctuation,
        style: config.style,
    }
}

/// UTF-16 offset of each Unicode scalar, plus one past the end.
fn utf16_offsets(text: &str) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(text.chars().count() + 1);
    offsets.push(0);
    let mut units = 0usize;
    for ch in text.chars() {
        units += ch.len_utf16();
        offsets.push(units);
    }
    offsets
}

fn char_to_utf16(offsets: &[usize], char_index: usize) -> usize {
    offsets
        .get(char_index)
        .copied()
        .or_else(|| offsets.last().copied())
        .unwrap_or(0)
}

fn utf16_slice(text: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = start.min(units.len());
    let end = end.max(start).min(units.len());
    String::from_utf16(&units[start..end])
        .unwrap_or_else(|_| String::from_utf16_lossy(&units[start..end]))
}

fn spans_overlap(start: usize, end: usize, open_start: i32, open_end: i32) -> bool {
    if open_end <= open_start || open_start < 0 {
        return false;
    }
    let open_start = open_start as usize;
    let open_end = open_end as usize;
    start < open_end && open_start < end
}

/// Desktop `visibleHarperLints` drops a spelling hit whose first token is already ignored.
fn spelling_ignored(matched: &str, ignored: &HashSet<&str>) -> bool {
    let lines = gazer_core::harper_dictionary_lines(&[matched.to_owned()]);
    lines
        .first()
        .is_some_and(|word| !word.is_empty() && ignored.contains(word.as_str()))
}

#[cfg(test)]
mod tests {
    use super::{utf16_slice, HarperEngine, LintConfig};
    use gazer_core::HarperLintGroup;
    use std::collections::BTreeSet;

    fn end_of(phrase: &str) -> usize {
        phrase.encode_utf16().count()
    }

    fn engine() -> HarperEngine {
        HarperEngine::new()
    }

    fn all_on() -> LintConfig {
        LintConfig {
            spelling: true,
            grammar: true,
            capitalization: true,
            punctuation: true,
            style: true,
            ..LintConfig::default()
        }
    }

    fn groups(engine: &mut HarperEngine, phrase: &str, config: &LintConfig) -> BTreeSet<String> {
        engine
            .lint(phrase, end_of(phrase), config)
            .lints
            .iter()
            .map(|lint| lint.group.name().to_owned())
            .collect()
    }

    fn assert_toggle(phrase: &str, group: HarperLintGroup, set: impl Fn(&mut LintConfig, bool)) {
        let mut engine = engine();
        let mut on = all_on();
        set(&mut on, true);
        let name = group.name();
        assert!(
            groups(&mut engine, phrase, &on).contains(name),
            "{phrase:?} with {name} on: {:?}",
            groups(&mut engine, phrase, &on)
        );
        let mut off = on.clone();
        set(&mut off, false);
        assert!(
            !groups(&mut engine, phrase, &off).contains(name),
            "{phrase:?} with {name} off: {:?}",
            groups(&mut engine, phrase, &off)
        );
    }

    #[test]
    fn american_and_british_color() {
        let mut engine = engine();
        let colour = "Do you like the colour?";
        let mut american = LintConfig::default();
        let mut british = LintConfig {
            dialect: "british".to_owned(),
            ..LintConfig::default()
        };
        let american_lints = engine.lint(colour, end_of(colour), &american);
        let british_lints = engine.lint(colour, end_of(colour), &british);
        assert!(
            american_lints
                .lints
                .iter()
                .any(|lint| { utf16_slice(colour, lint.start_utf16, lint.end_utf16) == "colour" }),
            "{:?}",
            american_lints.lints
        );
        assert!(
            british_lints.lints.iter().all(|lint| utf16_slice(
                colour,
                lint.start_utf16,
                lint.end_utf16
            ) != "colour"),
            "{:?}",
            british_lints.lints
        );

        let color = "Do you like the color?";
        american.dialect = "Klingon".to_owned();
        british.dialect = "British".to_owned();
        let american_color = engine.lint(color, end_of(color), &american);
        let british_color = engine.lint(color, end_of(color), &british);
        assert!(american_color
            .lints
            .iter()
            .all(|lint| { utf16_slice(color, lint.start_utf16, lint.end_utf16) != "color" }));
        assert!(british_color
            .lints
            .iter()
            .any(|lint| { utf16_slice(color, lint.start_utf16, lint.end_utf16) == "color" }));
    }

    #[test]
    fn category_toggles() {
        assert_toggle("teh.", HarperLintGroup::Spelling, |config, on| {
            config.spelling = on;
        });
        assert_toggle(
            "Did they forked the repo?",
            HarperLintGroup::Grammar,
            |config, on| config.grammar = on,
        );
        assert_toggle(
            "First of all, i am not happy with this.",
            HarperLintGroup::Capitalization,
            |config, on| config.capitalization = on,
        );
        assert_toggle(
            "cats,dogs run today.",
            HarperLintGroup::Punctuation,
            |config, on| {
                config.punctuation = on;
            },
        );
        assert_toggle(
            "This is is a test.",
            HarperLintGroup::Style,
            |config, on| {
                config.style = on;
            },
        );
    }

    #[test]
    fn style_defaults_off_and_spelling_defaults_on() {
        let mut engine = engine();
        let style = "This is is a test.";
        let defaults = LintConfig::default();
        assert!(!defaults.style);
        assert!(defaults.spelling);
        assert!(!groups(&mut engine, style, &defaults).contains("Style"));
        let mut styled = defaults.clone();
        styled.style = true;
        assert!(groups(&mut engine, style, &styled).contains("Style"));
        assert!(groups(&mut engine, "teh.", &defaults).contains("Spelling"));
    }

    #[test]
    fn ignored_words_suppress_spelling() {
        let mut engine = engine();
        let phrase = "zzqxj.";
        let plain = engine.lint(phrase, end_of(phrase), &LintConfig::default());
        assert!(
            plain.lints.iter().any(|lint| {
                lint.group == HarperLintGroup::Spelling
                    && utf16_slice(phrase, lint.start_utf16, lint.end_utf16) == "zzqxj"
            }),
            "{:?}",
            plain.lints
        );
        let ignored = LintConfig {
            ignored_words: vec!["ZZQXJ!".to_owned()],
            ..LintConfig::default()
        };
        let hidden = engine.lint(phrase, end_of(phrase), &ignored);
        assert!(
            hidden
                .lints
                .iter()
                .all(|lint| { utf16_slice(phrase, lint.start_utf16, lint.end_utf16) != "zzqxj" }),
            "{:?}",
            hidden.lints
        );
    }

    #[test]
    fn lint_all_keeps_the_open_token() {
        let mut engine = engine();
        let bare = "zzqxj";
        let config = LintConfig::default();
        let hidden = engine.lint(bare, end_of(bare), &config);
        assert!(hidden.lints.is_empty(), "{:?}", hidden.lints);
        let kept = engine.lint_all(bare, &config);
        assert!(
            kept.lints.iter().any(|lint| {
                lint.group == HarperLintGroup::Spelling
                    && utf16_slice(bare, lint.start_utf16, lint.end_utf16) == "zzqxj"
            }),
            "{:?}",
            kept.lints
        );
    }

    #[test]
    fn open_token_at_the_caret_is_suppressed() {
        let mut engine = engine();
        let config = LintConfig::default();
        let bare = "zzqxj";
        let hidden = engine.lint(bare, bare.len(), &config);
        assert!(hidden.lints.is_empty(), "{:?}", hidden.lints);
        let inside = engine.lint(bare, 2, &config);
        assert!(inside.lints.is_empty(), "{:?}", inside.lints);
        let before = engine.lint(bare, 0, &config);
        assert!(
            before
                .lints
                .iter()
                .any(|lint| lint.group == HarperLintGroup::Spelling),
            "{:?}",
            before.lints
        );
        let closed = "zzqxj.";
        let shown = engine.lint(closed, end_of(closed), &config);
        assert!(
            shown
                .lints
                .iter()
                .any(|lint| { utf16_slice(closed, lint.start_utf16, lint.end_utf16) == "zzqxj" }),
            "{:?}",
            shown.lints
        );
    }

    #[test]
    fn emoji_spans_are_utf16_code_units() {
        let mut engine = engine();
        // A closer after the word, or the caret treats `colour` as unfinished.
        let phrase = "😀 colour.";
        let result = engine.lint(phrase, end_of(phrase), &LintConfig::default());
        let colour = result
            .lints
            .iter()
            .find(|lint| utf16_slice(phrase, lint.start_utf16, lint.end_utf16) == "colour")
            .unwrap_or_else(|| panic!("{phrase:?} -> {:?}", result.lints));
        // The emoji is one scalar and two UTF-16 units, then a space.
        assert_eq!(colour.start_utf16, 3);
        assert_eq!(colour.end_utf16, 9);
        assert_ne!(colour.start_utf16, 2);
    }

    #[test]
    fn spelling_replacements_offer_the_for_teh() {
        let mut engine = engine();
        let hits = engine.spelling_replacements("teh");
        assert!(
            hits.iter().any(|hit| hit.eq_ignore_ascii_case("the")),
            "expected the among {hits:?}"
        );
        assert!(engine.spelling_replacements("the").is_empty());
    }

    #[test]
    fn spelling_replacements_in_uses_the_dialect_and_the_dictionary() {
        let mut engine = engine();
        let british = LintConfig {
            dialect: "British".to_owned(),
            ..LintConfig::default()
        };
        assert!(
            engine
                .spelling_replacements_in("colour", &british)
                .is_empty(),
            "British keeps colour"
        );
        let ignored = LintConfig {
            ignored_words: vec!["teh".to_owned()],
            ..LintConfig::default()
        };
        assert!(engine.spelling_replacements_in("teh", &ignored).is_empty());
        assert!(engine
            .spelling_replacements("colour")
            .iter()
            .any(|hit| hit.eq_ignore_ascii_case("color")));
    }

    #[test]
    fn spelling_suggestion_is_a_replacement() {
        let mut engine = engine();
        let phrase = "Do you like the colour?";
        let result = engine.lint(phrase, end_of(phrase), &LintConfig::default());
        let colour = result
            .lints
            .iter()
            .find(|lint| utf16_slice(phrase, lint.start_utf16, lint.end_utf16) == "colour")
            .unwrap_or_else(|| panic!("{:?}", result.lints));
        let suggestion = colour.suggestions.first().expect("colour suggestion");
        assert_eq!(suggestion.replacement, "color");
        assert_eq!(suggestion.label, "color");
        assert_eq!(suggestion.start_utf16, colour.start_utf16);
        assert_eq!(suggestion.end_utf16, colour.end_utf16);
    }

    #[test]
    fn preview_marks_two_length_changing_fixes() {
        let mut engine = engine();
        let phrase = "I like the colour and my favourite hat.";
        let result = engine.lint(phrase, end_of(phrase), &LintConfig::default());
        let preview = &result.preview;
        assert!(preview.available, "{:?}", result.lints);
        assert_eq!(preview.phrase, "I like the color and my favorite hat.");
        assert!(preview.applied_count >= 2);
        let marked: Vec<_> = preview
            .pieces
            .iter()
            .filter(|piece| piece.marked)
            .map(|piece| piece.text.as_str())
            .collect();
        assert_eq!(marked, ["color", "favorite"]);
        let active: Vec<_> = preview
            .pieces
            .iter()
            .filter(|piece| piece.active)
            .map(|piece| piece.text.as_str())
            .collect();
        assert_eq!(active, ["favorite"]);
        let joined: String = preview
            .pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect();
        assert_eq!(joined, preview.phrase);
    }

    #[test]
    fn dictionary_rebuilds_only_when_dialect_or_words_change() {
        let mut engine = engine();
        let start = engine.generation();
        let _ = engine.lint("teh.", 4, &LintConfig::default());
        assert_eq!(engine.generation(), start);

        let mut british = LintConfig {
            dialect: "British".to_owned(),
            ..LintConfig::default()
        };
        let _ = engine.lint("teh.", 4, &british);
        assert!(engine.generation() > start);
        let after_dialect = engine.generation();

        british.ignored_words = vec!["zzqxj".to_owned()];
        let _ = engine.lint("zzqxj.", 6, &british);
        assert!(engine.generation() > after_dialect);
        let after_words = engine.generation();

        british.style = true;
        british.ignored_words = vec!["ZZQXJ".to_owned()];
        let _ = engine.lint("zzqxj.", 6, &british);
        assert_eq!(engine.generation(), after_words);
    }
}
