//! The phrase bank both apps share.
//!
//! Lines come from the desktop starter sentences plus `data/spoken.txt`.
//! A line this person speaks later is added to the same bank.

use std::sync::{Mutex, OnceLock};

use crate::phrase::PhraseBank;
use crate::tokenize::query_at;

const STARTERS: &str = include_str!("../../resources/predict/starter-sentences.txt");
const SPOKEN: &str = include_str!("../data/spoken.txt");

fn bank() -> &'static Mutex<PhraseBank> {
    static BANK: OnceLock<Mutex<PhraseBank>> = OnceLock::new();
    BANK.get_or_init(|| Mutex::new(PhraseBank::from_lines(&corpus_lines())))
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

/// Word chips first. Spelling is appended only when there are fewer than [`SPELL_BELOW`]
/// of them, skipping duplicates, and the list stops at `limit`.
pub fn merge_spelling(mut words: Vec<String>, spelling: &[String], limit: usize) -> Vec<String> {
    if limit < words.len() {
        words.truncate(limit);
    }
    if words.len() >= SPELL_BELOW || words.len() >= limit {
        return words;
    }
    for word in spelling {
        let word = word.trim();
        if word.is_empty() || words.iter().any(|seen| seen.eq_ignore_ascii_case(word)) {
            continue;
        }
        words.push(word.to_string());
        if words.len() >= limit {
            break;
        }
    }
    words
}

/// Next words for the phrase to the left of `caret`. Casing is already applied.
pub fn suggest(text: &str, caret: i32, limit: usize) -> Vec<String> {
    let query = query_at(text, caret);
    let phrases = bank().lock().unwrap_or_else(|err| err.into_inner());
    phrases.suggestions(&query.sentence, &query.prefix, query.sentence_start, limit)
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
