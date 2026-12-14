//! In-memory 4-gram model and the query that ranks suggestions.
//!
//! Context rows are sorted, and a lookup finds the run with two
//! `partition_point` searches. Each context keeps at most `top_k` candidates.
//! Relative frequencies use the unpruned context total, then the row is cut.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::context::{context_tail, left_edge, BOS_MARK};
use crate::personal::Personal;
use crate::phrase::PhraseBank;
use crate::quant::{
    backoff_penalty, log_from_score, pack_candidate, quantize_log, unpack_candidate, SCORE_MAX,
};
use crate::tokenize::{capitalize_first, prefix_matches, query_at, sentences, Query};

const ID_UNK: u32 = 0;
const ID_BOS: u32 = 1;
const ID_EOS: u32 = 2;
const ID_LIMIT: u32 = 1 << 20;
const PREFIX_SCAN_CAP: usize = 2048;

/// Why [`build_from_sentences`] refused a corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    VocabTooLarge { words: usize },
    TopKTooLarge { top_k: usize },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VocabTooLarge { words } => {
                write!(f, "vocabulary of {words} words does not fit in 20 bits")
            }
            Self::TopKTooLarge { top_k } => {
                write!(f, "top_k {top_k} does not fit in the context length byte")
            }
        }
    }
}

impl std::error::Error for BuildError {}

/// Knobs for [`build_from_sentences`].
///
/// `min_counts` is `[unigram, bigram, trigram, 4-gram]`. A large corpus should
/// raise the 4-gram floor (3 is a reasonable start) so the counters stay bounded.
/// This builder still holds the counts in memory; a sharded counter comes later.
#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub min_counts: [u32; 4],
    pub top_k: usize,
    pub blocklist: Vec<String>,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            min_counts: [1, 1, 1, 1],
            top_k: 8,
            blocklist: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct OrderTable {
    stride: usize,
    keys: Vec<u32>,
    start: Vec<u32>,
    len: Vec<u8>,
    cands: Vec<u32>,
}

impl OrderTable {
    fn empty(stride: usize) -> Self {
        Self {
            stride,
            keys: Vec::new(),
            start: Vec::new(),
            len: Vec::new(),
            cands: Vec::new(),
        }
    }

    /// Index range of `key` inside the sorted key table. `key.len()` is the stride.
    fn equal_range(&self, key: &[u32]) -> (usize, usize) {
        let n = self.keys.len() / self.stride;
        let start = partition_point(n, |index| key_at(&self.keys, self.stride, index) < key);
        let end = start
            + partition_point(n - start, |index| {
                key_at(&self.keys, self.stride, start + index) <= key
            });
        (start, end)
    }
}

