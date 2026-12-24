//! Paint assist pies, reticle, magnifier lens, and status overlays.
//!
//! Colors come from `Theme`. Geometry comes from `gazer_core::assist`.

use eframe::egui;
use gazer_core::assist::{
    point_on_ray, ComboMouse, ComboSlice, DragChoice, LeftDrag, LookToDest, LookToMaps,
    LookToScroll, MagPickPhase, PieBand, PieLayout, RescueState, SplashPhase, SplashState,
    TrackingLossState,
};

use crate::assist::{self, AssistRuntime};
use crate::icons::Icons;
use crate::session::Session;
use crate::theme::{progress_on_fill, Rgba, Theme};
use gazer_core::page::{progress_fill_slice, radial_ring_geom, BoardRect, ProgressStyle};

fn color32(color: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

fn with_alpha(color: Rgba, alpha: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, alpha)
}

/// Mouse pick marker, progress, and activation flash.
pub struct PickPaint {
    pub flags: i32,
    pub style: ProgressStyle,
    pub progress_color: Rgba,
    pub fill_color: Rgba,
    pub flash_color: Rgba,
}

impl PickPaint {
    pub fn from_session(session: &Session, theme: &Theme) -> Self {
        let canvas = theme.bg_main;
        let progress_color = theme
            .resolve_token(&session.color_token("progressColor", "#99FF473D"), canvas)
            .unwrap_or(theme.progress);
        let fill_color = theme
            .resolve_token(
                &session.color_token("progressFillColor", "#99FF473D"),
                canvas,
            )
            .unwrap_or(progress_color);
        let flash = theme
            .resolve_token(&session.color_token("flashColor", "#FFFFFF"), canvas)
            .unwrap_or(Rgba::rgb(255, 255, 255));
        let flash_color = if session.flash_custom() {
            flash
        } else {
            let alpha = ((255.0 * session.flash_foreground_opacity() as f32) / 100.0)
                .round()
                .clamp(0.0, 255.0) as u8;
            flash.with_alpha(alpha)
        };
        Self {
            flags: session.mouse_pick_style(),
            style: session.mouse_progress_style(),
            progress_color,
            fill_color,
            flash_color,
        }
    }
}

/// Draw every live assist overlay and record hit rects for the window region.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &AssistRuntime,
    theme: &Theme,
    icons: &mut Icons,
    show_magnifier: bool,
    painted: &mut Vec<egui::Rect>,
    now_ms: i64,
    aim: Option<(f64, f64)>,
    dwell_progress: f64,
    pick: PickPaint,
) {
    if runtime.splash.active() {
        paint_splash(painter, viewport, &runtime.splash, theme, painted);
    }
    if runtime.suspend.suspended() {
        paint_dwell_suspend(painter, viewport, painted);
    }
    if runtime.tracking.banner_visible(now_ms) {
        paint_tracking_loss(painter, viewport, &runtime.tracking, painted);
    }
    if runtime.rescue.mode() != gazer_core::assist::RescueMode::Hidden {
        paint_rescue(painter, viewport, &runtime.rescue, now_ms, theme, painted);
    }
    paint_look_maps(ui, painter, viewport, &runtime.maps, theme, icons, painted);
    if runtime.combo.wheel_visible() {
        paint_combo(ui, painter, viewport, &runtime.combo, theme, icons, painted);
    }
    if runtime.mag.phase == MagPickPhase::MagPoint {
        paint_mag_pick(ui, painter, viewport, runtime, theme, painted);
    }
    paint_mouse_pick(painter, viewport, runtime, aim, now_ms, &pick, painted);
    if runtime.drag.active() {
        paint_left_drag(painter, viewport, &runtime.drag, theme, painted);
    }
    if show_magnifier {
        paint_magnifier(ui, painter, viewport, runtime, theme, painted, aim);
    }
    if runtime.reticle.enabled() {
        if let Some((x, y)) = runtime.reticle.position().or(aim) {
            paint_reticle(
                painter,
                viewport,
                x,
                y,
                runtime.reticle.opacity(),
                dwell_progress,
                theme,
                painted,
            );
        }
    }
}

