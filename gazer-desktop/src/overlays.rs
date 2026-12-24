//! Paint assist pies, reticle, magnifier lens, and status overlays.
//!
//! Colors come from `Theme`. Geometry comes from `gazer_core::assist`.

use eframe::egui;
use gazer_core::assist::{
    point_on_ray, splash_nav_rect, AssistRect, ComboMouse, ComboSlice, DragChoice, LeftDrag,
    LookToDest, LookToMaps, LookToScroll, MagPickPhase, PieBand, PieLayout, RescueState, SplashNav,
    SplashPhase, SplashState, TrackingLossState, SPLASH_CHIP_RADIUS, SPLASH_GAZE_RADIUS,
    SPLASH_MINI_TOP_PAD, SPLASH_STEP_COUNT, SPLASH_WANTED_SCALE,
};

use crate::assist::{self, AssistRuntime, SplashBitmap};
use crate::icons::Icons;
use crate::session::Session;
use crate::theme::{progress_on_fill, Rgba, Theme};
use gazer_core::page::{
    progress_fill_slice, radial_ring_geom, BoardEffect, BoardRect, BoardTarget, ProgressStyle,
};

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
    runtime: &mut AssistRuntime,
    theme: &Theme,
    icons: &mut Icons,
    show_magnifier: bool,
    painted: &mut Vec<egui::Rect>,
    now_ms: i64,
    aim: Option<(f64, f64)>,
    dwell_progress: f64,
    pick: PickPaint,
    targets: &[BoardTarget],
    pause_gaps: &[egui::Rect],
) {
    if runtime.splash.active() {
        paint_splash(
            ui, painter, viewport, runtime, theme, icons, painted, now_ms, targets,
        );
    }
    if runtime.suspend.suspended() && !runtime.splash.active() {
        paint_dwell_suspend(painter, viewport, pause_gaps, painted);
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

fn ensure_splash_texture(
    ctx: &egui::Context,
    slot: &mut Option<egui::TextureHandle>,
    bitmap: Option<&SplashBitmap>,
    name: &str,
) {
    if slot.is_some() {
        return;
    }
    let Some(bitmap) = bitmap else {
        return;
    };
    if bitmap.width == 0
        || bitmap.height == 0
        || bitmap.rgba.len() < (bitmap.width * bitmap.height * 4) as usize
    {
        return;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [bitmap.width as usize, bitmap.height as usize],
        &bitmap.rgba,
    );
    *slot = Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR));
}

fn splash_screen(viewport: egui::Rect) -> AssistRect {
    AssistRect::new(
        0.0,
        0.0,
        f64::from(viewport.width()),
        f64::from(viewport.height()),
    )
}

fn target_named<'a>(targets: &'a [BoardTarget], id: &str) -> Option<&'a BoardTarget> {
    targets.iter().find(|target| target.id == id)
}

fn menu_target(targets: &[BoardTarget]) -> Option<&BoardTarget> {
    target_named(targets, "show").or_else(|| target_named(targets, "hide"))
}

fn ease_in_out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn splash_fitted_scale(screen: AssistRect, dwell: Option<BoardRect>) -> f64 {
    if screen.h < 80.0 {
        return SPLASH_WANTED_SCALE;
    }
    let extra = dwell
        .map(|rect| (rect.y + rect.h * 0.5 + 48.0 - screen.bottom()).max(0.0))
        .unwrap_or(0.0);
    let avail = screen.h - SPLASH_MINI_TOP_PAD - 16.0;
    let s_max = avail / (screen.h + extra).max(1.0);
    SPLASH_WANTED_SCALE.min(s_max).clamp(0.78, 0.90)
}

fn splash_view_scale(splash: &SplashState, screen: AssistRect, dwell: Option<BoardRect>) -> f64 {
    let spec = splash.spec();
    let fitted = splash_fitted_scale(screen, dwell);
    let from = if spec.scale_from_one { 1.0 } else { fitted };
    let to = if spec.scale_to_one { 1.0 } else { fitted };
    from + (to - from) * ease_in_out_cubic(splash.phase_t())
}

fn splash_mini_top_pad(splash: &SplashState) -> f64 {
    let spec = splash.spec();
    let from = if spec.scale_from_one {
        0.0
    } else {
        SPLASH_MINI_TOP_PAD
    };
    let to = if spec.scale_to_one {
        0.0
    } else {
        SPLASH_MINI_TOP_PAD
    };
    from + (to - from) * ease_in_out_cubic(splash.phase_t())
}

