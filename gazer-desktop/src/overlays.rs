//! Paint assist pies, reticle, magnifier lens, and status overlays.
//!
//! Colors come from `Theme`. Geometry comes from `gazer_core::assist`.

use eframe::egui;
use gazer_core::assist::{
    look_to_overlay_radius_px, look_to_ring_stroke_px, point_on_ray, splash_nav_rect, AssistRect,
    ComboMouse, ComboSlice, DragChoice, LeftDrag, LeftDragPhase, LookToDest, LookToMaps,
    LookToScroll, MagPickPhase, PieBand, PieLayout, RescueMode, RescueState, SplashNav,
    SplashPhase, SplashState, TrackingLossState, SPLASH_CHIP_RADIUS, SPLASH_GAZE_RADIUS,
    SPLASH_MINI_TOP_PAD, SPLASH_STEP_COUNT, SPLASH_WANTED_SCALE,
};

use crate::assist::{AssistRuntime, SplashBitmap};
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

/// Live magnifier lens size and zoom from settings.
#[derive(Clone, Copy)]
pub struct LensPaint {
    pub size: f32,
    pub zoom: f32,
}

/// ComboMouse / look-to pie fills.
#[derive(Clone, Copy)]
pub struct PieColors {
    pub inner: Rgba,
    pub outer: Rgba,
}

impl PieColors {
    pub fn from_session(session: &Session, theme: &Theme) -> Self {
        let canvas = theme.bg_main;
        Self {
            inner: theme
                .resolve_token(&session.combo_inner_color(), canvas)
                .unwrap_or(Rgba::rgba(51, 170, 255, 102)),
            outer: theme
                .resolve_token(&session.combo_outer_color(), canvas)
                .unwrap_or(Rgba::rgba(255, 170, 51, 102)),
        }
    }
}

/// One assist overlay hole. `visual` pieces live on the overlay HWND.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayMark {
    pub rect: egui::Rect,
    pub visual: bool,
}

fn push_hit(painted: &mut Vec<OverlayMark>, rect: egui::Rect, interactive: bool) {
    if interactive {
        painted.push(OverlayMark {
            rect,
            visual: false,
        });
    }
}

fn push_board(painted: &mut Vec<OverlayMark>, rect: egui::Rect) {
    if rect.width() > 0.5 && rect.height() > 0.5 {
        painted.push(OverlayMark {
            rect,
            visual: false,
        });
    }
}

