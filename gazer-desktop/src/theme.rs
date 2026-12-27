//! Theme tokens, Fluent chrome, and Material tint palettes.
//!
//! Matches `ui/Theme`, `ui/ThemeScheme`, `ui/MaterialPalette`, and `ui/PickerPalette`.
//! Page XML stores tokens (`bg95`, `teal70`, `#AARRGGBB`); paint resolves them here.

use serde_json::Value;

/// Straight (non-premultiplied) sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[allow(clippy::self_named_constructors)]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    #[cfg(test)]
    pub fn is_clear(self) -> bool {
        self.a == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Light,
    LightTinted,
    DarkTinted,
    Dark,
}

impl Appearance {
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::DarkTinted)
    }

    pub fn from_token(token: &str) -> Self {
        match token.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "lighttinted" | "light_tinted" | "light-tinted" => Self::LightTinted,
            "darktinted" | "dark_tinted" | "dark-tinted" => Self::DarkTinted,
            _ => Self::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TintFamily {
    None,
    Primary,
    Complementary,
    Analogous1,
    Analogous2,
    Tertiary1,
    Tertiary2,
}

impl TintFamily {
    pub fn from_token(token: &str) -> Self {
        match token.trim().to_ascii_lowercase().as_str() {
            "primary" => Self::Primary,
            "complementary" | "complimentary" => Self::Complementary,
            "analogous" | "analogous1" => Self::Analogous1,
            "analogous2" => Self::Analogous2,
            "tertiary1" | "triadic1" => Self::Tertiary1,
            "tertiary" | "tertiary2" | "triadic" | "triadic2" => Self::Tertiary2,
            _ => Self::None,
        }
    }
}

const TONE_WEIGHTS: [i32; 12] = [100, 95, 90, 80, 70, 60, 50, 40, 30, 20, 10, 5];
const REST_TONE: i32 = 100;
const HOVER_TONE_STEPS: i32 = 1;
const FG_HOLD_FROM: i32 = 80;
const FG_HOLD_STEPS: i32 = 2;
const ACTIVE_ACCENT_MIX: f64 = 0.5;
const READABLE_CONTRAST: f64 = 4.5;
const SAT_MIN: i32 = 20;
const SAT_MAX: i32 = 100;
const SAT_DEFAULT: i32 = 60;
const SAT_STEP: i32 = 20;
const BRIGHT_MIN: i32 = 0;
const BRIGHT_MAX: i32 = 4;
const BRIGHT_DEFAULT: i32 = 2;
const PROGRESS_FILL_ALPHA: u8 = 0x99;

const PICKER_FAMILIES: [&str; 18] = [
    "red", "orange", "amber", "yellow", "lime", "green", "emerald", "teal", "cyan", "sky", "blue",
    "indigo", "violet", "purple", "fuchsia", "pink", "rose", "neutral",
];
const PICKER_WEIGHTS: [i32; 11] = [5, 10, 20, 30, 40, 50, 60, 70, 80, 90, 95];
const PICKER_HEX: [&str; 198] = [
    "#fef2f2", "#ffe2e2", "#ffc9c9", "#ffa2a2", "#ff6467", "#fb2c36", "#e7000b", "#c10007",
    "#9f0712", "#82181a", "#460809", "#fff7ed", "#ffedd4", "#ffd6a7", "#ffb86a", "#ff8904",
    "#ff6900", "#f54900", "#ca3500", "#9f2d00", "#7e2a0c", "#441306", "#fffbeb", "#fef3c6",
    "#fee685", "#ffd230", "#ffb900", "#fe9a00", "#e17100", "#bb4d00", "#973c00", "#7b3306",
    "#461901", "#fefce8", "#fef9c2", "#fff085", "#ffdf20", "#fdc700", "#f0b100", "#d08700",
    "#a65f00", "#894b00", "#733e0a", "#432004", "#f7fee7", "#ecfcca", "#d8f999", "#bbf451",
    "#9ae600", "#7ccf00", "#5ea500", "#497d00", "#3c6300", "#35530e", "#192e03", "#f0fdf4",
    "#dcfce7", "#b9f8cf", "#7bf1a8", "#05df72", "#00c950", "#00a63e", "#008236", "#016630",
    "#0d542b", "#032e15", "#ecfdf5", "#d0fae5", "#a4f4cf", "#5ee9b5", "#00d492", "#00bc7d",
    "#009966", "#007a55", "#006045", "#004f3b", "#002c22", "#f0fdfa", "#cbfbf1", "#96f7e4",
    "#46ecd5", "#00d5be", "#00bba7", "#009689", "#00786f", "#005f5a", "#0b4f4a", "#022f2e",
    "#ecfeff", "#cefafe", "#a2f4fd", "#53eafd", "#00d3f2", "#00b8db", "#0092b8", "#007595",
    "#005f78", "#104e64", "#053345", "#f0f9ff", "#dff2fe", "#b8e6fe", "#74d4ff", "#00bcff",
    "#00a6f4", "#0084d1", "#0069a8", "#00598a", "#024a70", "#052f4a", "#eff6ff", "#dbeafe",
    "#bedbff", "#8ec5ff", "#51a2ff", "#2b7fff", "#155dfc", "#1447e6", "#193cb8", "#1c398e",
    "#162456", "#eef2ff", "#e0e7ff", "#c6d2ff", "#a3b3ff", "#7c86ff", "#615fff", "#4f39f6",
    "#432dd7", "#372aac", "#312c85", "#1e1a4d", "#f5f3ff", "#ede9fe", "#ddd6ff", "#c4b4ff",
    "#a684ff", "#8e51ff", "#7f22fe", "#7008e7", "#5d0ec0", "#4d179a", "#2f0d68", "#faf5ff",
    "#f3e8ff", "#e9d4ff", "#dab2ff", "#c27aff", "#ad46ff", "#9810fa", "#8200db", "#6e11b0",
    "#59168b", "#3c0366", "#fdf4ff", "#fae8ff", "#f6cfff", "#f4a8ff", "#ed6aff", "#e12afb",
    "#c800de", "#a800b7", "#8a0194", "#721378", "#4b004f", "#fdf2f8", "#fce7f3", "#fccee8",
    "#fda5d5", "#fb64b6", "#f6339a", "#e60076", "#c6005c", "#a3004c", "#861043", "#510424",
    "#fff1f2", "#ffe4e6", "#ffccd3", "#ffa1ad", "#ff637e", "#ff2056", "#ec003f", "#c70036",
    "#a50036", "#8b0836", "#4d0218", "#fafafa", "#f5f5f5", "#e5e5e5", "#d4d4d4", "#a1a1a1",
    "#737373", "#525252", "#404040", "#262626", "#171717", "#0a0a0a",
];

/// Live chrome palette. Factory dark matches `AppSettings::resolvedTheme`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg_main: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub danger: Rgba,
    pub progress: Rgba,
    pub appearance: Appearance,
}

