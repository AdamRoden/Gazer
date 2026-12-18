//! The dock from `resources/layouts/main.xml`, drawn in this window.
//!
//! A click on a `ShowLayers` target changes the visible layer. Other actions
//! are named in the status line. Qt still paints the shipped boards, and this
//! window does not inject keys or gaze.

use std::path::PathBuf;

use eframe::egui;

use gazer_core::page::{
    hit_board, layout_page, load_page_file, BoardScreen, BoardTarget, PageDocument,
};

pub struct BoardView {
    page: Result<PageDocument, String>,
    shown: Vec<i32>,
    status: String,
}

impl BoardView {
    pub fn load_dock() -> Self {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts/main.xml");
        match load_page_file(&path) {
            Ok(page) => {
                let shown = page.show_layers.clone();
                Self {
                    page: Ok(page),
                    shown,
                    status: "Dock".to_string(),
                }
            }
            Err(error) => Self {
                page: Err(error),
                shown: vec![1],
                status: String::new(),
            },
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        ui.heading("Dock");
        let Err(error) = &self.page else {
            self.paint(ui);
            return;
        };
        ui.label(error);
    }

    fn paint(&mut self, ui: &mut egui::Ui) {
        ui.label(format!(
            "{} · layers {}",
            self.status,
            self.shown
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        ));
        let width = ui.available_width();
        let height = 240.0;
        let (response, painter) =
            ui.allocate_painter(egui::vec2(width, height), egui::Sense::click());
        painter.rect_filled(response.rect, 0.0, egui::Color32::from_rgb(18, 18, 20));
        let Ok(page) = &self.page else {
            return;
        };
        let screen = BoardScreen {
            width: f64::from(width),
            height: f64::from(height),
        };
        let targets = layout_page(page, screen, &self.shown);
        for target in &targets {
            paint_target(&painter, response.rect, target);
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        let x = f64::from(pointer.x - response.rect.min.x);
        let y = f64::from(pointer.y - response.rect.min.y);
        let Some(hit) = hit_board(&targets, x, y) else {
            return;
        };
        if response.clicked() {
            self.activate(hit);
        }
    }

    fn activate(&mut self, hit: &BoardTarget) {
        if let Some(layers) = &hit.show_layers {
            self.shown.clone_from(layers);
        }
        self.status.clone_from(&hit.label);
    }
}

fn paint_target(painter: &egui::Painter, origin: egui::Rect, target: &BoardTarget) {
    let rect = egui::Rect::from_min_size(
        origin.min + egui::vec2(target.rect.x as f32, target.rect.y as f32),
        egui::vec2(target.rect.w as f32, target.rect.h as f32),
    );
    painter.rect_filled(rect, 8.0, fill_color(&target.background));
    painter.rect_stroke(
        rect,
        8.0,
        egui::Stroke::new(1.0, egui::Color32::from_white_alpha(40)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &target.label,
        egui::FontId::proportional(14.0),
        text_color(&target.foreground),
    );
}

fn fill_color(token: &str) -> egui::Color32 {
    parse_color(token).unwrap_or(egui::Color32::from_rgba_unmultiplied(0, 0, 0, 170))
}

fn text_color(token: &str) -> egui::Color32 {
    parse_color(token).unwrap_or(egui::Color32::WHITE)
}

fn parse_color(token: &str) -> Option<egui::Color32> {
    let hex = token.trim().trim_start_matches('#');
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(egui::Color32::from_rgb(
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
        )),
        8 => Some(egui::Color32::from_rgba_unmultiplied(
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
            (value >> 24) as u8,
        )),
        _ => None,
    }
}
