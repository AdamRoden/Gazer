use gazer_predict::{
    build_from_sentences, predict, query_at, validate_header, write_header, BuildOptions, Personal,
    PhraseBank, Section, BACKOFF_ALPHA, MAGIC,
};

fn end(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap()
}

fn model(lines: &[&str]) -> gazer_predict::Model {
    build_from_sentences(lines, &BuildOptions::default()).unwrap()
}

#[test]
fn next_word_follows_the_sentence_and_resets_after_a_boundary() {
    let trained = model(&[
        "I want water.",
        "I want water.",
        "I want food.",
        "I need help.",
    ]);
    let phrase = "I want ";
    let hits = predict(&trained, None, None, phrase, end(phrase), 5);
    assert_eq!(hits[0].text, "water");
    assert_eq!(hits[1].text, "food");

    let fresh = "I want water. ";
    let hits = predict(&trained, None, None, fresh, end(fresh), 5);
    assert_eq!(hits[0].text, "I");
    assert!(
        hits[0].log_prob
            > hits
                .iter()
                .find(|hit| hit.text == "water")
                .map(|hit| hit.log_prob)
                .unwrap_or(f64::MIN)
    );
}

#[test]
fn prefix_completes_the_open_token() {
    let trained = model(&["I want water.", "I want food."]);
    let hits = predict(&trained, None, None, "I wa", end("I wa"), 5);
    assert_eq!(hits[0].text, "want");
}

#[test]
fn apostrophe_free_prefix_matches_a_contraction() {
    let trained = model(&["I don't know."]);
    let hits = predict(&trained, None, None, "I don", end("I don"), 5);
    assert_eq!(hits[0].text.to_lowercase(), "don't");
}

#[test]
fn personal_counts_promote_a_word_the_corpus_never_saw() {
    let trained = model(&["I want water.", "I want water.", "I want food."]);
    let mut personal = Personal::new();
    let left = vec!["i".to_string(), "want".to_string()];
    for _ in 0..40 {
        personal.observe(&left, "xyzzy", false);
    }
    let phrase = "I want ";
    let hits = predict(&trained, Some(&personal), None, phrase, end(phrase), 5);
    assert_eq!(hits[0].text, "xyzzy");
}

#[test]
fn an_unseen_personal_context_leaves_the_shipped_ranking() {
    let trained = model(&["I want water.", "I want water.", "I want food."]);
    let mut personal = Personal::new();
    personal.observe(&["please".to_string()], "xyzzy", false);
    let phrase = "I want ";
    let hits = predict(&trained, Some(&personal), None, phrase, end(phrase), 5);
    assert_eq!(hits[0].text, "water");
}

#[test]
fn blocklist_drops_a_word_at_build_time() {
    let mut options = BuildOptions::default();
    options.blocklist.push("water".to_string());
    let trained = build_from_sentences(
        &["I want water.", "I want water.", "I want food."],
        &options,
    )
    .unwrap();
    let phrase = "I want ";
    let hits = predict(&trained, None, None, phrase, end(phrase), 5);
    assert!(hits.iter().all(|hit| hit.text.to_lowercase() != "water"));
    assert_eq!(hits[0].text, "food");
}

#[test]
fn suggestions_never_include_special_tokens() {
    let trained = model(&["I want water."]);
    let hits = predict(&trained, None, None, "", 0, 8);
    for hit in hits {
        assert!(!hit.text.starts_with('<'));
    }
}

#[test]
fn query_history_stops_at_three_words() {
    let query = query_at("one two three four ", end("one two three four "));
    assert!(query.truncated);
    assert_eq!(
        query.history,
        vec!["two".to_string(), "three".to_string(), "four".to_string()]
    );
}

#[test]
fn header_magic_is_gznp() {
    assert_eq!(&MAGIC.to_le_bytes(), b"GZNP");
    let mut bytes = write_header(
        &[Section {
            offset: 64,
            length: 0,
        }],
        &[0u8; 32],
    );
    bytes.resize(64, 0);
    assert!(validate_header(&bytes).is_ok());
}

#[test]
fn a_chosen_line_outranks_the_statistical_model() {
    let trained = model(&["I want water.", "I want water.", "I want food."]);
    let phrases = PhraseBank::from_lines(&["I want the remote"]);
    let phrase = "I want ";
    let hits = predict(&trained, None, Some(&phrases), phrase, end(phrase), 5);
    assert_eq!(hits[0].text, "the");
}

#[test]
fn a_long_line_still_continues_past_the_four_gram_window() {
    let trained = model(&["I want water."]);
    let phrases = PhraseBank::from_lines(&["one two three four five"]);
    let spoken = "one two three four ";
    let hits = predict(&trained, None, Some(&phrases), spoken, end(spoken), 5);
    assert_eq!(hits[0].text, "five");
}

#[test]
fn phrase_casing_is_kept() {
    let trained = model(&["I want water."]);
    let phrases = PhraseBank::from_lines(&["Stranger Things"]);
    let spoken = "Stranger ";
    let hits = predict(&trained, None, Some(&phrases), spoken, end(spoken), 5);
    assert_eq!(hits[0].text, "Things");
}

#[test]
fn backoff_constant_matches_the_spec() {
    assert!((BACKOFF_ALPHA - 0.4).abs() < f64::EPSILON);
}

#[test]
fn sentence_case_does_not_stick_to_the_next_use() {
    let bank = PhraseBank::from_lines(&["Water is good."]);
    let mid = bank.suggestions(&["i".to_string(), "need".to_string()], "w", false, 8);
    assert_eq!(mid.first().map(String::as_str), Some("water"));
    let start = bank.suggestions(&[], "", true, 4);
    assert_eq!(start.first().map(String::as_str), Some("Water"));
}

#[test]
fn a_proper_name_keeps_its_capital_mid_sentence() {
    let bank = PhraseBank::from_lines(&["John is here.", "Tell John now."]);
    let hits = bank.suggestions(&["tell".to_string()], "", false, 4);
    assert_eq!(hits.first().map(String::as_str), Some("John"));
}

#[test]
fn an_internal_capital_is_kept() {
    let bank = PhraseBank::from_lines(&["I want my iPhone."]);
    let hits = bank.suggestions(
        &["i".to_string(), "want".to_string(), "my".to_string()],
        "",
        false,
        4,
    );
    assert_eq!(hits, vec!["iPhone".to_string()]);
}

#[test]
fn a_typed_line_does_not_become_shipped_vocabulary() {
    let mut bank = PhraseBank::from_lines(&["I want water."]);
    assert!(bank.is_shipped_word("water"));
    bank.add_line("I want watre");
    assert!(!bank.is_shipped_word("watre"));
    let hits = bank.suggestions(&["i".to_string(), "want".to_string()], "", false, 8);
    assert!(hits.iter().any(|hit| hit == "water"));
    assert!(hits.iter().all(|hit| hit != "watre"));
    bank.allow_words(["watre"]);
    let hits = bank.suggestions(&["i".to_string(), "want".to_string()], "", false, 8);
    assert!(hits.iter().any(|hit| hit == "watre"));
}

#[test]
fn an_empty_prefix_without_a_matching_line_adds_no_common_words() {
    let bank = PhraseBank::from_lines(&["How are you?"]);
    assert!(bank
        .suggestions(&["purple".to_string()], "", false, 8)
        .is_empty());
    let how = bank.suggestions(&["tell".to_string()], "h", false, 4);
    assert_eq!(how.first().map(String::as_str), Some("how"));
}