fn paint_splash(
    painter: &egui::Painter,
    viewport: egui::Rect,
    splash: &SplashState,
    theme: &Theme,
    painted: &mut Vec<egui::Rect>,
) {
    let alpha = (splash.fade_alpha() * splash.enter_fade() * 230.0) as u8;
    painter.rect_filled(viewport, 0.0, with_alpha(theme.bg_main, alpha));
    let title = match splash.phase() {
        SplashPhase::Welcome => "Welcome to Gazer",
        SplashPhase::Menu => "Menu",
        SplashPhase::OpenMenu => "Drawer",
        SplashPhase::Sleep => "Sleep",
        SplashPhase::Suspend => "Dwell paused",
        SplashPhase::Callouts => "Tools",
        SplashPhase::Fade | SplashPhase::Done => "",
    };
    if !title.is_empty() {
        painter.text(
            viewport.center() - egui::vec2(0.0, 24.0),
            egui::Align2::CENTER_CENTER,
            title,
            egui::FontId::proportional(36.0),
            with_alpha(theme.text, alpha.max(180)),
        );
        painter.text(
            viewport.center() + egui::vec2(0.0, 18.0),
            egui::Align2::CENTER_CENTER,
            "Look to dwell. Skip with the corner chip.",
            egui::FontId::proportional(16.0),
            with_alpha(theme.text_secondary, alpha.max(140)),
        );
    }
    painted.push(viewport);
}

fn paint_dwell_suspend(
    painter: &egui::Painter,
    viewport: egui::Rect,
    painted: &mut Vec<egui::Rect>,
) {
    let border = 6.0;
    let amber = egui::Color32::from_rgba_unmultiplied(255, 170, 60, 55);
    painter.rect_filled(
        egui::Rect::from_min_size(viewport.min, egui::vec2(viewport.width(), border)),
        0.0,
        amber,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(viewport.min.x, viewport.max.y - border),
            egui::vec2(viewport.width(), border),
        ),
        0.0,
        amber,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(viewport.min, egui::vec2(border, viewport.height())),
        0.0,
        amber,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(viewport.max.x - border, viewport.min.y),
            egui::vec2(border, viewport.height()),
        ),
        0.0,
        amber,
    );
    painter.text(
        egui::pos2(viewport.center().x, viewport.min.y + border + 16.0),
        egui::Align2::CENTER_CENTER,
        "Dwell paused — look at the break to resume",
        egui::FontId::proportional(13.0),
        egui::Color32::from_rgba_unmultiplied(255, 200, 120, 120),
    );
    painted.push(viewport);
}

fn paint_tracking_loss(
    painter: &egui::Painter,
    viewport: egui::Rect,
    tracking: &TrackingLossState,
    painted: &mut Vec<egui::Rect>,
) {
    let rect = egui::Rect::from_center_size(
        egui::pos2(viewport.center().x, viewport.max.y - 64.0 - 42.0),
        egui::vec2(460.0, 84.0),
    );
    painter.rect_filled(
        rect,
        16.0,
        egui::Color32::from_rgba_unmultiplied(20, 20, 24, 230),
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        tracking.status_text(),
        egui::FontId::proportional(18.0),
        egui::Color32::WHITE,
    );
    painted.push(rect.expand(16.0));
}

fn paint_rescue(
    painter: &egui::Painter,
    viewport: egui::Rect,
    rescue: &RescueState,
    now_ms: i64,
    theme: &Theme,
    painted: &mut Vec<egui::Rect>,
) {
    let screen = gazer_core::assist::AssistRect::new(
        0.0,
        0.0,
        f64::from(viewport.width()),
        f64::from(viewport.height()),
    );
    let cells = rescue.cell_rects(screen);
    let progress = rescue.progress(now_ms) as f32;
    for (index, cell) in cells.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            viewport.min + egui::vec2(cell.x as f32, cell.y as f32),
            egui::vec2(cell.w as f32, cell.h as f32),
        );
        painter.rect_filled(
            rect,
            16.0,
            egui::Color32::from_rgba_unmultiplied(20, 20, 24, 220),
        );
        if rescue.hover() == Some(index) && progress > 0.0 {
            let mut fill = rect.shrink(8.0);
            fill.max.x = fill.min.x + fill.width() * progress;
            painter.rect_filled(
                fill,
                10.0,
                egui::Color32::from_rgba_unmultiplied(255, 170, 60, 140),
            );
        }
        let label = rescue.labels().get(index).copied().unwrap_or("");
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(20.0),
            color32(theme.text),
        );
        painted.push(rect.expand(12.0));
    }
}