/// Record assist chrome. The overlay HWND paints these; the host region
/// ignores `visual` marks.
fn push_visual(painted: &mut Vec<OverlayMark>, rect: egui::Rect) {
    if rect.width() > 0.5 && rect.height() > 0.5 {
        painted.push(OverlayMark { rect, visual: true });
    }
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

/// True when the assist HWND must exist. An idle fullscreen DXGI overlay
/// covers the monitor for DWM even with alpha 0, so other apps stop presenting
/// until this window dirties a frame.
#[must_use]
pub fn chrome_visible(
    runtime: &AssistRuntime,
    show_magnifier: bool,
    aim: Option<(f64, f64)>,
    now_ms: i64,
) -> bool {
    if runtime.splash.active()
        || (runtime.suspend.suspended() && !runtime.splash.active())
        || runtime.tracking.banner_visible(now_ms)
        || runtime.rescue.mode() != RescueMode::Hidden
        || runtime.combo.wheel_visible()
        || runtime.mag.phase == MagPickPhase::MagPoint
        || runtime.mag.armed()
        || runtime.drag.active()
        || show_magnifier
        || runtime.look_preview
        || runtime.pick_flashing(now_ms)
    {
        return true;
    }
    if runtime.reticle.enabled() && runtime.reticle.position().or(aim).is_some() {
        return true;
    }
    for dest in [
        LookToDest::Scroll,
        LookToDest::Mouse,
        LookToDest::LeftStick,
        LookToDest::RightStick,
    ] {
        let map = runtime.maps.map(dest);
        if map.enabled() && map.has_origin() {
            return true;
        }
    }
    false
}

const TOOL_FIT_PAD: f32 = 32.0;

/// Overlay HWND in layout (monitor) space. Marks are painter coords of the
/// overlay viewport (`viewport.min` is that origin). Splash and dwell-suspend
/// keep a desktop-sized plane; other chrome shrinks to the union plus pad.
#[must_use]
pub fn tool_bbox_from_marks(
    marks: &[OverlayMark],
    viewport: egui::Rect,
    runtime: &AssistRuntime,
) -> Option<egui::Rect> {
    let (width, height) = crate::overlay::primary_points();
    let monitor = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, height));
    if runtime.splash.active() || runtime.suspend.suspended() {
        return Some(monitor);
    }
    let mut union: Option<egui::Rect> = None;
    let shift = egui::vec2(-viewport.min.x, -viewport.min.y);
    for mark in marks {
        if mark.rect.width() < 0.5 || mark.rect.height() < 0.5 {
            continue;
        }
        let layout = mark.rect.translate(shift);
        union = Some(match union {
            Some(current) => current.union(layout),
            None => layout,
        });
    }
    let fitted = union?.expand(TOOL_FIT_PAD).intersect(monitor);
    (fitted.width() >= 1.0 && fitted.height() >= 1.0).then_some(fitted)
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
    painted: &mut Vec<OverlayMark>,
    now_ms: i64,
    aim: Option<(f64, f64)>,
    dwell_progress: f64,
    pick: PickPaint,
    lens: LensPaint,
    pies: PieColors,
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
    paint_look_maps(
        ui,
        painter,
        viewport,
        &runtime.maps,
        runtime.look_preview,
        runtime.look_preview_dest,
        theme,
        icons,
        painted,
        pies,
    );
    if runtime.combo.wheel_visible() {
        paint_combo(
            ui,
            painter,
            viewport,
            &runtime.combo,
            theme,
            icons,
            painted,
            pies,
        );
    }
    if runtime.mag.phase == MagPickPhase::MagPoint {
        paint_mag_pick(
            ui, painter, viewport, runtime, theme, aim, now_ms, &pick, painted,
        );
    }
    if runtime.mag.phase != MagPickPhase::MagPoint {
        paint_mouse_pick(painter, viewport, runtime, aim, now_ms, &pick, painted);
    }
    if runtime.drag.active() {
        paint_left_drag(ui, painter, viewport, &runtime.drag, theme, icons, painted);
    }
    if show_magnifier {
        paint_magnifier(
            ui, painter, viewport, runtime, theme, aim, lens, painted, now_ms,
        );
    }
    if runtime.reticle.enabled() {
        if let Some((x, y)) = runtime.reticle.position().or(aim) {
            paint_reticle(
                painter,
                viewport,
                x,
                y,
                runtime.reticle.opacity(),
                theme,
                painted,
            );
        }
    }
    let _ = dwell_progress;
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
    painted: &mut Vec<OverlayMark>,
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
        push_board(painted, viewport);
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
        push_board(painted, mini.expand(8.0));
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
                push_board(painted, zone);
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
    painted: &mut Vec<OverlayMark>,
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
        push_board(painted, rect);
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
    painted: &mut Vec<OverlayMark>,
) {
    let border = 6.0;
    let amber = egui::Color32::from_rgba_unmultiplied(255, 170, 60, 55);
    for strip in dwell_suspend_strips(viewport, border, gaps) {
        painter.rect_filled(strip, 0.0, amber);
        push_board(painted, strip);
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
    push_board(painted, hint);
}

fn paint_tracking_loss(
    painter: &egui::Painter,
    viewport: egui::Rect,
    tracking: &TrackingLossState,
    painted: &mut Vec<OverlayMark>,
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
    push_board(painted, rect.expand(16.0));
}

fn paint_rescue(
    painter: &egui::Painter,
    viewport: egui::Rect,
    rescue: &RescueState,
    now_ms: i64,
    theme: &Theme,
    painted: &mut Vec<OverlayMark>,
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
        push_board(painted, rect.expand(12.0));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_look_maps(
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    maps: &LookToMaps,
    preview: bool,
    preview_dest: LookToDest,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<OverlayMark>,
    pies: PieColors,
) {
    for dest in [
        LookToDest::Scroll,
        LookToDest::Mouse,
        LookToDest::LeftStick,
        LookToDest::RightStick,
    ] {
        let map = maps.map(dest);
        let preview_this = preview && dest == preview_dest;
        if !map.enabled() && !preview_this {
            continue;
        }
        if !map.has_origin() && !preview_this {
            continue;
        }
        paint_look_map(
            ui,
            painter,
            viewport,
            map,
            preview_this,
            theme,
            icons,
            painted,
            pies,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_look_map(
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    map: &LookToScroll,
    preview: bool,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<OverlayMark>,
    pies: PieColors,
) {
    let origin = if map.has_origin() {
        let (ox, oy) = map.origin();
        viewport.min + egui::vec2(ox as f32, oy as f32)
    } else {
        viewport.center()
    };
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
                    pie.buttons[id as usize]
                        .icon(map.config().axis_mode)
                        .to_string()
                } else {
                    String::new()
                }
            },
            Some(speed_label(map)),
            false,
            -1,
            (0.0, 0.0),
            pies,
        );
        push_hit(
            painted,
            egui::Rect::from_center_size(
                origin,
                egui::vec2(
                    map.pie_layout().pie_outer as f32 * 2.0 + 20.0,
                    map.pie_layout().pie_outer as f32 * 2.0 + 20.0,
                ),
            ),
            true,
        );
        return;
    }
    if preview {
        paint_look_rings(painter, origin, map, theme);
        paint_look_gaze(painter, origin, map, theme);
        if map.config().chrome_pause.shown() {
            paint_look_activator(ui, painter, origin, map, theme, icons);
        }
    } else {
        if !map.suspended() && map.config().chrome_inner.shown() {
            paint_look_orb(painter, origin, map, theme);
        }
        if map.config().chrome_max.shown()
            || (map.config().outer_deadzone_enabled && map.config().chrome_outer.shown())
        {
            paint_look_rings(painter, origin, map, theme);
        }
        if map.config().chrome_pause.shown() {
            paint_look_activator(ui, painter, origin, map, theme, icons);
        }
    }
    let radius = look_map_overlay_radius(map, preview);
    push_visual(
        painted,
        egui::Rect::from_center_size(origin, egui::vec2(radius * 2.0, radius * 2.0)),
    );
}

fn look_map_overlay_radius(map: &LookToScroll, preview: bool) -> f32 {
    let cfg = map.config();
    let hub = cfg.hub_px.max(16) as f32 + 18.0;
    let show_rings = preview
        || cfg.chrome_max.shown()
        || (cfg.outer_deadzone_enabled && cfg.chrome_outer.shown());
    if show_rings {
        look_to_overlay_radius_px(cfg) as f32 + 24.0
    } else if !map.suspended() && cfg.chrome_inner.shown() {
        let falloff = (cfg.max_px - cfg.deadzone_px).max(40) as f32;
        (cfg.deadzone_px as f32 + (falloff / 3.0).max(48.0)).max(hub) + 8.0
    } else {
        hub
    }
}

fn speed_label(map: &LookToScroll) -> String {
    format!("{:.3}", map.config().max_speed)
}

#[allow(clippy::too_many_arguments)]
fn paint_combo(
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    combo: &ComboMouse,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<OverlayMark>,
    pies: PieColors,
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
        |id| {
            ComboSlice::from_id(id)
                .map(ComboSlice::icon)
                .unwrap_or("")
                .to_string()
        },
        None,
        combo.drag_held(),
        ComboSlice::Drag as i32,
        combo.nudge_dir(),
        pies,
    );
    let outer = combo.layout().pie_outer as f32;
    push_hit(
        painted,
        egui::Rect::from_center_size(origin, egui::vec2(outer * 2.0 + 20.0, outer * 2.0 + 20.0)),
        true,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_pie(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    layout: &PieLayout,
    band: PieBand,
    wedge: i32,
    progress: f64,
    theme: &Theme,
    icons: &mut Icons,
    icon_for: impl Fn(i32) -> String,
    hub: Option<String>,
    armed: bool,
    armed_wedge: i32,
    drift: (f64, f64),
    pies: PieColors,
) {
    let inner_fill = color32(pies.inner);
    let outer_fill = color32(pies.outer);
    for slice in &layout.wedges {
        let hover = band == PieBand::Slice && wedge == slice.id;
        let is_armed = armed && armed_wedge == slice.id;
        let mut fill = outer_fill;
        if hover || is_armed {
            fill = egui::Color32::from_rgba_unmultiplied(
                fill.r(),
                fill.g(),
                fill.b(),
                fill.a().saturating_add(20),
            );
        }
        if is_armed {
            fill = color32(theme.default_active());
        }
        let stroke = if is_armed {
            color32(theme.accent_hover)
        } else {
            color32(theme.accent)
        };
        paint_wedge(painter, origin, slice, fill, stroke, hover || is_armed);
        if hover {
            paint_wedge_progress(
                painter,
                origin,
                slice,
                progress.max(0.08) as f32,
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
            let fg = if is_armed {
                theme.accent
            } else {
                Rgba::rgba(255, 255, 255, 235)
            };
            icons.paint(ctx, painter, &name, icon, fg);
        }
    }
    paint_annulus(
        painter,
        origin,
        layout.deadzone as f32,
        layout.ring_outer as f32,
        inner_fill,
    );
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
        paint_annulus_progress(
            painter,
            origin,
            layout.deadzone as f32,
            layout.ring_outer as f32,
            progress.max(0.08) as f32,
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
    paint_annulus_span(
        painter,
        origin,
        wedge.inner as f32,
        wedge.outer as f32,
        wedge.start_cw,
        wedge.span_deg,
        fill,
    );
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
    let pen = egui::Stroke::new(if thick { 3.0 } else { 2.0 }, stroke);
    painter.add(egui::Shape::line(outer.clone(), pen));
    painter.add(egui::Shape::line(inner.clone(), pen));
    if let (Some(first_o), Some(first_i)) = (outer.first(), inner.first()) {
        painter.line_segment([*first_o, *first_i], pen);
    }
    if let (Some(last_o), Some(last_i)) = (outer.last(), inner.last()) {
        painter.line_segment([*last_o, *last_i], pen);
    }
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

fn paint_reticle(
    painter: &egui::Painter,
    viewport: egui::Rect,
    x: f64,
    y: f64,
    opacity: f64,
    theme: &Theme,
    painted: &mut Vec<OverlayMark>,
) {
    let center = viewport.min + egui::vec2(x as f32, y as f32);
    let radius = 75.0;
    push_visual(
        painted,
        egui::Rect::from_center_size(center, egui::vec2(radius * 2.0, radius * 2.0)),
    );
    let alpha = (opacity.clamp(0.05, 0.50) * 255.0).round() as u8;
    painter.circle_filled(center, radius, with_alpha(theme.progress, alpha));
}

#[allow(clippy::too_many_arguments)]
fn paint_magnifier(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &mut AssistRuntime,
    theme: &Theme,
    aim: Option<(f64, f64)>,
    lens: LensPaint,
    painted: &mut Vec<OverlayMark>,
    now_ms: i64,
) {
    let Some((x, y)) = runtime.reticle.position().or(aim) else {
        return;
    };
    let lens_size = lens.size.clamp(160.0, 900.0);
    let zoom = lens.zoom.clamp(1.25, 6.0);
    let source = (lens_size / zoom).round().max(20.0) as i32;
    let (px, py) = runtime.view_to_px(x, y);
    let source_px = runtime.view_len_to_px(f64::from(source)).max(2);
    let center = viewport.min + egui::vec2(x as f32, y as f32);
    push_visual(
        painted,
        egui::Rect::from_center_size(center, egui::vec2(lens_size, lens_size)),
    );
    painter.circle_filled(center, lens_size * 0.5, egui::Color32::from_rgb(20, 24, 30));
    if let Some(pixels) = runtime
        .lens_pixels(
            now_ms,
            px - source_px / 2,
            py - source_px / 2,
            source_px,
            source_px,
        )
        .map(|pixels| pixels.to_vec())
    {
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [source_px as usize, source_px as usize],
            &pixels,
        );
        let texture = ui
            .ctx()
            .load_texture("gazer-mag", image, egui::TextureOptions::LINEAR);
        paint_textured_ellipse(
            painter,
            texture.id(),
            center,
            lens_size * 0.5 - 2.0,
            lens_size * 0.5 - 2.0,
        );
    }
    painter.circle_stroke(
        center,
        lens_size * 0.5 - 2.0,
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
}

#[allow(clippy::too_many_arguments)]
fn paint_mag_pick(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &mut AssistRuntime,
    theme: &Theme,
    aim: Option<(f64, f64)>,
    now_ms: i64,
    pick: &PickPaint,
    painted: &mut Vec<OverlayMark>,
) {
    let dest = runtime.mag.display;
    if dest.width < 2 || dest.height < 2 {
        return;
    }
    let rect = egui::Rect::from_min_size(
        viewport.min + egui::vec2(dest.left as f32, dest.top as f32),
        egui::vec2(dest.width as f32, dest.height as f32),
    );
    push_visual(painted, rect);
    let src = runtime.mag.source;
    let texture = if src.width >= 2 && src.height >= 2 {
        let (left, top) = runtime.view_to_px(f64::from(src.left), f64::from(src.top));
        let width = runtime.view_len_to_px(f64::from(src.width));
        let height = runtime.view_len_to_px(f64::from(src.height));
        runtime
            .mag_pick_pixels(now_ms, left, top, width, height)
            .map(|pixels| {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width as usize, height as usize],
                    pixels,
                );
                ui.ctx()
                    .load_texture("gazer-mag-pick", image, egui::TextureOptions::LINEAR)
            })
    } else {
        None
    };
    if runtime.mag.round_window {
        painter.circle_filled(
            rect.center(),
            rect.width().min(rect.height()) * 0.5,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 180),
        );
        if let Some(texture) = texture.as_ref() {
            paint_textured_ellipse(
                painter,
                texture.id(),
                rect.center(),
                rect.width() * 0.5 - 1.5,
                rect.height() * 0.5 - 1.5,
            );
        }
        painter.circle_stroke(
            rect.center(),
            rect.width().min(rect.height()) * 0.5 - 1.5,
            egui::Stroke::new(3.0, color32(theme.progress)),
        );
    } else {
        painter.rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 180),
        );
        if let Some(texture) = texture.as_ref() {
            painter.image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(3.0, color32(theme.progress)),
            egui::StrokeKind::Inside,
        );
    }
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 18.0),
        egui::Align2::CENTER_CENTER,
        "Dwell to pick point (static zoom)",
        egui::FontId::proportional(14.0),
        egui::Color32::WHITE,
    );
    if let Some((gx, gy)) = aim {
        let local = viewport.min + egui::vec2(gx as f32, gy as f32);
        if rect.contains(local) {
            paint_pick_style(
                painter,
                local,
                pick,
                runtime.mag.progress(),
                runtime.pick_flashing(now_ms),
            );
        }
    }
}

