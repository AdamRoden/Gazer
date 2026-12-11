//! Language Control rules shared with desktop Harper.
//!
//! Offsets are UTF-16 code units, matching `QString`. Word characters follow
//! `QChar` on one code unit: a letter (general category L*), a decimal digit
//! (Nd), `'`, or `-`. A surrogate is never a word character, so a character
//! outside the BMP is not one either. Closers are the ASCII characters
//! space, `.`, `?`, and `!`.
//!
//! `QString::toLower` walks one scalar at a time and does not apply the
//! context-sensitive final-sigma rule. `QChar::toLower` keeps the original
//! unit when the lowercase form grows. Case-insensitive compare uses Unicode
//! casefold, which is what `QString::compare(..., Qt::CaseInsensitive)` does.
//! Trimming uses [`crate::is_qt_space`], not Rust's Unicode whitespace.

use std::collections::HashSet;

mod tables;

/// Personal dictionary cap. Same value as desktop `kMaxHarperDictionary`.
pub const MAX_HARPER_DICTIONARY: usize = 2000;
/// Abbreviation cap. Same value as desktop `kMaxHarperReplacements`.
pub const MAX_HARPER_REPLACEMENTS: usize = 64;
/// Lines written for harper-ls. Same value as the desktop dictionary-file cap.
pub const MAX_HARPER_DICTIONARY_LINES: usize = 5000;

/// Harper dialect names, in desktop order. Unknown input becomes the first one.
pub const HARPER_DIALECTS: [&str; 5] = ["American", "British", "Canadian", "Australian", "Indian"];

/// One abbreviation. `from` keeps the typed case; matching is case-insensitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarperReplacement {
    pub from: String,
    pub to: String,
}

/// A hit from [`match_harper_auto_replace`]. Offsets are UTF-16 code units.
/// `matched` false leaves `start`, `end`, and `text` empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarperAutoReplace {
    pub matched: bool,
    pub start: i32,
    pub end: i32,
    pub text: String,
}

/// The unfinished token at a caret. Offsets are UTF-16 code units.
/// `open` false leaves `start` and `end` at 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarperOpenToken {
    pub open: bool,
    pub start: i32,
    pub end: i32,
}

/// Which Language Control switch a Harper lint kind or rule name belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarperLintGroup {
    Spelling,
    Grammar,
    Capitalization,
    Punctuation,
    Style,
}

impl HarperLintGroup {
    /// Desktop group name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Spelling => "Spelling",
            Self::Grammar => "Grammar",
            Self::Capitalization => "Capitalization",
            Self::Punctuation => "Punctuation",
            Self::Style => "Style",
        }
    }

    /// `name()` parsed back. Anything else is not a group.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Spelling" => Some(Self::Spelling),
            "Grammar" => Some(Self::Grammar),
            "Capitalization" => Some(Self::Capitalization),
            "Punctuation" => Some(Self::Punctuation),
            "Style" => Some(Self::Style),
            _ => None,
        }
    }
}

/// Which lint groups are shown. Style is off until the user turns it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarperLintFilter {
    pub spelling: bool,
    pub grammar: bool,
    pub capitalization: bool,
    pub punctuation: bool,
    pub style: bool,
}

impl Default for HarperLintFilter {
    fn default() -> Self {
        Self {
            spelling: true,
            grammar: true,
            capitalization: true,
            punctuation: true,
            style: false,
        }
    }
}

/// Known dialect name, or American when `raw` is empty or not a Harper dialect.
#[must_use]
pub fn canonical_harper_dialect(raw: &str) -> &'static str {
    let trimmed = qt_trim(raw);
    let key = casefold_str(trimmed);
    for name in HARPER_DIALECTS {
        if key == casefold_str(name) {
            return name;
        }
    }
    HARPER_DIALECTS[0]
}

