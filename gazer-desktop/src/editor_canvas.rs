//! Canvas preview: select, snap, dwell test, place, and zone drag.

use std::time::Instant;

use eframe::egui;
use gazer_core::page::{layout_scene, BoardLayout, BoardRect, BoardScreen, PageDocument};

use super::doc::{self, AddKind, Selection};
use super::{page_layers, PageEditor};
use crate::board;
use crate::theme::Rgba;

const PREVIEW_WIDTH: f64 = 1920.0;
const PREVIEW_HEIGHT: f64 = 1080.0;
const HANDLE: f32 = 8.0;
const EDGE_LEFT: u8 = 1;
const EDGE_RIGHT: u8 = 2;
const EDGE_TOP: u8 = 4;
const EDGE_BOTTOM: u8 = 8;

#[derive(Debug, Clone)]
pub(super) enum CanvasSession {
    Idle,
    Place(AddKind),
    Drag(DragKind),
}

#[derive(Debug, Clone)]
pub(super) enum DragKind {
    CellDrop {
        id: String,
        pointer: egui::Pos2,
    },
    ZoneMove {
        id: String,
        pointer: egui::Pos2,
        press: BoardRect,
        ghost: BoardRect,
    },
    Resize {
        id: String,
        zone: bool,
        mask: u8,
        pointer: egui::Pos2,
        press: BoardRect,
        ghost: BoardRect,
    },
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Guide {
    X(f64),
    Y(f64),
}

impl CanvasSession {
    fn ghost(&self) -> Option<BoardRect> {
        match self {
            Self::Drag(DragKind::ZoneMove { ghost, .. } | DragKind::Resize { ghost, .. }) => {
                Some(*ghost)
            }
            _ => None,
        }
    }
}

impl PageEditor {
    pub(super) fn preview_pane(&mut self, ui: &mut egui::Ui, theme: &crate::theme::Theme) {
        ui.label("Preview");
        if self.preview.stale {
            ui.colored_label(
                egui::Color32::from_rgb(230, 190, 80),
                "Showing last valid preview",
            );
        }
        let layers = self
            .preview
            .preview
            .as_ref()
            .map(page_layers)
            .unwrap_or_default();
        let shown = if self.layer_filter > 0 {
            vec![self.layer_filter]
        } else {
            self.shown.clone()
        };
        if self.layer_filter <= 0 && layers.len() > 1 {
            ui.horizontal(|ui| {
                ui.label("Layers");
                for layer in layers {
                    let mut on = self.shown.contains(&layer);
                    if ui.checkbox(&mut on, layer.to_string()).changed() {
                        if on {
                            if !self.shown.contains(&layer) {
                                self.shown.push(layer);
                                self.shown.sort_unstable();
                            }
                        } else {
                            self.shown.retain(|shown| *shown != layer);
                            if self.shown.is_empty() {
                                self.shown.push(layer);
                            }
                        }
                    }
                }
            });
        }
        if self.test_mode {
            ui.colored_label(
                egui::Color32::from_rgb(80, 180, 200),
                "Canvas test: hover a cell to watch dwell",
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        if let CanvasSession::Place(kind) = &self.session {
            ui.colored_label(
                egui::Color32::from_rgb(80, 180, 200),
                format!("Place {}: click the canvas  (Esc cancels)", kind.label()),
            );
        }
        let size = ui.available_size();
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        let studio = theme
            .resolve_token("bg90", theme.bg_main)
            .unwrap_or(theme.bg_main);
        painter.rect_filled(response.rect, 4.0, color32(studio));
        let screen = BoardScreen::new(PREVIEW_WIDTH, PREVIEW_HEIGHT);
        let layout = {
            let Some(page) = self.preview.preview.as_ref() else {
                painter.text(
                    response.rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "No valid page to preview",
                    egui::FontId::proportional(14.0),
                    egui::Color32::LIGHT_GRAY,
                );
                return;
            };
            board::paint_preview(
                ui.ctx(),
                &painter,
                response.rect,
                page,
                &shown,
                screen,
                theme,
                &mut self.icons,
            );
            layout_scene(page, screen, &shown, &|_| false, false)
        };
        let (origin, scale) = preview_fit(response.rect, screen, self.zoom);
        if self.show_grid {
            paint_grid(&painter, response.rect, origin, scale);
        }
        let selected = self.leaf_ids();
        for id in &selected {
            if let Some(target) = layout.targets.iter().find(|target| target.id == *id) {
                let accent = if Some(id.as_str()) == self.sel.item_id() {
                    color32(theme.accent)
                } else {
                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 140)
                };
                painter.rect_stroke(
                    map_rect(origin, scale, target.rect),
                    2.0,
                    egui::Stroke::new(2.0, accent),
                    egui::StrokeKind::Outside,
                );
            }
        }
        for guide in &self.snap_guides {
            let stroke = egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_unmultiplied(80, 180, 220, 200),
            );
            match guide {
                Guide::X(pos) => {
                    let x = origin.x + *pos as f32 * scale;
                    painter.line_segment(
                        [
                            egui::pos2(x, response.rect.top()),
                            egui::pos2(x, response.rect.bottom()),
                        ],
                        stroke,
                    );
                }
                Guide::Y(pos) => {
                    let y = origin.y + *pos as f32 * scale;
                    painter.line_segment(
                        [
                            egui::pos2(response.rect.left(), y),
                            egui::pos2(response.rect.right(), y),
                        ],
                        stroke,
                    );
                }
            }
        }
        if self.test_mode {
            let hover = response
                .hover_pos()
                .and_then(|pos| hit_id(&layout, origin, scale, pos));
            let hold_ms = hover
                .as_deref()
                .and_then(|id| self.preview.preview.as_ref().map(|page| dwell_ms(page, id)))
                .unwrap_or(800);
            self.tick_test(hover, hold_ms);
            if let Some(id) = &self.test_hover {
                if let Some(target) = layout.targets.iter().find(|target| target.id == *id) {
                    let rect = map_rect(origin, scale, target.rect);
                    let fill = color32(theme.accent).gamma_multiply(0.35);
                    let width = rect.width() * self.test_progress;
                    painter.rect_filled(
                        egui::Rect::from_min_size(rect.min, egui::vec2(width, rect.height())),
                        2.0,
                        fill,
                    );
                }
            }
        }
        if let Some(rect) = self.session.ghost() {
            painter.rect_stroke(
                map_rect(origin, scale, rect),
                2.0,
                egui::Stroke::new(
                    1.5,
                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 180),
                ),
                egui::StrokeKind::Outside,
            );
        }
        response.context_menu(|ui| self.item_context_menu(ui));
        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.handle_click(&layout, origin, scale, pos, ui);
            }
        }
        if !matches!(self.session, CanvasSession::Place(_)) {
            if response.drag_started() {
                if let Some(pos) = response.interact_pointer_pos() {
                    self.begin_drag(&layout, origin, scale, pos);
                }
            }
            if response.dragged() {
                if let Some(pos) = response.interact_pointer_pos() {
                    self.drag_to(&layout, scale, pos);
                }
            }
            if response.drag_stopped() {
                if let Some(pos) = response.interact_pointer_pos() {
                    self.end_drag(&layout, origin, scale, pos);
                }
            }
        }
    }

    fn handle_click(
        &mut self,
        layout: &BoardLayout,
        origin: egui::Pos2,
        scale: f32,
        pos: egui::Pos2,
        ui: &egui::Ui,
    ) {
        if let CanvasSession::Place(kind) =
            std::mem::replace(&mut self.session, CanvasSession::Idle)
        {
            self.place_at(kind, layout, origin, scale, pos);
            return;
        }
        let next = self
            .check
            .document
            .as_ref()
            .map(|authored| select_at(authored, layout, origin, scale, pos))
            .unwrap_or(Selection::Page);
        let shift = ui.input(|input| input.modifiers.shift);
        self.apply_click(next, shift);
    }

    fn place_at(
        &mut self,
        kind: AddKind,
        layout: &BoardLayout,
        origin: egui::Pos2,
        scale: f32,
        pos: egui::Pos2,
    ) {
        let mut next = Selection::Page;
        if kind == AddKind::Zone {
            let (x, y) = unmap(origin, scale, pos);
            self.mutate(|doc| next = doc::add_zone_at(doc, x, y));
        } else {
            let slot = self
                .check
                .document
                .as_ref()
                .and_then(|page| cell_at(page, layout, origin, scale, pos));
            if let Some((grid_id, row, col)) = slot {
                self.mutate(|doc| next = doc::add_item_at(doc, kind, &grid_id, row, col));
            } else {
                let sel = self.sel.clone();
                self.mutate(|doc| next = doc::add_item(doc, kind, &sel));
            }
        }
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Added".to_string();
        }
    }

    fn begin_drag(
        &mut self,
        layout: &BoardLayout,
        origin: egui::Pos2,
        scale: f32,
        pos: egui::Pos2,
    ) {
        self.snap_guides.clear();
        let Some(id) = hit_id(layout, origin, scale, pos) else {
            self.session = CanvasSession::Idle;
            return;
        };
        let Some(target) = layout.targets.iter().find(|target| target.id == id) else {
            self.session = CanvasSession::Idle;
            return;
        };
        let press = target.rect;
        let mask = edge_mask(map_rect(origin, scale, press), pos);
        let is_zone = self
            .check
            .document
            .as_ref()
            .is_some_and(|page| page.find_zone(&id).is_some());
        self.session = CanvasSession::Drag(if mask != 0 {
            DragKind::Resize {
                id,
                zone: is_zone,
                mask,
                pointer: pos,
                press,
                ghost: press,
            }
        } else if is_zone {
            DragKind::ZoneMove {
                id,
                pointer: pos,
                press,
                ghost: press,
            }
        } else {
            DragKind::CellDrop { id, pointer: pos }
        });
    }

    fn drag_to(&mut self, layout: &BoardLayout, scale: f32, pos: egui::Pos2) {
        let CanvasSession::Drag(kind) = &mut self.session else {
            return;
        };
        match kind {
            DragKind::CellDrop { .. } => {}
            DragKind::ZoneMove {
                id,
                pointer,
                press,
                ghost,
            } => {
                let dx = (pos.x - pointer.x) as f64 / scale.max(0.001) as f64;
                let dy = (pos.y - pointer.y) as f64 / scale.max(0.001) as f64;
                let mut rect = *press;
                rect.x += dx;
                rect.y += dy;
                let (snapped, guides) = snap_move(rect, &stops(layout, id), scale);
                *ghost = BoardRect {
                    x: snapped.x,
                    y: snapped.y,
                    w: snapped.w.max(16.0),
                    h: snapped.h.max(16.0),
                };
                self.snap_guides = guides;
            }
            DragKind::Resize {
                id,
                mask,
                pointer,
                press,
                ghost,
                ..
            } => {
                let dx = (pos.x - pointer.x) as f64 / scale.max(0.001) as f64;
                let dy = (pos.y - pointer.y) as f64 / scale.max(0.001) as f64;
                let rect = apply_edges(*press, *mask, dx, dy);
                let (snapped, guides) = snap_rect(rect, *mask, &stops(layout, id), scale);
                *ghost = BoardRect {
                    x: snapped.x,
                    y: snapped.y,
                    w: snapped.w.max(16.0),
                    h: snapped.h.max(16.0),
                };
                self.snap_guides = guides;
            }
        }
    }

    fn end_drag(&mut self, layout: &BoardLayout, origin: egui::Pos2, scale: f32, pos: egui::Pos2) {
        let CanvasSession::Drag(kind) = std::mem::replace(&mut self.session, CanvasSession::Idle)
        else {
            return;
        };
        self.snap_guides.clear();
        let pointer = match &kind {
            DragKind::CellDrop { pointer, .. }
            | DragKind::ZoneMove { pointer, .. }
            | DragKind::Resize { pointer, .. } => *pointer,
        };
        if (pos.x - pointer.x).abs() < 4.0 && (pos.y - pointer.y).abs() < 4.0 {
            return;
        }
        match kind {
            DragKind::CellDrop { id, .. } => {
                if let Some(onto) = hit_id(layout, origin, scale, pos) {
                    if id != onto {
                        self.drop_onto(&id, &onto);
                    }
                }
            }
            DragKind::ZoneMove { id, ghost, .. } => {
                self.mutate(|page| doc::resize_zone(page, &id, ghost.x, ghost.y, ghost.w, ghost.h));
                self.sel = Selection::Zone(id);
                self.status = "Moved".to_string();
            }
            DragKind::Resize {
                id,
                zone: true,
                ghost,
                ..
            } => {
                self.mutate(|page| doc::resize_zone(page, &id, ghost.x, ghost.y, ghost.w, ghost.h));
                self.sel = Selection::Zone(id);
                self.status = "Resized".to_string();
            }
            DragKind::Resize {
                id,
                zone: false,
                mask,
                ..
            } => {
                let hit = self
                    .check
                    .document
                    .as_ref()
                    .and_then(|page| cell_at(page, layout, origin, scale, pos));
                let cell = self
                    .check
                    .document
                    .as_ref()
                    .and_then(|page| page.find_cell(&id))
                    .map(|cell| (cell.row, cell.col, cell.row_span, cell.col_span));
                if let (Some((_, row, col)), Some((r, c, rs, cs))) = (hit, cell) {
                    let span = span_from_edges(r, c, rs, cs, row, col, mask);
                    self.mutate(|doc| {
                        doc::resize_cell_span(doc, &id, span.0, span.1, span.2, span.3);
                    });
                    self.sel = Selection::Cell(id);
                    self.status = "Resized".to_string();
                }
            }
        }
    }

    pub(super) fn apply_click(&mut self, next: Selection, shift: bool) {
        if shift && next.is_leaf() && self.sel.is_leaf() {
            if let Some(id) = next.item_id() {
                if self.sel.item_id() == Some(id) {
                    return;
                }
                if let Some(index) = self.extra.iter().position(|item| item == id) {
                    self.extra.remove(index);
                } else {
                    self.extra.push(id.to_string());
                }
            }
            return;
        }
        self.sel = next;
        self.extra.clear();
    }

    pub(super) fn leaf_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if self.sel.is_leaf() {
            if let Some(id) = self.sel.item_id() {
                ids.push(id.to_string());
            }
        }
        for extra in &self.extra {
            if !ids.iter().any(|id| id == extra) {
                ids.push(extra.clone());
            }
        }
        ids
    }

    pub(super) fn fit_grid(&mut self) {
        let Some(page) = &self.check.document else {
            self.zoom = 1.0;
            return;
        };
        let grid = match &self.sel {
            Selection::Grid(id) => page.find_grid(id),
            _ => page.grids.first(),
        };
        let Some(grid) = grid else {
            self.zoom = 1.0;
            return;
        };
        let width = if grid.size.x.is_set() {
            grid.size.x.value.max(1.0)
        } else {
            800.0
        };
        let height = if grid.size.y.is_set() {
            grid.size.y.value.max(1.0)
        } else {
            280.0
        };
        self.zoom = (PREVIEW_WIDTH / width)
            .min(PREVIEW_HEIGHT / height)
            .clamp(1.0, 4.0) as f32;
    }

    fn tick_test(&mut self, hover: Option<String>, hold_ms: i32) {
        if hover != self.test_hover {
            self.test_hover = hover;
            self.test_started = Some(Instant::now());
            self.test_progress = 0.0;
        }
        if self.test_hover.is_none() {
            return;
        }
        let elapsed = self
            .test_started
            .map(|start| start.elapsed().as_millis() as f32)
            .unwrap_or(0.0);
        self.test_progress = (elapsed / hold_ms.max(1) as f32).fract();
    }
}

