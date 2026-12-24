//! Wrapped phrase layout, caret, and word selection.
//!
//! Glyph advances are UTF-16 units, matching `QString` indexes. The desktop
//! measures those advances with the live font; tests pass a fixed width.

/// One wrapped line. `cursor_x[i]` is the x of caret `start + i`.
#[derive(Debug, Clone, PartialEq)]
pub struct PhraseLine {
    pub start: i32,
    pub end: i32,
    pub y: f32,
    pub height: f32,
    pub cursor_x: Vec<f32>,
}

/// One selectable word. Punctuation and spaces are gaps.
#[derive(Debug, Clone, PartialEq)]
pub struct PhraseWord {
    pub start: i32,
    pub end: i32,
    pub rects: Vec<PhraseRect>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhraseRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PhraseRect {
    #[must_use]
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.w && y <= self.y + self.h
    }
}

/// Result of a caret or word edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhraseSelect {
    pub caret: i32,
    pub sel_start: i32,
    pub sel_end: i32,
}

/// Lay out `text` with one advance per UTF-16 unit. Wraps on spaces, then anywhere.
#[must_use]
pub fn layout_phrase(
    text: &str,
    advances: &[f32],
    width: f32,
    line_height: f32,
) -> Vec<PhraseLine> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let width = width.max(1.0);
    let line_height = line_height.max(1.0);
    if units.is_empty() {
        return vec![PhraseLine {
            start: 0,
            end: 0,
            y: 0.0,
            height: line_height,
            cursor_x: vec![0.0],
        }];
    }
    let mut lines = Vec::new();
    let mut start = 0usize;
    while start < units.len() {
        let mut end = start;
        let mut x = 0.0;
        let mut last_break = start;
        while end < units.len() {
            let adv = advance_at(advances, end);
            if end > start && x + adv > width {
                break;
            }
            x += adv;
            end += 1;
            if is_break_unit(units[end - 1]) {
                last_break = end;
            }
        }
        if end < units.len() && last_break > start {
            end = last_break;
        }
        if end == start {
            end = (start + 1).min(units.len());
        }
        let mut cursor_x = Vec::with_capacity(end - start + 1);
        let mut at = 0.0;
        cursor_x.push(0.0);
        for index in start..end {
            at += advance_at(advances, index);
            cursor_x.push(at);
        }
        let y = lines.len() as f32 * line_height;
        lines.push(PhraseLine {
            start: start as i32,
            end: end as i32,
            y,
            height: line_height,
            cursor_x,
        });
        start = end;
    }
    lines
}

/// Caret at a point in the padded phrase box. Coordinates are relative to the pad origin.
#[must_use]
pub fn caret_at_point(lines: &[PhraseLine], x: f32, y: f32) -> i32 {
    let Some(line) = line_at_y(lines, y) else {
        return 0;
    };
    nearest_caret(line, x)
}

/// Screen position of `caret`. Soft wraps pin to the earlier line.
#[must_use]
pub fn caret_xy(lines: &[PhraseLine], caret: i32) -> (f32, f32, f32) {
    if lines.is_empty() {
        return (0.0, 0.0, 1.0);
    }
    let caret = caret.max(0);
    if let Some(index) = boundary_line(lines, caret) {
        let line = &lines[index];
        let x = *line.cursor_x.last().unwrap_or(&0.0);
        return (x, line.y, line.height);
    }
    for line in lines {
        if caret >= line.start && caret <= line.end {
            let i = (caret - line.start) as usize;
            let x = line.cursor_x.get(i).copied().unwrap_or(0.0);
            return (x, line.y, line.height);
        }
    }
    let last = lines.last().unwrap();
    (*last.cursor_x.last().unwrap_or(&0.0), last.y, last.height)
}

/// Letter/digit runs, matching `alphanumericCaretTokens`.
#[must_use]
pub fn word_tokens(text: &str) -> Vec<(i32, i32)> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < units.len() {
        if !is_word_unit(units[i]) {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < units.len() && is_word_unit(units[i]) {
            i += 1;
        }
        out.push((start as i32, i as i32));
    }
    out
}

/// Word rects from wrapped lines.
#[must_use]
pub fn word_spans(lines: &[PhraseLine], tokens: &[(i32, i32)]) -> Vec<PhraseWord> {
    let mut out = Vec::new();
    for &(start, end) in tokens {
        if end <= start {
            continue;
        }
        let mut rects = Vec::new();
        for line in lines {
            let a = start.max(line.start);
            let b = end.min(line.end);
            if a >= b {
                continue;
            }
            let i1 = (a - line.start) as usize;
            let i2 = (b - line.start) as usize;
            if i1 >= line.cursor_x.len() || i2 >= line.cursor_x.len() {
                continue;
            }
            let x1 = line.cursor_x[i1];
            let x2 = line.cursor_x[i2];
            rects.push(PhraseRect {
                x: x1.min(x2),
                y: line.y,
                w: (x2 - x1).abs().max(1.0),
                h: line.height.max(1.0),
            });
        }
        if !rects.is_empty() {
            out.push(PhraseWord { start, end, rects });
        }
    }
    out
}

