//! Fix-all sentence preview. Same edit order as desktop `ComposeHarper.cpp`,
//! with mark ranges shifted when an earlier edit changes the UTF-16 length.

use crate::{Lint, SentencePiece, SentencePreview};

struct Planned {
    start: usize,
    end: usize,
    text: String,
    active: bool,
}

struct Mark {
    start: usize,
    end: usize,
    active: bool,
}

pub(crate) fn sentence_preview(phrase: &str, lints: &[Lint]) -> SentencePreview {
    let Some(latest) = latest_with_suggestion(lints) else {
        return SentencePreview::unavailable();
    };
    let mut planned = Vec::new();
    for (index, lint) in lints.iter().enumerate() {
        let Some(suggestion) = lint.suggestions.first() else {
            continue;
        };
        if suggestion.label.is_empty() {
            continue;
        }
        planned.push(Planned {
            start: suggestion.start_utf16,
            end: suggestion.end_utf16,
            text: suggestion.replacement.clone(),
            active: index == latest,
        });
    }
    if planned.is_empty() {
        return SentencePreview::unavailable();
    }
    // Rightmost edit first, so a left edit still addresses the original string.
    planned.sort_by_key(|edit| std::cmp::Reverse(edit.start));

    let mut units: Vec<u16> = phrase.encode_utf16().collect();
    let mut marks: Vec<Mark> = Vec::new();
    let mut guard = units.len();
    let mut applied = 0usize;
    for edit in planned {
        let start = edit.start.min(units.len());
        let end = edit.end.max(start).min(units.len());
        if end > guard {
            continue;
        }
        let replacement: Vec<u16> = edit.text.encode_utf16().collect();
        let new_len = replacement.len();
        let delta = new_len as isize - (end - start) as isize;
        units.splice(start..end, replacement);
        // Marks already recorded sit at or after `end`. A shorter or longer
        // replacement moves them by `delta`.
        for mark in &mut marks {
            if mark.start >= end {
                mark.start = shift(mark.start, delta);
                mark.end = shift(mark.end, delta);
            }
        }
        if new_len > 0 {
            marks.push(Mark {
                start,
                end: start + new_len,
                active: edit.active,
            });
        }
        guard = start;
        applied += 1;
    }

    let next = units_to_string(&units);
    if applied == 0 || next == phrase {
        return SentencePreview::unavailable();
    }
    marks.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));
    let pieces = pieces_from(&units, &marks);
    debug_assert_eq!(
        pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<String>(),
        next
    );
    SentencePreview {
        available: true,
        phrase: next,
        pieces,
        applied_count: applied,
    }
}

/// Highest end, then highest start. Only lints that have a suggestion qualify.
fn latest_with_suggestion(lints: &[Lint]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, lint) in lints.iter().enumerate() {
        if lint.suggestions.is_empty() {
            continue;
        }
        let take = match best {
            None => true,
            Some(prev) => {
                let other = &lints[prev];
                lint.end_utf16 > other.end_utf16
                    || (lint.end_utf16 == other.end_utf16 && lint.start_utf16 > other.start_utf16)
            }
        };
        if take {
            best = Some(index);
        }
    }
    best
}

fn pieces_from(units: &[u16], marks: &[Mark]) -> Vec<SentencePiece> {
    let mut pieces = Vec::new();
    let mut cursor = 0usize;
    for mark in marks {
        if mark.start > cursor {
            push_piece(&mut pieces, units, cursor, mark.start, false, false);
        }
        let start = mark.start.max(cursor);
        if mark.end > start {
            push_piece(&mut pieces, units, start, mark.end, true, mark.active);
        }
        cursor = cursor.max(mark.end);
    }
    if cursor < units.len() {
        push_piece(&mut pieces, units, cursor, units.len(), false, false);
    }
    pieces
}

fn push_piece(
    pieces: &mut Vec<SentencePiece>,
    units: &[u16],
    start: usize,
    end: usize,
    marked: bool,
    active: bool,
) {
    let text = slice_units(units, start, end);
    if text.is_empty() {
        return;
    }
    pieces.push(SentencePiece {
        text,
        marked,
        active,
    });
}

fn shift(pos: usize, delta: isize) -> usize {
    pos.checked_add_signed(delta).unwrap_or(0)
}

fn slice_units(units: &[u16], start: usize, end: usize) -> String {
    let start = start.min(units.len());
    let end = end.max(start).min(units.len());
    units_to_string(&units[start..end])
}

fn units_to_string(units: &[u16]) -> String {
    String::from_utf16(units).unwrap_or_else(|_| String::from_utf16_lossy(units))
}