fn dwell_ms(page: &PageDocument, id: &str) -> i32 {
    let leaf = page
        .find_leaf(id)
        .and_then(|leaf| leaf.dwell.activation.as_ref())
        .and_then(|steps| steps.first().copied());
    leaf.or_else(|| {
        page.dwell
            .activation
            .as_ref()
            .and_then(|steps| steps.first().copied())
    })
    .filter(|ms| *ms > 0)
    .unwrap_or(800)
}

fn paint_grid(painter: &egui::Painter, viewport: egui::Rect, origin: egui::Pos2, scale: f32) {
    let step = 40.0 * scale;
    if step < 8.0 {
        return;
    }
    let stroke = egui::Stroke::new(
        1.0,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18),
    );
    let mut x = origin.x;
    while x < viewport.right() {
        painter.line_segment(
            [
                egui::pos2(x, viewport.top()),
                egui::pos2(x, viewport.bottom()),
            ],
            stroke,
        );
        x += step;
    }
    let mut y = origin.y;
    while y < viewport.bottom() {
        painter.line_segment(
            [
                egui::pos2(viewport.left(), y),
                egui::pos2(viewport.right(), y),
            ],
            stroke,
        );
        y += step;
    }
}

fn preview_fit(viewport: egui::Rect, screen: BoardScreen, zoom: f32) -> (egui::Pos2, f32) {
    let scale = ((viewport.width() as f64 / screen.width)
        .min(viewport.height() as f64 / screen.height)) as f32
        * zoom.max(0.25);
    let fitted = egui::vec2(screen.width as f32 * scale, screen.height as f32 * scale);
    let origin = egui::pos2(
        viewport.min.x + (viewport.width() - fitted.x) * 0.5,
        viewport.min.y + (viewport.height() - fitted.y) * 0.5,
    );
    (origin, scale)
}

