//! Dimension, track, anchor, and chrome-token parsing. Matches `PageDimParse`.

use super::types::{
    DimUnit, FillDir, PageAnchor, PageBox, PageDim, PageDimPair, PageTrackSize, ProgressStyle,
    TrackKind,
};

pub(crate) fn qt_to_f64(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(v) = s.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let (sign, rest) = if let Some(rest) = s.strip_prefix('+') {
        ("+", rest)
    } else if let Some(rest) = s.strip_prefix('-') {
        ("-", rest)
    } else {
        ("", s)
    };
    let normalized = if let Some(rest) = rest.strip_prefix('.') {
        format!("{sign}0.{rest}")
    } else {
        let rest = rest.strip_suffix('.')?;
        format!("{sign}{rest}.0")
    };
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(crate) fn qt_to_i32(raw: &str) -> Option<i32> {
    let s = raw.trim();
    if s.is_empty() || s.contains(['.', 'e', 'E']) {
        return None;
    }
    s.parse::<i32>().ok()
}

fn is_numeric_token(token: &str) -> Option<f64> {
    if token.is_empty() {
        return None;
    }
    if token
        .chars()
        .any(|c| c.is_ascii_alphabetic() && c != 'e' && c != 'E')
    {
        return None;
    }
    if token.chars().any(|c| !c.is_ascii() && c.is_alphabetic()) {
        return None;
    }
    qt_to_f64(token)
}

fn is_simple_fraction(token: &str) -> Option<f64> {
    let slash = token.find('/')?;
    if slash == 0 || token[slash + 1..].contains('/') {
        return None;
    }
    let numerator = is_numeric_token(token[..slash].trim())?;
    let denominator = is_numeric_token(token[slash + 1..].trim())?;
    if denominator == 0.0 {
        return None;
    }
    Some(numerator / denominator)
}

fn looks_like_expression(token: &str) -> bool {
    let mut slashes = 0;
    let mut minuses = 0;
    for (index, ch) in token.chars().enumerate() {
        let letter = ch.is_ascii_alphabetic() || (!ch.is_ascii() && ch.is_alphabetic());
        if letter || matches!(ch, '_' | '*' | '+' | '(' | ')') {
            return true;
        }
        if ch == '/' {
            slashes += 1;
        } else if ch == '-' && index > 0 {
            minuses += 1;
        }
    }
    slashes > 1 || minuses > 0
}

fn is_space(ch: char) -> bool {
    u16::try_from(u32::from(ch))
        .ok()
        .is_some_and(crate::is_qt_space)
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphabetic() || (!ch.is_ascii() && ch.is_alphabetic())
}

fn is_ident_cont(ch: char) -> bool {
    is_ident_start(ch) || ch.is_ascii_digit() || (!ch.is_ascii() && ch.is_numeric())
}

struct Expr<'a> {
    chars: Vec<char>,
    index: usize,
    raw: &'a str,
    error: Option<String>,
    width: f64,
    height: f64,
}

impl<'a> Expr<'a> {
    fn fail(&mut self, message: String) {
        if self.error.is_none() {
            self.error = Some(message);
        }
    }

    fn skip(&mut self) {
        while self.index < self.chars.len() && is_space(self.chars[self.index]) {
            self.index += 1;
        }
    }

