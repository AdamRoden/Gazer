//! The phrase bank both apps share.
//!
//! Lines come from the desktop starter sentences plus `data/spoken.txt`.
//! A line this person speaks later is added to the same bank.

use std::sync::{Mutex, OnceLock};

use crate::phrase::PhraseBank;
use crate::tokenize::{normalize_word, prefix_matches, query_at};

const STARTERS: &str = include_str!("../../resources/predict/starter-sentences.txt");
const SPOKEN: &str = include_str!("../data/spoken.txt");

fn bank() -> &'static Mutex<PhraseBank> {
    static BANK: OnceLock<Mutex<PhraseBank>> = OnceLock::new();
    BANK.get_or_init(|| {
        let mut phrases = PhraseBank::from_lines(&corpus_lines());
        phrases.allow_words(gazer_core::proper_name_list().iter().copied());
        Mutex::new(phrases)
    })
}

fn corpus_lines() -> Vec<String> {
    let mut lines = Vec::new();
    for source in [STARTERS, SPOKEN] {
        for line in source.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            lines.push(line.to_string());
        }
    }
    lines
}

/// Ask Harper only when the word list is shorter than this.
pub const SPELL_BELOW: usize = 5;

/// The open word at `caret`, already normalized. Empty when the caret is not inside a word.
pub fn open_prefix(text: &str, caret: i32) -> String {
    query_at(text, caret).prefix
}

/// Phrase hits stay in front. Completions fill up to `limit`. Corrections are added
/// only while the row is shorter than [`SPELL_BELOW`].
pub fn merge_fills(
    mut words: Vec<String>,
    completions: &[String],
    corrections: &[String],
    limit: usize,
) -> Vec<String> {
    if limit < words.len() {
        words.truncate(limit);
    }
    push_unique(&mut words, completions, limit);
    if words.len() < SPELL_BELOW {
        push_unique(&mut words, corrections, SPELL_BELOW.min(limit));
    }
    words
}

/// Split `extra` with [`prefix_matches`]. A word that continues `prefix` is a completion.
/// Anything else is a correction. An empty prefix leaves `words` unchanged.
pub fn merge_extra(
    words: Vec<String>,
    extra: &[String],
    prefix: &str,
    limit: usize,
) -> Vec<String> {
    let prefix = normalize_word(prefix);
    if prefix.is_empty() {
        return merge_fills(words, &[], &[], limit);
    }
    let mut completions = Vec::new();
    let mut corrections = Vec::new();
    for word in extra {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            continue;
        }
        let norm = normalize_word(trimmed);
        if !norm.is_empty() && prefix_matches(&norm, &prefix) {
            completions.push(trimmed.to_string());
        } else {
            corrections.push(trimmed.to_string());
        }
    }
    merge_fills(words, &completions, &corrections, limit)
}

fn push_unique(words: &mut Vec<String>, extra: &[String], limit: usize) {
    for word in extra {
        let word = word.trim();
        if word.is_empty() || words.iter().any(|seen| seen.eq_ignore_ascii_case(word)) {
            continue;
        }
        words.push(word.to_string());
        if words.len() >= limit {
            break;
        }
    }
}

/// Spelling corrections use the same cap as [`merge_fills`].
pub fn merge_spelling(words: Vec<String>, spelling: &[String], limit: usize) -> Vec<String> {
    merge_fills(words, &[], spelling, limit)
}

/// How many saved lines a process teaches itself. Older lines stay in the file.
pub const MAX_USER_LINES: usize = 4000;

/// Add the newest saved lines in `text` to the shared bank.
///
/// Blank lines and `#` comments are skipped. Only the last [`MAX_USER_LINES`] count.
pub fn load_user_lines(text: &str) {
    let lines = newest_saved_lines(text, MAX_USER_LINES);
    for line in lines {
        note_line(line);
    }
}

fn newest_saved_lines(text: &str, max: usize) -> Vec<&str> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let start = lines.len().saturating_sub(max);
    lines[start..].to_vec()
}