fn map_rect(origin: egui::Pos2, scale: f32, rect: BoardRect) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(
            origin.x + rect.x as f32 * scale,
            origin.y + rect.y as f32 * scale,
        ),
        egui::vec2(rect.w as f32 * scale, rect.h as f32 * scale),
    )
}

fn unmap(origin: egui::Pos2, scale: f32, pos: egui::Pos2) -> (f64, f64) {
    let scale = scale.max(0.001) as f64;
    (
        (pos.x as f64 - origin.x as f64) / scale,
        (pos.y as f64 - origin.y as f64) / scale,
    )
}

fn color32(color: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

fn hit_id(layout: &BoardLayout, origin: egui::Pos2, scale: f32, pos: egui::Pos2) -> Option<String> {
    layout
        .targets
        .iter()
        .rev()
        .find(|target| map_rect(origin, scale, target.rect).contains(pos))
        .map(|target| target.id.clone())
}

fn select_at(
    page: &PageDocument,
    layout: &BoardLayout,
    origin: egui::Pos2,
    scale: f32,
    pos: egui::Pos2,
) -> Selection {
    let Some(id) = hit_id(layout, origin, scale, pos) else {
        if let Some((grid_id, _, _)) = cell_at(page, layout, origin, scale, pos) {
            return Selection::Grid(grid_id);
        }
        return Selection::Page;
    };
    if page.find_cell(&id).is_some() {
        Selection::Cell(id)
    } else if page.find_zone(&id).is_some() {
        Selection::Zone(id)
    } else if page.find_grid(&id).is_some() {
        Selection::Grid(id)
    } else if let Some((grid_id, _, _)) = cell_at(page, layout, origin, scale, pos) {
        Selection::Grid(grid_id)
    } else {
        Selection::Page
    }
}

fn cell_at(
    page: &PageDocument,
    layout: &BoardLayout,
    origin: egui::Pos2,
    scale: f32,
    pos: egui::Pos2,
) -> Option<(String, i32, i32)> {
    for surface in layout.surfaces.iter().rev() {
        if surface.grid_id.is_empty() {
            continue;
        }
        let rect = map_rect(origin, scale, surface.rect);
        if !rect.contains(pos) {
            continue;
        }
        let grid = page.find_grid(&surface.grid_id)?;
        let cols = grid.columns.max(1) as f32;
        let rows = grid.rows.max(1) as f32;
        let col = ((pos.x - rect.min.x) / rect.width() * cols).floor() as i32;
        let row = ((pos.y - rect.min.y) / rect.height() * rows).floor() as i32;
        return Some((
            grid.id.clone(),
            row.clamp(0, grid.rows.max(1) - 1),
            col.clamp(0, grid.columns.max(1) - 1),
        ));
    }
    None
}

fn edge_mask(rect: egui::Rect, pos: egui::Pos2) -> u8 {
    let mut mask = 0;
    if (pos.x - rect.left()).abs() <= HANDLE {
        mask |= EDGE_LEFT;
    }
    if (pos.x - rect.right()).abs() <= HANDLE {
        mask |= EDGE_RIGHT;
    }
    if (pos.y - rect.top()).abs() <= HANDLE {
        mask |= EDGE_TOP;
    }
    if (pos.y - rect.bottom()).abs() <= HANDLE {
        mask |= EDGE_BOTTOM;
    }
    mask
}

fn apply_edges(mut rect: BoardRect, mask: u8, dx: f64, dy: f64) -> BoardRect {
    if mask & EDGE_LEFT != 0 {
        rect.x += dx;
        rect.w -= dx;
    }
    if mask & EDGE_RIGHT != 0 {
        rect.w += dx;
    }
    if mask & EDGE_TOP != 0 {
        rect.y += dy;
        rect.h -= dy;
    }
    if mask & EDGE_BOTTOM != 0 {
        rect.h += dy;
    }
    if rect.w < 16.0 {
        if mask & EDGE_LEFT != 0 {
            rect.x = rect.x + rect.w - 16.0;
        }
        rect.w = 16.0;
    }
    if rect.h < 16.0 {
        if mask & EDGE_TOP != 0 {
            rect.y = rect.y + rect.h - 16.0;
        }
        rect.h = 16.0;
    }
    rect
}

fn span_from_edges(
    row: i32,
    col: i32,
    row_span: i32,
    col_span: i32,
    hit_row: i32,
    hit_col: i32,
    mask: u8,
) -> (i32, i32, i32, i32) {
    let mut r0 = row;
    let mut c0 = col;
    let mut r1 = row + row_span.max(1) - 1;
    let mut c1 = col + col_span.max(1) - 1;
    if mask & EDGE_RIGHT != 0 {
        c1 = hit_col.max(c0);
    }
    if mask & EDGE_LEFT != 0 {
        c0 = hit_col.min(c1);
    }
    if mask & EDGE_BOTTOM != 0 {
        r1 = hit_row.max(r0);
    }
    if mask & EDGE_TOP != 0 {
        r0 = hit_row.min(r1);
    }
    (
        r0.max(0),
        c0.max(0),
        (r1 - r0 + 1).max(1),
        (c1 - c0 + 1).max(1),
    )
}

struct Stops {
    xs: Vec<f64>,
    ys: Vec<f64>,
}

fn stops(layout: &BoardLayout, skip: &str) -> Stops {
    let mut xs = vec![0.0, PREVIEW_WIDTH / 2.0, PREVIEW_WIDTH];
    let mut ys = vec![0.0, PREVIEW_HEIGHT / 2.0, PREVIEW_HEIGHT];
    for surface in &layout.surfaces {
        add_rect_stops(&mut xs, &mut ys, surface.rect, true);
    }
    for target in &layout.targets {
        if target.id == skip {
            continue;
        }
        add_rect_stops(&mut xs, &mut ys, target.rect, true);
    }
    Stops { xs, ys }
}

fn add_rect_stops(xs: &mut Vec<f64>, ys: &mut Vec<f64>, rect: BoardRect, centers: bool) {
    xs.push(rect.x);
    xs.push(rect.x + rect.w);
    ys.push(rect.y);
    ys.push(rect.y + rect.h);
    if centers {
        xs.push(rect.x + rect.w / 2.0);
        ys.push(rect.y + rect.h / 2.0);
    }
}

fn snap_thresh(scale: f32) -> f64 {
    (8.0 / scale.max(0.05) as f64).clamp(4.0, 24.0)
}

fn snap_value(v: f64, stops: &[f64], thresh: f64) -> Option<f64> {
    let mut best = None;
    let mut best_d = thresh;
    for stop in stops {
        let d = (v - stop).abs();
        if d < best_d {
            best_d = d;
            best = Some(*stop);
        }
    }
    best
}

fn nearest_edge(edges: [f64; 3], stops: &[f64], thresh: f64) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for edge in edges {
        if let Some(stop) = snap_value(edge, stops, thresh) {
            let d = stop - edge;
            if d.abs() < thresh && best.is_none_or(|(adj, _)| d.abs() < adj.abs() || adj == 0.0) {
                best = Some((d, stop));
            }
        }
    }
    best
}