    fn eat(&mut self, ch: char) -> bool {
        self.skip();
        if self.index < self.chars.len() && self.chars[self.index] == ch {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn parse(&mut self) -> f64 {
        let value = self.parse_add();
        self.skip();
        if self.error.is_none() && self.index < self.chars.len() {
            let rest: String = self.chars[self.index..].iter().collect();
            self.fail(format!("Unexpected '{rest}' in '{}'", self.raw));
            return 0.0;
        }
        if self.error.is_some() {
            0.0
        } else {
            value
        }
    }

    fn parse_add(&mut self) -> f64 {
        let mut value = self.parse_mul();
        loop {
            if self.error.is_some() {
                return 0.0;
            }
            if self.eat('+') {
                value += self.parse_mul();
            } else if self.eat('-') {
                value -= self.parse_mul();
            } else {
                return value;
            }
        }
    }

    fn parse_mul(&mut self) -> f64 {
        let mut value = self.parse_unary();
        loop {
            if self.error.is_some() {
                return 0.0;
            }
            if self.eat('*') {
                value *= self.parse_unary();
            } else if self.eat('/') {
                let divisor = self.parse_unary();
                if divisor == 0.0 {
                    self.fail(format!("Division by zero in '{}'", self.raw));
                    return 0.0;
                }
                value /= divisor;
            } else {
                return value;
            }
        }
    }

    fn parse_unary(&mut self) -> f64 {
        if self.eat('+') {
            return self.parse_unary();
        }
        if self.eat('-') {
            return -self.parse_unary();
        }
        self.parse_primary()
    }

    fn parse_clamp(&mut self) -> f64 {
        if !self.eat('(') {
            self.fail(format!("Expected '(' after clamp in '{}'", self.raw));
            return 0.0;
        }
        let value = self.parse_add();
        if self.error.is_some() {
            return 0.0;
        }
        if !self.eat(',') {
            self.fail(format!(
                "clamp() takes 3 arguments (value, min, max) in '{}'",
                self.raw
            ));
            return 0.0;
        }
        let low = self.parse_add();
        if self.error.is_some() {
            return 0.0;
        }
        if !self.eat(',') {
            self.fail(format!(
                "clamp() takes 3 arguments (value, min, max) in '{}'",
                self.raw
            ));
            return 0.0;
        }
        let high = self.parse_add();
        if self.error.is_some() {
            return 0.0;
        }
        if self.eat(',') {
            self.fail(format!(
                "clamp() takes 3 arguments (value, min, max) in '{}'",
                self.raw
            ));
            return 0.0;
        }
        if !self.eat(')') {
            self.fail(format!("Missing ')' in '{}'", self.raw));
            return 0.0;
        }
        if low > high {
            return high;
        }
        value.clamp(low, high)
    }

    fn parse_primary(&mut self) -> f64 {
        self.skip();
        if self.error.is_some() {
            return 0.0;
        }
        if self.index >= self.chars.len() {
            self.fail(format!("Incomplete expression '{}'", self.raw));
            return 0.0;
        }
        if self.eat('(') {
            let value = self.parse_add();
            if !self.eat(')') {
                self.fail(format!("Missing ')' in '{}'", self.raw));
                return 0.0;
            }
            return value;
        }
        let ch = self.chars[self.index];
        if is_ident_start(ch) {
            let start = self.index;
            self.index += 1;
            while self.index < self.chars.len() && is_ident_cont(self.chars[self.index]) {
                self.index += 1;
            }
            let ident: String = self.chars[start..self.index].iter().collect();
            let key = ident.to_ascii_lowercase();
            if key == "clamp" {
                return self.parse_clamp();
            }
            if key == "a_screenwidth" {
                return self.width;
            }
            if key == "a_screenheight" {
                return self.height;
            }
            self.fail(format!("Unknown identifier '{ident}'"));
            return 0.0;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = self.index;
            let mut seen_dot = ch == '.';
            self.index += 1;
            while self.index < self.chars.len() {
                let next = self.chars[self.index];
                if next.is_ascii_digit() {
                    self.index += 1;
                    continue;
                }
                if next == '.' && !seen_dot {
                    seen_dot = true;
                    self.index += 1;
                    continue;
                }
                if (next == 'e' || next == 'E') && self.index + 1 < self.chars.len() {
                    let exponent = self.chars[self.index + 1];
                    if exponent.is_ascii_digit() || exponent == '+' || exponent == '-' {
                        self.index += 2;
                        while self.index < self.chars.len()
                            && self.chars[self.index].is_ascii_digit()
                        {
                            self.index += 1;
                        }
                        break;
                    }
                }
                break;
            }
            let number: String = self.chars[start..self.index].iter().collect();
            match qt_to_f64(&number) {
                Some(value) => value,
                None => {
                    self.fail(format!("Invalid number '{number}' in '{}'", self.raw));
                    0.0
                }
            }
        } else {
            self.fail(format!("Unexpected '{ch}' in '{}'", self.raw));
            0.0
        }
    }
}

pub(crate) fn eval_dim_expression(expr: &str, width: f64, height: f64) -> Result<f64, String> {
    let raw = expr.trim();
    if raw.is_empty() {
        return Err("Empty expression".to_string());
    }
    let mut expr = Expr {
        chars: raw.chars().collect(),
        index: 0,
        raw,
        error: None,
        width,
        height,
    };
    let value = expr.parse();
    match expr.error {
        Some(error) => Err(error),
        None => Ok(value),
    }
}

pub(crate) fn parse_dim(token: &str) -> Result<PageDim, String> {
    let raw = token.trim();
    if raw.is_empty() {
        return Ok(PageDim::default());
    }
    let mut text = raw.to_string();
    let mut height_rel = false;
    if text.chars().nth(1).is_some() {
        if let Some(stripped) = text.strip_suffix(['h', 'H']) {
            let body = stripped.trim();
            if is_numeric_token(body).is_some() || is_simple_fraction(body).is_some() {
                height_rel = true;
                text = body.to_string();
            }
        }
    }
    let mut dim = if let Some(fraction) = is_simple_fraction(&text) {
        PageDim::proportion(fraction)
    } else if let Some(value) = is_numeric_token(&text) {
        if text.contains('.') {
            PageDim::proportion(value)
        } else {
            PageDim::pixels(value)
        }
    } else if looks_like_expression(&text) || text.contains('/') {
        if height_rel {
            return Err(format!(
                "Height suffix cannot apply to expression '{token}'"
            ));
        }
        eval_dim_expression(&text, 1920.0, 1080.0)?;
        PageDim::expression(text.trim())
    } else {
        return Err(format!("Invalid dimension '{token}'"));
    };
    if height_rel {
        if dim.unit == DimUnit::Pixels || dim.unit == DimUnit::Expression {
            return Err(format!("Height suffix requires a proportion '{token}'"));
        }
        dim.unit = DimUnit::HeightProportion;
    }
    Ok(dim)
}

fn split_top_level(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return Err(format!("Unmatched ')' in '{text}'"));
                }
            }
            ',' if depth == 0 => {
                out.push(text[start..index].to_string());
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(format!("Unmatched '(' in '{text}'"));
    }
    out.push(text[start..].to_string());
    Ok(out)
}