/// `QChar` letter or digit, or ASCII `'` / `-`. Supplementary scalars are not.
#[must_use]
pub fn harper_is_word_char(c: char) -> bool {
    let Ok(unit) = u16::try_from(u32::from(c)) else {
        return false;
    };
    word_unit(unit)
}

/// ASCII space, `.`, `?`, or `!`.
#[must_use]
pub fn harper_is_closer(c: char) -> bool {
    matches!(c, ' ' | '.' | '?' | '!')
}

/// Every UTF-16 unit is a Harper word character. Empty text is not a token.
#[must_use]
pub fn harper_is_word_token(text: &str) -> bool {
    let units = encode(text);
    !units.is_empty() && units.iter().copied().all(word_unit)
}

/// Lowercase, unique, in-order dictionary words. Drops anything that is not one token.
#[must_use]
pub fn normalize_harper_dictionary(words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in words {
        let word = qt_to_lower(qt_trim(raw));
        if !harper_is_word_token(&word) || !seen.insert(word.clone()) {
            continue;
        }
        out.push(word);
        if out.len() >= MAX_HARPER_DICTIONARY {
            break;
        }
    }
    out
}

/// Trimmed abbreviations. The first casing of a short form wins. `from` stays as typed.
#[must_use]
pub fn normalize_harper_replacements(rules: &[HarperReplacement]) -> Vec<HarperReplacement> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for rule in rules {
        let from = qt_trim(&rule.from).to_owned();
        let to = qt_trim(&rule.to).to_owned();
        let key = qt_to_lower(&from);
        if !harper_is_word_token(&from) || to.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(HarperReplacement { from, to });
        if out.len() >= MAX_HARPER_REPLACEMENTS {
            break;
        }
    }
    out
}

/// One dictionary token per line: simple-lowercased, split on non-word units, unique.
#[must_use]
pub fn harper_dictionary_lines(words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in words {
        let mut token = Vec::new();
        for unit in raw.encode_utf16() {
            if word_unit(unit) {
                token.push(simple_lower_unit(unit));
            } else {
                push_dict_token(&mut token, &mut out, &mut seen);
            }
        }
        push_dict_token(&mut token, &mut out, &mut seen);
        if out.len() >= MAX_HARPER_DICTIONARY_LINES {
            break;
        }
    }
    out
}

/// The word being typed, if the caret is inside it or at its end with no closer after it.
#[must_use]
pub fn harper_open_token(phrase: &str, caret: i32) -> HarperOpenToken {
    let units = encode(phrase);
    let n = len_i32(units.len());
    let caret = clamp_i32(caret, 0, n);
    let mut i = 0i32;
    while i < n {
        if !word_unit(units[at(i)]) {
            i += 1;
            continue;
        }
        let word_start = i;
        while i < n && word_unit(units[at(i)]) {
            i += 1;
        }
        let word_end = i;
        let inside = caret > word_start && caret < word_end;
        let unfinished = caret == word_end && (word_end == n || !closer_unit(units[at(word_end)]));
        if inside || unfinished {
            return HarperOpenToken {
                open: true,
                start: word_start,
                end: word_end,
            };
        }
    }
    HarperOpenToken {
        open: false,
        start: 0,
        end: 0,
    }
}

