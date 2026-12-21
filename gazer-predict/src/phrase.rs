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
    /// Normalized words from the lines this bank was built with.
    /// Words added later with [`Self::add_line`] are not included.
    shipped: HashSet<String>,
    /// Extra real words registered by the host: the wide lexicon and the
    /// person's spelling dictionary. Suggestions never leave `shipped` ∪ `extra`.
    extra: HashSet<String>,
}

impl PhraseBank {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a bank from one utterance per entry. Blank entries are skipped.
    pub fn from_lines<S: AsRef<str>>(lines: &[S]) -> Self {
        let mut bank = Self::new();
        for line in lines {
            bank.add_line_inner(line.as_ref(), true);
        }
        bank
    }

    /// Remember an utterance. Several sentences in one string are stored separately.
    ///
    /// A leading capital that only exists because the word started a sentence is
    /// stored lowercase. Proper names, `I`, and any other capital stay.
    /// These words are not marked as shipped vocabulary.
    pub fn add_line(&mut self, text: &str) {
        self.add_line_inner(text, false);
    }

    fn add_line_inner(&mut self, text: &str, shipped: bool) {
        for sentence in sentences(text) {
            if sentence.is_empty() {
                continue;
            }
            let mut stored = Vec::with_capacity(sentence.len());
            for (index, token) in sentence.iter().enumerate() {
                let mut token = token.clone();
                token.display = stored_display(&token.display, &token.norm, index == 0);
                if shipped && !token.norm.is_empty() {
                    self.shipped.insert(token.norm.clone());
                }
                self.words
                    .entry(token.norm.clone())
                    .or_default()
                    .note(&token.display);
                stored.push(token);
            }
            self.lines.push(stored);
        }
    }

    /// True when `word` occurred in the lines passed to [`Self::from_lines`].
    pub fn is_shipped_word(&self, word: &str) -> bool {
        let norm = crate::tokenize::normalize_word(word);
        !norm.is_empty() && self.shipped.contains(&norm)
    }

    /// Remember more real words. A later call adds to the set. It does not remove.
    pub fn allow_words<I, S>(&mut self, words: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for word in words {
            let norm = crate::tokenize::normalize_word(word.as_ref());
            if !norm.is_empty() {
                self.extra.insert(norm);
            }
        }
    }

    fn allows(&self, norm: &str) -> bool {
        self.shipped.contains(norm) || self.extra.contains(norm)
    }

    /// True when a chip may show `word`.
    pub fn is_allowed_word(&self, word: &str) -> bool {
        let norm = crate::tokenize::normalize_word(word);
        !norm.is_empty() && self.allows(&norm)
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
            if !self.allows(&norm) {
                continue;
            }
            push_hit(&mut out, &mut seen, &norm, &display, sentence_start, limit);
            if out.len() == limit {
                return out;
            }
        }
        if prefix.is_empty() {
            return out;
        }
        let mut rest: Vec<(u32, &str, &str)> = self
            .words
            .iter()
            .filter(|(norm, _)| self.allows(norm) && prefix_matches(norm, prefix))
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
    ///
    /// Counts are by normalized word. The display is the casing stored most often
    /// for that continuation.
    fn continuations(&self, sentence: &[String], prefix: &str) -> Vec<(String, String)> {
        let mut counts: HashMap<String, Surfaces> = HashMap::new();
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
            counts
                .entry(next.norm.clone())
                .or_default()
                .note(&next.display);
        }
        let mut rows: Vec<(String, String, u32)> = counts
            .into_iter()
            .filter_map(|(norm, surfaces)| {
                let display = surfaces.best()?.to_string();
                Some((norm, display, surfaces.total()))
            })
            .collect();
        rows.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        rows.into_iter()
            .map(|(norm, display, _)| (norm, display))
            .collect()
    }
}

/// Casing saved for a word. Sentence-initial capitals of ordinary words are dropped.
fn stored_display(display: &str, norm: &str, sentence_initial: bool) -> String {
    if norm == "i" {
        return "I".to_string();
    }
    if gazer_core::is_proper_name(norm) {
        if is_simple_sentence_case(display) || !display.chars().any(|ch| ch.is_uppercase()) {
            return capitalize_first(norm);
        }
        return display.to_string();
    }
    if sentence_initial && is_simple_sentence_case(display) {
        return norm.to_string();
    }
    display.to_string()
}

/// First letter upper, and no later letter upper. `Water` matches. `NASA` and `McDonald` do not.
fn is_simple_sentence_case(display: &str) -> bool {
    let mut letters = display.chars().filter(|ch| ch.is_alphabetic());
    let Some(first) = letters.next() else {
        return false;
    };
    first.is_uppercase() && letters.all(|ch| !ch.is_uppercase())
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
    } else if sentence_start && !display.chars().any(|ch| ch.is_uppercase()) {
        capitalize_first(display)
    } else {
        display.to_string()
    };
    out.push(text);
}