pub(crate) fn parse_pair(csv: &str) -> Result<PageDimPair, String> {
    let text = csv.trim();
    if text.is_empty() {
        return Ok(PageDimPair::default());
    }
    let parts = split_top_level(text)?;
    if parts.len() != 2 {
        return Err(format!("Expected x,y pair, got '{text}'"));
    }
    Ok(PageDimPair {
        x: parse_dim(&parts[0])?,
        y: parse_dim(&parts[1])?,
    })
}

pub(crate) fn parse_int_list(csv: &str) -> Result<Vec<i32>, String> {
    let text = csv.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in text.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        let Some(value) = qt_to_i32(token) else {
            return Err(format!("Invalid integer '{token}' in '{text}'"));
        };
        out.push(value);
    }
    Ok(out)
}

pub(crate) fn parse_anchor(name: &str) -> Result<PageAnchor, ()> {
    let key = name.trim().to_ascii_lowercase();
    let anchor = match key.as_str() {
        "" | "topleft" | "nw" | "northwest" => PageAnchor::TopLeft,
        "top" | "topcenter" | "up" | "n" | "north" => PageAnchor::Top,
        "topright" | "ne" | "northeast" => PageAnchor::TopRight,
        "left" | "leftcenter" | "centerleft" | "w" | "west" => PageAnchor::Left,
        "center" => PageAnchor::Center,
        "right" | "rightcenter" | "centerright" | "e" | "east" => PageAnchor::Right,
        "bottomleft" | "sw" | "southwest" => PageAnchor::BottomLeft,
        "bottom" | "bottomcenter" | "down" | "s" | "south" => PageAnchor::Bottom,
        "bottomright" | "se" | "southeast" => PageAnchor::BottomRight,
        _ => return Err(()),
    };
    Ok(anchor)
}

pub(crate) fn anchor_name(anchor: PageAnchor) -> &'static str {
    match anchor {
        PageAnchor::TopLeft => "TopLeft",
        PageAnchor::Top => "Top",
        PageAnchor::TopRight => "TopRight",
        PageAnchor::Left => "Left",
        PageAnchor::Center => "Center",
        PageAnchor::Right => "Right",
        PageAnchor::BottomLeft => "BottomLeft",
        PageAnchor::Bottom => "Bottom",
        PageAnchor::BottomRight => "BottomRight",
    }
}

