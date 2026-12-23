//! Shift-aware keycap labels, matching `input/KeyGlyphs.cpp`.

use gazer_core::page::{ActionType, PageAction};

struct Pair {
    unshifted: char,
    shifted: char,
}

const PAIRS: &[Pair] = &[
    Pair {
        unshifted: '`',
        shifted: '~',
    },
    Pair {
        unshifted: '1',
        shifted: '!',
    },
    Pair {
        unshifted: '2',
        shifted: '@',
    },
    Pair {
        unshifted: '3',
        shifted: '#',
    },
    Pair {
        unshifted: '4',
        shifted: '$',
    },
    Pair {
        unshifted: '5',
        shifted: '%',
    },
    Pair {
        unshifted: '6',
        shifted: '^',
    },
    Pair {
        unshifted: '7',
        shifted: '&',
    },
    Pair {
        unshifted: '8',
        shifted: '*',
    },
    Pair {
        unshifted: '9',
        shifted: '(',
    },
    Pair {
        unshifted: '0',
        shifted: ')',
    },
    Pair {
        unshifted: '-',
        shifted: '_',
    },
    Pair {
        unshifted: '=',
        shifted: '+',
    },
    Pair {
        unshifted: '[',
        shifted: '{',
    },
    Pair {
        unshifted: ']',
        shifted: '}',
    },
    Pair {
        unshifted: ';',
        shifted: ':',
    },
    Pair {
        unshifted: '\'',
        shifted: '"',
    },
    Pair {
        unshifted: '\\',
        shifted: '|',
    },
    Pair {
        unshifted: ',',
        shifted: '<',
    },
    Pair {
        unshifted: '.',
        shifted: '>',
    },
    Pair {
        unshifted: '/',
        shifted: '?',
    },
];

fn find_pair(ch: char) -> Option<&'static Pair> {
    PAIRS
        .iter()
        .find(|pair| pair.unshifted == ch || pair.shifted == ch)
}

fn shifted_char(ch: char) -> char {
    if ch.is_alphabetic() {
        return ch.to_uppercase().next().unwrap_or(ch);
    }
    find_pair(ch).map(|pair| pair.shifted).unwrap_or(ch)
}

fn is_typable_label(label: &str, send_key: &str) -> bool {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 2 {
        return false;
    }
    if label.eq_ignore_ascii_case(send_key) {
        return true;
    }
    let mut chars = send_key.chars();
    let Some(ch) = chars.next() else {
        return false;
    };
    if chars.next().is_some() {
        return false;
    }
    if label.eq_ignore_ascii_case(&ch.to_string()) {
        return true;
    }
    if let Some(pair) = find_pair(ch) {
        return label == pair.unshifted.to_string() || label == pair.shifted.to_string();
    }
    false
}

fn shifted_glyph(send_key: &str) -> Option<String> {
    let mut chars = send_key.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(shifted_char(ch).to_string())
}

fn display_label_for_key(label: &str, send_key: &str, shift_held: bool) -> String {
    if !shift_held || send_key.is_empty() {
        return label.to_string();
    }
    let Some(glyph) = shifted_glyph(send_key) else {
        return label.to_string();
    };
    if !is_typable_label(label, send_key) {
        return label.to_string();
    }
    glyph
}

fn override_send_key<'a>(send_key: &'a str, shift_send_key: &'a str, shift_held: bool) -> &'a str {
    let shift = shift_send_key.trim();
    if shift_held && !shift.is_empty() {
        shift
    } else {
        send_key.trim()
    }
}

/// Label shown on a key while Shift is held or latched.
pub fn display_label(label: &str, icon: &str, actions: &[PageAction], shift_held: bool) -> String {
    let mut send_key = "";
    let mut shift_send_key = "";
    for action in actions {
        if action.ty != ActionType::Send
            || !action.send_edge.trim().is_empty()
            || (!action.send_key.is_empty()
                && gazer_core::page::ModifierState::is_modifier(&action.send_key))
        {
            continue;
        }
        send_key = &action.send_key;
        shift_send_key = &action.shift_send_key;
        break;
    }
    if shift_held && !shift_send_key.trim().is_empty() {
        if !icon.is_empty() && label.is_empty() {
            return label.to_string();
        }
        return override_send_key(send_key, shift_send_key, true).to_string();
    }
    let mut shown = label.to_string();
    if shown.is_empty() && icon.is_empty() && !send_key.trim().is_empty() {
        shown = send_key.trim().to_string();
    }
    display_label_for_key(&shown, send_key, shift_held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::page::PageAction;

    fn send(key: &str) -> PageAction {
        PageAction {
            ty: ActionType::Send,
            send_key: key.to_string(),
            ..PageAction::default()
        }
    }

    #[test]
    fn shift_swaps_digit_and_letter_caps() {
        assert_eq!(display_label("1", "", &[send("1")], true), "!");
        assert_eq!(display_label("q", "", &[send("q")], true), "Q");
        assert_eq!(display_label("1", "", &[send("1")], false), "1");
        assert_eq!(display_label("Space", "", &[send("Space")], true), "Space");
    }
}