fn paint_look_maps(
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    maps: &LookToMaps,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
) {
    for dest in [
        LookToDest::Scroll,
        LookToDest::Mouse,
        LookToDest::LeftStick,
        LookToDest::RightStick,
    ] {
        let map = maps.map(dest);
        if !map.enabled() || !map.has_origin() {
            continue;
        }
        paint_look_map(ui, painter, viewport, map, theme, icons, painted);
    }
}

fn paint_look_map(
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    map: &LookToScroll,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
) {
    let (ox, oy) = map.origin();
    let origin = viewport.min + egui::vec2(ox as f32, oy as f32);
    if map.pie_open() {
        paint_pie(
            ui.ctx(),
            painter,
            origin,
            map.pie_layout(),
            map.pie_band(),
            map.pie_wedge(),
            map.pie_progress(),
            theme,
            icons,
            |id| {
                let pie = &map.config().pie;
                if id >= 0 && (id as usize) < pie.count {
                    pie.buttons[id as usize].icon(map.config().axis_mode)
                } else {
                    ""
                }
            },
            Some(speed_label(map)),
            false,
            -1,
            (0.0, 0.0),
        );
        painted.push(egui::Rect::from_center_size(
            origin,
            egui::vec2(
                map.pie_layout().pie_outer as f32 * 2.0 + 20.0,
                map.pie_layout().pie_outer as f32 * 2.0 + 20.0,
            ),
        ));
        return;
    }
    let hub = map.config().hub_px.max(8) as f32;
    painter.circle_stroke(origin, hub, egui::Stroke::new(2.4, color32(theme.progress)));
    if map.suspended() {
        painter.circle_filled(origin, hub * 0.45, with_alpha(theme.progress, 90));
    }
    painted.push(egui::Rect::from_center_size(
        origin,
        egui::vec2(hub * 2.0 + 16.0, hub * 2.0 + 16.0),
    ));
    let dead = map.config().deadzone_px as f32;
    painter.circle_stroke(
        origin,
        dead,
        egui::Stroke::new(2.0, with_alpha(theme.progress, 140)),
    );
    painted.push(egui::Rect::from_center_size(
        origin,
        egui::vec2(dead * 2.0 + 16.0, dead * 2.0 + 16.0),
    ));
}

fn speed_label(map: &LookToScroll) -> String {
    format!("{:.3}", map.config().max_speed)
}

fn paint_combo(
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    combo: &ComboMouse,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
) {
    let (ox, oy) = combo.origin();
    let origin = viewport.min + egui::vec2(ox as f32, oy as f32);
    paint_pie(
        ui.ctx(),
        painter,
        origin,
        combo.layout(),
        combo.band(),
        combo.slice() as i32,
        combo.progress(),
        theme,
        icons,
        |id| ComboSlice::from_id(id).map(ComboSlice::icon).unwrap_or(""),
        None,
        combo.drag_held(),
        ComboSlice::Drag as i32,
        combo.nudge_dir(),
    );
    let outer = combo.layout().pie_outer as f32;
    painted.push(egui::Rect::from_center_size(
        origin,
        egui::vec2(outer * 2.0 + 20.0, outer * 2.0 + 20.0),
    ));
}

