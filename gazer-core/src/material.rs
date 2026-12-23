//! Material Design 2 palette generator (50–900 plus complementary / analogous /
//! triadic). Port of `ui/MaterialPalette.cpp` (MIT).

/// Shade 500 is index 5. Index 0 is 50, index 9 is 900.
pub const SHADE_COUNT: usize = 10;
pub const FAMILY_COUNT: usize = 6;
pub const PROGRESS_FILL_ALPHA: u8 = 0x99;

/// Parse a family token used by Theme palette rows and shade commands.
#[must_use]
pub fn family_index(name: &str) -> Option<usize> {
    match name.trim().to_ascii_lowercase().as_str() {
        "primary" => Some(0),
        "complementary" | "complimentary" => Some(1),
        "analogous" | "analogous1" | "analogous-1" => Some(2),
        "analogous2" | "analogous-2" => Some(3),
        "tertiary1" | "triadic1" | "triadic-1" => Some(4),
        "tertiary" | "tertiary2" | "triadic" | "triadic2" | "triadic-2" => Some(5),
        _ => None,
    }
}

/// One generated shade as `#RRGGBB`. Index is clamped to 0…9.
#[must_use]
pub fn shade_hex(primary: &str, family: &str, index: i32) -> String {
    let (r, g, b) = parse_rgb(primary).unwrap_or((0x1E, 0x97, 0xF3));
    let family = family_index(family).unwrap_or(0);
    let shade = index.clamp(0, SHADE_COUNT as i32 - 1) as usize;
    let (sr, sg, sb) = shade_rgb(r, g, b, family, shade);
    format!("#{sr:02X}{sg:02X}{sb:02X}")
}

/// Progress pick: Material shade with the Qt `0x99` fill alpha.
#[must_use]
pub fn progress_shade_hex(primary: &str, family: &str, index: i32) -> String {
    let rgb = shade_hex(primary, family, index);
    format!(
        "#{:02X}{}",
        PROGRESS_FILL_ALPHA,
        rgb.trim_start_matches('#')
    )
}

/// Material 500 of one family, matching `MaterialPalette::shade(..., 5)`.
#[must_use]
pub fn tint_hex(primary: &str, family: &str) -> String {
    shade_hex(primary, family, 5)
}

#[must_use]
pub fn same_rgb(a: &str, b: &str) -> bool {
    parse_rgb(a) == parse_rgb(b) && parse_rgb(a).is_some()
}

/// RGB of one generated shade. Family 0 primary … 5 triadic2.
#[must_use]
pub fn shade_rgb(r: u8, g: u8, b: u8, family: usize, shade: usize) -> (u8, u8, u8) {
    let palettes = generate(r, g, b);
    palettes[family.min(FAMILY_COUNT - 1)][shade.min(SHADE_COUNT - 1)]
}

fn generate(r: u8, g: u8, b: u8) -> [[(u8, u8, u8); 10]; 6] {
    let rgb = RgbF::from_u8(r, g, b);
    [
        fill_shades(rgb),
        fill_shades(rotate_rgb(rgb, 180.0)),
        fill_shades(rotate_rgb(rgb, -30.0)),
        fill_shades(rotate_rgb(rgb, 30.0)),
        fill_shades(rotate_rgb(rgb, 60.0)),
        fill_shades(rotate_rgb(rgb, 120.0)),
    ]
}

fn parse_rgb(token: &str) -> Option<(u8, u8, u8)> {
    let hex = token.trim().trim_start_matches('#');
    if !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(((value >> 16) as u8, (value >> 8) as u8, value as u8)),
        8 => Some(((value >> 16) as u8, (value >> 8) as u8, value as u8)),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct RgbF {
    r: f64,
    g: f64,
    b: f64,
}

impl RgbF {
    fn from_u8(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: f64::from(r) / 255.0,
            g: f64::from(g) / 255.0,
            b: f64::from(b) / 255.0,
        }
    }

    fn to_u8(self) -> (u8, u8, u8) {
        (
            (255.0 * self.r.clamp(0.0, 1.0)).round() as u8,
            (255.0 * self.g.clamp(0.0, 1.0)).round() as u8,
            (255.0 * self.b.clamp(0.0, 1.0)).round() as u8,
        )
    }
}

fn rotate_rgb(color: RgbF, angle: f64) -> RgbF {
    let mut hsl = rgb_f_to_hsl(color);
    hsl.0 = (hsl.0 + angle).rem_euclid(360.0);
    hsl_to_rgb_f(hsl)
}

fn rgb_f_to_hsl(color: RgbF) -> (f64, f64, f64) {
    let max = color.r.max(color.g).max(color.b);
    let min = color.r.min(color.g).min(color.b);
    let delta = max - min;
    let l = (0.5 * (max + min)).clamp(0.0, 1.0);
    let mut h = 0.0;
    let mut s = 0.0;
    if delta > 1.0 / 65536.0 {
        h = if (max - color.r).abs() < 1e-12 {
            60.0 * ((color.g - color.b) / delta)
        } else if (max - color.g).abs() < 1e-12 {
            60.0 * ((color.b - color.r) / delta) + 120.0
        } else {
            60.0 * ((color.r - color.g) / delta) + 240.0
        };
        s = if l > 0.0 && l <= 0.5 {
            (delta / (2.0 * l)).clamp(0.0, 1.0)
        } else {
            (delta / (2.0 - 2.0 * l)).clamp(0.0, 1.0)
        };
    }
    h = (h + 360.0).round().rem_euclid(360.0);
    (h, s, l)
}

fn hsl_to_rgb_f(color: (f64, f64, f64)) -> RgbF {
    let chroma = (1.0 - (2.0 * color.2 - 1.0).abs()) * color.1;
    let mut hue = color.0.rem_euclid(360.0) / 60.0;
    if hue < 0.0 {
        hue += 6.0;
    }
    let x = chroma * (1.0 - ((hue % 2.0) - 1.0).abs());
    let mut out = RgbF {
        r: color.2 - chroma / 2.0,
        g: color.2 - chroma / 2.0,
        b: color.2 - chroma / 2.0,
    };
    match hue.floor() as i32 {
        0 => {
            out.r += chroma;
            out.g += x;
        }
        1 => {
            out.r += x;
            out.g += chroma;
        }
        2 => {
            out.g += chroma;
            out.b += x;
        }
        3 => {
            out.g += x;
            out.b += chroma;
        }
        4 => {
            out.r += x;
            out.b += chroma;
        }
        _ => {
            out.r += chroma;
            out.b += x;
        }
    }
    out
}

include!("material_tables.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_primary_shades_run_darkest_to_lightest() {
        let dark = shade_hex("#1E97F3", "primary", 9);
        let mid = shade_hex("#1E97F3", "primary", 5);
        let light = shade_hex("#1E97F3", "primary", 1);
        let luma = |hex: &str| {
            let (r, g, b) = parse_rgb(hex).unwrap();
            u32::from(r) + u32::from(g) + u32::from(b)
        };
        assert!(luma(&dark) < luma(&mid));
        assert!(luma(&mid) < luma(&light));
        assert_eq!(progress_shade_hex("#1E97F3", "primary", 5).len(), 9);
        assert!(progress_shade_hex("#FF0000", "primary", 5).starts_with("#99"));
    }

    #[test]
    fn custom_primary_changes_generated_shades() {
        let factory = shade_hex("#1E97F3", "primary", 5);
        let custom = shade_hex("#FF0000", "primary", 5);
        assert_ne!(factory, custom);
        assert_ne!(
            shade_hex("#1E97F3", "complementary", 5),
            shade_hex("#FF0000", "complementary", 5)
        );
    }
}