fn paint_mouse_pick(
    painter: &egui::Painter,
    viewport: egui::Rect,
    runtime: &AssistRuntime,
    aim: Option<(f64, f64)>,
    now_ms: i64,
    pick: &PickPaint,
    painted: &mut Vec<OverlayMark>,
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
    push_visual(
        painted,
        egui::Rect::from_center_size(center, egui::vec2(64.0, 64.0)),
    );
    let progress = if runtime.mag.armed() {
        runtime.mag.progress()
    } else {
        0.0
    };
    paint_pick_style(painter, center, pick, progress, flashing);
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
    ui: &egui::Ui,
    painter: &egui::Painter,
    viewport: egui::Rect,
    drag: &LeftDrag,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<OverlayMark>,
) {
    let start = viewport.min + egui::vec2(drag.start_x as f32, drag.start_y as f32);
    let end = viewport.min + egui::vec2(drag.tip_x as f32, drag.tip_y as f32);
    push_visual(painted, drag_line_bounds(start, end));
    paint_dotted_arrow(painter, start, end, color32(theme.accent));
    painter.circle_stroke(start, 9.0, egui::Stroke::new(2.0, egui::Color32::BLACK));
    painter.circle_filled(start, 9.0, color32(theme.accent));
    painter.circle_filled(start, 3.0, egui::Color32::WHITE);
    if drag.phase == LeftDragPhase::Aim {
        painter.circle_stroke(
            end,
            24.0,
            egui::Stroke::new(
                2.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 90),
            ),
        );
        paint_progress_arc(
            painter,
            end,
            24.0,
            0.0,
            360.0,
            drag.progress() as f32,
            color32(theme.accent),
        );
    }
    if let Some(fan) = drag.fan {
        for (index, (choice, cx, cy)) in fan.buttons.iter().enumerate() {
            let center = viewport.min + egui::vec2(*cx as f32, *cy as f32);
            let hot = drag.hot == Some(index);
            let rim = match choice {
                DragChoice::Release => egui::Color32::from_rgb(52, 168, 92),
                DragChoice::Cancel => egui::Color32::from_rgb(196, 72, 72),
                DragChoice::Move => egui::Color32::from_rgb(245, 196, 32),
            };
            painter.circle_filled(
                center + egui::vec2(0.0, 2.0),
                fan.button_radius as f32,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 80),
            );
            painter.circle_filled(
                center,
                fan.button_radius as f32,
                if hot {
                    egui::Color32::from_rgba_unmultiplied(48, 54, 64, 242)
                } else {
                    egui::Color32::from_rgba_unmultiplied(28, 32, 40, 235)
                },
            );
            painter.circle_stroke(
                center,
                fan.button_radius as f32,
                egui::Stroke::new(if hot { 4.0 } else { 3.0 }, rim),
            );
            if hot {
                paint_progress_arc(
                    painter,
                    center,
                    fan.button_radius as f32 + 8.0,
                    0.0,
                    360.0,
                    drag.progress() as f32,
                    rim,
                );
            }
            let side = fan.button_radius as f32 * 1.35;
            let icon = egui::Rect::from_center_size(center, egui::vec2(side, side));
            let name = match choice {
                DragChoice::Move => "mouseMove",
                DragChoice::Release => "check",
                DragChoice::Cancel => "close",
            };
            icons.paint(
                ui.ctx(),
                painter,
                name,
                icon,
                Rgba::rgba(255, 255, 255, 235),
            );
            push_hit(
                painted,
                egui::Rect::from_center_size(
                    center,
                    egui::vec2(fan.hit_radius as f32 * 2.0, fan.hit_radius as f32 * 2.0),
                ),
                true,
            );
        }
    }
}