pub(crate) fn strict_bool(token: &str) -> Option<bool> {
    match token.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn fuzzy_eq(left: f64, right: f64) -> bool {
    (left - right).abs() * 1_000_000_000_000.0 <= left.abs().min(right.abs())
}

pub(crate) fn format_g8(value: f64) -> String {
    if value.is_finite() {
        let rounded = value.round();
        if fuzzy_eq(value, rounded) && rounded.abs() < i64::MAX as f64 {
            return format!("{}", rounded as i64);
        }
    }
    let mut text = format!("{value:.8}");
    if text.contains('.') && !text.contains('e') && !text.contains('E') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

pub(crate) fn dim_token(dim: &PageDim) -> String {
    if !dim.is_set() {
        return String::new();
    }
    if dim.unit == DimUnit::Expression {
        return dim.expr.clone();
    }
    if dim.unit == DimUnit::Proportion || dim.unit == DimUnit::HeightProportion {
        let mut text = format_g8(dim.value);
        if !text.contains('.') && !text.to_ascii_lowercase().contains('e') {
            text.push_str(".0");
        }
        if dim.unit == DimUnit::HeightProportion {
            text.push('h');
        }
        return text;
    }
    if fuzzy_eq(dim.value, dim.value.round()) {
        return format!("{}", dim.value.round() as i64);
    }
    format_g8(dim.value)
}

pub(crate) fn pair_token(pair: &PageDimPair) -> String {
    if !pair.is_set() {
        return String::new();
    }
    let x = if pair.x.is_set() {
        dim_token(&pair.x)
    } else {
        "0".to_string()
    };
    let y = if pair.y.is_set() {
        dim_token(&pair.y)
    } else {
        "0".to_string()
    };
    format!("{x},{y}")
}

pub(crate) fn parse_track(token: &str) -> Result<PageTrackSize, String> {
    let text = token.trim();
    if text.is_empty() {
        return Err("Empty track size".to_string());
    }
    if text.len() > 2 && text.to_ascii_lowercase().ends_with("px") {
        if let Some(px) = is_numeric_token(text[..text.len() - 2].trim()) {
            return Ok(PageTrackSize::from_dim(PageDim::pixels(px)));
        }
    }
    if let Some(prefix) = text.strip_suffix('*') {
        let prefix = prefix.trim();
        if prefix.is_empty() {
            return Ok(PageTrackSize::star(1.0));
        }
        if let Some(star) = is_numeric_token(prefix) {
            if star > 0.0 {
                return Ok(PageTrackSize::star(star));
            }
        }
        return Err(format!("Invalid star track '{token}'"));
    }
    let dim = parse_dim(text)?;
    if !dim.is_set() {
        return Err(format!("Invalid track size '{token}'"));
    }
    Ok(PageTrackSize::from_dim(dim))
}

pub(crate) fn parse_track_list(csv: &str) -> Result<Vec<PageTrackSize>, String> {
    let text = csv.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in split_top_level(text)? {
        if part.trim().is_empty() {
            continue;
        }
        let track = parse_track(&part)?;
        if track.kind == TrackKind::Dim && !track.dim.is_set() {
            return Err(format!("Invalid track size '{part}'"));
        }
        out.push(track);
    }
    Ok(out)
}

pub(crate) fn parse_one_track(raw: &str) -> Result<PageTrackSize, String> {
    let list = parse_track_list(raw)?;
    if list.len() != 1 {
        return Err(format!("Invalid track '{raw}'"));
    }
    Ok(list.into_iter().next().expect("length checked"))
}

pub(crate) fn track_token(track: &PageTrackSize) -> String {
    if track.kind == TrackKind::Star {
        if track.is_unit_star() {
            return "*".to_string();
        }
        if fuzzy_eq(track.star, track.star.round()) {
            return format!("{}*", track.star.round() as i64);
        }
        return format!("{}*", format_g8(track.star));
    }
    dim_token(&track.dim)
}

pub(crate) fn track_list_token(tracks: &[PageTrackSize]) -> String {
    tracks.iter().map(track_token).collect::<Vec<_>>().join(",")
}

impl PageBox {
    pub(crate) fn from_token(token: &str) -> Self {
        let mut values = Vec::new();
        for part in token.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some(value) = qt_to_f64(part) {
                values.push(value);
            }
            if values.len() == 4 {
                break;
            }
        }
        Self { values }
    }

    pub(crate) fn to_token(&self) -> String {
        if self.values.is_empty() {
            return String::new();
        }
        let first = self.values[0];
        if self.values.iter().all(|value| fuzzy_eq(*value, first)) {
            return format_g8(first);
        }
        self.values
            .iter()
            .map(|value| format_g8(*value))
            .collect::<Vec<_>>()
            .join(",")
    }
}

impl PageDim {
    pub(crate) fn expression(text: &str) -> Self {
        Self {
            unit: DimUnit::Expression,
            value: 0.0,
            expr: text.trim().to_string(),
        }
    }

    /// Pixels, a proportion of `axis`, a proportion of `height`, or an
    /// expression against the screen. An unset dim or a failed expression is 0.
    pub fn resolve(&self, axis: f64, height: f64, screen_w: f64, screen_h: f64) -> f64 {
        match self.unit {
            DimUnit::Unset => 0.0,
            DimUnit::Pixels => self.value,
            DimUnit::HeightProportion => height * self.value,
            DimUnit::Proportion => axis * self.value,
            DimUnit::Expression => {
                eval_dim_expression(&self.expr, screen_w, screen_h).unwrap_or(0.0)
            }
        }
    }
}

/// Virtual desktop origin and size, plus the primary screen size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSpace {
    pub desk_x: i32,
    pub desk_y: i32,
    pub desk_w: i32,
    pub desk_h: i32,
    pub screen_w: i32,
    pub screen_h: i32,
}

