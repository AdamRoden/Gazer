//! UTF-16 offsets and Qt character classes that the ASCII fixtures do not cover.

use gazer_core::{
    delete_word_before, pad_insert, plan_phrase_backspace, plan_phrase_insert, remove_token,
    remove_word, tokenize,
};

fn units(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap()
}

#[test]
fn emoji_token_uses_utf16_offsets() {
    let text = "a😀b";
    assert_eq!(units(text), 4);
    let tokens = tokenize(text);
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].text, "a😀b");
    assert_eq!(tokens[0].start, 0);
    assert_eq!(tokens[0].end, 4);
}

#[test]
fn nbsp_stays_inside_a_token_and_other_spaces_split_only_when_ascii() {
    let tokens = tokenize("a\u{00A0}b c");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].text, "a\u{00A0}b");
    assert_eq!(tokens[0].end, 3);
    assert_eq!(tokens[1].text, "c");
    assert_eq!(tokens[1].start, 4);

    // Em space is not ASCII whitespace, so `\S+` keeps it. Vertical tab splits.
    assert_eq!(tokenize("a\u{2003}b").len(), 1);
    assert_eq!(tokenize("a\u{000B}b").len(), 2);
    // U+FEFF is whitespace in JS `\s` and not in Qt `\S` or `QChar::isSpace`.
    assert_eq!(tokenize("a\u{FEFF}b").len(), 1);
}

#[test]
fn qt_space_bounds_a_word_for_nbsp_and_c1_but_not_nel() {
    // Trailing space is part of the deletion, so a word with only a trailing NBSP goes away.
    assert_eq!(delete_word_before("ab\u{00A0}", 3).text, "");

    // The separator before the word is kept. NBSP and U+001C are `QChar::isSpace`
    // (U+001C is not `char::is_whitespace`). U+0085 NEL is the other way around,
    // so it stays inside the deleted run.
    let nbsp = delete_word_before("ab\u{00A0}cd", 5);
    assert_eq!(nbsp.text, "ab\u{00A0}");
    assert_eq!(nbsp.caret, 3);

    let file_sep = delete_word_before("ab\u{001C}cd", 5);
    assert_eq!(file_sep.text, "ab\u{001C}");
    assert_eq!(file_sep.caret, 3);

    let nel = delete_word_before("ab\u{0085}cd", 5);
    assert_eq!(nel.text, "");
    assert_eq!(nel.caret, 0);
}

#[test]
fn em_space_is_one_token_and_still_a_word_boundary() {
    let text = "ab\u{2003}cd";
    assert_eq!(tokenize(text).len(), 1);
    let edit = delete_word_before(text, units(text));
    assert_eq!(edit.text, "ab\u{2003}");
    assert_eq!(edit.caret, 3);
}

#[test]
fn pad_treats_nbsp_as_space_and_emoji_as_a_neighbor() {
    assert_eq!(pad_insert("a\u{00A0}", 2, "b"), "b");
    assert_eq!(pad_insert("😀", 0, "x"), "x ");
    assert_eq!(pad_insert("😀", 2, "x"), " x");
    // A start past the end clamps the insert, then `mid` from the original index is empty.
    assert_eq!(pad_insert("hi", 100, "x"), "");
}

#[test]
fn accented_sentence_start_and_lexicon_name() {
    let first = plan_phrase_insert("école", 5, ' ', &|_| false);
    assert!(first.apply);
    assert_eq!(first.text, "École ");
    assert_eq!(first.start, 0);
    assert_eq!(first.end, 5);
    assert_eq!(first.caret, 6);
    assert!(!first.punct_undo);

    let text = "to élise";
    let named = plan_phrase_insert(text, units(text), ' ', &|word| word == "élise");
    assert!(named.apply);
    assert_eq!(named.text, "Élise ");
    assert_eq!(named.start, 3);

    let lowered = plan_phrase_backspace("École ", 6, false, &|_| false);
    assert!(lowered.apply);
    assert_eq!(lowered.text, "école");
    assert_eq!(lowered.caret, 5);
}

