//! Rasterize a cell icon from `resources/icons/svg`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;

pub struct Icons {
    files: Option<HashMap<String, PathBuf>>,
    cache: HashMap<String, Option<egui::TextureHandle>>,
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
    ) {
        let Some(texture) = self.texture(ctx, name) else {
            return;
        };
        let side = rect.width().min(rect.height());
        let fitted = egui::Rect::from_center_size(rect.center(), egui::vec2(side, side));
        painter.image(
            texture.id(),
            fitted,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }

    fn texture(&mut self, ctx: &egui::Context, name: &str) -> Option<&egui::TextureHandle> {
        if !self.cache.contains_key(name) {
            let image = self
                .files()
                .get(&name.to_ascii_lowercase())
                .and_then(|path| raster(path));
            let handle = image.map(|image| {
                ctx.load_texture(format!("icon-{name}"), image, egui::TextureOptions::LINEAR)
            });
            self.cache.insert(name.to_string(), handle);
        }
        self.cache.get(name).and_then(Option::as_ref)
    }

    fn files(&mut self) -> &HashMap<String, PathBuf> {
        self.files.get_or_insert_with(icon_files)
    }
}

fn icon_files() -> HashMap<String, PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/icons/svg");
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

fn raster(path: &Path) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let width = 64u32;
    let height = 64u32;
    let transform = resvg::tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        pixmap.data(),
    ))
}