#[allow(clippy::too_many_arguments)]
fn paint_pie(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    layout: &PieLayout,
    band: PieBand,
    wedge: i32,
    progress: f64,
    theme: &Theme,
    icons: &mut Icons,
    icon_for: impl Fn(i32) -> &'static str,
    hub: Option<String>,
    armed: bool,
    armed_wedge: i32,
    drift: (f64, f64),
) {
    let inner_fill = egui::Color32::from_rgba_unmultiplied(255, 196, 40, 51);
    let outer_fill = egui::Color32::from_rgba_unmultiplied(12, 14, 18, 153);
    for slice in &layout.wedges {
        let hover = band == PieBand::Slice && wedge == slice.id;
        let is_armed = armed && armed_wedge == slice.id;
        let fill = if is_armed {
            with_alpha(theme.accent, 180)
        } else if hover {
            egui::Color32::from_rgba_unmultiplied(12, 14, 18, 173)
        } else {
            outer_fill
        };
        paint_wedge(
            painter,
            origin,
            slice,
            fill,
            color32(theme.accent),
            hover || is_armed,
        );
        if hover && progress > 0.0 {
            paint_progress_arc(
                painter,
                origin,
                slice.outer as f32,
                slice.start_cw,
                slice.span_deg,
                progress as f32,
                color32(theme.progress),
            );
        }
        let mid = slice.start_cw + slice.span_deg * 0.5;
        let mid_r = (slice.inner + slice.outer) * 0.5;
        let (ix, iy) = point_on_ray(f64::from(origin.x), f64::from(origin.y), mid, mid_r);
        let side = ((slice.outer - slice.inner) * 0.78).clamp(28.0, 108.0) as f32;
        let icon =
            egui::Rect::from_center_size(egui::pos2(ix as f32, iy as f32), egui::vec2(side, side));
        let name = icon_for(slice.id);
        if !name.is_empty() {
            icons.paint(ctx, painter, name, icon, Rgba::rgba(255, 255, 255, 235));
        }
    }
    painter.circle_filled(origin, layout.ring_outer as f32, inner_fill);
    painter.circle_filled(origin, layout.deadzone as f32, egui::Color32::TRANSPARENT);
    painter.circle_stroke(
        origin,
        layout.deadzone as f32,
        egui::Stroke::new(2.0, color32(theme.accent)),
    );
    painter.circle_stroke(
        origin,
        layout.ring_outer as f32,
        egui::Stroke::new(2.0, color32(theme.accent)),
    );
    if band == PieBand::Drift {
        paint_progress_arc(
            painter,
            origin,
            layout.ring_outer as f32,
            0.0,
            360.0,
            progress as f32,
            color32(theme.progress),
        );
        let len = (drift.0 * drift.0 + drift.1 * drift.1).sqrt();
        if len > 0.05 {
            let tip = origin
                + egui::vec2(
                    (drift.0 / len * ((layout.deadzone + layout.ring_outer) * 0.5)) as f32,
                    (drift.1 / len * ((layout.deadzone + layout.ring_outer) * 0.5)) as f32,
                );
            painter.line_segment(
                [origin, tip],
                egui::Stroke::new(2.4, color32(theme.progress)),
            );
        }
    }
    if let Some(label) = hub {
        painter.text(
            origin,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional((layout.deadzone as f32 * 0.45).clamp(14.0, 28.0)),
            egui::Color32::WHITE,
        );
    }
}

fn paint_wedge(
    painter: &egui::Painter,
    origin: egui::Pos2,
    wedge: &gazer_core::assist::PieWedge,
    fill: egui::Color32,
    stroke: egui::Color32,
    thick: bool,
) {
    let steps = ((wedge.span_deg / 6.0).ceil() as usize).max(6);
    let mut outer = Vec::with_capacity(steps + 1);
    let mut inner = Vec::with_capacity(steps + 1);
    for index in 0..=steps {
        let deg = wedge.start_cw + wedge.span_deg * (index as f64 / steps as f64);
        let (ox, oy) = point_on_ray(f64::from(origin.x), f64::from(origin.y), deg, wedge.outer);
        let (ix, iy) = point_on_ray(f64::from(origin.x), f64::from(origin.y), deg, wedge.inner);
        outer.push(egui::pos2(ox as f32, oy as f32));
        inner.push(egui::pos2(ix as f32, iy as f32));
    }
    let mut path = outer;
    inner.reverse();
    path.extend(inner);
    painter.add(egui::Shape::convex_polygon(
        path,
        fill,
        egui::Stroke::new(if thick { 3.0 } else { 2.0 }, stroke),
    ));
}

