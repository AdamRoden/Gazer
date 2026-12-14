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
    fn a_spoken_line_is_offered_the_next_time() {
        let line = "purple giraffes dance at midnight";
        note_line(line);
        let spoken = "purple giraffes dance ";
        let hits = suggest(spoken, end(spoken), 4);
        assert_eq!(hits.first().map(String::as_str), Some("at"));
    }
}
