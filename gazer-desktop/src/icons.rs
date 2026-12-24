//! Rasterize a cell icon from `resources/icons/svg`.
//!
//! Tinted rasters are cached by `(name, color, size)` so a chip can paint the
//! same glyph every frame without re-rasterizing, matching `MaterialIcons.cpp`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;

use crate::theme::Rgba;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CacheKey {
    name: String,
    rgba: u32,
    size: u32,
}

pub struct Icons {
    files: Option<HashMap<String, PathBuf>>,
    cache: HashMap<CacheKey, Option<egui::TextureHandle>>,
}

impl Icons {
    pub fn new() -> Self {
        Self {
            files: None,
            cache: HashMap::new(),
        }
    }

    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        name: &str,
        rect: egui::Rect,
        tint: Rgba,
    ) -> bool {
        let pad = rect.width().min(rect.height()) * 0.08;
        let box_ = rect.shrink(pad);
        if box_.width() < 1.0 || box_.height() < 1.0 {
            return false;
        }
        let side = box_.width().min(box_.height()).max(1.0);
        let px = side.round().clamp(8.0, 256.0) as u32;
        let Some(texture) = self.texture(ctx, name, tint, px) else {
            return false;
        };
        let fitted = egui::Rect::from_center_size(box_.center(), egui::vec2(side, side));
        painter.image(
            texture.id(),
            fitted,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        true
    }

    fn texture(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        tint: Rgba,
        size: u32,
    ) -> Option<&egui::TextureHandle> {
        let key = CacheKey {
            name: normalize(name),
            rgba: pack(tint),
            size,
        };
        if !self.cache.contains_key(&key) {
            let image = self
                .files()
                .get(&key.name)
                .and_then(|path| raster(path, size, tint));
            let handle = image.map(|image| {
                ctx.load_texture(
                    format!("icon-{}-{:08x}-{}", key.name, key.rgba, key.size),
                    image,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.cache.insert(key.clone(), handle);
        }
        self.cache.get(&key).and_then(Option::as_ref)
    }

    fn files(&mut self) -> &HashMap<String, PathBuf> {
        self.files.get_or_insert_with(icon_files)
    }
}

/// Icon box inside a chip. `placement` is `center`, `left`, or `above`.
pub fn icon_rect(chip: egui::Rect, placement: &str, has_label: bool, scale: f32) -> egui::Rect {
    let pad = (10.0 * scale).min(chip.width().min(chip.height()) * 0.12);
    let inner = chip.shrink(pad);
    match placement {
        "left" if has_label => {
            let side = inner.height().min(inner.width() * 0.38).max(8.0 * scale);
            egui::Rect::from_min_size(
                egui::pos2(inner.left(), inner.center().y - side * 0.5),
                egui::vec2(side, side),
            )
        }
        "above" if has_label => {
            let band = inner.height() * 0.58;
            let area =
                egui::Rect::from_min_max(inner.min, egui::pos2(inner.right(), inner.top() + band));
            let side = area.width().min(area.height()).max(8.0 * scale);
            egui::Rect::from_center_size(area.center(), egui::vec2(side, side))
        }
        _ => inner,
    }
}

/// Label box that sits beside or under the icon.
pub fn label_rect(chip: egui::Rect, placement: &str, has_icon: bool, scale: f32) -> egui::Rect {
    if !has_icon {
        return chip.shrink(6.0 * scale);
    }
    let icon = icon_rect(chip, placement, true, scale);
    match placement {
        "left" => egui::Rect::from_min_max(
            egui::pos2(icon.right() + 8.0 * scale, chip.top() + 4.0 * scale),
            egui::pos2(chip.right() - 6.0 * scale, chip.bottom() - 4.0 * scale),
        ),
        "above" => egui::Rect::from_min_max(
            egui::pos2(chip.left() + 6.0 * scale, icon.bottom() + 2.0 * scale),
            egui::pos2(chip.right() - 6.0 * scale, chip.bottom() - 4.0 * scale),
        ),
        _ => chip.shrink(6.0 * scale),
    }
}

fn normalize(name: &str) -> String {
    let mut stem = name.trim().to_ascii_lowercase();
    if let Some(stripped) = stem.strip_suffix("icon") {
        stem = stripped.to_string();
    }
    stem
}

fn pack(color: Rgba) -> u32 {
    (u32::from(color.a) << 24)
        | (u32::from(color.r) << 16)
        | (u32::from(color.g) << 8)
        | u32::from(color.b)
}

fn icon_files() -> HashMap<String, PathBuf> {
    let dir = crate::paths::icons_svg_dir();
    let mut files = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("svg"))
        {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            files.insert(stem.to_ascii_lowercase(), path);
        }
    }
    files
}

fn raster(path: &Path, size: u32, tint: Rgba) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    let svg = tree.size();
    const PROBE: u32 = 192;
    let probe_transform = resvg::tiny_skia::Transform::from_scale(
        PROBE as f32 / svg.width(),
        PROBE as f32 / svg.height(),
    );
    let mut probe = resvg::tiny_skia::Pixmap::new(PROBE, PROBE)?;
    resvg::render(&tree, probe_transform, &mut probe.as_mut());
    let ink = ink_bounds(probe.data(), PROBE, PROBE).unwrap_or((0, 0, PROBE - 1, PROBE - 1));
    let slack_x = ((ink.2 - ink.0 + 1) as f32 * 0.04).ceil() as u32;
    let slack_y = ((ink.3 - ink.1 + 1) as f32 * 0.04).ceil() as u32;
    let x0 = ink.0.saturating_sub(slack_x);
    let y0 = ink.1.saturating_sub(slack_y);
    let x1 = (ink.2 + slack_x).min(PROBE - 1);
    let y1 = (ink.3 + slack_y).min(PROBE - 1);
    let ink_w = (x1 - x0 + 1).max(1) as f32;
    let ink_h = (y1 - y0 + 1).max(1) as f32;
    let width = size.max(1);
    let height = size.max(1);
    let scale = (width as f32 / ink_w).min(height as f32 / ink_h);
    let dest_w = ink_w * scale;
    let dest_h = ink_h * scale;
    let dx = (width as f32 - dest_w) * 0.5;
    let dy = (height as f32 - dest_h) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_row(
        (PROBE as f32 / svg.width()) * scale,
        0.0,
        0.0,
        (PROBE as f32 / svg.height()) * scale,
        dx - x0 as f32 * scale,
        dy - y0 as f32 * scale,
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    tint_pixels(pixmap.data_mut(), tint);
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        pixmap.data(),
    ))
}

