//! Segoe UI faces used by the Qt board.
//!
//! Windows ships `segoeui.ttf` and `seguisb.ttf`. Headless tests and Linux fall
//! back to egui's default proportional family.

use eframe::egui;

pub const SEGOE: &str = "segoe";
pub const SEGOE_SEMIBOLD: &str = "segoe-semibold";

/// Qt point sizes are 1/72 inch. At 96 dpi that is `pt * 96 / 72` logical pixels.
pub fn pt_to_px(pt: f32) -> f32 {
    pt * 96.0 / 72.0
}

pub fn family(bold: bool) -> egui::FontFamily {
    if bold && semibold_loaded() {
        egui::FontFamily::Name(SEGOE_SEMIBOLD.into())
    } else if regular_loaded() {
        egui::FontFamily::Name(SEGOE.into())
    } else {
        egui::FontFamily::Proportional
    }
}

pub fn font_id(size_px: f32, bold: bool, mono: bool) -> egui::FontId {
    if mono {
        egui::FontId::monospace(size_px)
    } else {
        egui::FontId::new(size_px, family(bold))
    }
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let default_fallbacks = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let regular = read_windows_font("segoeui.ttf");
    let semibold = read_windows_font("seguisb.ttf");
    if let Some(bytes) = regular {
        fonts
            .font_data
            .insert(SEGOE.to_owned(), egui::FontData::from_owned(bytes).into());
        let mut chain = vec![SEGOE.to_owned()];
        chain.extend(default_fallbacks.iter().cloned());
        fonts
            .families
            .insert(egui::FontFamily::Name(SEGOE.into()), chain);
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, SEGOE.to_owned());
        REGULAR_LOADED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(bytes) = semibold {
        fonts.font_data.insert(
            SEGOE_SEMIBOLD.to_owned(),
            egui::FontData::from_owned(bytes).into(),
        );
        let mut chain = vec![SEGOE_SEMIBOLD.to_owned()];
        if REGULAR_LOADED.load(std::sync::atomic::Ordering::Relaxed) {
            chain.push(SEGOE.to_owned());
        }
        chain.extend(default_fallbacks);
        fonts
            .families
            .insert(egui::FontFamily::Name(SEGOE_SEMIBOLD.into()), chain);
        SEMIBOLD_LOADED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    ctx.set_fonts(fonts);
}

static REGULAR_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SEMIBOLD_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn regular_loaded() -> bool {
    REGULAR_LOADED.load(std::sync::atomic::Ordering::Relaxed)
}

fn semibold_loaded() -> bool {
    SEMIBOLD_LOADED.load(std::sync::atomic::Ordering::Relaxed)
}

fn read_windows_font(name: &str) -> Option<Vec<u8>> {
    let path = std::path::Path::new(r"C:\Windows\Fonts").join(name);
    std::fs::read(path).ok()
}

#[cfg(test)]
mod tests {
    use super::pt_to_px;

    #[test]
    fn qt_points_become_96dpi_pixels() {
        assert!((pt_to_px(14.0) - 14.0 * 96.0 / 72.0).abs() < 1e-4);
        assert!(pt_to_px(14.0) > 18.0);
    }
}