#[cfg(test)]
mod tests {
    use super::sentence_preview;
    use crate::{Lint, SentencePreview, SuggestionEdit};
    use gazer_core::HarperLintGroup;

    fn lint(start: usize, end: usize, suggestion: SuggestionEdit) -> Lint {
        Lint {
            rule: "Test".to_owned(),
            kind: "Spelling".to_owned(),
            group: HarperLintGroup::Spelling,
            message: String::new(),
            start_utf16: start,
            end_utf16: end,
            suggestions: vec![suggestion],
        }
    }

    fn replace(start: usize, end: usize, text: &str) -> SuggestionEdit {
        SuggestionEdit {
            label: if text.is_empty() {
                "Remove".to_owned()
            } else {
                text.to_owned()
            },
            replacement: text.to_owned(),
            start_utf16: start,
            end_utf16: end,
        }
    }

    fn insert(at: usize, text: &str) -> SuggestionEdit {
        SuggestionEdit {
            label: format!("Insert {text}"),
            replacement: text.to_owned(),
            start_utf16: at,
            end_utf16: at,
        }
    }

    fn marked(preview: &SentencePreview) -> Vec<&str> {
        preview
            .pieces
            .iter()
            .filter(|piece| piece.marked)
            .map(|piece| piece.text.as_str())
            .collect()
    }

    fn active(preview: &SentencePreview) -> Vec<&str> {
        preview
            .pieces
            .iter()
            .filter(|piece| piece.active)
            .map(|piece| piece.text.as_str())
            .collect()
    }

    #[test]
    fn length_changes_shift_later_marks() {
        let lints = vec![
            lint(0, 2, replace(0, 2, "AAA")),
            lint(2, 4, replace(2, 4, "B")),
            lint(4, 6, replace(4, 6, "CCCC")),
        ];
        let preview = sentence_preview("aabbcc", &lints);
        assert!(preview.available);
        assert_eq!(preview.phrase, "AAABCCCC");
        assert_eq!(preview.applied_count, 3);
        assert_eq!(marked(&preview), ["AAA", "B", "CCCC"]);
        assert_eq!(active(&preview), ["CCCC"]);
        let joined: String = preview
            .pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect();
        assert_eq!(joined, preview.phrase);
    }

    #[test]
    fn insert_and_shorter_replace_shift_the_insert() {
        let lints = vec![lint(0, 2, replace(0, 2, "A")), lint(3, 5, insert(5, "Z"))];
        let preview = sentence_preview("ab cd", &lints);
        assert_eq!(preview.phrase, "A cdZ");
        assert_eq!(preview.applied_count, 2);
        assert_eq!(marked(&preview), ["A", "Z"]);
        assert_eq!(active(&preview), ["Z"]);
    }

    #[test]
    fn deletion_leaves_no_empty_piece() {
        let lints = vec![
            lint(0, 2, replace(0, 2, "")),
            lint(2, 4, replace(2, 4, "XYZ")),
        ];
        let preview = sentence_preview("abcd", &lints);
        assert_eq!(preview.phrase, "XYZ");
        assert_eq!(preview.applied_count, 2);
        assert_eq!(marked(&preview), ["XYZ"]);
        assert!(preview.pieces.iter().all(|piece| !piece.text.is_empty()));
    }

    #[test]
    fn overlapping_edits_keep_the_rightmost() {
        let lints = vec![
            lint(0, 6, replace(0, 6, "OUTER")),
            lint(2, 6, replace(2, 6, "IN")),
        ];
        let preview = sentence_preview("abcdef", &lints);
        assert_eq!(preview.phrase, "abIN");
        assert_eq!(preview.applied_count, 1);
        assert_eq!(active(&preview), ["IN"]);
    }

    #[test]
    fn unchanged_phrase_is_unavailable() {
        let lints = vec![lint(0, 2, replace(0, 2, "ab"))];
        let preview = sentence_preview("ab", &lints);
        assert!(!preview.available);
        assert!(preview.phrase.is_empty());
        assert!(preview.pieces.is_empty());
        assert_eq!(preview.applied_count, 0);
    }

    #[test]
    fn tie_on_end_picks_the_higher_start() {
        let lints = vec![
            lint(0, 4, replace(0, 4, "LEFT")),
            lint(1, 4, replace(1, 4, "RIGHT")),
        ];
        let preview = sentence_preview("abcd", &lints);
        assert_eq!(active(&preview), ["RIGHT"]);
        assert_eq!(preview.phrase, "aRIGHT");
    }
}