fn drag_line_bounds(start: egui::Pos2, end: egui::Pos2) -> egui::Rect {
    egui::Rect::from_two_pos(start, end).expand(28.0)
}

fn paint_look_rings(
    painter: &egui::Painter,
    origin: egui::Pos2,
    map: &LookToScroll,
    theme: &Theme,
) {
    let cfg = map.config();
    let inner = cfg.chrome_inner;
    let max_part = cfg.chrome_max;
    let outer_part = cfg.chrome_outer;
    let dz = cfg.deadzone_px.max(1) as f32;
    let max_r = (cfg.deadzone_px + 1).max(cfg.max_px) as f32;
    let outer = (cfg.max_px + 1).max(cfg.outer_deadzone_px) as f32;
    let gain = map.last_gain() as f32;
    let a_ramp = (28.0 + 36.0 * gain).round().clamp(0.0, 255.0) as u8;
    let accent = theme.progress;
    let overlay_r = look_to_overlay_radius_px(cfg) as f32 + 24.0;
    if cfg.outer_deadzone_enabled && outer_part.shown() && outer > max_r + 0.5 {
        if outer_part.fill && overlay_r > outer + 0.5 {
            paint_annulus(painter, origin, outer, overlay_r, with_alpha(accent, 22));
        }
        if outer_part.border {
            painter.circle_stroke(
                origin,
                outer,
                egui::Stroke::new(
                    look_to_ring_stroke_px(f64::from(outer)) as f32,
                    with_alpha(accent, 90),
                ),
            );
        }
    }
    if max_part.shown() {
        if max_part.fill {
            if cfg.outer_deadzone_enabled && outer > max_r + 0.5 {
                paint_annulus(painter, origin, max_r, outer, with_alpha(accent, 42));
            }
            paint_annulus(painter, origin, dz, max_r, with_alpha(accent, a_ramp));
        }
        if max_part.border {
            painter.circle_stroke(
                origin,
                max_r,
                egui::Stroke::new(
                    look_to_ring_stroke_px(f64::from(max_r)) as f32,
                    with_alpha(accent, 170),
                ),
            );
        }
    }
    if inner.shown() {
        if inner.fill {
            painter.circle_filled(origin, dz, with_alpha(accent, 36));
        }
        if inner.border {
            painter.circle_stroke(
                origin,
                dz,
                egui::Stroke::new(
                    look_to_ring_stroke_px(f64::from(dz)) as f32,
                    with_alpha(accent, 200),
                ),
            );
        }
    }
}

