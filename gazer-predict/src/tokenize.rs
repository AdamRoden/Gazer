//! Tokenizer for next-word prediction.
//!
//! Carets are UTF-16 code units, the same counting `QString` and JavaScript
//! use. A word is a run of letters, numbers, apostrophes, or hyphens. A dot
//! between two ASCII digits stays inside the token (`3.14`) and does not end
//! the sentence. `.` `?` and `!` otherwise end the sentence, and the next
//! word starts with an empty history. Emoji and other symbols split tokens
//! and do not end the sentence.

use crate::context::MAX_HISTORY;

/// One word. `start` and `end` are UTF-16 offsets. `norm` is the lookup key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub norm: String,
    pub display: String,
    pub start: i32,
    pub end: i32,
}

/// What [`query_at`] sees to the left of the caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    /// Open token, already normalized. Empty when the caret is not inside a word.
    pub prefix: String,
    /// Up to [`MAX_HISTORY`] finished words in this sentence, oldest first.
    pub history: Vec<String>,
    /// Every finished word in this sentence, oldest first. Phrase lines match this,
    /// so a long line is not cut down to the 4-gram window.
    pub sentence: Vec<String>,
    /// `history` dropped words further left in the same sentence.
    pub truncated: bool,
    /// No finished word stands between the sentence boundary and the caret.
    pub sentence_start: bool,
    pub caret: i32,
}

struct Piece {
    token: Token,
    boundary_before: bool,
}