fn partition_point(len: usize, mut pred: impl FnMut(usize) -> bool) -> usize {
    let mut lo = 0;
    let mut hi = len;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if pred(mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn key_at(keys: &[u32], stride: usize, index: usize) -> &[u32] {
    let at = index * stride;
    &keys[at..at + stride]
}

/// Shipped model. Word ids `0`, `1`, and `2` are `<UNK>`, `<BOS>`, and `<EOS>`
/// and are never returned as suggestions.
#[derive(Debug, Clone)]
pub struct Model {
    words: Vec<String>,
    norms: Vec<String>,
    ids: HashMap<String, u32>,
    unigram: Vec<u16>,
    by_freq: Vec<u32>,
    orders: [OrderTable; 3],
    blocked: HashSet<String>,
}

/// One suggestion. `log_prob` is a natural log after personal interpolation.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub text: String,
    pub log_prob: f64,
}

struct StaticEval {
    scores: HashMap<u32, i32>,
    unigram_penalty: u32,
}

/// Count `lines` into a model. Each line may hold several sentences.
pub fn build_from_sentences<S: AsRef<str>>(
    lines: &[S],
    options: &BuildOptions,
) -> Result<Model, BuildError> {
    if options.top_k > usize::from(u8::MAX) {
        return Err(BuildError::TopKTooLarge {
            top_k: options.top_k,
        });
    }
    let blocked = block_set(options);
    let mut uni: HashMap<String, u32> = HashMap::new();
    let mut surfaces: HashMap<String, HashMap<String, u32>> = HashMap::new();
    let mut higher: [HashMap<Vec<String>, HashMap<String, u32>>; 3] =
        [HashMap::new(), HashMap::new(), HashMap::new()];
    let mut ctx_total: [HashMap<Vec<String>, u32>; 3] =
        [HashMap::new(), HashMap::new(), HashMap::new()];

    for line in lines {
        for sentence in sentences(line.as_ref()) {
            let mut history: Vec<String> = Vec::new();
            for token in sentence {
                if blocked.contains(&token.norm) {
                    continue;
                }
                *uni.entry(token.norm.clone()).or_insert(0) += 1;
                *surfaces
                    .entry(token.norm.clone())
                    .or_default()
                    .entry(token.display)
                    .or_insert(0) += 1;
                let truncated = history.len() > crate::MAX_HISTORY;
                let window = window_of(&history);
                let edge = left_edge(&window, truncated);
                for order in 2..=4 {
                    let Some(ctx) = context_tail(&edge, order - 1) else {
                        continue;
                    };
                    let slot = &mut higher[order - 2];
                    *slot
                        .entry(ctx.to_vec())
                        .or_default()
                        .entry(token.norm.clone())
                        .or_insert(0) += 1;
                    *ctx_total[order - 2].entry(ctx.to_vec()).or_insert(0) += 1;
                }
                history.push(token.norm);
            }
        }
    }

    let mut ranked: Vec<(String, u32)> = uni
        .into_iter()
        .filter(|(_, count)| *count >= options.min_counts[0])
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if ranked.len() + 3 > ID_LIMIT as usize {
        return Err(BuildError::VocabTooLarge {
            words: ranked.len(),
        });
    }

    let mut words = vec![String::new(); (ID_EOS + 1) as usize];
    words[ID_UNK as usize] = "<UNK>".to_string();
    words[ID_BOS as usize] = "<BOS>".to_string();
    words[ID_EOS as usize] = "<EOS>".to_string();
    let mut norms = vec![String::new(); (ID_EOS + 1) as usize];
    norms[ID_UNK as usize] = "<unk>".to_string();
    norms[ID_BOS as usize] = "<bos>".to_string();
    norms[ID_EOS as usize] = "<eos>".to_string();
    let mut ids = HashMap::new();
    ids.insert(BOS_MARK.to_string(), ID_BOS);
    let mut unigram_counts = vec![0u32; ranked.len() + words.len()];
    for (norm, count) in &ranked {
        let id = u32::try_from(words.len()).unwrap_or(ID_LIMIT);
        ids.insert(norm.clone(), id);
        words.push(choose_surface(norm, surfaces.get(norm)));
        norms.push(norm.clone());
        unigram_counts[id as usize] = *count;
    }

    let total_uni: u64 = ranked.iter().map(|(_, count)| u64::from(*count)).sum();
    let mut unigram = vec![0u16; words.len()];
    for (index, count) in unigram_counts.iter().enumerate().skip(3) {
        unigram[index] = quantize_count(*count, total_uni);
    }
    let mut by_freq: Vec<u32> = (3..words.len() as u32).collect();
    by_freq.sort_by(|a, b| {
        unigram_counts[*b as usize]
            .cmp(&unigram_counts[*a as usize])
            .then_with(|| norms[*a as usize].cmp(&norms[*b as usize]))
    });

    let mut orders = [
        OrderTable::empty(1),
        OrderTable::empty(2),
        OrderTable::empty(3),
    ];
    for order in 2..=4 {
        orders[order - 2] = build_order(
            &higher[order - 2],
            &ctx_total[order - 2],
            &ids,
            options.min_counts[order - 1],
            options.top_k,
            order - 1,
        );
    }

    Ok(Model {
        words,
        norms,
        ids,
        unigram,
        by_freq,
        orders,
        blocked,
    })
}

/// Rank up to `limit` suggestions for the phrase to the left of `caret`.
pub fn predict(
    model: &Model,
    personal: Option<&Personal>,
    phrases: Option<&PhraseBank>,
    text: &str,
    caret: i32,
    limit: usize,
) -> Vec<Suggestion> {
    if limit == 0 {
        return Vec::new();
    }
    let query = query_at(text, caret);
    rank(model, personal, phrases, &query, limit)
}

fn rank(
    model: &Model,
    personal: Option<&Personal>,
    phrases: Option<&PhraseBank>,
    query: &Query,
    limit: usize,
) -> Vec<Suggestion> {
    let mut scored = phrase_suggestions(phrases, query, limit);
    if scored.len() >= limit {
        return scored;
    }
    let edge = left_edge(&query.history, query.truncated);
    let left_ids = edge
        .iter()
        .map(|word| model.ids.get(word).copied().unwrap_or(ID_UNK))
        .collect::<Vec<_>>();
    let eval = static_eval(model, &left_ids);
    let personal_left = edge;

    let mut pool: Vec<PoolItem> = Vec::new();
    for id in eval.scores.keys() {
        push_id(model, &mut pool, *id, &query.prefix);
    }
    if let Some(personal) = personal {
        for norm in personal.candidates(&personal_left) {
            push_norm(model, &mut pool, norm, &query.prefix);
        }
    }
    if pool.len() < limit {
        fill_rest(model, &eval, &query.prefix, limit, &mut pool);
    }

    let mix_n = personal
        .map(|store| store.mix_count(&personal_left))
        .unwrap_or(0);
    let weight = Personal::mix_weight(mix_n);
    let mut seen: HashSet<String> = scored.iter().map(|item| item.text.to_lowercase()).collect();
    let mut rest = Vec::new();
    for item in pool {
        if model.blocked.contains(&item.norm) || item.norm == BOS_MARK {
            continue;
        }
        let p_static = match item.id {
            Some(id) => static_prob(model, &eval, id),
            None => 0.0,
        };
        let p_personal = personal
            .map(|store| store.probability(&personal_left, &item.norm))
            .unwrap_or(0.0);
        let blended = (1.0 - weight) * p_static + weight * p_personal;
        if blended <= 0.0 || !blended.is_finite() {
            continue;
        }
        let text = present(model, personal, &item.norm, query.sentence_start);
        if !seen.insert(text.to_lowercase()) {
            continue;
        }
        rest.push(Suggestion {
            text,
            log_prob: blended.ln(),
        });
    }
    rest.sort_by(|a, b| {
        b.log_prob
            .total_cmp(&a.log_prob)
            .then_with(|| a.text.cmp(&b.text))
    });
    for hit in rest {
        if scored.len() == limit {
            break;
        }
        scored.push(hit);
    }
    scored
}

fn phrase_suggestions(
    phrases: Option<&PhraseBank>,
    query: &Query,
    limit: usize,
) -> Vec<Suggestion> {
    let Some(bank) = phrases else {
        return Vec::new();
    };
    bank.suggestions(&query.sentence, &query.prefix, query.sentence_start, limit)
        .into_iter()
        .map(|text| Suggestion {
            text,
            log_prob: 0.0,
        })
        .collect()
}

struct PoolItem {
    id: Option<u32>,
    norm: String,
}

fn push_id(model: &Model, pool: &mut Vec<PoolItem>, id: u32, prefix: &str) {
    if id < 3 || id as usize >= model.norms.len() {
        return;
    }
    let norm = &model.norms[id as usize];
    if !prefix.is_empty() && !prefix_matches(norm, prefix) {
        return;
    }
    if pool.iter().any(|item| item.norm == *norm) {
        return;
    }
    pool.push(PoolItem {
        id: Some(id),
        norm: norm.clone(),
    });
}

fn push_norm(model: &Model, pool: &mut Vec<PoolItem>, norm: String, prefix: &str) {
    if norm.is_empty() || model.blocked.contains(&norm) {
        return;
    }
    if !prefix.is_empty() && !prefix_matches(&norm, prefix) {
        return;
    }
    if pool.iter().any(|item| item.norm == norm) {
        return;
    }
    let id = model.ids.get(&norm).copied().filter(|id| *id >= 3);
    pool.push(PoolItem { id, norm });
}

fn fill_rest(
    model: &Model,
    eval: &StaticEval,
    prefix: &str,
    limit: usize,
    pool: &mut Vec<PoolItem>,
) {
    let mut scanned = 0usize;
    for id in &model.by_freq {
        if pool.len() >= limit {
            break;
        }
        if !prefix.is_empty() {
            scanned += 1;
            if scanned > PREFIX_SCAN_CAP {
                break;
            }
        }
        if eval.scores.contains_key(id) && prefix.is_empty() {
            continue;
        }
        push_id(model, pool, *id, prefix);
    }
}

fn static_eval(model: &Model, left: &[u32]) -> StaticEval {
    let mut scores = HashMap::new();
    let mut missed = 0u32;
    for order in [4usize, 3, 2] {
        let need = order - 1;
        if left.len() < need {
            continue;
        }
        let key = &left[left.len() - need..];
        let table = &model.orders[order - 2];
        let (lo, hi) = table.equal_range(key);
        if lo == hi {
            missed += 1;
            continue;
        }
        let penalty = backoff_penalty(missed);
        for index in lo..hi {
            let start = table.start[index] as usize;
            let len = table.len[index] as usize;
            let end = (start + len).min(table.cands.len());
            for packed in &table.cands[start..end] {
                let (id, q) = unpack_candidate(*packed);
                if id < 3 {
                    continue;
                }
                scores.entry(id).or_insert(i32::from(q) + penalty);
            }
        }
        missed += 1;
    }
    StaticEval {
        scores,
        unigram_penalty: missed,
    }
}

fn static_prob(model: &Model, eval: &StaticEval, id: u32) -> f64 {
    let q = if let Some(score) = eval.scores.get(&id) {
        *score
    } else {
        let Some(uni) = model.unigram.get(id as usize) else {
            return 0.0;
        };
        i32::from(*uni) + backoff_penalty(eval.unigram_penalty)
    };
    log_from_score(q).exp()
}

fn present(model: &Model, personal: Option<&Personal>, norm: &str, sentence_start: bool) -> String {
    if norm == "i" {
        return "I".to_string();
    }
    let canonical = model
        .ids
        .get(norm)
        .and_then(|id| model.words.get(*id as usize))
        .map(String::as_str)
        .or_else(|| personal.and_then(|store| store.surface(norm)))
        .unwrap_or(norm);
    if sentence_start {
        capitalize_first(canonical)
    } else {
        canonical.to_string()
    }
}

fn window_of(history: &[String]) -> Vec<String> {
    if history.len() > crate::MAX_HISTORY {
        history[history.len() - crate::MAX_HISTORY..].to_vec()
    } else {
        history.to_vec()
    }
}

fn block_set(options: &BuildOptions) -> HashSet<String> {
    options
        .blocklist
        .iter()
        .map(|word| crate::tokenize::normalize_word(word))
        .filter(|word| !word.is_empty())
        .collect()
}

fn choose_surface(norm: &str, counts: Option<&HashMap<String, u32>>) -> String {
    let Some(counts) = counts else {
        return norm.to_string();
    };
    counts
        .iter()
        .max_by(|(a_text, a_count), (b_text, b_count)| {
            a_count.cmp(b_count).then_with(|| {
                (*a_text == norm)
                    .cmp(&(*b_text == norm))
                    .then_with(|| b_text.cmp(a_text))
            })
        })
        .map(|(text, _)| text.clone())
        .unwrap_or_else(|| norm.to_string())
}

fn quantize_count(count: u32, total: u64) -> u16 {
    if count == 0 || total == 0 {
        return 0;
    }
    let prob = f64::from(count) / total as f64;
    quantize_log(prob.ln()).min(SCORE_MAX)
}

type RankedContext = (Vec<u32>, Vec<(u32, u16)>);

fn build_order(
    rows: &HashMap<Vec<String>, HashMap<String, u32>>,
    totals: &HashMap<Vec<String>, u32>,
    ids: &HashMap<String, u32>,
    min_count: u32,
    top_k: usize,
    stride: usize,
) -> OrderTable {
    let mut contexts: Vec<RankedContext> = Vec::new();
    for (ctx, row) in rows {
        let Some(key) = map_ctx(ctx, ids) else {
            continue;
        };
        if key.len() != stride {
            continue;
        }
        let total = u64::from(totals.get(ctx).copied().unwrap_or(0));
        let mut cands: Vec<(u32, u32, u16)> = Vec::new();
        for (word, count) in row {
            if *count < min_count {
                continue;
            }
            let Some(id) = ids.get(word).copied() else {
                continue;
            };
            if id < 3 {
                continue;
            }
            cands.push((id, *count, quantize_count(*count, total)));
        }
        if cands.is_empty() {
            continue;
        }
        cands.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        cands.truncate(top_k);
        cands.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        contexts.push((
            key,
            cands
                .into_iter()
                .map(|(id, _, score)| (id, score))
                .collect(),
        ));
    }
    contexts.sort_by(|a, b| a.0.cmp(&b.0));

    let mut table = OrderTable::empty(stride);
    for (key, cands) in contexts {
        let start = u32::try_from(table.cands.len()).unwrap_or(u32::MAX);
        let len = u8::try_from(cands.len()).unwrap_or(u8::MAX);
        table.keys.extend(key);
        table.start.push(start);
        table.len.push(len);
        for (id, score) in cands {
            table.cands.push(pack_candidate(id, score));
        }
    }
    table
}

fn map_ctx(ctx: &[String], ids: &HashMap<String, u32>) -> Option<Vec<u32>> {
    let mut key = Vec::with_capacity(ctx.len());
    for word in ctx {
        if word == BOS_MARK {
            key.push(ID_BOS);
            continue;
        }
        key.push(*ids.get(word)?);
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_context_keys_cover_the_whole_run() {
        let table = OrderTable {
            stride: 1,
            keys: vec![5, 5, 7],
            start: vec![0, 1, 2],
            len: vec![1, 1, 1],
            cands: vec![
                pack_candidate(10, 100),
                pack_candidate(11, 90),
                pack_candidate(12, 80),
            ],
        };
        assert_eq!(table.equal_range(&[5]), (0, 2));
        assert_eq!(table.equal_range(&[7]), (2, 3));
        assert_eq!(table.equal_range(&[6]), (2, 2));
    }
}