fn snap_move(rect: BoardRect, stops: &Stops, scale: f32) -> (BoardRect, Vec<Guide>) {
    let thresh = snap_thresh(scale);
    let mut guides = Vec::new();
    let mut out = rect;
    if let Some((adj, stop)) = nearest_edge(
        [rect.x, rect.x + rect.w / 2.0, rect.x + rect.w],
        &stops.xs,
        thresh,
    ) {
        out.x += adj;
        guides.push(Guide::X(stop));
    }
    if let Some((adj, stop)) = nearest_edge(
        [rect.y, rect.y + rect.h / 2.0, rect.y + rect.h],
        &stops.ys,
        thresh,
    ) {
        out.y += adj;
        guides.push(Guide::Y(stop));
    }
    (out, guides)
}

fn snap_rect(rect: BoardRect, mask: u8, stops: &Stops, scale: f32) -> (BoardRect, Vec<Guide>) {
    let thresh = snap_thresh(scale);
    let mut out = rect;
    let mut guides = Vec::new();
    let mut snap_edge = |v: f64, stops: &[f64], vertical: bool| {
        if let Some(stop) = snap_value(v, stops, thresh) {
            guides.push(if vertical {
                Guide::X(stop)
            } else {
                Guide::Y(stop)
            });
            stop
        } else {
            v
        }
    };
    if mask & EDGE_LEFT != 0 {
        let right = out.x + out.w;
        out.x = snap_edge(out.x, &stops.xs, true);
        out.w = (right - out.x).max(16.0);
    }
    if mask & EDGE_RIGHT != 0 {
        let right = snap_edge(out.x + out.w, &stops.xs, true);
        out.w = (right - out.x).max(16.0);
    }
    if mask & EDGE_TOP != 0 {
        let bottom = out.y + out.h;
        out.y = snap_edge(out.y, &stops.ys, false);
        out.h = (bottom - out.y).max(16.0);
    }
    if mask & EDGE_BOTTOM != 0 {
        let bottom = snap_edge(out.y + out.h, &stops.ys, false);
        out.h = (bottom - out.y).max(16.0);
    }
    (out, guides)
}