fn paint_look_gaze(painter: &egui::Painter, origin: egui::Pos2, map: &LookToScroll, theme: &Theme) {
    let (gx, gy) = map.last_offset();
    let dist = (gx * gx + gy * gy).sqrt();
    if dist < 1.0 {
        return;
    }
    let tip = origin + egui::vec2(gx as f32, gy as f32);
    let accent = theme.progress;
    painter.line_segment(
        [origin, tip],
        egui::Stroke::new(1.6, with_alpha(accent, 140)),
    );
    let fill_a = (80.0 + 140.0 * map.last_gain()).round().clamp(0.0, 255.0) as u8;
    painter.circle_filled(tip, 6.0, with_alpha(accent, fill_a));
    painter.circle_stroke(
        tip,
        6.0,
        egui::Stroke::new(
            1.4,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 200),
        ),
    );
}

fn paint_look_orb(painter: &egui::Painter, origin: egui::Pos2, map: &LookToScroll, theme: &Theme) {
    let inner = map.config().chrome_inner;
    if !inner.shown() {
        return;
    }
    let (gx, gy) = map.last_offset();
    let gain = map.last_gain();
    let len = (gx * gx + gy * gy).sqrt();
    let mut stretch = 0.0;
    let mut ang = 0.0;
    if len > 0.05 && gain > 0.02 {
        let falloff = (map.config().max_px - map.config().deadzone_px).max(40) as f64;
        stretch = (falloff / 3.0).max(48.0) * gain;
        ang = gy.atan2(gx).to_degrees();
    }
    let radius = map.config().deadzone_px.max(1) as f32;
    let shift = (stretch * 0.5) as f32;
    let accent = theme.progress;
    if inner.fill {
        let fill_alpha = (22.0 + 20.0 * gain).round().clamp(0.0, 255.0) as u8;
        for grow in [10.0, 6.0, 3.0, 0.0] {
            paint_stretched_ellipse(
                painter,
                origin,
                shift,
                radius + shift + grow,
                radius + grow,
                ang as f32,
                with_alpha(accent, fill_alpha / 3),
                None,
            );
        }
        paint_stretched_ellipse(
            painter,
            origin,
            shift,
            radius + shift,
            radius,
            ang as f32,
            with_alpha(accent, fill_alpha),
            None,
        );
    }
    if inner.border {
        paint_stretched_ellipse(
            painter,
            origin,
            shift,
            radius + shift,
            radius,
            ang as f32,
            egui::Color32::TRANSPARENT,
            Some(egui::Stroke::new(2.4, with_alpha(accent, 200))),
        );
    }
}