fn paint_progress_arc(
    painter: &egui::Painter,
    origin: egui::Pos2,
    radius: f32,
    start_cw: f64,
    span_deg: f64,
    progress: f32,
    color: egui::Color32,
) {
    let sweep = span_deg * f64::from(progress.clamp(0.0, 1.0));
    let steps = ((sweep / 6.0).ceil() as usize).max(2);
    let mut points = Vec::with_capacity(steps + 1);
    for index in 0..=steps {
        let deg = start_cw + sweep * (index as f64 / steps as f64);
        let (x, y) = point_on_ray(
            f64::from(origin.x),
            f64::from(origin.y),
            deg,
            f64::from(radius),
        );
        points.push(egui::pos2(x as f32, y as f32));
    }
    painter.add(egui::Shape::line(points, egui::Stroke::new(5.0, color)));
}

#[allow(clippy::too_many_arguments)]
fn paint_reticle(
    painter: &egui::Painter,
    viewport: egui::Rect,
    x: f64,
    y: f64,
    opacity: f64,
    dwell: f64,
    theme: &Theme,
    painted: &mut Vec<egui::Rect>,
) {
    let center = viewport.min + egui::vec2(x as f32, y as f32);
    let alpha = (opacity.clamp(0.05, 0.5) * 255.0) as u8;
    painter.circle_filled(center, 18.0, with_alpha(theme.progress, alpha));
    painter.circle_stroke(
        center,
        22.0,
        egui::Stroke::new(2.0, with_alpha(theme.accent, alpha)),
    );
    painter.line_segment(
        [
            center - egui::vec2(10.0, 0.0),
            center + egui::vec2(10.0, 0.0),
        ],
        egui::Stroke::new(1.5, with_alpha(theme.text, alpha)),
    );
    painter.line_segment(
        [
            center - egui::vec2(0.0, 10.0),
            center + egui::vec2(0.0, 10.0),
        ],
        egui::Stroke::new(1.5, with_alpha(theme.text, alpha)),
    );
    if dwell > 0.0 {
        paint_progress_arc(
            painter,
            center,
            26.0,
            0.0,
            360.0,
            dwell as f32,
            color32(theme.progress),
        );
    }
    painted.push(egui::Rect::from_center_size(center, egui::vec2(56.0, 56.0)));
}

fn paint_magnifier(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &AssistRuntime,
    theme: &Theme,
    painted: &mut Vec<egui::Rect>,
    aim: Option<(f64, f64)>,
) {
    let Some((x, y)) = runtime.reticle.position().or(aim) else {
        return;
    };
    let lens = 220.0;
    let zoom = 2.0;
    let source = (lens / zoom) as i32;
    let (px, py) = runtime.view_to_px(x, y);
    let source_px = runtime.view_len_to_px(f64::from(source));
    if let Some(pixels) =
        assist::capture(px - source_px / 2, py - source_px / 2, source_px, source_px)
    {
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [source_px as usize, source_px as usize],
            &pixels,
        );
        let texture = ui
            .ctx()
            .load_texture("gazer-mag", image, egui::TextureOptions::LINEAR);
        let center = viewport.min + egui::vec2(x as f32, y as f32);
        let rect = egui::Rect::from_center_size(center, egui::vec2(lens, lens));
        painter.circle_filled(center, lens * 0.5, egui::Color32::from_rgb(20, 24, 30));
        painter.image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        painter.circle_stroke(
            center,
            lens * 0.5 - 2.0,
            egui::Stroke::new(3.0, color32(theme.accent)),
        );
        painter.line_segment(
            [
                center - egui::vec2(10.0, 0.0),
                center + egui::vec2(10.0, 0.0),
            ],
            egui::Stroke::new(1.5, with_alpha(theme.accent, 180)),
        );
        painter.line_segment(
            [
                center - egui::vec2(0.0, 10.0),
                center + egui::vec2(0.0, 10.0),
            ],
            egui::Stroke::new(1.5, with_alpha(theme.accent, 180)),
        );
        painted.push(rect);
    }
}