impl MoveSpace {
    #[must_use]
    pub fn primary(width: i32, height: i32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        Self {
            desk_x: 0,
            desk_y: 0,
            desk_w: width,
            desk_h: height,
            screen_w: width,
            screen_h: height,
        }
    }
}

/// Resolve XML `Move` / `LeftDrag` coordinates the way `PageDimParse::resolveMoveCoords` does.
///
/// X uses desktop width as the axis and desktop height as the height ref.
/// Y uses desktop height for both. Absolute non-pixel units add the desktop origin.
#[must_use]
pub fn resolve_move_coords(
    x: &PageDim,
    y: &PageDim,
    relative: bool,
    space: MoveSpace,
) -> Option<(i32, i32)> {
    if !x.is_set() || !y.is_set() {
        return None;
    }
    let desk_w = f64::from(space.desk_w.max(1));
    let desk_h = f64::from(space.desk_h.max(1));
    let screen_w = f64::from(space.screen_w.max(1));
    let screen_h = f64::from(space.screen_h.max(1));
    let mut px = x.resolve(desk_w, desk_h, screen_w, screen_h).round() as i32;
    let mut py = y.resolve(desk_h, desk_h, screen_w, screen_h).round() as i32;
    if !relative {
        if x.unit != DimUnit::Pixels {
            px += space.desk_x;
        }
        if y.unit != DimUnit::Pixels {
            py += space.desk_y;
        }
    }
    Some((px, py))
}

/// Unit step for a `Move` direction, matching `PageDimParse::anchorDelta`.
#[must_use]
pub fn anchor_delta(anchor: PageAnchor, amount: i32) -> (i32, i32) {
    let (dx, dy) = match anchor {
        PageAnchor::TopLeft => (-1, -1),
        PageAnchor::Top => (0, -1),
        PageAnchor::TopRight => (1, -1),
        PageAnchor::Left => (-1, 0),
        PageAnchor::Center => (0, 0),
        PageAnchor::Right => (1, 0),
        PageAnchor::BottomLeft => (-1, 1),
        PageAnchor::Bottom => (0, 1),
        PageAnchor::BottomRight => (1, 1),
    };
    (dx * amount, dy * amount)
}

impl ProgressStyle {
    pub(crate) fn from_csv(csv: &str) -> Self {
        let mut style = Self {
            radial: false,
            pie: false,
            fill: false,
            fill_dir: FillDir::Center,
        };
        for part in csv.split(',') {
            let part = part.trim().to_ascii_lowercase();
            if part.is_empty() {
                continue;
            }
            match part.as_str() {
                "radial" | "ring" => style.radial = true,
                "pie" => style.pie = true,
                "fill" | "background" => {
                    style.fill = true;
                    style.fill_dir = FillDir::Center;
                }
                "fillup" | "up" => {
                    style.fill = true;
                    style.fill_dir = FillDir::Up;
                }
                "filldown" | "down" => {
                    style.fill = true;
                    style.fill_dir = FillDir::Down;
                }
                "fillright" | "right" => {
                    style.fill = true;
                    style.fill_dir = FillDir::Right;
                }
                "fillleft" | "left" => {
                    style.fill = true;
                    style.fill_dir = FillDir::Left;
                }
                _ => {}
            }
        }
        style.ensure_default();
        style
    }