/// Split `text` into sentences. The sentence ender is not part of a token.
pub fn sentences(text: &str) -> Vec<Vec<Token>> {
    let mut out: Vec<Vec<Token>> = Vec::new();
    let mut cur: Vec<Token> = Vec::new();
    for piece in scan(text) {
        if piece.boundary_before && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(piece.token);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Normalize one word. Empty when `word` is not a single token.
pub fn normalize_word(word: &str) -> String {
    let parsed = sentences(word);
    if parsed.len() != 1 || parsed[0].len() != 1 {
        return String::new();
    }
    let token = &parsed[0][0];
    if token.start != 0 || token.end != utf16_len(word) {
        return String::new();
    }
    token.norm.clone()
}

/// Tokenize `text` up to `caret` the way the ranker reads a phrase.
pub fn query_at(text: &str, caret: i32) -> Query {
    let caret = snap_caret(text, caret);
    let pieces = scan(text);
    let active = pieces.iter().position(|piece| {
        (caret > piece.token.start && caret < piece.token.end) || caret == piece.token.end
    });
    let context_end = match active {
        Some(index) => pieces[index].token.start,
        None => caret,
    };

    let mut history_all = Vec::new();
    let mut covered = 0i32;
    for (index, piece) in pieces.iter().enumerate() {
        if piece.token.end > context_end || piece.token.start >= context_end {
            break;
        }
        if active == Some(index) {
            continue;
        }
        if piece.boundary_before {
            history_all.clear();
        }
        history_all.push(piece.token.norm.clone());
        covered = piece.token.end;
    }
    if gap_ends_sentence(text, covered, context_end) {
        history_all.clear();
    }

    let truncated = history_all.len() > MAX_HISTORY;
    let history = if truncated {
        history_all[history_all.len() - MAX_HISTORY..].to_vec()
    } else {
        history_all.clone()
    };
    let prefix = active
        .map(|index| pieces[index].token.norm.clone())
        .unwrap_or_default();
    Query {
        sentence_start: history_all.is_empty(),
        prefix,
        history,
        sentence: history_all,
        truncated,
        caret,
    }
}

fn scan(text: &str) -> Vec<Piece> {
    let chars = utf16_chars(text);
    let mut out = Vec::new();
    let mut boundary_next = false;
    let mut i = 0;
    while i < chars.len() {
        if !is_word_char(chars[i].0) {
            if is_sentence_end(chars[i].0) {
                boundary_next = true;
            }
            i += 1;
            continue;
        }
        let tok_start = chars[i].1;
        let mut display = String::new();
        let mut folded = String::new();
        let mut tok_end = chars[i].2;
        while i < chars.len() {
            let ch = chars[i].0;
            if is_word_char(ch) {
                display.push(ch);
                folded.push(fold_char(ch));
                tok_end = chars[i].2;
                i += 1;
                continue;
            }
            if is_decimal_dot(&chars, i) {
                display.push('.');
                folded.push('.');
                tok_end = chars[i].2;
                i += 1;
                continue;
            }
            break;
        }
        let norm = folded.to_lowercase();
        if norm.is_empty() {
            continue;
        }
        out.push(Piece {
            token: Token {
                norm,
                display,
                start: tok_start,
                end: tok_end,
            },
            boundary_before: boundary_next,
        });
        boundary_next = false;
    }
    out
}

fn gap_ends_sentence(text: &str, from: i32, to: i32) -> bool {
    if to <= from {
        return false;
    }
    let chars = utf16_chars(text);
    let mut prev_digit = false;
    for (index, (ch, start, _)) in chars.iter().enumerate() {
        if *start < from {
            prev_digit = ch.is_ascii_digit();
            continue;
        }
        if *start >= to {
            break;
        }
        let decimal = *ch == '.' && prev_digit && next_is_digit(&chars, index);
        if is_sentence_end(*ch) && !decimal {
            return true;
        }
        prev_digit = ch.is_ascii_digit();
    }
    false
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric()
        || matches!(
            ch,
            '\'' | '\u{2018}' | '\u{2019}' | '-' | '\u{2010}' | '\u{2011}'
        )
}

fn is_sentence_end(ch: char) -> bool {
    matches!(ch, '.' | '?' | '!')
}

fn fold_char(ch: char) -> char {
    match ch {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{2010}' | '\u{2011}' => '-',
        other => other,
    }
}

fn is_decimal_dot(chars: &[(char, i32, i32)], index: usize) -> bool {
    if chars.get(index).map(|item| item.0) != Some('.') || index == 0 {
        return false;
    }
    chars[index - 1].0.is_ascii_digit() && next_is_digit(chars, index)
}

fn next_is_digit(chars: &[(char, i32, i32)], index: usize) -> bool {
    chars
        .get(index + 1)
        .map(|item| item.0.is_ascii_digit())
        .unwrap_or(false)
}

fn utf16_chars(text: &str) -> Vec<(char, i32, i32)> {
    let mut out = Vec::new();
    let mut at = 0i32;
    for ch in text.chars() {
        let width = i32::try_from(ch.len_utf16()).unwrap_or(1);
        let end = at.saturating_add(width);
        out.push((ch, at, end));
        at = end;
    }
    out
}

fn utf16_len(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

pub(crate) fn capitalize_first(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let upper: String = first.to_uppercase().collect();
    upper + chars.as_str()
}

/// `don` matches `don't`. An empty prefix matches everything.
pub(crate) fn prefix_matches(norm: &str, prefix: &str) -> bool {
    if prefix.is_empty() || norm.starts_with(prefix) {
        return true;
    }
    let bare_norm: String = norm.chars().filter(|ch| *ch != '\'').collect();
    let bare_prefix: String = prefix.chars().filter(|ch| *ch != '\'').collect();
    !bare_prefix.is_empty() && bare_norm.starts_with(&bare_prefix)
}

/// A caret that lands inside a surrogate pair moves to the end of that character.
fn snap_caret(text: &str, caret: i32) -> i32 {
    let len = utf16_len(text);
    let caret = caret.clamp(0, len);
    let mut at = 0i32;
    for ch in text.chars() {
        let width = i32::try_from(ch.len_utf16()).unwrap_or(1);
        let end = at.saturating_add(width);
        if caret > at && caret < end {
            return end;
        }
        at = end;
    }
    caret
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_contractions_decimals_and_accents() {
        let parsed = sentences("don't drop the 3.14 or Amélie");
        let norms: Vec<_> = parsed[0].iter().map(|token| token.norm.as_str()).collect();
        assert_eq!(norms, ["don't", "drop", "the", "3.14", "or", "amélie"]);
    }

    #[test]
    fn curly_apostrophe_folds_to_ascii() {
        assert_eq!(normalize_word("don\u{2019}t"), "don't");
    }

    #[test]
    fn emoji_splits_words_and_does_not_end_the_sentence() {
        let parsed = sentences("hello👋world. Next");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0][0].norm, "hello");
        assert_eq!(parsed[0][1].norm, "world");
        assert_eq!(parsed[1][0].norm, "next");
    }

    #[test]
    fn sentence_reset_drops_the_previous_clause() {
        let caret = i32::try_from("I want water. ".encode_utf16().count()).unwrap();
        let query = query_at("I want water. ", caret);
        assert_eq!(query.prefix, "");
        assert!(query.history.is_empty());
        assert!(query.sentence_start);
    }

    #[test]
    fn caret_at_a_word_end_is_a_prefix() {
        let query = query_at("I wa", 4);
        assert_eq!(query.prefix, "wa");
        assert_eq!(query.history, vec!["i".to_string()]);
        assert!(!query.sentence_start);
    }

    #[test]
    fn caret_inside_an_emoji_snaps_to_the_character_end() {
        let query = query_at("\u{1F44B}a", 1);
        assert_eq!(query.caret, 2);
        assert_eq!(query.prefix, "");
    }
}