impl Default for Theme {
    fn default() -> Self {
        ThemeSeeds::factory().resolve()
    }
}

impl Theme {
    pub fn dark_preset() -> Self {
        Self {
            bg_main: parse_hex("#0a0a0b").unwrap(),
            border: parse_hex("#2a2c2e").unwrap(),
            accent: parse_hex("#8ab4f8").unwrap(),
            accent_hover: parse_hex("#aecbfa").unwrap(),
            text: parse_hex("#e3e3e3").unwrap(),
            text_secondary: parse_hex("#7e8285").unwrap(),
            danger: parse_hex("#f2b8b5").unwrap(),
            progress: Rgba::rgb(0, 220, 255),
            appearance: Appearance::Dark,
        }
    }

    pub fn light_preset() -> Self {
        Self {
            bg_main: parse_hex("#f0f4f9").unwrap(),
            border: parse_hex("#c4c7c5").unwrap(),
            accent: parse_hex("#0b57d0").unwrap(),
            accent_hover: parse_hex("#0842a0").unwrap(),
            text: parse_hex("#1f1f1f").unwrap(),
            text_secondary: parse_hex("#444746").unwrap(),
            danger: parse_hex("#b3261e").unwrap(),
            progress: Rgba::rgb(0, 220, 255),
            appearance: Appearance::Light,
        }
    }

    pub fn from_settings(doc: &Value) -> Self {
        ThemeSeeds::from_settings(doc).resolve()
    }

    /// Cell fill for an armed / selected control. Matches Qt `defaultActive`.
    pub fn default_active(&self) -> Rgba {
        self.resolve_fill("background", self.bg_main, false, true)
    }

    pub fn page_canvas(&self, page_bg: &str) -> Rgba {
        if page_bg.trim().is_empty() {
            return self.bg_main;
        }
        self.resolve_token(page_bg, self.bg_main)
            .unwrap_or(self.bg_main)
    }