/// Next words for the phrase to the left of `caret`. Casing is already applied.
pub fn suggest(text: &str, caret: i32, limit: usize) -> Vec<String> {
    let query = query_at(text, caret);
    let phrases = bank().lock().unwrap_or_else(|err| err.into_inner());
    phrases.suggestions(&query.sentence, &query.prefix, query.sentence_start, limit)
}

/// True when `word` is in the starter sentences or `spoken.txt`, not a line added later.
pub fn is_shipped_word(word: &str) -> bool {
    let phrases = bank().lock().unwrap_or_else(|err| err.into_inner());
    phrases.is_shipped_word(word)
}

/// Add real words the host already trusts: a lexicon, or the spelling dictionary.
pub fn allow_words(words: &[String]) {
    let mut phrases = bank().lock().unwrap_or_else(|err| err.into_inner());
    phrases.allow_words(words);
}

/// True when a chip may show `word`. Shipped lines, proper names, and [`allow_words`].
pub fn is_allowed_word(word: &str) -> bool {
    let phrases = bank().lock().unwrap_or_else(|err| err.into_inner());
    phrases.is_allowed_word(word)
}

/// Remember an utterance this person just said.
pub fn note_line(text: &str) {
    if text.trim().is_empty() {
        return;
    }
    let mut phrases = bank().lock().unwrap_or_else(|err| err.into_inner());
    phrases.add_line(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(text: &str) -> i32 {
        i32::try_from(text.encode_utf16().count()).unwrap()
    }

    #[test]
    fn starter_sentences_complete_i_want() {
        let hits = suggest("I want ", end("I want "), 64);
        assert_eq!(hits.first().map(String::as_str), Some("to"));
        assert!(hits.iter().any(|hit| hit == "water"));
    }

    #[test]
    fn fills_keep_phrase_hits_and_hold_corrections_at_five() {
        let merged = merge_fills(
            vec!["to".to_string(), "water".to_string()],
            &["keyboard".to_string(), "to".to_string()],
            &[
                "teh".to_string(),
                "the".to_string(),
                "too".to_string(),
                "ten".to_string(),
            ],
            8,
        );
        assert_eq!(merged, ["to", "water", "keyboard", "teh", "the"]);
        let full = merge_fills(
            ["a", "b", "c", "d", "e"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            &["keyboard".to_string()],
            &["zzz".to_string()],
            8,
        );
        assert_eq!(full, ["a", "b", "c", "d", "e", "keyboard"]);
    }

    #[test]
    fn spelling_stops_at_five_chips() {
        let capped = merge_spelling(
            vec!["to".to_string(), "water".to_string()],
            &[
                "a".to_string(),
                "b".to_string(),
                "c".to_string(),
                "d".to_string(),
            ],
            8,
        );
        assert_eq!(capped, ["to", "water", "a", "b", "c"]);
    }

    #[test]
    fn saved_lines_keep_the_newest() {
        let text = "# note\n\none\ntwo\nthree\n";
        assert_eq!(newest_saved_lines(text, 2), ["two", "three"]);
    }

    #[test]
    fn spelling_is_appended_only_under_five_word_chips() {
        let short = merge_spelling(
            vec!["to".to_string(), "water".to_string()],
            &["the".to_string(), "to".to_string()],
            8,
        );
        assert_eq!(short, ["to", "water", "the"]);
        let full = merge_spelling(
            ["a", "b", "c", "d", "e"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            &["zzz".to_string()],
            8,
        );
        assert_eq!(full, ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn open_prefix_is_the_word_being_typed() {
        assert_eq!(open_prefix("I wa", end("I wa")), "wa");
        assert_eq!(open_prefix("I want ", end("I want ")), "");
    }

    #[test]
    fn a_spoken_line_is_offered_the_next_time() {
        let line = "purple giraffes dance at midnight";
        note_line(line);
        let spoken = "purple giraffes dance ";
        let hits = suggest(spoken, end(spoken), 4);
        assert_eq!(hits.first().map(String::as_str), Some("at"));
    }
}