fn paint_mag_pick(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &AssistRuntime,
    theme: &Theme,
    painted: &mut Vec<egui::Rect>,
) {
    let mag = &runtime.mag;
    let src = mag.source;
    if src.width < 2 || src.height < 2 {
        return;
    }
    let (left, top) = runtime.view_to_px(f64::from(src.left), f64::from(src.top));
    let width = runtime.view_len_to_px(f64::from(src.width));
    let height = runtime.view_len_to_px(f64::from(src.height));
    if let Some(pixels) = assist::capture(left, top, width, height) {
        let image =
            egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &pixels);
        let texture = ui
            .ctx()
            .load_texture("gazer-mag-pick", image, egui::TextureOptions::LINEAR);
        let dest = mag.display;
        let rect = egui::Rect::from_min_size(
            viewport.min + egui::vec2(dest.left as f32, dest.top as f32),
            egui::vec2(dest.width as f32, dest.height as f32),
        );
        painter.image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(3.0, color32(theme.accent)),
            egui::StrokeKind::Outside,
        );
        painted.push(rect);
    }
}

fn paint_mouse_pick(
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &AssistRuntime,
    aim: Option<(f64, f64)>,
    now_ms: i64,
    pick: &PickPaint,
    painted: &mut Vec<egui::Rect>,
) {
    let flashing = runtime.pick_flashing(now_ms);
    let at = if flashing {
        runtime.pick_flash_at().or(aim)
    } else if runtime.mag.armed() {
        aim
    } else {
        None
    };
    let Some((x, y)) = at else {
        return;
    };
    let center = viewport.min + egui::vec2(x as f32, y as f32);
    let progress = if runtime.mag.armed() {
        runtime.mag.progress()
    } else {
        0.0
    };
    paint_pick_style(painter, center, pick, progress, flashing);
    painted.push(egui::Rect::from_center_size(center, egui::vec2(64.0, 64.0)));
}

fn paint_pick_style(
    painter: &egui::Painter,
    center: egui::Pos2,
    pick: &PickPaint,
    progress: f64,
    flashing: bool,
) {
    if pick.flags & 4 != 0 {
        let stroke_back =
            egui::Stroke::new(3.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 180));
        let stroke_front = egui::Stroke::new(1.6, egui::Color32::WHITE);
        painter.line_segment(
            [
                center - egui::vec2(28.0, 0.0),
                center + egui::vec2(28.0, 0.0),
            ],
            stroke_back,
        );
        painter.line_segment(
            [
                center - egui::vec2(0.0, 28.0),
                center + egui::vec2(0.0, 28.0),
            ],
            stroke_back,
        );
        painter.line_segment(
            [
                center - egui::vec2(28.0, 0.0),
                center + egui::vec2(28.0, 0.0),
            ],
            stroke_front,
        );
        painter.line_segment(
            [
                center - egui::vec2(0.0, 28.0),
                center + egui::vec2(0.0, 28.0),
            ],
            stroke_front,
        );
    }
    if pick.flags & 2 != 0 {
        painter.circle_filled(center, 5.5, color32(pick.progress_color));
        painter.circle_stroke(center, 5.5, egui::Stroke::new(1.2, egui::Color32::BLACK));
    }
    if pick.flags & 1 != 0 {
        let points = vec![
            center,
            center + egui::vec2(0.0, 22.0),
            center + egui::vec2(6.0, 16.0),
            center + egui::vec2(10.0, 26.0),
            center + egui::vec2(14.0, 24.0),
            center + egui::vec2(10.0, 14.0),
            center + egui::vec2(18.0, 14.0),
        ];
        painter.add(egui::Shape::Path(egui::epaint::PathShape {
            points,
            closed: true,
            fill: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 235),
            stroke: egui::Stroke::new(1.4, egui::Color32::BLACK).into(),
        }));
    }
    let box_ = egui::Rect::from_center_size(center, egui::vec2(64.0, 64.0));
    if progress > 0.01 && (pick.style.radial || pick.style.pie || pick.style.fill) {
        paint_pick_progress(painter, box_, progress, pick);
    }
    if flashing {
        painter.circle_filled(center, 32.0, color32(pick.flash_color));
        painter.circle_stroke(
            center,
            32.0,
            egui::Stroke::new(3.5, color32(pick.flash_color)),
        );
    }
}