    pub fn resolve_token(&self, token: &str, seed: Rgba) -> Option<Rgba> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(named) = self.named_color(trimmed, seed) {
            return Some(named);
        }
        parse_css_color(trimmed)
    }

    pub fn resolve_fill(&self, token: &str, seed: Rgba, hovered: bool, active: bool) -> Rgba {
        let canvas = if seed.a == 0 { self.bg_main } else { seed };
        let trimmed = token.trim();
        let rest = if trimmed.is_empty() {
            canvas
        } else {
            self.resolve_token(trimmed, canvas).unwrap_or(canvas)
        };
        if !hovered && !active {
            return rest;
        }
        let tone = tone_ref(trimmed);
        if active {
            if tone.family == "bg" || tone.family == "neutral" {
                let shaded = shade_toward_black(rest, HOVER_TONE_STEPS, tone.weight);
                return mix(shaded, self.accent, ACTIVE_ACCENT_MIX);
            }
            return shade_toward_black(canvas, HOVER_TONE_STEPS, REST_TONE);
        }
        let darker = stepped_weight(tone.weight, HOVER_TONE_STEPS);
        if tone.family == "accent" {
            return mix_tone_inner(self.accent, darker);
        }
        if tone.family == "bg" {
            return mix_tone_inner(canvas, darker);
        }
        if let Some(family) = picker_family_index(&tone.family) {
            return picker_color(family, darker).unwrap_or(rest);
        }
        mix_tone_inner(rest, darker)
    }

    pub fn readable_foreground(&self, fill: Rgba, authored: &str, canvas: Rgba) -> Rgba {
        let behind = if canvas.a == 0 { self.bg_main } else { canvas };
        let surface = composite_over(fill, behind);
        let judged = shade_toward_black(surface, FG_HOLD_STEPS, FG_HOLD_FROM);
        let pick = |preferred: Rgba| {
            if contrast_ratio(preferred, judged) >= READABLE_CONTRAST {
                preferred
            } else {
                contrast_on(surface)
            }
        };
        let token = authored.trim();
        if token.is_empty() || token.eq_ignore_ascii_case("foreground") {
            return pick(self.text);
        }
        if let Some(color) = self.resolve_token(token, canvas) {
            if token.starts_with('#') {
                return color;
            }
            return pick(color);
        }
        pick(self.text)
    }

    fn named_color(&self, name: &str, seed: Rgba) -> Option<Rgba> {
        let token = name.trim().to_ascii_lowercase();
        let canvas = if seed.a == 0 { self.bg_main } else { seed };
        match token.as_str() {
            "background" | "bg" | "surface" => return Some(canvas),
            "accent" => return Some(self.accent),
            "progress" => return Some(self.progress),
            "foreground" | "text" => return Some(self.text),
            "danger" => return Some(self.danger),
            "warning" => return picker_color(picker_family_index("amber")?, 50),
            "border" => return Some(self.border),
            "textmuted" | "textsecondary" => return Some(self.text_secondary),
            "transparent" => return Some(Rgba::rgba(0, 0, 0, 0)),
            _ => {}
        }
        let tone = parse_tone_token(&token)?;
        if tone.family == "accent" {
            return Some(mix_tone_inner(self.accent, tone.weight));
        }
        if tone.family == "bg" || tone.family == "surface" {
            return Some(mix_tone_inner(canvas, tone.weight));
        }
        picker_color(picker_family_index(&tone.family)?, tone.weight)
    }
}

/// Settings seeds that build the live Fluent palette.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeSeeds {
    pub appearance: Appearance,
    pub saturation: i32,
    pub brightness: i32,
    pub tint: TintFamily,
    pub primary: Rgba,
    pub secondary: Rgba,
    pub text: Option<Rgba>,
    pub danger: Option<Rgba>,
    pub source: Option<Rgba>,
}

impl ThemeSeeds {
    pub fn factory() -> Self {
        Self {
            appearance: Appearance::Dark,
            saturation: SAT_DEFAULT,
            brightness: BRIGHT_DEFAULT,
            tint: TintFamily::None,
            primary: parse_hex("#1E97F3").unwrap(),
            secondary: parse_hex("#99FF473D").unwrap(),
            text: None,
            danger: None,
            source: None,
        }
    }