/// Expand one abbreviation when `inserted` is a single closer. The closer is not in `phrase` yet.
#[must_use]
pub fn match_harper_auto_replace(
    phrase: &str,
    caret: i32,
    inserted: &str,
    rules: &[HarperReplacement],
) -> HarperAutoReplace {
    let inserted_units = encode(inserted);
    if inserted_units.len() != 1 || !closer_unit(inserted_units[0]) {
        return unmatched();
    }
    let units = encode(phrase);
    let n = len_i32(units.len());
    if caret < 0 || caret > n {
        return unmatched();
    }
    let mut start = caret;
    while start > 0 && word_unit(units[at(start - 1)]) {
        start -= 1;
    }
    if start == caret {
        return unmatched();
    }
    let token_fold = casefold_units(&units[at(start)..at(caret)]);
    let mut best: Option<&HarperReplacement> = None;
    let mut best_len = 0usize;
    for rule in rules {
        if !harper_is_word_token(&rule.from) || qt_trim(&rule.to).is_empty() {
            continue;
        }
        if casefold_str(&rule.from) != token_fold {
            continue;
        }
        let from_len = rule.from.encode_utf16().count();
        if best.is_none() || from_len > best_len {
            best = Some(rule);
            best_len = from_len;
        }
    }
    let Some(rule) = best else {
        return unmatched();
    };
    let mut text = qt_trim(&rule.to).to_owned();
    let Some(closer) = char::from_u32(u32::from(inserted_units[0])) else {
        return unmatched();
    };
    text.push(closer);
    HarperAutoReplace {
        matched: true,
        start,
        end: caret,
        text,
    }
}

/// Lint kind or rule name, case-insensitive. A name that is not in the table is grammar.
#[must_use]
pub fn harper_lint_group(kind_or_rule: &str) -> HarperLintGroup {
    let key = casefold_str(qt_trim(kind_or_rule));
    for (name, group) in RULE_GROUPS {
        if key == casefold_str(name) {
            return *group;
        }
    }
    HarperLintGroup::Grammar
}

/// Whether `filter` shows lints in `group`.
#[must_use]
pub fn harper_group_enabled(group: HarperLintGroup, filter: &HarperLintFilter) -> bool {
    match group {
        HarperLintGroup::Spelling => filter.spelling,
        HarperLintGroup::Grammar => filter.grammar,
        HarperLintGroup::Capitalization => filter.capitalization,
        HarperLintGroup::Punctuation => filter.punctuation,
        HarperLintGroup::Style => filter.style,
    }
}

/// Exact lint-kind and rule names from desktop `kRuleGroups`. ASCII sorted.
const RULE_GROUPS: &[(&str, HarperLintGroup)] = &[
    ("AvoidCurses", HarperLintGroup::Style),
    ("BoringWords", HarperLintGroup::Style),
    ("BoundaryError", HarperLintGroup::Punctuation),
    ("Capitalization", HarperLintGroup::Capitalization),
    (
        "CapitalizePersonalPronouns",
        HarperLintGroup::Capitalization,
    ),
    ("Eggcorn", HarperLintGroup::Spelling),
    ("EllipsisLength", HarperLintGroup::Punctuation),
    ("Enhancement", HarperLintGroup::Style),
    ("Formatting", HarperLintGroup::Punctuation),
    ("LongSentences", HarperLintGroup::Style),
    ("Malapropism", HarperLintGroup::Spelling),
    ("Miscellaneous", HarperLintGroup::Style),
    ("Nonstandard", HarperLintGroup::Style),
    (
        "NumberSuffixCapitalization",
        HarperLintGroup::Capitalization,
    ),
    ("Punctuation", HarperLintGroup::Punctuation),
    ("QuoteSpacing", HarperLintGroup::Punctuation),
    ("Readability", HarperLintGroup::Style),
    ("Redundancy", HarperLintGroup::Style),
    ("Regionalism", HarperLintGroup::Style),
    ("RepeatedWords", HarperLintGroup::Style),
    ("Repetition", HarperLintGroup::Style),
    ("SentenceCapitalization", HarperLintGroup::Capitalization),
    ("Spaces", HarperLintGroup::Punctuation),
    ("SpellCheck", HarperLintGroup::Spelling),
    ("SpelledNumbers", HarperLintGroup::Style),
    ("Spelling", HarperLintGroup::Spelling),
    ("Style", HarperLintGroup::Style),
    ("Typo", HarperLintGroup::Spelling),
    ("UnclosedQuotes", HarperLintGroup::Punctuation),
    ("WrongApostrophe", HarperLintGroup::Punctuation),
];