/// Word under `(x, y)`, or `-1`.
#[must_use]
pub fn word_index_at(words: &[PhraseWord], x: f32, y: f32) -> i32 {
    let mut best = -1;
    let mut best_area = 0.0;
    for (index, word) in words.iter().enumerate() {
        for rect in &word.rects {
            if !rect.contains(x, y) {
                continue;
            }
            let area = rect.w * rect.h;
            if best < 0 || area < best_area {
                best = index as i32;
                best_area = area;
            }
        }
    }
    best
}

/// Select one word, or extend the range when `shift` is set.
#[must_use]
pub fn select_word_range(
    caret: i32,
    sel_start: i32,
    sel_end: i32,
    word_start: i32,
    word_end: i32,
    shift: bool,
) -> PhraseSelect {
    if word_inside(word_start, word_end, sel_start, sel_end) {
        return PhraseSelect {
            caret,
            sel_start,
            sel_end,
        };
    }
    let has_sel = sel_start >= 0 && sel_end > sel_start;
    if !shift || !has_sel {
        return PhraseSelect {
            caret: word_end,
            sel_start: word_start,
            sel_end: word_end,
        };
    }
    let start = sel_start.min(word_start);
    let end = sel_end.max(word_end);
    PhraseSelect {
        caret: if word_start < sel_start { start } else { end },
        sel_start: start,
        sel_end: end,
    }
}

fn advance_at(advances: &[f32], index: usize) -> f32 {
    advances.get(index).copied().unwrap_or(8.0).max(0.0)
}

fn is_break_unit(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x09 | 0x0A)
}

fn is_word_unit(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(|ch| ch.is_alphanumeric())
}

fn line_at_y(lines: &[PhraseLine], y: f32) -> Option<&PhraseLine> {
    if lines.is_empty() {
        return None;
    }
    for line in lines {
        if y >= line.y && y < line.y + line.height {
            return Some(line);
        }
    }
    if y < lines[0].y {
        Some(&lines[0])
    } else {
        lines.last()
    }
}

fn nearest_caret(line: &PhraseLine, x: f32) -> i32 {
    let mut best = line.start;
    let mut best_d = f32::MAX;
    for (i, cursor) in line.cursor_x.iter().enumerate() {
        let d = (cursor - x).abs();
        if d < best_d {
            best_d = d;
            best = line.start + i as i32;
        }
    }
    best
}

fn boundary_line(lines: &[PhraseLine], caret: i32) -> Option<usize> {
    (0..lines.len().saturating_sub(1))
        .find(|&i| caret == lines[i].end && lines[i + 1].start == caret)
}

fn word_inside(word_start: i32, word_end: i32, sel_start: i32, sel_end: i32) -> bool {
    sel_start >= 0 && sel_end > sel_start && word_start >= sel_start && word_end <= sel_end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advances(text: &str, width: f32) -> Vec<f32> {
        text.encode_utf16().map(|_| width).collect()
    }

    #[test]
    fn wrap_tracks_lines_and_places_caret_on_the_second_line() {
        let text = "hello world";
        let lines = layout_phrase(text, &advances(text, 10.0), 50.0, 20.0);
        assert!(lines.len() >= 2, "{lines:?}");
        assert_eq!(lines[0].start, 0);
        let caret = caret_at_point(&lines, 15.0, 25.0);
        assert!(caret > lines[1].start);
        let (x, y, h) = caret_xy(&lines, caret);
        assert!(y >= 20.0);
        assert_eq!(h, 20.0);
        assert!(x >= 0.0);
    }

    #[test]
    fn word_hit_selects_the_token_under_the_point() {
        let text = "Hi there";
        let lines = layout_phrase(text, &advances(text, 10.0), 200.0, 16.0);
        let words = word_spans(&lines, &word_tokens(text));
        assert_eq!(words.len(), 2);
        let index = word_index_at(&words, 5.0, 8.0);
        assert_eq!(index, 0);
        let picked = select_word_range(0, -1, -1, words[0].start, words[0].end, false);
        assert_eq!(picked.sel_start, 0);
        assert_eq!(picked.sel_end, 2);
        let ranged = select_word_range(
            picked.caret,
            picked.sel_start,
            picked.sel_end,
            words[1].start,
            words[1].end,
            true,
        );
        assert_eq!(ranged.sel_start, 0);
        assert_eq!(ranged.sel_end, 8);
    }
}
