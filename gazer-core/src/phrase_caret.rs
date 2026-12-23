//! Phrase caret moves matching Speak `arrowLeft` / `home` / `end`.
//!
//! Offsets are UTF-16 code units.

/// Direction keys the compose page captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretMove {
    Left,
    Right,
    Home,
    End,
}

/// UTF-16 length of `text`.
#[must_use]
pub fn utf16_len(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// Move `caret` by one key. Out-of-range carets clamp first.
#[must_use]
pub fn move_caret(text: &str, caret_utf16: i32, dir: CaretMove) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = i32::try_from(units.len()).unwrap_or(i32::MAX);
    let caret = caret_utf16.clamp(0, len);
    match dir {
        CaretMove::Home => 0,
        CaretMove::End => len,
        CaretMove::Left => prev_boundary(&units, caret),
        CaretMove::Right => next_boundary(&units, caret),
    }
}

/// Place the caret at a 0–1 position along the phrase, used by gaze on the display.
#[must_use]
pub fn caret_at_ratio(text: &str, ratio: f32) -> i32 {
    let len = utf16_len(text);
    if len <= 0 {
        return 0;
    }
    let ratio = ratio.clamp(0.0, 1.0);
    let raw = (ratio * len as f32).round() as i32;
    snap_boundary(text, raw)
}

fn snap_boundary(text: &str, caret: i32) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = i32::try_from(units.len()).unwrap_or(i32::MAX);
    let mut at = caret.clamp(0, len) as usize;
    if at > 0 && at < units.len() && is_low_surrogate(units[at]) {
        at -= 1;
    }
    at as i32
}

fn prev_boundary(units: &[u16], caret: i32) -> i32 {
    if caret <= 0 {
        return 0;
    }
    let mut at = (caret as usize).min(units.len()) - 1;
    if at > 0 && is_low_surrogate(units[at]) {
        at -= 1;
    }
    at as i32
}

fn next_boundary(units: &[u16], caret: i32) -> i32 {
    let len = units.len();
    if caret as usize >= len {
        return len as i32;
    }
    let mut at = caret as usize + 1;
    if at < len && is_low_surrogate(units[at]) {
        at += 1;
    }
    at.min(len) as i32
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_keys_walk_utf16_and_clamp() {
        let text = "Hi 🙂";
        assert_eq!(move_caret(text, 0, CaretMove::Left), 0);
        assert_eq!(move_caret(text, 0, CaretMove::Right), 1);
        let end = utf16_len(text);
        assert_eq!(move_caret(text, end, CaretMove::Right), end);
        assert_eq!(move_caret(text, end, CaretMove::Home), 0);
        assert_eq!(move_caret(text, 0, CaretMove::End), end);
        let after_emoji = move_caret(text, 3, CaretMove::Right);
        assert_eq!(after_emoji, end);
        assert_eq!(caret_at_ratio("abcd", 0.0), 0);
        assert_eq!(caret_at_ratio("abcd", 1.0), 4);
    }
}
