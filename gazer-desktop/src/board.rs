//! The dock from `resources/layouts/main.xml`, drawn on the window.
//!
//! The page is placed on the whole viewport, which is the fullscreen overlay.
//! A click hits the painted rect. Tobii gaze, when a tracker is connected, hits
//! the dwell box. Otherwise the pointer does. The window stays clear around the
//! chips. This window does not inject input.

use std::path::PathBuf;

use eframe::egui;

use crate::gaze::{self, Tracker};

use gazer_core::page::{
    hit_board, hit_gaze, layout_page, load_page_file, BoardScreen, BoardTarget, PageDocument,
};

pub struct BoardView {
    page: Result<PageDocument, String>,
    shown: Vec<i32>,
    status: String,
    gaze: GazeClock,
    tracker: Tracker,
    painted: Vec<egui::Rect>,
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
                    gaze: GazeClock::default(),
                    tracker: Tracker::start(),
                    painted: Vec::new(),
                }
            }
            Err(error) => Self {
                page: Err(error),
                shown: vec![1],
                status: String::new(),
                gaze: GazeClock::default(),
                tracker: Tracker::start(),
                painted: Vec::new(),
            },
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let viewport = ui.ctx().content_rect();
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click());
        let screen = BoardScreen {
            width: f64::from(viewport.width()),
            height: f64::from(viewport.height()),
        };
        let targets = match &self.page {
            Ok(page) => layout_page(page, screen, &self.shown),
            Err(error) => {
                self.painted.clear();
                self.painted
                    .push(paint_status(&painter, response.rect.left_top(), error));
                return;
            }
        };
        let now = ui.input(|input| input.time);
        let aimed = gaze_aim(&self.tracker, &response, viewport, &targets);
        let tick = self.gaze.poll(aimed.as_ref(), now);
        if matches!(tick, GazeTick::Fire) {
            if let Some(hit) = aimed
                .as_ref()
                .and_then(|aimed| targets.iter().find(|target| target.id == aimed.id))
            {
                self.activate(hit);
            }
        }
        if self.tracker.using_eyes() || self.gaze.wants_frame() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let gaze_id = self.gaze.id.clone();
        self.painted.clear();
        for target in &targets {
            self.painted.push(chip_rect(viewport.min, target));
            paint_target(
                &painter,
                viewport.min,
                target,
                fill_for(&gaze_id, &target.id, tick),
            );
        }
        let status = paint_status(
            &painter,
            response.rect.left_top(),
            &format!(
                "{} · {} · layers {}",
                self.status,
                self.tracker.label(),
                self.shown
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        );
        self.painted.push(status);
        if response.clicked() {
            let Some(pointer) = response.interact_pointer_pos() else {
                return;
            };
            let x = f64::from(pointer.x - viewport.min.x);
            let y = f64::from(pointer.y - viewport.min.y);
            let Some(hit) = hit_board(&targets, x, y) else {
                return;
            };
            self.activate(hit);
        }
    }

    pub fn painted(&self) -> &[egui::Rect] {
        &self.painted
    }

    fn activate(&mut self, hit: &BoardTarget) {
        if let Some(layers) = &hit.show_layers {
            self.shown.clone_from(layers);
        }
        self.status.clone_from(&hit.label);
    }
}

/// Factory timing from `AppSettings` when the page left dwell unset.
const DEFAULT_SCAN_MS: i32 = 100;
const DEFAULT_ACTIVATION: [i32; 6] = [800, 700, 600, 500, 400, 200];

struct Aimed {
    id: String,
    scan_ms: i32,
    step_ms: i32,
}

impl Aimed {
    fn from_target(target: &BoardTarget) -> Self {
        let steps = match target.activation.as_deref() {
            Some(steps) if !steps.is_empty() => steps,
            _ => &DEFAULT_ACTIVATION,
        };
        Self {
            id: target.id.clone(),
            scan_ms: target.scan_ms.unwrap_or(DEFAULT_SCAN_MS).max(0),
            step_ms: steps[0].max(0),
        }
    }
}

#[derive(Clone, Copy)]
enum GazeTick {
    Idle,
    Waiting,
    Progress(f32),
    Fire,
}

#[derive(Default)]
struct GazeClock {
    id: String,
    started: f64,
    fired: bool,
}

impl GazeClock {
    fn poll(&mut self, aimed: Option<&Aimed>, now: f64) -> GazeTick {
        let Some(aimed) = aimed else {
            self.id.clear();
            self.fired = false;
            return GazeTick::Idle;
        };
        if self.id != aimed.id {
            self.id.clone_from(&aimed.id);
            self.started = now;
            self.fired = false;
        }
        if self.fired {
            return GazeTick::Progress(1.0);
        }
        let elapsed = (now - self.started) * 1000.0;
        let scan = f64::from(aimed.scan_ms);
        let step = f64::from(aimed.step_ms);
        if elapsed < scan {
            return GazeTick::Waiting;
        }
        if step <= 0.0 || elapsed >= scan + step {
            self.fired = true;
            return GazeTick::Fire;
        }
        GazeTick::Progress(((elapsed - scan) / step) as f32)
    }

    fn wants_frame(&self) -> bool {
        !self.id.is_empty() && !self.fired
    }
}

fn fill_for(gaze_id: &str, target_id: &str, tick: GazeTick) -> f32 {
    if gaze_id != target_id {
        return 0.0;
    }
    match tick {
        GazeTick::Idle | GazeTick::Waiting => 0.0,
        GazeTick::Progress(progress) => progress,
        GazeTick::Fire => 1.0,
    }
}

fn gaze_aim(
    tracker: &Tracker,
    response: &egui::Response,
    viewport: egui::Rect,
    targets: &[BoardTarget],
) -> Option<Aimed> {
    let (x, y) = if tracker.using_eyes() {
        let (nx, ny) = tracker.normalized()?;
        gaze::viewport_point(
            nx,
            ny,
            f64::from(viewport.width()),
            f64::from(viewport.height()),
        )
    } else {
        let pointer = response.hover_pos()?;
        (
            f64::from(pointer.x - viewport.min.x),
            f64::from(pointer.y - viewport.min.y),
        )
    };
    hit_gaze(targets, x, y).map(Aimed::from_target)
}

fn paint_status(painter: &egui::Painter, at: egui::Pos2, text: &str) -> egui::Rect {
    let pos = at + egui::vec2(12.0, 8.0);
    let galley = painter.layout(
        text.to_owned(),
        egui::FontId::proportional(14.0),
        egui::Color32::WHITE,
        f32::INFINITY,
    );
    let rect = egui::Rect::from_min_size(pos, galley.size()).expand(4.0);
    painter.galley(pos, galley, egui::Color32::WHITE);
    rect
}

fn chip_rect(origin: egui::Pos2, target: &BoardTarget) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(target.rect.x as f32, target.rect.y as f32),
        egui::vec2(target.rect.w as f32, target.rect.h as f32),
    )
}

fn paint_target(painter: &egui::Painter, origin: egui::Pos2, target: &BoardTarget, progress: f32) {
    let rect = chip_rect(origin, target);
    painter.rect_filled(rect, 8.0, fill_color(&target.background));
    if progress > 0.0 {
        let alpha = (progress * 120.0).clamp(0.0, 120.0) as u8;
        painter.rect_filled(rect, 8.0, egui::Color32::from_white_alpha(alpha));
    }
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