    pub fn from_settings(doc: &Value) -> Self {
        let mut seeds = Self::factory();
        if let Some(text) = doc.get("themeAppearance").and_then(Value::as_str) {
            seeds.appearance = Appearance::from_token(text);
        }
        if let Some(n) = json_i32(doc.get("themeSaturation")) {
            seeds.saturation = snap_saturation(n);
        }
        if let Some(n) = json_i32(doc.get("themeBrightness")) {
            seeds.brightness = n.clamp(BRIGHT_MIN, BRIGHT_MAX);
        }
        if let Some(text) = doc.get("themeTintFamily").and_then(Value::as_str) {
            seeds.tint = TintFamily::from_token(text);
        }
        if let Some(text) = doc.get("customPrimaryColor").and_then(Value::as_str) {
            if let Some(color) = parse_css_color(text) {
                seeds.primary = color;
            }
        }
        if let Some(text) = doc.get("customSecondaryColor").and_then(Value::as_str) {
            if let Some(color) = parse_css_color(text) {
                seeds.secondary = color;
            }
        }
        if let Some(text) = doc.get("customTextColor").and_then(Value::as_str) {
            seeds.text = parse_css_color(text);
        }
        if let Some(text) = doc.get("customDangerColor").and_then(Value::as_str) {
            seeds.danger = parse_css_color(text);
        }
        if let Some(text) = doc.get("customSourceColor").and_then(Value::as_str) {
            seeds.source = parse_css_color(text);
        }
        seeds
    }

    pub fn resolve(&self) -> Theme {
        let source = self.source.unwrap_or(self.primary);
        let tint = surface_tint(self.tint, source);
        let mut theme = fluent(
            self.appearance,
            self.saturation,
            self.primary,
            self.secondary,
            self.brightness,
            tint,
        );
        if let Some(text) = self.text {
            theme.text = text;
        }
        if let Some(danger) = self.danger {
            theme.danger = danger;
        }
        theme
    }
}

pub fn parse_css_color(token: &str) -> Option<Rgba> {
    let trimmed = token.trim();
    if trimmed.eq_ignore_ascii_case("transparent") {
        return Some(Rgba::rgba(0, 0, 0, 0));
    }
    parse_hex(trimmed)
}

pub fn parse_hex(token: &str) -> Option<Rgba> {
    let hex = token.trim().trim_start_matches('#');
    if !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(Rgba::rgb(
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
        )),
        8 => Some(Rgba::rgba(
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
            (value >> 24) as u8,
        )),
        _ => None,
    }
}

pub fn mix(a: Rgba, b: Rgba, t: f64) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * t).round() as u8;
    Rgba {
        r: ch(a.r, b.r),
        g: ch(a.g, b.g),
        b: ch(a.b, b.b),
        a: ch(a.a, b.a),
    }
}

pub fn contrast_on(fill: Rgba) -> Rgba {
    if fill.a == 0 {
        return Theme::dark_preset().text;
    }
    let judged = shade_toward_black(fill, FG_HOLD_STEPS, FG_HOLD_FROM);
    let dark = Theme::light_preset().text;
    let light = Theme::dark_preset().text;
    if contrast_ratio(light, judged) >= contrast_ratio(dark, judged) {
        light
    } else {
        dark
    }
}

/// Mix `seed` toward white or black by tone weight, matching Qt `mixTone`.
pub fn mix_tone(seed: Rgba, weight: i32) -> Rgba {
    mix_tone_inner(seed, weight)
}

const PROGRESS_HSL_DISTANCE: f64 = 0.60;
const PROGRESS_LUMINANCE_SHIFT: f64 = 0.8;

/// Shift progress toward the foreground when it sits too close to the fill.
pub fn progress_on_fill(fill: Rgba, progress: Rgba, foreground: Rgba, canvas: Rgba) -> Rgba {
    if progress.a == 0 {
        return progress;
    }
    let surface = composite_over(fill, canvas);
    let distance = hsl_distance(progress, surface);
    if distance >= PROGRESS_HSL_DISTANCE {
        return progress;
    }
    let ink = if foreground.a > 0 {
        composite_over(foreground, surface)
    } else {
        contrast_on(surface)
    };
    let from = relative_luminance(progress);
    let toward = relative_luminance(ink);
    if (toward - from).abs() < 1e-4 {
        return progress;
    }
    let closeness = 1.0 - distance / PROGRESS_HSL_DISTANCE;
    let target = from + PROGRESS_LUMINANCE_SHIFT * closeness * (toward - from);
    recolor_to_luminance(progress, target)
}