fn push_dict_token(token: &mut Vec<u16>, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    if token.is_empty() {
        return;
    }
    let text = units_to_string(token);
    token.clear();
    if seen.contains(&text) || out.len() >= MAX_HARPER_DICTIONARY_LINES {
        return;
    }
    seen.insert(text.clone());
    out.push(text);
}

fn unmatched() -> HarperAutoReplace {
    HarperAutoReplace {
        matched: false,
        start: 0,
        end: 0,
        text: String::new(),
    }
}

fn word_unit(unit: u16) -> bool {
    let Some(ch) = char::from_u32(u32::from(unit)) else {
        return false;
    };
    ch == '\'' || ch == '-' || is_decimal_digit(ch) || is_qt_letter(ch)
}

fn closer_unit(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(harper_is_closer)
}

fn is_qt_letter(ch: char) -> bool {
    let cp = u32::from(ch);
    ch.is_alphabetic() && !tables::in_ranges(cp, tables::NON_LETTER_ALPHABETIC)
}

fn is_decimal_digit(ch: char) -> bool {
    tables::in_ranges(u32::from(ch), tables::DECIMAL_DIGITS)
}

/// `QString::toLower`: one scalar at a time, so final sigma stays `σ`.
fn qt_to_lower(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        out.extend(ch.to_lowercase());
    }
    out
}

/// `QChar::toLower`. A mapping that grows keeps the original unit.
fn simple_lower_unit(unit: u16) -> u16 {
    let Some(ch) = char::from_u32(u32::from(unit)) else {
        return unit;
    };
    let mut lower = ch.to_lowercase();
    let Some(first) = lower.next() else {
        return unit;
    };
    if lower.next().is_some() {
        return unit;
    }
    let mut buf = [0u16; 2];
    let encoded = first.encode_utf16(&mut buf);
    if encoded.len() == 1 {
        encoded[0]
    } else {
        unit
    }
}

fn casefold_str(text: &str) -> Vec<u16> {
    let mut out = Vec::new();
    for unit in text.encode_utf16() {
        append_casefold_unit(unit, &mut out);
    }
    out
}

fn casefold_units(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    for &unit in units {
        append_casefold_unit(unit, &mut out);
    }
    out
}

fn append_casefold_unit(unit: u16, out: &mut Vec<u16>) {
    let cp = u32::from(unit);
    if let Ok(index) = tables::CASEFOLD_SPECIAL.binary_search_by_key(&cp, |row| row.0) {
        push_str_units(tables::CASEFOLD_SPECIAL[index].1, out);
        return;
    }
    let Some(ch) = char::from_u32(cp) else {
        out.push(unit);
        return;
    };
    for folded in ch.to_lowercase() {
        push_char_units(folded, out);
    }
}

fn qt_trim(text: &str) -> &str {
    let mut start = 0;
    for ch in text.chars() {
        if !is_qt_space_char(ch) {
            break;
        }
        start += ch.len_utf8();
    }
    let mut end = text.len();
    while end > start {
        let Some(ch) = text[start..end].chars().next_back() else {
            break;
        };
        if !is_qt_space_char(ch) {
            break;
        }
        end -= ch.len_utf8();
    }
    &text[start..end]
}

fn is_qt_space_char(ch: char) -> bool {
    u16::try_from(u32::from(ch)).is_ok_and(crate::is_qt_space)
}

fn push_str_units(text: &str, out: &mut Vec<u16>) {
    out.extend(text.encode_utf16());
}

fn push_char_units(ch: char, out: &mut Vec<u16>) {
    let mut buf = [0u16; 2];
    out.extend_from_slice(ch.encode_utf16(&mut buf));
}