fn splash_mini_screen(
    splash: &SplashState,
    viewport: egui::Rect,
    dwell: Option<BoardRect>,
) -> egui::Rect {
    let screen = splash_screen(viewport);
    let scale = splash_view_scale(splash, screen, dwell);
    let w = viewport.width() * scale as f32;
    let h = viewport.height() * scale as f32;
    let left = viewport.center().x - w * 0.5;
    let top = viewport.top() + splash_mini_top_pad(splash) as f32;
    egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(w, h))
}

fn map_board_to_mini(rect: BoardRect, mini: egui::Rect, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(
            mini.left() + rect.x as f32 * scale,
            mini.top() + rect.y as f32 * scale,
        ),
        egui::vec2(rect.w as f32 * scale, rect.h as f32 * scale),
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_splash(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &mut AssistRuntime,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
    now_ms: i64,
    targets: &[BoardTarget],
) {
    let splash = runtime.splash.clone();
    let fade = (splash.fade_alpha() * 255.0).round().clamp(0.0, 255.0) as u8;
    if fade == 0 {
        return;
    }
    ensure_splash_texture(
        ui.ctx(),
        &mut runtime.splash_frost_tex,
        runtime.splash_frost.as_ref(),
        "splash-frost",
    );
    ensure_splash_texture(
        ui.ctx(),
        &mut runtime.splash_grab_tex,
        runtime.splash_grab.as_ref(),
        "splash-grab",
    );
    let frost = runtime.splash_frost_tex.clone();
    let grab = runtime.splash_grab_tex.clone();
    let captured = frost.is_some();
    if captured {
        if let Some(tex) = &frost {
            painter.image(
                tex.id(),
                viewport,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, fade),
            );
        }
        let spec = splash.spec();
        let tint_a = ((if spec.mini { 200.0 } else { 150.0 }) * splash.fade_alpha())
            .round()
            .clamp(0.0, 255.0) as u8;
        painter.rect_filled(viewport, 0.0, with_alpha(theme.bg_main, tint_a));
        painted.push(viewport);
    }

    let screen = splash_screen(viewport);
    let menu = menu_target(targets);
    let dwell = menu.map(|target| target.dwell);
    let scale = splash_view_scale(&splash, screen, dwell) as f32;
    let mini = splash_mini_screen(&splash, viewport, dwell);
    if scale < 0.995 {
        paint_mini_screen(
            painter,
            mini,
            grab.as_ref().or(frost.as_ref()),
            theme,
            fade,
            targets,
            scale,
        );
        painted.push(mini.expand(8.0));
        if splash.spec().suspend == 1 {
            paint_splash_suspend(painter, mini, targets, scale, fade);
        }
    }

    if splash.spec().welcome {
        let opacity = (if splash.phase() == SplashPhase::Welcome {
            splash.enter_fade()
        } else {
            1.0 - splash.phase_t()
        } * splash.fade_alpha()) as f32;
        paint_splash_welcome(painter, viewport, theme, opacity);
    }

    let spec = splash.spec();
    if !spec.title.is_empty() {
        let cluster = splash_nav_rect(screen, SplashNav::Prev);
        painter.text(
            egui::pos2(
                viewport.center().x,
                viewport.min.y + cluster.y as f32 - 22.0,
            ),
            egui::Align2::CENTER_CENTER,
            format!("{}  ·  {} / {}", spec.title, spec.step, SPLASH_STEP_COUNT),
            egui::FontId::proportional(16.0),
            with_alpha(theme.text_secondary, fade),
        );
    }

    if spec.gaze_cue {
        let pulse = 0.55 + 0.45 * (0.5 + 0.5 * ((now_ms as f32) / 280.0).sin());
        if let Some(target) = menu {
            let zone = map_board_to_mini(target.dwell, mini, scale.max(0.01));
            if zone.width() >= 8.0 {
                painter.rect_filled(
                    zone,
                    14.0,
                    egui::Color32::from_rgba_unmultiplied(
                        theme.accent.r,
                        theme.accent.g,
                        theme.accent.b,
                        (((70.0 + 40.0 * pulse) as f64) * splash.fade_alpha()) as u8,
                    ),
                );
                painted.push(zone);
            }
        }
    }

    paint_splash_nav(ui, painter, viewport, &splash, theme, icons, painted, fade);
}

