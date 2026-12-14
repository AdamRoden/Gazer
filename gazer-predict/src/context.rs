//! Sentence-left context shared by the shipped model and the personal counts.
//!
//! A 4-gram needs three words to the left. The beginning of the sentence is a
//! beginning-of-sentence mark so the first words are not scored as unigrams.
//! Once three real words are in the window the mark falls out of the key.

/// Private mark. It is not a word character, so the tokenizer cannot emit it.
pub(crate) const BOS_MARK: &str = "\u{2}";

/// Words of history kept on a query. One more than this and the left edge is dropped.
pub const MAX_HISTORY: usize = 3;

/// Left edge used to build an n-gram key. Oldest first.
///
/// `truncated` means `history` already dropped words that stood further left
/// in this sentence, so the beginning mark must not be inserted in front of them.
pub(crate) fn left_edge(history: &[String], truncated: bool) -> Vec<String> {
    let mut left = Vec::with_capacity(history.len() + 1);
    if !truncated {
        left.push(BOS_MARK.to_string());
    }
    left.extend(history.iter().cloned());
    left
}

/// Last `need` items of `left`, when the left edge is long enough.
pub(crate) fn context_tail(left: &[String], need: usize) -> Option<&[String]> {
    if left.len() < need {
        return None;
    }
    Some(&left[left.len() - need..])
}

pub(crate) fn context_key(parts: &[String]) -> String {
    let mut key = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            key.push('\u{1}');
        }
        key.push_str(part);
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_sentence_keeps_the_beginning_mark_in_the_four_gram() {
        let history = vec!["i".to_string(), "want".to_string()];
        let left = left_edge(&history, false);
        let key = context_tail(&left, 3).unwrap();
        assert_eq!(key, [BOS_MARK, "i", "want"]);
    }

    #[test]
    fn three_words_push_the_beginning_mark_out_of_the_four_gram() {
        let history = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let left = left_edge(&history, false);
        let key = context_tail(&left, 3).unwrap();
        assert_eq!(key, ["a", "b", "c"]);
    }
}