fn paint_pick_progress(painter: &egui::Painter, rect: egui::Rect, progress: f64, pick: &PickPaint) {
    let canvas = Rgba::rgba(0, 0, 0, 0);
    let fill = Rgba::rgba(20, 20, 24, 180);
    let fg = Rgba::rgb(255, 255, 255);
    let progress_color = progress_on_fill(fill, pick.progress_color, fg, canvas);
    let mut fill_color = progress_on_fill(fill, pick.fill_color, fg, canvas);
    let fill_alpha = (f32::from(fill_color.a) * progress as f32 + 20.0 * progress as f32)
        .round()
        .clamp(0.0, 255.0) as u8;
    fill_color = fill_color.with_alpha(fill_alpha);
    if pick.style.fill {
        let slice = progress_fill_slice(
            BoardRect {
                x: f64::from(rect.left()),
                y: f64::from(rect.top()),
                w: f64::from(rect.width()),
                h: f64::from(rect.height()),
            },
            progress,
            pick.style.fill_dir,
        );
        let fill_rect = egui::Rect::from_min_size(
            egui::pos2(slice.x as f32, slice.y as f32),
            egui::vec2(slice.w as f32, slice.h as f32),
        )
        .intersect(rect);
        if fill_rect.width() > 0.0 && fill_rect.height() > 0.0 {
            painter.with_clip_rect(fill_rect).circle_filled(
                rect.center(),
                32.0,
                color32(fill_color),
            );
        }
    }
    let ring = radial_ring_geom(BoardRect {
        x: f64::from(rect.left()),
        y: f64::from(rect.top()),
        w: f64::from(rect.width()),
        h: f64::from(rect.height()),
    });
    if pick.style.pie {
        let mut points = vec![rect.center()];
        let start = -std::f32::consts::FRAC_PI_2;
        let sweep = -std::f32::consts::TAU * progress as f32;
        for i in 0..=32 {
            let t = i as f32 / 32.0;
            let angle = start + sweep * t;
            points.push(rect.center() + egui::vec2(angle.cos(), angle.sin()) * 32.0);
        }
        painter.add(egui::Shape::convex_polygon(
            points,
            color32(progress_color),
            egui::Stroke::NONE,
        ));
    }
    if pick.style.radial {
        let track_a = ((f32::from(progress_color.a) * 80.0) / 255.0).round() as u8;
        painter.circle_stroke(
            rect.center(),
            ring.arc.w as f32 * 0.5,
            egui::Stroke::new(
                ring.stroke as f32,
                color32(progress_color.with_alpha(track_a)),
            ),
        );
        paint_progress_arc(
            painter,
            rect.center(),
            ring.arc.w as f32 * 0.5,
            0.0,
            360.0,
            progress as f32,
            color32(progress_color),
        );
    }
}

fn paint_left_drag(
    painter: &egui::Painter,
    viewport: egui::Rect,
    drag: &LeftDrag,
    theme: &Theme,
    painted: &mut Vec<egui::Rect>,
) {
    let start = viewport.min + egui::vec2(drag.start_x as f32, drag.start_y as f32);
    let end = viewport.min + egui::vec2(drag.end_x as f32, drag.end_y as f32);
    painter.line_segment([start, end], egui::Stroke::new(2.0, color32(theme.accent)));
    painter.circle_filled(start, 6.0, color32(theme.accent));
    if let Some(fan) = drag.fan {
        for (index, (choice, cx, cy)) in fan.buttons.iter().enumerate() {
            let center = viewport.min + egui::vec2(*cx as f32, *cy as f32);
            let hot = drag.hot == Some(index);
            painter.circle_filled(
                center,
                fan.button_radius as f32,
                if hot {
                    with_alpha(theme.accent, 200)
                } else {
                    egui::Color32::from_rgba_unmultiplied(20, 20, 24, 220)
                },
            );
            let label = match choice {
                DragChoice::Release => "Release",
                DragChoice::Move => "Move",
                DragChoice::Cancel => "Cancel",
            };
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(14.0),
                color32(theme.text),
            );
            painted.push(egui::Rect::from_center_size(
                center,
                egui::vec2(fan.hit_radius as f32 * 2.0, fan.hit_radius as f32 * 2.0),
            ));
        }
    }
}