    pub(crate) fn to_csv(self) -> String {
        let mut parts = Vec::new();
        if self.radial {
            parts.push("radial");
        }
        if self.pie {
            parts.push("pie");
        }
        if self.fill {
            parts.push(match self.fill_dir {
                FillDir::Up => "fillup",
                FillDir::Down => "filldown",
                FillDir::Right => "fillright",
                FillDir::Left => "fillleft",
                FillDir::Center => "fill",
            });
        }
        parts.join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_proportions_and_height() {
        let pixels = parse_dim("150").unwrap();
        assert_eq!(pixels.unit, DimUnit::Pixels);
        assert_eq!(pixels.value, 150.0);
        assert_eq!(dim_token(&pixels), "150");

        let whole = parse_dim("1.0").unwrap();
        assert_eq!(whole.unit, DimUnit::Proportion);
        assert_eq!(dim_token(&whole), "1.0");

        let fraction = parse_dim("1/2").unwrap();
        assert_eq!(fraction.unit, DimUnit::Proportion);
        assert_eq!(fraction.value, 0.5);

        let height = parse_dim("0.25h").unwrap();
        assert_eq!(height.unit, DimUnit::HeightProportion);
        assert_eq!(dim_token(&height), "0.25h");

        assert!(parse_dim("1h").unwrap_err().contains("proportion"));
    }

    #[test]
    fn clamp_pair_does_not_split_on_inner_commas() {
        let pair =
            parse_pair("clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth), A_ScreenHeight").unwrap();
        assert_eq!(pair.x.unit, DimUnit::Expression);
        assert!(pair.x.expr.starts_with("clamp("));
        assert_eq!(pair.y.expr, "A_ScreenHeight");
        let value = eval_dim_expression(&pair.x.expr, 1920.0, 1080.0).unwrap();
        assert!((value - 1920.0).abs() < 1e-6);
    }

    #[test]
    fn tracks_keep_pixels_and_star_weights() {
        let tracks = parse_track_list("80px,*,120").unwrap();
        assert_eq!(tracks[0].dim.unit, DimUnit::Pixels);
        assert_eq!(tracks[0].dim.value, 80.0);
        assert!(tracks[1].is_unit_star());
        assert_eq!(tracks[2].dim.value, 120.0);
        assert_eq!(track_list_token(&tracks), "80,*,120");

        let columns = parse_track_list("200,2*,*").unwrap();
        assert_eq!(columns[1].star, 2.0);
        assert_eq!(track_list_token(&columns), "200,2*,*");
    }

    #[test]
    fn anchor_and_bool_tokens() {
        assert_eq!(parse_anchor("BottomLeft").unwrap(), PageAnchor::BottomLeft);
        assert_eq!(parse_anchor("sw").unwrap(), PageAnchor::BottomLeft);
        assert!(parse_anchor("middle").is_err());
        assert_eq!(strict_bool("YES"), Some(true));
        assert_eq!(strict_bool("0"), Some(false));
        assert_eq!(strict_bool("maybe"), None);
    }

    #[test]
    fn move_coords_resolve_pixels_and_proportions() {
        let space = MoveSpace {
            desk_x: 100,
            desk_y: 50,
            desk_w: 1920,
            desk_h: 1080,
            screen_w: 1920,
            screen_h: 1080,
        };
        let px = parse_dim("10").unwrap();
        let py = parse_dim("20").unwrap();
        assert_eq!(resolve_move_coords(&px, &py, false, space), Some((10, 20)));
        assert_eq!(resolve_move_coords(&px, &py, true, space), Some((10, 20)));
        let half = parse_dim("0.5").unwrap();
        let quarter = parse_dim("0.25").unwrap();
        assert_eq!(
            resolve_move_coords(&half, &quarter, false, space),
            Some((1060, 320))
        );
        assert_eq!(
            resolve_move_coords(&half, &quarter, true, space),
            Some((960, 270))
        );
        assert_eq!(anchor_delta(PageAnchor::Top, 40), (0, -40));
        assert_eq!(anchor_delta(PageAnchor::BottomRight, 10), (10, 10));
    }
}