#[allow(clippy::too_many_arguments)]
fn paint_mini_screen(
    painter: &egui::Painter,
    mini: egui::Rect,
    image: Option<&egui::TextureHandle>,
    theme: &Theme,
    fade: u8,
    targets: &[BoardTarget],
    scale: f32,
) {
    if mini.width() < 8.0 || mini.height() < 8.0 {
        return;
    }
    painter.rect_filled(
        mini.translate(egui::vec2(10.0, 14.0)),
        10.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, (110.0 * f32::from(fade) / 255.0) as u8),
    );
    let bezel = mini.expand(6.0);
    painter.rect_filled(bezel, 12.0, with_alpha(theme.bg_main, fade));
    painter.rect_stroke(
        bezel,
        12.0,
        egui::Stroke::new(
            2.0,
            egui::Color32::from_rgba_unmultiplied(
                theme.accent.r,
                theme.accent.g,
                theme.accent.b,
                (160.0 * f32::from(fade) / 255.0) as u8,
            ),
        ),
        egui::StrokeKind::Outside,
    );
    if let Some(tex) = image {
        painter.image(
            tex.id(),
            mini,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, fade),
        );
    } else {
        painter.rect_filled(mini, 6.0, with_alpha(theme.bg_main, fade.min(220)));
        for target in targets {
            if target.rect.w < 8.0 || target.rect.h < 8.0 {
                continue;
            }
            let chip = map_board_to_mini(target.rect, mini, scale);
            painter.rect_filled(
                chip,
                8.0,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, fade.min(160)),
            );
        }
    }
}

fn paint_splash_suspend(
    painter: &egui::Painter,
    mini: egui::Rect,
    targets: &[BoardTarget],
    scale: f32,
    fade: u8,
) {
    let outer = mini.expand(6.0);
    let amber =
        egui::Color32::from_rgba_unmultiplied(255, 170, 60, (90.0 * f32::from(fade) / 255.0) as u8);
    painter.rect_filled(
        egui::Rect::from_min_max(outer.left_top(), egui::pos2(outer.right(), mini.top())),
        0.0,
        amber,
    );
    painter.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(outer.left(), mini.bottom()),
            outer.right_bottom(),
        ),
        0.0,
        amber,
    );
    painter.rect_filled(
        egui::Rect::from_min_max(outer.left_top(), egui::pos2(mini.left(), outer.bottom())),
        0.0,
        amber,
    );
    painter.rect_filled(
        egui::Rect::from_min_max(egui::pos2(mini.right(), outer.top()), outer.right_bottom()),
        0.0,
        amber,
    );
    if let Some(sleep) = target_named(targets, "sleep") {
        let chip = map_board_to_mini(sleep.rect, mini, scale).expand2(egui::vec2(14.0, 12.0));
        painter.rect_filled(chip, 0.0, egui::Color32::TRANSPARENT);
    }
}