fn hsl_distance(a: Rgba, b: Rgba) -> f64 {
    let (h1, s1, l1) = rgb_to_hsl(a);
    let (h2, s2, l2) = rgb_to_hsl(b);
    let ds = (s1 - s2).abs() as f64 / 255.0;
    let dl = (l1 - l2).abs() as f64 / 255.0;
    let mut dh = 0.0;
    if s1 > 0 && s2 > 0 {
        let mut arc = (h1 - h2).abs();
        if arc > 180 {
            arc = 360 - arc;
        }
        dh = (arc as f64 / 180.0) * (s1.min(s2) as f64 / 255.0);
    }
    dh + ds + dl
}

fn recolor_to_luminance(color: Rgba, target: f64) -> Rgba {
    let (h, s, _) = rgb_to_hsl(color);
    let at = |lightness: i32| hsl_to_rgb(h, s, lightness.clamp(0, 255), color.a);
    let mut lo = 0;
    let mut hi = 255;
    while lo < hi {
        let mid = (lo + hi) / 2;
        if relative_luminance(at(mid)) < target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let mut best = lo;
    if lo > 0 {
        let at_lo = (relative_luminance(at(lo)) - target).abs();
        let at_prev = (relative_luminance(at(lo - 1)) - target).abs();
        if at_prev < at_lo {
            best = lo - 1;
        }
    }
    at(best)
}

fn hsl_to_rgb(h: i32, s: i32, l: i32, a: u8) -> Rgba {
    let hf = f64::from(h).rem_euclid(360.0) / 360.0;
    let sf = f64::from(s) / 255.0;
    let lf = f64::from(l) / 255.0;
    if sf <= 1e-9 {
        let v = (lf * 255.0).round() as u8;
        return Rgba {
            r: v,
            g: v,
            b: v,
            a,
        };
    }
    let q = if lf < 0.5 {
        lf * (1.0 + sf)
    } else {
        lf + sf - lf * sf
    };
    let p = 2.0 * lf - q;
    let hue = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let c = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (c * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Rgba {
        r: hue(hf + 1.0 / 3.0),
        g: hue(hf),
        b: hue(hf - 1.0 / 3.0),
        a,
    }
}

pub fn contrast_ratio(a: Rgba, b: Rgba) -> f64 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn relative_luminance(c: Rgba) -> f64 {
    let lin = |ch: u8| {
        let s = f64::from(ch) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn json_i32(value: Option<&Value>) -> Option<i32> {
    value.and_then(|item| {
        item.as_i64()
            .map(|n| n as i32)
            .or_else(|| item.as_f64().map(|n| n as i32))
            .or_else(|| item.as_str().and_then(|text| text.parse().ok()))
    })
}

fn snap_saturation(value: i32) -> i32 {
    let clamped = value.clamp(SAT_MIN, SAT_MAX);
    let idx = (clamped - SAT_MIN + SAT_STEP / 2) / SAT_STEP;
    SAT_MIN + idx.clamp(0, 4) * SAT_STEP
}

#[derive(Clone)]
struct ToneRef {
    family: String,
    weight: i32,
}

fn tone_index(weight: i32) -> Option<usize> {
    TONE_WEIGHTS.iter().position(|item| *item == weight)
}

fn stepped_weight(weight: i32, steps: i32) -> i32 {
    let index = tone_index(weight).unwrap_or(0) as i32;
    TONE_WEIGHTS[(index + steps).clamp(0, TONE_WEIGHTS.len() as i32 - 1) as usize]
}

fn parse_tone_token(name: &str) -> Option<ToneRef> {
    let token = name.trim().to_ascii_lowercase();
    let take = |prefix: &str| -> Option<ToneRef> {
        let rest = token.strip_prefix(prefix)?;
        if rest.is_empty() {
            return None;
        }
        let weight: i32 = rest.parse().ok()?;
        tone_index(weight)?;
        Some(ToneRef {
            family: prefix.to_string(),
            weight,
        })
    };
    if let Some(bg) = take("bg") {
        return Some(bg);
    }
    if let Some(surface) = take("surface") {
        return Some(surface);
    }
    if let Some(accent) = take("accent") {
        return Some(accent);
    }
    for family in PICKER_FAMILIES {
        if let Some(parsed) = take(family) {
            if picker_shade_index(parsed.weight).is_some() {
                return Some(parsed);
            }
            return None;
        }
    }
    None
}

fn tone_ref(token: &str) -> ToneRef {
    let trimmed = token.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "background" || trimmed == "bg" || trimmed == "surface" {
        return ToneRef {
            family: "bg".to_string(),
            weight: REST_TONE,
        };
    }
    if trimmed == "accent" {
        return ToneRef {
            family: "accent".to_string(),
            weight: REST_TONE,
        };
    }
    parse_tone_token(&trimmed).unwrap_or(ToneRef {
        family: String::new(),
        weight: REST_TONE,
    })
}

fn mix_tone_inner(seed: Rgba, weight: i32) -> Rgba {
    let weight = if tone_index(weight).is_some() {
        weight
    } else {
        REST_TONE
    };
    let toward = if lightness(seed) <= 140 {
        Rgba::rgb(255, 255, 255)
    } else {
        Rgba::rgb(0, 0, 0)
    };
    let mut out = mix(seed, toward, (100 - weight) as f64 / 100.0);
    out.a = seed.a;
    out
}

fn shade_toward_black(fill: Rgba, steps: i32, from_weight: i32) -> Rgba {
    let weight = if tone_index(from_weight).is_some() {
        from_weight
    } else {
        REST_TONE
    };
    let darker = stepped_weight(weight, steps.max(0));
    mix(fill, Rgba::rgb(0, 0, 0), (weight - darker) as f64 / 100.0)
}

fn composite_over(color: Rgba, behind: Rgba) -> Rgba {
    let base = if behind.a == 0 {
        Rgba::rgb(10, 10, 11)
    } else {
        behind
    };
    if color.a == 0 {
        return base;
    }
    if color.a == 255 {
        return color;
    }
    mix(base, color.with_alpha(255), f64::from(color.a) / 255.0)
}

fn lightness(color: Rgba) -> i32 {
    let (_, _, l) = rgb_to_hsl(color);
    l
}

fn rgb_to_hsl(color: Rgba) -> (i32, i32, i32) {
    let r = f64::from(color.r) / 255.0;
    let g = f64::from(color.g) / 255.0;
    let b = f64::from(color.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let delta = max - min;
    let (h, s) = if delta < 1e-9 {
        (0.0, 0.0)
    } else {
        let s = if l > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };
        let h = if (max - r).abs() < 1e-9 {
            (g - b) / delta + if g < b { 6.0 } else { 0.0 }
        } else if (max - g).abs() < 1e-9 {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        (h * 60.0, s)
    };
    (
        h.round() as i32,
        (s * 255.0).round() as i32,
        (l * 255.0).round() as i32,
    )
}

fn picker_family_index(family: &str) -> Option<usize> {
    PICKER_FAMILIES
        .iter()
        .position(|item| *item == family.trim().to_ascii_lowercase())
}

fn picker_shade_index(weight: i32) -> Option<usize> {
    PICKER_WEIGHTS.iter().position(|item| *item == weight)
}

fn picker_color(family: usize, weight: i32) -> Option<Rgba> {
    let shade = picker_shade_index(weight)?;
    parse_hex(PICKER_HEX[family * PICKER_WEIGHTS.len() + shade])
}

fn fluent(
    appearance: Appearance,
    saturation: i32,
    primary_in: Rgba,
    secondary_in: Rgba,
    brightness: i32,
    surface_tint: Option<Rgba>,
) -> Theme {
    let dark = appearance.is_dark();
    let primary = scale_saturation(primary_in, saturation);
    let tinted = surface_tint.is_some();
    let mix_hue = surface_tint
        .map(|tint| scale_saturation(tint, saturation))
        .unwrap_or(primary);
    let t = saturation.clamp(0, 100) as f64 / 100.0;
    let mut bg_tint = 0.0;
    if tinted {
        let tint_vis = 1.0 + 0.18 * (brightness - BRIGHT_DEFAULT) as f64;
        bg_tint = ((if dark { 0.14 } else { 0.16 }) + 0.10 * t) * 0.5 * tint_vis;
    }
    let (bg_v, border_v) = appearance_neutrals(dark, brightness);
    let n_bg = Rgba::rgb(bg_v, bg_v, bg_v);
    let n_border = Rgba::rgb(border_v, border_v, border_v);
    let body = if dark {
        Rgba::rgb(255, 255, 255)
    } else {
        Rgba::rgb(0x1A, 0x1A, 0x1A)
    };
    let progress_seed = if secondary_in.a > 0 {
        scale_saturation(secondary_in, saturation)
    } else {
        primary
    };
    let progress = if progress_seed.a == 255 {
        progress_seed.with_alpha(PROGRESS_FILL_ALPHA)
    } else {
        progress_seed
    };
    Theme {
        bg_main: keep_value(mix(n_bg, mix_hue, bg_tint), n_bg),
        border: keep_value(mix(n_border, mix_hue, bg_tint), n_border),
        accent: primary,
        accent_hover: scale_saturation(appearance_tone(primary, appearance), saturation),
        text: body,
        text_secondary: if dark {
            Rgba::rgb(0xC8, 0xC8, 0xC8)
        } else {
            Rgba::rgb(0x5D, 0x5D, 0x5D)
        },
        danger: scale_saturation(
            appearance_tone(Rgba::rgb(0xE5, 0x39, 0x35), appearance),
            saturation,
        ),
        progress,
        appearance,
    }
}

fn appearance_neutrals(dark: bool, brightness: i32) -> (u8, u8) {
    let b = brightness.clamp(BRIGHT_MIN, BRIGHT_MAX) as usize;
    const DARK: [(u8, u8); 5] = [(4, 18), (7, 22), (10, 28), (14, 40), (20, 50)];
    const LIGHT: [(u8, u8); 5] = [(243, 208), (232, 196), (216, 180), (196, 162), (172, 142)];
    if dark {
        DARK[b]
    } else {
        LIGHT[b]
    }
}

fn scale_saturation(color: Rgba, saturation_percent: i32) -> Rgba {
    let sat = saturation_percent.clamp(SAT_MIN, SAT_MAX);
    if sat == SAT_DEFAULT {
        return color;
    }
    let (h, s, v, a) = rgb_to_hsv(color);
    let scale = if sat >= SAT_DEFAULT {
        1.0 + (sat - SAT_DEFAULT) as f64 / (SAT_MAX - SAT_DEFAULT) as f64 * 0.55
    } else {
        0.18 + sat as f64 / SAT_DEFAULT as f64 * 0.82
    };
    let ns = (f64::from(s) * scale).round().clamp(0.0, 255.0) as u8;
    hsv_to_rgb(h, ns, v, a)
}

fn appearance_tone(brand: Rgba, appearance: Appearance) -> Rgba {
    let (h, s, mut v, a) = rgb_to_hsv(brand);
    if appearance.is_dark() {
        v = (i32::from(v) + 36).clamp(170, 255) as u8;
    } else {
        v = (i32::from(v) - 28).clamp(70, 160) as u8;
    }
    hsv_to_rgb(h, s, v, a)
}

fn keep_value(color: Rgba, value_source: Rgba) -> Rgba {
    let (h, s, _, a) = rgb_to_hsv(color);
    let (_, _, v, _) = rgb_to_hsv(value_source);
    hsv_to_rgb(h, s, v, a)
}

pub fn rgb_to_hsv(color: Rgba) -> (i32, u8, u8, u8) {
    let r = f64::from(color.r) / 255.0;
    let g = f64::from(color.g) / 255.0;
    let b = f64::from(color.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta < 1e-9 {
        0.0
    } else if (max - r).abs() < 1e-9 {
        60.0 * (((g - b) / delta) % 6.0)
    } else if (max - g).abs() < 1e-9 {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = if max <= 0.0 { 0.0 } else { delta / max };
    (
        h.round() as i32,
        (s * 255.0).round() as u8,
        (max * 255.0).round() as u8,
        color.a,
    )
}

pub fn hsv_to_rgb(h: i32, s: u8, v: u8, a: u8) -> Rgba {
    let h = h.rem_euclid(360);
    let s = f64::from(s) / 255.0;
    let v = f64::from(v) / 255.0;
    let c = v * s;
    let x = c * (1.0 - (((h as f64 / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgba::rgba(
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
        a,
    )
}

fn surface_tint(family: TintFamily, primary: Rgba) -> Option<Rgba> {
    let index = match family {
        TintFamily::None => return None,
        TintFamily::Primary => 0,
        TintFamily::Complementary => 1,
        TintFamily::Analogous1 => 2,
        TintFamily::Analogous2 => 3,
        TintFamily::Tertiary1 => 4,
        TintFamily::Tertiary2 => 5,
    };
    Some(material_shade(primary, index, 5))
}

/// Material 500 of one generated family. Index 0 primary … 5 triadic2.
fn material_shade(source: Rgba, family: usize, shade: usize) -> Rgba {
    let (r, g, b) = gazer_core::material::shade_rgb(source.r, source.g, source.b, family, shade);
    Rgba::rgb(r, g, b)
}

/// Tailwind picker hex at `index`, family-major, shade 50…950.
#[must_use]
pub fn picker_palette_color(index: usize, alpha: u8) -> Option<Rgba> {
    let hex = PICKER_HEX.get(index)?;
    parse_hex(hex).map(|color| color.with_alpha(alpha))
}

#[must_use]
pub fn picker_palette_count() -> usize {
    PICKER_HEX.len()
}

/// Column is family (red = 0). Row is shade with 950 at top (row 0).
#[must_use]
pub fn picker_palette_row_col(index: usize) -> Option<(usize, usize)> {
    if index >= PICKER_HEX.len() {
        return None;
    }
    let family = index / PICKER_WEIGHTS.len();
    let shade = index % PICKER_WEIGHTS.len();
    Some((family, PICKER_WEIGHTS.len() - 1 - shade))
}

#[must_use]
pub fn hex_of(color: Rgba) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.a, color.r, color.g, color.b
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn factory_dark_resolves_shipped_tokens() {
        let theme = Theme::default();
        assert!(theme.appearance.is_dark());
        assert_eq!(
            theme.resolve_token("transparent", theme.bg_main).unwrap().a,
            0
        );
        assert_eq!(
            theme.resolve_token("#aa000000", theme.bg_main).unwrap(),
            Rgba::rgba(0, 0, 0, 0xaa)
        );
        assert_eq!(
            theme.resolve_token("teal70", theme.bg_main).unwrap(),
            parse_hex("#00786f").unwrap()
        );
        let bg95 = theme.resolve_token("bg95", theme.bg_main).unwrap();
        assert_ne!(bg95, theme.bg_main);
        let accent20 = theme.resolve_token("accent20", theme.bg_main).unwrap();
        assert_ne!(accent20, theme.accent);
        assert_eq!(
            theme.resolve_token("accent", theme.bg_main).unwrap(),
            theme.accent
        );
        assert_eq!(
            theme.resolve_token("danger", theme.bg_main).unwrap(),
            theme.danger
        );
        assert_eq!(
            theme.resolve_token("textMuted", theme.bg_main).unwrap(),
            theme.text_secondary
        );
        assert_eq!(
            theme.resolve_token("surface80", theme.bg_main).unwrap(),
            theme.resolve_token("bg80", theme.bg_main).unwrap()
        );
        assert!(theme.resolve_token("warning", theme.bg_main).is_some());
    }

    #[test]
    fn settings_light_mode_and_custom_accent() {
        let theme = Theme::from_settings(&json!({
            "themeAppearance": "light",
            "customPrimaryColor": "#0b57d0",
            "themeSaturation": 60,
            "themeBrightness": 2
        }));
        assert!(!theme.appearance.is_dark());
        assert_eq!(theme.accent, parse_hex("#0b57d0").unwrap());
        let dark = Theme::from_settings(&json!({ "themeAppearance": "dark" }));
        assert!(dark.appearance.is_dark());
    }

    #[test]
    fn custom_text_danger_and_source_colors_apply() {
        let theme = Theme::from_settings(&json!({
            "themeAppearance": "dark",
            "customTextColor": "#112233",
            "customDangerColor": "#abcdef",
            "customSourceColor": "#010203",
            "themeTintFamily": "none"
        }));
        assert_eq!(theme.text, parse_hex("#112233").unwrap());
        assert_eq!(theme.danger, parse_hex("#abcdef").unwrap());
        let tinted = Theme::from_settings(&json!({
            "themeAppearance": "dark",
            "themeTintFamily": "primary",
            "customPrimaryColor": "#1E97F3",
            "customSourceColor": "#ff0000"
        }));
        let plain = Theme::from_settings(&json!({
            "themeAppearance": "dark",
            "themeTintFamily": "primary",
            "customPrimaryColor": "#1E97F3"
        }));
        assert_ne!(tinted.bg_main, plain.bg_main);
    }

    #[test]
    fn hex_and_tone_helpers() {
        assert_eq!(parse_hex("#112233").unwrap(), Rgba::rgb(0x11, 0x22, 0x33));
        assert!(parse_css_color("transparent").unwrap().is_clear());
        let mixed = mix(Rgba::rgb(0, 0, 0), Rgba::rgb(255, 255, 255), 0.5);
        assert_eq!(mixed, Rgba::rgb(128, 128, 128));
        assert_eq!(picker_palette_count(), 198);
        assert_eq!(picker_palette_row_col(0), Some((0, 10)));
        assert_eq!(
            picker_palette_color(0, 255).unwrap(),
            parse_hex("#fef2f2").unwrap()
        );
    }
}
