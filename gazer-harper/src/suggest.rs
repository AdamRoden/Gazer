//! Harper suggestion variants, capped the way desktop chips are.

use harper_core::linting::Suggestion;

use crate::SuggestionEdit;

/// Desktop `harperChipsForLint` keeps five chips.
const MAX_SUGGESTIONS: usize = 5;

pub(crate) fn map_suggestions(
    start_utf16: usize,
    end_utf16: usize,
    suggestions: &[Suggestion],
) -> Vec<SuggestionEdit> {
    suggestions
        .iter()
        .take(MAX_SUGGESTIONS)
        .map(|suggestion| map_one(start_utf16, end_utf16, suggestion))
        .collect()
}

fn map_one(start: usize, end: usize, suggestion: &Suggestion) -> SuggestionEdit {
    match suggestion {
        Suggestion::ReplaceWith(chars) => {
            let replacement: String = chars.iter().collect();
            let label = if replacement.is_empty() {
                "Remove".to_owned()
            } else {
                replacement.clone()
            };
            SuggestionEdit {
                label,
                replacement,
                start_utf16: start,
                end_utf16: end,
            }
        }
        Suggestion::InsertAfter(chars) => {
            let replacement: String = chars.iter().collect();
            let label = if replacement.is_empty() {
                "Insert".to_owned()
            } else {
                format!("Insert {replacement}")
            };
            SuggestionEdit {
                label,
                replacement,
                start_utf16: end,
                end_utf16: end,
            }
        }
        Suggestion::Remove => SuggestionEdit {
            label: "Remove".to_owned(),
            replacement: String::new(),
            start_utf16: start,
            end_utf16: end,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::map_suggestions;
    use harper_core::linting::Suggestion;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn replace_insert_and_remove() {
        let suggestions = [
            Suggestion::ReplaceWith(chars("the")),
            Suggestion::ReplaceWith(Vec::new()),
            Suggestion::InsertAfter(chars(",")),
            Suggestion::InsertAfter(Vec::new()),
            Suggestion::Remove,
        ];
        let edits = map_suggestions(2, 5, &suggestions);
        assert_eq!(edits.len(), 5);

        assert_eq!(edits[0].label, "the");
        assert_eq!(edits[0].replacement, "the");
        assert_eq!((edits[0].start_utf16, edits[0].end_utf16), (2, 5));

        assert_eq!(edits[1].label, "Remove");
        assert_eq!(edits[1].replacement, "");
        assert_eq!((edits[1].start_utf16, edits[1].end_utf16), (2, 5));

        assert_eq!(edits[2].label, "Insert ,");
        assert_eq!(edits[2].replacement, ",");
        assert_eq!((edits[2].start_utf16, edits[2].end_utf16), (5, 5));

        assert_eq!(edits[3].label, "Insert");
        assert_eq!(edits[3].replacement, "");
        assert_eq!((edits[3].start_utf16, edits[3].end_utf16), (5, 5));

        assert_eq!(edits[4].label, "Remove");
        assert_eq!(edits[4].replacement, "");
        assert_eq!((edits[4].start_utf16, edits[4].end_utf16), (2, 5));
    }

    #[test]
    fn caps_at_five_suggestions() {
        let suggestions: Vec<Suggestion> = (0..8)
            .map(|i| Suggestion::ReplaceWith(chars(&format!("s{i}"))))
            .collect();
        let edits = map_suggestions(0, 1, &suggestions);
        let labels: Vec<_> = edits.iter().map(|edit| edit.label.as_str()).collect();
        assert_eq!(labels, ["s0", "s1", "s2", "s3", "s4"]);
    }
}