fn encode(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn units_to_string(units: &[u16]) -> String {
    String::from_utf16(units).unwrap_or_else(|_| String::from_utf16_lossy(units))
}

fn len_i32(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

fn at(index: i32) -> usize {
    usize::try_from(index).unwrap_or(0)
}

fn clamp_i32(value: i32, lo: i32, hi: i32) -> i32 {
    value.max(lo).min(hi)
}

#[cfg(test)]
mod tests {
    use super::{
        harper_dictionary_lines, harper_is_word_char, normalize_harper_dictionary,
        normalize_harper_replacements, HarperReplacement, MAX_HARPER_DICTIONARY,
        MAX_HARPER_DICTIONARY_LINES, MAX_HARPER_REPLACEMENTS, RULE_GROUPS,
    };

    #[test]
    fn rule_names_are_ascii_sorted_and_unique() {
        for pair in RULE_GROUPS.windows(2) {
            assert!(pair[0].0 < pair[1].0, "{} then {}", pair[0].0, pair[1].0);
        }
        assert_eq!(RULE_GROUPS.len(), 30);
    }

    #[test]
    fn tables_are_sorted_and_do_not_overlap() {
        assert_sorted(super::tables::NON_LETTER_ALPHABETIC);
        assert_sorted(super::tables::DECIMAL_DIGITS);
        for pair in super::tables::CASEFOLD_SPECIAL.windows(2) {
            assert!(pair[0].0 < pair[1].0);
        }
    }

    fn assert_sorted(ranges: &[(u32, u32)]) {
        for pair in ranges.windows(2) {
            assert!(pair[0].0 <= pair[0].1);
            assert!(pair[0].1 < pair[1].0);
        }
        if let Some(last) = ranges.last() {
            assert!(last.0 <= last.1);
        }
    }

    #[test]
    fn word_char_matches_qt_classes() {
        assert!(harper_is_word_char('é'));
        assert!(harper_is_word_char('字'));
        assert!(harper_is_word_char('５'));
        assert!(harper_is_word_char('\''));
        assert!(harper_is_word_char('-'));
        assert!(!harper_is_word_char('²'));
        assert!(!harper_is_word_char('Ⅳ'));
        assert!(!harper_is_word_char('①'));
        assert!(!harper_is_word_char('\u{24B6}'));
        assert!(!harper_is_word_char('\u{0897}'));
        assert!(!harper_is_word_char('😀'));
        assert!(!harper_is_word_char('\u{2019}'));
    }

    #[test]
    fn caps_drop_the_rest_and_ignore_duplicates() {
        assert_eq!(MAX_HARPER_DICTIONARY, 2000);
        assert_eq!(MAX_HARPER_REPLACEMENTS, 64);
        assert_eq!(MAX_HARPER_DICTIONARY_LINES, 5000);

        let mut words: Vec<String> = (0..2005).map(|i| format!("w{i}")).collect();
        words.insert(0, "  W0 ".to_owned());
        words.insert(1, "no way".to_owned());
        let dict = normalize_harper_dictionary(&words);
        assert_eq!(dict.len(), 2000);
        assert_eq!(dict[0], "w0");
        assert_eq!(dict[1999], "w1999");

        let mut rules: Vec<HarperReplacement> = (0..70)
            .map(|i| HarperReplacement {
                from: format!("a{i}"),
                to: format!("b{i}"),
            })
            .collect();
        rules.insert(
            0,
            HarperReplacement {
                from: " A0 ".to_owned(),
                to: " kept ".to_owned(),
            },
        );
        let kept = normalize_harper_replacements(&rules);
        assert_eq!(kept.len(), 64);
        assert_eq!(kept[0].from, "A0");
        assert_eq!(kept[0].to, "kept");
        assert_eq!(kept[63].from, "a63");
        assert_eq!(kept[63].to, "b63");

        let lines_in: Vec<String> = (0..5002).map(|i| format!("w{i}")).collect();
        let lines = harper_dictionary_lines(&lines_in);
        assert_eq!(lines.len(), 5000);
        assert_eq!(lines[0], "w0");
        assert_eq!(lines[4999], "w4999");
    }
}