fn paint_look_activator(
    ui: &egui::Ui,
    painter: &egui::Painter,
    origin: egui::Pos2,
    map: &LookToScroll,
    theme: &Theme,
    icons: &mut Icons,
) {
    let pause = map.config().chrome_pause;
    let hub_r = map.config().hub_px.max(16) as f32;
    if pause.fill {
        painter.circle_filled(
            origin,
            hub_r,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 50),
        );
        painter.circle_filled(origin, hub_r, with_alpha(theme.progress, 40));
    }
    if pause.border {
        painter.circle_stroke(
            origin,
            hub_r,
            egui::Stroke::new(2.2, with_alpha(theme.progress, 150)),
        );
    }
    if map.suspended() {
        let side = hub_r * 1.2;
        let icon = egui::Rect::from_center_size(origin, egui::vec2(side, side));
        icons.paint(
            ui.ctx(),
            painter,
            "Sleep",
            icon,
            Rgba::rgba(255, 255, 255, 230),
        );
    } else if map.config().hub_enabled {
        painter.circle_stroke(
            origin,
            (hub_r - 1.5).max(4.0),
            egui::Stroke::new(
                2.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 90),
            ),
        );
        paint_progress_arc(
            painter,
            origin,
            (hub_r - 1.5).max(4.0),
            0.0,
            360.0,
            map.center_progress() as f32,
            color32(theme.progress),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_stretched_ellipse(
    painter: &egui::Painter,
    origin: egui::Pos2,
    shift: f32,
    rx: f32,
    ry: f32,
    ang_deg: f32,
    fill: egui::Color32,
    stroke: Option<egui::Stroke>,
) {
    let steps = 48;
    let rad = ang_deg.to_radians();
    let (sin, cos) = rad.sin_cos();
    let mut points = Vec::with_capacity(steps);
    for index in 0..steps {
        let t = index as f32 / steps as f32 * std::f32::consts::TAU;
        let lx = shift + rx * t.cos();
        let ly = ry * t.sin();
        points.push(egui::pos2(
            origin.x + lx * cos - ly * sin,
            origin.y + lx * sin + ly * cos,
        ));
    }
    if fill.a() > 0 {
        painter.add(egui::Shape::convex_polygon(
            points.clone(),
            fill,
            stroke.unwrap_or(egui::Stroke::NONE),
        ));
    } else if let Some(stroke) = stroke {
        painter.add(egui::Shape::closed_line(points, stroke));
    }
}

fn paint_wedge_progress(
    painter: &egui::Painter,
    origin: egui::Pos2,
    wedge: &gazer_core::assist::PieWedge,
    progress: f32,
    color: egui::Color32,
) {
    let span = wedge.span_deg * f64::from(progress.clamp(0.0, 1.0));
    if span <= 0.2 {
        return;
    }
    paint_annulus_span(
        painter,
        origin,
        wedge.inner as f32,
        wedge.outer as f32,
        wedge.start_cw,
        span,
        with_alpha_color(color, 90),
    );
}

fn paint_annulus(
    painter: &egui::Painter,
    origin: egui::Pos2,
    inner: f32,
    outer: f32,
    fill: egui::Color32,
) {
    paint_annulus_span(painter, origin, inner, outer, 0.0, 360.0, fill);
}

fn paint_annulus_progress(
    painter: &egui::Painter,
    origin: egui::Pos2,
    inner: f32,
    outer: f32,
    progress: f32,
    color: egui::Color32,
) {
    paint_annulus_span(
        painter,
        origin,
        inner,
        outer,
        0.0,
        360.0 * f64::from(progress.clamp(0.0, 1.0)),
        with_alpha_color(color, 90),
    );
}

fn paint_annulus_span(
    painter: &egui::Painter,
    origin: egui::Pos2,
    inner: f32,
    outer: f32,
    start_cw: f64,
    span_deg: f64,
    fill: egui::Color32,
) {
    if outer <= inner + 0.5 || span_deg <= 0.2 {
        return;
    }
    let steps = ((span_deg / 6.0).ceil() as usize).max(8);
    let mut mesh = egui::Mesh::default();
    for index in 0..=steps {
        let deg = start_cw + span_deg * (index as f64 / steps as f64);
        let (ox, oy) = point_on_ray(
            f64::from(origin.x),
            f64::from(origin.y),
            deg,
            f64::from(outer),
        );
        let (ix, iy) = point_on_ray(
            f64::from(origin.x),
            f64::from(origin.y),
            deg,
            f64::from(inner),
        );
        mesh.colored_vertex(egui::pos2(ox as f32, oy as f32), fill);
        mesh.colored_vertex(egui::pos2(ix as f32, iy as f32), fill);
        if index > 0 {
            let base = ((index - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_textured_ellipse(
    painter: &egui::Painter,
    texture: egui::TextureId,
    center: egui::Pos2,
    rx: f32,
    ry: f32,
) {
    let steps = 64;
    let mut mesh = egui::Mesh::with_texture(texture);
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::pos2(0.5, 0.5),
        color: egui::Color32::WHITE,
    });
    for index in 0..=steps {
        let t = index as f32 / steps as f32 * std::f32::consts::TAU;
        let (sin, cos) = t.sin_cos();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: egui::pos2(center.x + rx * cos, center.y + ry * sin),
            uv: egui::pos2(0.5 + 0.5 * cos, 0.5 + 0.5 * sin),
            color: egui::Color32::WHITE,
        });
        if index > 0 {
            mesh.add_triangle(0, index as u32, index as u32 + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_dotted_arrow(
    painter: &egui::Painter,
    start: egui::Pos2,
    end: egui::Pos2,
    ink: egui::Color32,
) {
    let delta = end - start;
    let len = delta.length();
    if len < 10.0 {
        return;
    }
    let unit = delta / len;
    let normal = egui::vec2(-unit.y, unit.x);
    let base = end - unit * 16.0;
    let shaft = (base - start).length();
    let mut traveled = 0.0;
    while traveled <= shaft {
        let point = start + unit * traveled;
        painter.circle_filled(
            point,
            3.2,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 180),
        );
        painter.circle_filled(point, 1.8, ink);
        traveled += 8.0;
    }
    painter.add(egui::Shape::convex_polygon(
        vec![end, base + normal * 9.0, base - normal * 9.0],
        ink,
        egui::Stroke::new(1.5, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 180)),
    ));
}

fn with_alpha_color(color: egui::Color32, alpha: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

#[cfg(test)]
mod tests {
    use super::{dwell_suspend_strips, unpause_gap_rects};
    use crate::assist::AssistRuntime;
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

    #[test]
    fn drag_line_bounds_cover_the_shaft_and_arrow() {
        let start = egui::pos2(100.0, 100.0);
        let end = egui::pos2(400.0, 220.0);
        let bounds = super::drag_line_bounds(start, end);
        assert!(bounds.contains(start));
        assert!(bounds.contains(end));
        assert!(bounds.width() >= 300.0);
        assert!(bounds.height() >= 28.0 * 2.0);
    }

    #[test]
    fn look_map_overlay_radius_grows_for_enabled_max_ring() {
        let mut map = gazer_core::assist::LookToScroll::new(gazer_core::assist::LookToDest::Scroll);
        map.set_enabled(true);
        map.set_origin(200.0, 200.0);
        let live = super::look_map_overlay_radius(&map, false);
        assert!(
            live >= map.config().max_px as f32,
            "enabled Max chrome must join the HWND region, got {live}"
        );
        let preview = super::look_map_overlay_radius(&map, true);
        assert!(preview >= live);
        let hub = map.config().hub_px as f32;
        assert!(live > hub);
    }

    #[test]
    fn visual_overlays_join_the_window_region() {
        let mut painted = Vec::new();
        let reticle =
            egui::Rect::from_center_size(egui::pos2(400.0, 300.0), egui::vec2(150.0, 150.0));
        let lens = egui::Rect::from_center_size(egui::pos2(400.0, 300.0), egui::vec2(400.0, 400.0));
        let pick = egui::Rect::from_center_size(egui::pos2(400.0, 300.0), egui::vec2(64.0, 64.0));
        super::push_hit(&mut painted, reticle, false);
        super::push_hit(&mut painted, lens, false);
        super::push_hit(&mut painted, pick, false);
        assert!(
            painted.is_empty(),
            "non-interactive pies still skip the hit list"
        );
        super::push_visual(&mut painted, reticle);
        super::push_visual(&mut painted, lens);
        super::push_visual(&mut painted, pick);
        assert_eq!(
            painted
                .iter()
                .map(|mark| (mark.rect, mark.visual))
                .collect::<Vec<_>>(),
            vec![(reticle, true), (lens, true), (pick, true)]
        );
        let fan = egui::Rect::from_center_size(egui::pos2(520.0, 300.0), egui::vec2(80.0, 80.0));
        super::push_hit(&mut painted, fan, true);
        assert_eq!(
            painted
                .iter()
                .map(|mark| (mark.rect, mark.visual))
                .collect::<Vec<_>>(),
            vec![(reticle, true), (lens, true), (pick, true), (fan, false)]
        );
    }

    #[test]
    fn idle_assist_does_not_need_the_overlay_hwnd() {
        let runtime = AssistRuntime::new();
        assert!(!super::chrome_visible(&runtime, false, None, 0));
        assert!(!super::chrome_visible(
            &runtime,
            false,
            Some((100.0, 100.0)),
            0
        ));
        assert!(super::chrome_visible(
            &runtime,
            true,
            Some((100.0, 100.0)),
            0
        ));
    }

    #[test]
    fn overlay_bbox_maps_painter_marks_into_layout_space() {
        let runtime = AssistRuntime::new();
        let viewport =
            egui::Rect::from_min_size(egui::pos2(-40.0, -80.0), egui::vec2(1920.0, 1080.0));
        let mark = super::OverlayMark {
            rect: egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(100.0, 50.0)),
            visual: true,
        };
        let bbox = super::tool_bbox_from_marks(&[mark], viewport, &runtime).unwrap();
        assert!(bbox.min.x <= 50.0 - 32.0 + 0.01);
        assert!(bbox.min.y <= 100.0 - 32.0 + 0.01);
        assert!(bbox.max.x >= 150.0 + 32.0 - 0.01);
        assert!(bbox.max.y >= 150.0 + 32.0 - 0.01);
        assert!(super::tool_bbox_from_marks(&[], viewport, &runtime).is_none());
    }

    #[test]
    fn splash_keeps_a_monitor_sized_overlay() {
        let mut runtime = AssistRuntime::new();
        runtime.play_splash();
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let bbox = super::tool_bbox_from_marks(&[], viewport, &runtime).unwrap();
        let (width, height) = crate::overlay::primary_points();
        assert!((bbox.width() - width).abs() < 0.5);
        assert!((bbox.height() - height).abs() < 0.5);
    }
}