#[test]
fn emoji_is_not_a_letter_and_a_split_pair_does_not_panic() {
    let edit = plan_phrase_insert("😀hi", 4, ' ', &|_| false);
    assert!(
        !edit.apply,
        "hi after an emoji is not the start of a sentence"
    );

    // Caret between the surrogate halves. Classification must not decode the pair.
    let split = plan_phrase_insert("😀", 1, ' ', &|_| false);
    assert!(!split.apply);
    assert_eq!(split.caret, 1);
}

#[test]
fn nbsp_before_a_word_is_a_sentence_space() {
    let text = "\u{00A0}hello";
    let edit = plan_phrase_insert(text, units(text), ' ', &|_| false);
    assert!(edit.apply);
    assert_eq!(edit.text, "Hello ");
    assert_eq!(edit.start, 1);
}

#[test]
fn delete_and_remove_emoji_words() {
    let text = "hi 😀";
    let edit = delete_word_before(text, units(text));
    assert_eq!(edit.text, "hi ");
    assert_eq!(edit.caret, 3);

    let phrase = "hi 😀 yo";
    let removed = remove_word(phrase, 1);
    assert_eq!(removed.text, "hi yo");
    assert_eq!(removed.caret, 3);
}

#[test]
fn remove_word_uses_the_tail_chip_window() {
    let words: Vec<String> = (0..13).map(|i| format!("w{i}")).collect();
    let text = words.join(" ");
    let pager = remove_word(&text, 0);
    assert_eq!(pager.text, text);
    assert_eq!(pager.caret, units(&text));

    // Window follows the tail: 13 tokens, 10 word slots, so slot 1 is w3.
    let removed = remove_word(&text, 1);
    assert!(!removed.text.contains("w3"));
    assert!(removed.text.contains("w2 w4"));
    assert_eq!(removed.caret, 9);
}

#[test]
fn remove_token_uses_a_plain_index() {
    let words: Vec<String> = (0..14).map(|i| format!("w{i}")).collect();
    let text = words.join(" ");
    let removed = remove_token(&text, 13).expect("14th word");
    let rest = words[..13].join(" ");
    assert_eq!(removed.text, rest);
    assert_eq!(removed.caret, units(&rest));
    assert!(remove_token(&text, 14).is_none());
    assert!(remove_token(&text, -1).is_none());

    // Window map is unchanged: 14 tokens, slot 0 is a pager, slot 1 is w4.
    let pager = remove_word(&text, 0);
    assert_eq!(pager.text, text);
    assert_eq!(pager.caret, units(&text));
    let window = remove_word(&text, 1);
    assert!(!window.text.contains("w4"));
    assert!(window.text.contains("w3 w5"));
}

#[test]
fn punct_pull_sets_punct_undo() {
    // The first word of a sentence is capitalized when the mark is pulled in.
    let edit = plan_phrase_insert("hello ", 6, '.', &|_| false);
    assert!(edit.apply);
    assert!(edit.punct_undo);
    assert_eq!(edit.text, "Hello. ");
    assert_eq!(edit.start, 0);
    assert_eq!(edit.end, 6);
    assert_eq!(edit.caret, 7);

    let mid = plan_phrase_insert("see hello ", 10, '.', &|_| false);
    assert!(mid.apply);
    assert!(mid.punct_undo);
    assert_eq!(mid.text, ". ");
    assert_eq!(mid.start, 9);
    assert_eq!(mid.caret, 11);
}

#[test]
fn sharp_s_capital_stays_one_unit() {
    // `QChar::toUpper` cannot expand ß to SS, so the first unit is unchanged.
    let edit = plan_phrase_insert("ßeta", 4, ' ', &|_| false);
    assert!(edit.apply);
    assert_eq!(edit.text, "ßeta ");
}
