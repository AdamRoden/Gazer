//! Counts learned from words this user has committed.
//!
//! The shipped model stays fixed. At query time a context that has `n`
//! personal observations lends the personal distribution weight `n / (n + 40)`,
//! the same smoothing constant the desktop character prior uses. A context
//! with no personal observations leaves the shipped ranking alone.

use std::collections::HashMap;

use crate::context::{context_key, context_tail, left_edge};
use crate::tokenize::normalize_word;

const PERSONAL_PRIOR: f64 = 40.0;

#[derive(Debug, Clone, Default)]
pub struct Personal {
    /// Context key → (word → count). The empty key is the unigram table.
    counts: HashMap<String, HashMap<String, u32>>,
    totals: HashMap<String, u32>,
    /// Last surface form typed for a normalized word.
    surfaces: HashMap<String, String>,
}

impl Personal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Count `word` after `left`. `left` is oldest first, in this sentence only.
    ///
    /// `truncated` has the same meaning as on [`crate::Query`]: `left` already
    /// dropped earlier words, so this is not the start of the sentence.
    /// `word` may be the typed surface (`Water`) or an already normalized key.
    pub fn observe(&mut self, left: &[String], word: &str, truncated: bool) {
        let norm = normalize_word(word);
        if norm.is_empty() {
            return;
        }
        self.surfaces.insert(norm.clone(), word.to_string());
        let edge = left_edge(left, truncated);
        self.bump("", &norm);
        for order in 2..=4 {
            let Some(ctx) = context_tail(&edge, order - 1) else {
                continue;
            };
            let key = context_key(ctx);
            self.bump(&key, &norm);
        }
    }

    pub(crate) fn surface<'a>(&'a self, norm: &str) -> Option<&'a str> {
        self.surfaces.get(norm).map(String::as_str)
    }

    /// Observations at the longest context of order 2–4 that this user has seen.
    /// Zero when only unigrams exist, so a new sentence shape stays on the shipped model.
    pub(crate) fn mix_count(&self, left: &[String]) -> u32 {
        for order in (2..=4).rev() {
            let Some(ctx) = context_tail(left, order - 1) else {
                continue;
            };
            let total = self.totals.get(&context_key(ctx)).copied().unwrap_or(0);
            if total > 0 {
                return total;
            }
        }
        0
    }

    pub(crate) fn mix_weight(count: u32) -> f64 {
        let n = f64::from(count);
        n / (n + PERSONAL_PRIOR)
    }

    /// Stupid backoff over personal counts. Zero when this user has never used `word`.
    pub(crate) fn probability(&self, left: &[String], word: &str) -> f64 {
        let mut scale = 1.0;
        for order in (2..=4).rev() {
            let Some(ctx) = context_tail(left, order - 1) else {
                continue;
            };
            let key = context_key(ctx);
            let total = self.totals.get(&key).copied().unwrap_or(0);
            if total == 0 {
                scale *= crate::BACKOFF_ALPHA;
                continue;
            }
            let seen = self
                .counts
                .get(&key)
                .and_then(|row| row.get(word))
                .copied()
                .unwrap_or(0);
            if seen > 0 {
                return scale * f64::from(seen) / f64::from(total);
            }
            scale *= crate::BACKOFF_ALPHA;
        }
        let total = self.totals.get("").copied().unwrap_or(0);
        let seen = self
            .counts
            .get("")
            .and_then(|row| row.get(word))
            .copied()
            .unwrap_or(0);
        if total == 0 || seen == 0 {
            return 0.0;
        }
        scale * f64::from(seen) / f64::from(total)
    }

    /// Words recorded on the contexts that cover `left`, most specific first.
    pub(crate) fn candidates(&self, left: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for order in (2..=4).rev() {
            let Some(ctx) = context_tail(left, order - 1) else {
                continue;
            };
            let Some(row) = self.counts.get(&context_key(ctx)) else {
                continue;
            };
            for word in row.keys() {
                if !out.iter().any(|seen| seen == word) {
                    out.push(word.clone());
                }
            }
        }
        out
    }

    fn bump(&mut self, key: &str, word: &str) {
        let row = self.counts.entry(key.to_string()).or_default();
        *row.entry(word.to_string()).or_insert(0) += 1;
        *self.totals.entry(key.to_string()).or_insert(0) += 1;
    }
}