#[cfg(test)]
mod tests {
    use super::super::doc::{self, Selection};
    use super::{snap_move, PageEditor, Stops};
    use gazer_core::page::{layout_scene, BoardRect, BoardScreen};

    #[test]
    fn shift_click_adds_and_removes_extra_ids() {
        let mut editor = PageEditor::open();
        editor.sel = Selection::Cell("hello".to_string());
        editor.apply_click(Selection::Cell("done".to_string()), true);
        assert_eq!(editor.extra, vec!["done".to_string()]);
        editor.apply_click(Selection::Cell("done".to_string()), true);
        assert!(editor.extra.is_empty());
    }

    #[test]
    fn snap_move_aligns_to_a_neighbor_edge() {
        let rect = BoardRect {
            x: 102.0,
            y: 10.0,
            w: 50.0,
            h: 20.0,
        };
        let stops = Stops {
            xs: vec![0.0, 100.0, 200.0],
            ys: vec![0.0, 10.0],
        };
        let (snapped, guides) = snap_move(rect, &stops, 1.0);
        assert_eq!(snapped.x, 100.0);
        assert!(guides
            .iter()
            .any(|guide| matches!(guide, super::Guide::X(pos) if *pos == 100.0)));
    }

    #[test]
    fn zone_move_commits_when_released_over_the_original_rect() {
        let mut editor = PageEditor::open();
        editor.load_text(super::super::STARTER_XML.to_string(), String::new());
        let mut zone_id = String::new();
        editor.mutate(|doc| {
            if let Selection::Zone(id) = doc::add_zone_at(doc, 200.0, 200.0) {
                zone_id = id;
            }
        });
        let page = editor.check.document.as_ref().unwrap().clone();
        let screen = BoardScreen::new(1920.0, 1080.0);
        let layout = layout_scene(&page, screen, &[1], &|_| false, false);
        let target = layout
            .targets
            .iter()
            .find(|target| target.id == zone_id)
            .expect("zone target");
        let origin = eframe::egui::pos2(0.0, 0.0);
        let scale = 1.0;
        let start = eframe::egui::pos2(target.rect.x as f32 + 20.0, target.rect.y as f32 + 20.0);
        let end = eframe::egui::pos2(start.x + 40.0, start.y + 10.0);
        editor.begin_drag(&layout, origin, scale, start);
        editor.drag_to(&layout, scale, end);
        editor.end_drag(&layout, origin, scale, end);
        let zone = editor
            .check
            .document
            .as_ref()
            .unwrap()
            .find_zone(&zone_id)
            .unwrap();
        assert!((zone.offset.x.value - 240.0).abs() < 1.0);
        assert!((zone.offset.y.value - 210.0).abs() < 1.0);
    }
}
