//! Lines the user wants to be able to say.
//!
//! A line can be an ordinary request, a name, or a quotation they already know.
//! Suggestions are the next word of a matching line, most common first. If that
//! list is shorter than the caller asked for, the remaining slots are other
//! words from the bank whose spelling matches the open prefix.

use std::collections::{HashMap, HashSet};

use crate::tokenize::{capitalize_first, prefix_matches, sentences, Token};

#[derive(Debug, Clone, Default)]
struct Surfaces {
    /// Display form → how often that casing was stored.
    forms: HashMap<String, u32>,
}

impl Surfaces {
    fn note(&mut self, display: &str) {
        *self.forms.entry(display.to_string()).or_insert(0) += 1;
    }

    fn best(&self) -> Option<&str> {
        self.forms
            .iter()
            .max_by(|(a_text, a_count), (b_text, b_count)| {
                a_count.cmp(b_count).then_with(|| b_text.cmp(a_text))
            })
            .map(|(text, _)| text.as_str())
    }

    fn total(&self) -> u32 {
        self.forms.values().copied().sum()
    }
}

/// Whole lines this person can say.
#[derive(Debug, Clone, Default)]
pub struct PhraseBank {
    lines: Vec<Vec<Token>>,
    words: HashMap<String, Surfaces>,
}

impl PhraseBank {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a bank from one utterance per entry. Blank entries are skipped.
    pub fn from_lines<S: AsRef<str>>(lines: &[S]) -> Self {
        let mut bank = Self::new();
        for line in lines {
            bank.add_line(line.as_ref());
        }
        bank
    }

    /// Remember an utterance. Several sentences in one string are stored separately.
    pub fn add_line(&mut self, text: &str) {
        for sentence in sentences(text) {
            if sentence.is_empty() {
                continue;
            }
            for token in &sentence {
                self.words
                    .entry(token.norm.clone())
                    .or_default()
                    .note(&token.display);
            }
            self.lines.push(sentence);
        }
    }

    /// Next words for `sentence`, then other bank words that match `prefix`.
    pub fn suggestions(
        &self,
        sentence: &[String],
        prefix: &str,
        sentence_start: bool,
        limit: usize,
    ) -> Vec<String> {
        if limit == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for (norm, display) in self.continuations(sentence, prefix) {
            push_hit(&mut out, &mut seen, &norm, &display, sentence_start, limit);
            if out.len() == limit {
                return out;
            }
        }
        let mut rest: Vec<(u32, &str, &str)> = self
            .words
            .iter()
            .filter(|(norm, _)| prefix_matches(norm, prefix))
            .filter_map(|(norm, surfaces)| {
                let display = surfaces.best()?;
                Some((surfaces.total(), norm.as_str(), display))
            })
            .collect();
        rest.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(b.2)));
        for (_count, norm, display) in rest {
            push_hit(&mut out, &mut seen, norm, display, sentence_start, limit);
            if out.len() == limit {
                break;
            }
        }
        out
    }

    /// Next words of lines that begin with `sentence`. Most common continuation first.
    fn continuations(&self, sentence: &[String], prefix: &str) -> Vec<(String, String)> {
        let mut counts: HashMap<(String, String), u32> = HashMap::new();
        for line in &self.lines {
            if line.len() <= sentence.len() {
                continue;
            }
            if line
                .iter()
                .zip(sentence.iter())
                .any(|(token, spoken)| token.norm != *spoken)
            {
                continue;
            }
            let next = &line[sentence.len()];
            if !prefix_matches(&next.norm, prefix) {
                continue;
            }
            *counts
                .entry((next.norm.clone(), next.display.clone()))
                .or_insert(0) += 1;
        }
        let mut rows: Vec<_> = counts.into_iter().collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0 .1.cmp(&b.0 .1)));
        rows.into_iter().map(|(word, _)| word).collect()
    }
}

fn push_hit(
    out: &mut Vec<String>,
    seen: &mut HashSet<String>,
    norm: &str,
    display: &str,
    sentence_start: bool,
    limit: usize,
) {
    if out.len() >= limit || norm.is_empty() || !seen.insert(norm.to_string()) {
        return;
    }
    let text = if norm == "i" {
        "I".to_string()
    } else if sentence_start {
        capitalize_first(display)
    } else {
        display.to_string()
    };
    out.push(text);
}