fn paint_splash_welcome(
    painter: &egui::Painter,
    viewport: egui::Rect,
    theme: &Theme,
    opacity: f32,
) {
    if opacity <= 0.02 {
        return;
    }
    let alpha = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
    painter.text(
        viewport.center() - egui::vec2(0.0, 168.0),
        egui::Align2::CENTER_CENTER,
        "Welcome to Gazer",
        egui::FontId::proportional(32.0),
        with_alpha(theme.text, alpha),
    );
    painter.text(
        viewport.center() - egui::vec2(0.0, 128.0),
        egui::Align2::CENTER_CENTER,
        "Look at Next to continue. Dock chips wake when you look just below the screen.",
        egui::FontId::proportional(16.0),
        with_alpha(theme.text_secondary, alpha),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_splash_nav(
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    splash: &SplashState,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
    fade: u8,
) {
    let screen = splash_screen(viewport);
    let chips = [
        (
            SplashNav::Prev,
            "ArrowLeft",
            "Previous",
            splash.prev_enabled(),
        ),
        (
            SplashNav::Next,
            "ArrowRight",
            if splash.phase() == SplashPhase::Callouts {
                "Done"
            } else {
                "Next"
            },
            splash.next_enabled(),
        ),
        (SplashNav::Skip, "close", "Skip", true),
    ];
    for (nav, icon, label, enabled) in chips {
        let local = splash_nav_rect(screen, nav);
        let rect = egui::Rect::from_min_size(
            viewport.min + egui::vec2(local.x as f32, local.y as f32),
            egui::vec2(local.w as f32, local.h as f32),
        );
        let alpha = if enabled {
            fade
        } else {
            (f32::from(fade) * 0.42) as u8
        };
        painter.rect_filled(
            rect,
            SPLASH_CHIP_RADIUS as f32,
            with_alpha(theme.bg_main, alpha.min(242)),
        );
        painter.rect_stroke(
            rect,
            SPLASH_CHIP_RADIUS as f32,
            egui::Stroke::new(1.5, with_alpha(theme.border, alpha)),
            egui::StrokeKind::Inside,
        );
        if splash.nav_hit() == nav && splash.nav_progress() > 0.02 {
            let fill_h = rect.height() * splash.nav_progress() as f32;
            let fill = egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - fill_h),
                rect.right_bottom(),
            );
            painter.with_clip_rect(fill).rect_filled(
                rect,
                SPLASH_CHIP_RADIUS as f32,
                with_alpha(theme.progress, alpha.min(180)),
            );
        }
        let icon_rect = egui::Rect::from_center_size(
            rect.center() - egui::vec2(0.0, 12.0),
            egui::vec2(36.0, 36.0),
        );
        let _ = icons.paint(
            ui.ctx(),
            painter,
            icon,
            icon_rect,
            theme.text.with_alpha(alpha),
        );
        painter.text(
            rect.center() + egui::vec2(0.0, 28.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(14.0),
            with_alpha(theme.text, alpha),
        );
        painted.push(rect);
    }
    let _ = SPLASH_GAZE_RADIUS;
}

/// Border strips for the pause overlay, with Qt-style resume gaps punched out.
pub(crate) fn dwell_suspend_strips(
    viewport: egui::Rect,
    border: f32,
    gaps: &[egui::Rect],
) -> Vec<egui::Rect> {
    let strips = [
        egui::Rect::from_min_size(viewport.min, egui::vec2(viewport.width(), border)),
        egui::Rect::from_min_size(
            egui::pos2(viewport.min.x, viewport.max.y - border),
            egui::vec2(viewport.width(), border),
        ),
        egui::Rect::from_min_size(viewport.min, egui::vec2(border, viewport.height())),
        egui::Rect::from_min_size(
            egui::pos2(viewport.max.x - border, viewport.min.y),
            egui::vec2(border, viewport.height()),
        ),
    ];
    let mut pieces = Vec::new();
    for strip in strips {
        pieces.extend(subtract_gaps(strip, gaps));
    }
    pieces
}

fn subtract_gaps(strip: egui::Rect, gaps: &[egui::Rect]) -> Vec<egui::Rect> {
    let mut pieces = vec![strip];
    for gap in gaps {
        let cut = gap.expand(12.0);
        let mut next = Vec::new();
        for piece in pieces {
            next.extend(subtract_rect(piece, cut));
        }
        pieces = next;
    }
    pieces
        .into_iter()
        .filter(|rect| rect.width() > 0.5 && rect.height() > 0.5)
        .collect()
}

fn subtract_rect(piece: egui::Rect, cut: egui::Rect) -> Vec<egui::Rect> {
    let hit = piece.intersect(cut);
    if hit.width() <= 0.0 || hit.height() <= 0.0 {
        return vec![piece];
    }
    let mut out = Vec::new();
    if hit.top() > piece.top() {
        out.push(egui::Rect::from_min_max(
            piece.left_top(),
            egui::pos2(piece.right(), hit.top()),
        ));
    }
    if hit.bottom() < piece.bottom() {
        out.push(egui::Rect::from_min_max(
            egui::pos2(piece.left(), hit.bottom()),
            piece.right_bottom(),
        ));
    }
    if hit.left() > piece.left() {
        out.push(egui::Rect::from_min_max(
            egui::pos2(piece.left(), hit.top()),
            egui::pos2(hit.left(), hit.bottom()),
        ));
    }
    if hit.right() < piece.right() {
        out.push(egui::Rect::from_min_max(
            egui::pos2(hit.right(), hit.top()),
            egui::pos2(piece.right(), hit.bottom()),
        ));
    }
    out
}

pub(crate) fn unpause_gap_rects(viewport: egui::Rect, targets: &[BoardTarget]) -> Vec<egui::Rect> {
    let mut gaps = Vec::new();
    for target in targets {
        if !target.interactive || !is_unpause_target(target) {
            continue;
        }
        let visual = egui::Rect::from_min_size(
            viewport.min + egui::vec2(target.rect.x as f32, target.rect.y as f32),
            egui::vec2(target.rect.w as f32, target.rect.h as f32),
        );
        let dwell = egui::Rect::from_min_size(
            viewport.min + egui::vec2(target.dwell.x as f32, target.dwell.y as f32),
            egui::vec2(target.dwell.w as f32, target.dwell.h as f32),
        );
        let united = visual.union(dwell).expand(16.0).intersect(viewport);
        if united.width() > 0.0 && united.height() > 0.0 {
            gaps.push(united);
        }
    }
    gaps
}

fn is_unpause_target(target: &BoardTarget) -> bool {
    target.effects.iter().any(|effect| match effect {
        BoardEffect::ToggleAssist(name) => name == "dwellSuspend",
        BoardEffect::Inject(name) => {
            name == "toggleDwellSuspend" || name == "resumeDwell" || name == "suspendDwell"
        }
        _ => false,
    })
}

fn paint_dwell_suspend(
    painter: &egui::Painter,
    viewport: egui::Rect,
    gaps: &[egui::Rect],
    painted: &mut Vec<egui::Rect>,
) {
    let border = 6.0;
    let amber = egui::Color32::from_rgba_unmultiplied(255, 170, 60, 55);
    for strip in dwell_suspend_strips(viewport, border, gaps) {
        painter.rect_filled(strip, 0.0, amber);
        painted.push(strip);
    }
    let hint = egui::Rect::from_center_size(
        egui::pos2(viewport.center().x, viewport.min.y + border + 16.0),
        egui::vec2(420.0, 24.0),
    );
    painter.text(
        hint.center(),
        egui::Align2::CENTER_CENTER,
        "Dwell paused — look at the break to resume",
        egui::FontId::proportional(13.0),
        egui::Color32::from_rgba_unmultiplied(255, 200, 120, 120),
    );
    painted.push(hint);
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

#[cfg(test)]
mod tests {
    use super::{dwell_suspend_strips, unpause_gap_rects};
    use eframe::egui;
    use gazer_core::assist::{splash_hit_nav, splash_nav_rect, AssistRect, SplashNav, SplashState};
    use gazer_core::page::{layout_scene, load_page_file, BoardScreen};

    #[test]
    fn splash_nav_chips_hit_previous_next_and_skip() {
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        let next = splash_nav_rect(screen, SplashNav::Next);
        assert_eq!(
            splash_hit_nav(screen, next.x + 10.0, next.y + 10.0),
            SplashNav::Next
        );
        let skip = splash_nav_rect(screen, SplashNav::Skip);
        let mut splash = SplashState::default();
        splash.start();
        splash.on_gaze(
            0,
            true,
            next.x + next.w * 0.5,
            next.y + next.h * 0.5,
            screen,
        );
        let mut now = 0;
        while splash.phase() == gazer_core::assist::SplashPhase::Welcome && now < 900 {
            now += 16;
            splash.on_gaze(
                now,
                true,
                next.x + next.w * 0.5,
                next.y + next.h * 0.5,
                screen,
            );
        }
        assert_eq!(splash.phase(), gazer_core::assist::SplashPhase::Menu);
        assert!(splash.click_nav(skip.x + 8.0, skip.y + 8.0, screen));
        assert_eq!(splash.phase(), gazer_core::assist::SplashPhase::Fade);
    }

    #[test]
    fn pause_border_strips_leave_the_viewport_interior_open() {
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 1080.0));
        let strips = dwell_suspend_strips(viewport, 6.0, &[]);
        assert!(!strips.is_empty());
        for strip in &strips {
            assert!(
                strip.width() <= 6.5 || strip.height() <= 6.5,
                "strip {strip:?} covers more than the border"
            );
            assert!(
                !strip.contains(viewport.center()),
                "pause border must not cover the desktop interior"
            );
        }
        let page = load_page_file(&crate::paths::layout_file("main")).unwrap();
        let layout = layout_scene(
            &page,
            BoardScreen::new(1920.0, 1080.0),
            &page.show_layers,
            &|_| false,
            true,
        );
        let gaps = unpause_gap_rects(viewport, &layout.targets);
        assert!(
            !gaps.is_empty(),
            "resume chips should punch gaps in the pause border"
        );
        let gapped = dwell_suspend_strips(viewport, 6.0, &gaps);
        for gap in &gaps {
            for strip in &gapped {
                let hit = strip.intersect(*gap);
                assert!(
                    hit.width() <= 0.5 || hit.height() <= 0.5,
                    "resume gap {gap:?} still covered by {strip:?}"
                );
            }
        }
    }
}