fn ink_bounds(pixels: &[u8], width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let mut x0 = width;
    let mut y0 = height;
    let mut x1 = 0;
    let mut y1 = 0;
    let mut found = false;
    for y in 0..height {
        for x in 0..width {
            let alpha = pixels[((y * width + x) * 4 + 3) as usize];
            if alpha > 12 {
                found = true;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    found.then_some((x0, y0, x1, y1))
}

fn tint_pixels(pixels: &mut [u8], tint: Rgba) {
    for chunk in pixels.as_chunks_mut::<4>().0 {
        let alpha = chunk[3];
        if alpha == 0 {
            continue;
        }
        let out_a = ((u16::from(alpha) * u16::from(tint.a)) / 255) as u8;
        chunk[0] = tint.r;
        chunk[1] = tint.g;
        chunk[2] = tint.b;
        chunk[3] = out_a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_splits_icon_and_label() {
        let chip = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(120.0, 80.0));
        let left = icon_rect(chip, "left", true, 1.0);
        let label = label_rect(chip, "left", true, 1.0);
        assert!(left.right() < label.left());
        let above = icon_rect(chip, "above", true, 1.0);
        let under = label_rect(chip, "above", true, 1.0);
        assert!(above.bottom() <= under.top() + 0.5);
        let only = icon_rect(chip, "center", false, 1.0);
        assert!(only.width() > 40.0);
    }

    #[test]
    fn raster_fills_and_centers_real_svg_icon() {
        let svg_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/icons/svg/settings.svg");
        let image = raster(
            &svg_path,
            48,
            Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
        )
        .expect("settings.svg should rasterize");
        assert_eq!(image.resolution(), [48, 48]);
        let mut lit = 0usize;
        let mut min_x = 48usize;
        let mut max_x = 0usize;
        let mut min_y = 48usize;
        let mut max_y = 0usize;
        for y in 0..48 {
            for x in 0..48 {
                if image.pixels()[y * 48 + x].a() > 128 {
                    lit += 1;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(
            lit > 300,
            "expected substantial ink coverage, got {lit} pixels"
        );
        assert!(
            max_x - min_x >= 32,
            "icon width too small: {min_x}..={max_x}"
        );
        assert!(
            max_y - min_y >= 32,
            "icon height too small: {min_y}..={max_y}"
        );
    }
}
