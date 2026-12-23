//! The dock from `resources/layouts/main.xml`, drawn on the window.
//!
//! The page is placed on the whole viewport, which is the fullscreen overlay.
//! A click hits the painted rect. Tobii gaze, when a tracker is connected, hits
//! the dwell box. Otherwise the pointer does. Speak-page keys edit that page's
//! phrase. Mouse clicks, moves, and scrolls are sent. Gamepad steps wait for ViGEm.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui;
use gazer_core::mapping::{load_mapping_file, MappingProfile};

use crate::actions::{self, Mods, Phrase, Pointer};
use crate::gaze::{self, Tracker};
use crate::head::Drive;
use crate::icons::{self, Icons};
use crate::inject;
use crate::pages::PageStack;
use crate::session::Session;
use crate::theme::{contrast_on, mix, Rgba, Theme};

use gazer_core::page::{
    hit_board_scene, hit_gaze_scene, layout_scene, resolved_corners, resolved_edges, BoardLayout,
    BoardRect, BoardScreen, BoardSurface, BoardTarget, PageDocument,
};

pub struct BoardView {
    stack: PageStack,
    status: String,
    gaze: GazeClock,
    tracker: Tracker,
    painted: Vec<egui::Rect>,
    profile: MappingProfile,
    icons: Icons,
    pointer: Pointer,
    mods: Mods,
    head: Drive,
    session: Session,
}

impl BoardView {
    pub fn load_dock() -> Self {
        let session = Session::load();
        let tracker = Tracker::start();
        tracker.set_tracker_pref(session.desktop().tracker_pref);
        Self {
            stack: PageStack::load_main(),
            status: "Dock".to_string(),
            gaze: GazeClock::default(),
            tracker,
            painted: Vec::new(),
            profile: shipped_profile(),
            icons: Icons::new(),
            pointer: Pointer::default(),
            mods: Mods::new(),
            head: Drive::load(),
            session,
        }
    }

    pub fn load_live_page(&mut self, page: PageDocument) {
        let name = if page.name.trim().is_empty() {
            page.id.clone()
        } else {
            page.name.clone()
        };
        self.stack.load_live_page(page);
        self.status = if name.is_empty() {
            "Live test".to_string()
        } else {
            name
        };
        self.gaze = GazeClock::default();
    }

    pub fn apply_desktop(&mut self, desktop: &gazer_core::DesktopSettings) {
        self.session.apply_desktop(desktop);
        self.head.apply(desktop.head.clone());
        self.tracker.set_tracker_pref(desktop.tracker_pref);
    }

    pub fn recenter_head(&mut self) -> Option<gazer_core::HeadConfig> {
        let pose = self.tracker.head()?;
        self.head.recenter(pose);
        Some(self.head.config().clone())
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, phrase: &mut Phrase) {
        let viewport = ui.ctx().content_rect();
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click());
        let screen = board_screen(viewport);
        if let Some(error) = self.stack.error() {
            self.painted.clear();
            self.painted
                .push(paint_status(&painter, response.rect.left_top(), error));
            return;
        }
        let phrase_text = phrase.text.clone();
        self.session.set_frame(
            phrase.shift,
            self.mods.down("LWin"),
            self.pointer.holding("left"),
            self.pointer.holding("middle"),
            self.pointer.holding("right"),
        );
        self.session.set_expanded(self.stack.expanded());
        let session = &self.session;
        let layout = self.stack.layout(
            screen,
            &phrase_text,
            &|key| session.prop(key),
            session.dwell_suspended(),
        );
        let targets = &layout.targets;
        self.drive_assist();
        let now = ui.input(|input| input.time);
        self.head.tick(&self.tracker, &self.profile, now);
        crate::guard::beat();
        let aimed = gaze_aim(
            &self.tracker,
            &response,
            viewport,
            &layout,
            self.head.gaze_offset(),
            &self.session,
        )
        .filter(|aimed| {
            targets.iter().any(|target| {
                aim_key(target) == aimed.id && live_target(target, self.session.dwell_suspended())
            })
        });
        let tick = self.gaze.poll(aimed.as_ref(), now);
        if matches!(tick, GazeTick::Fire) {
            if let Some(hit) = aimed
                .as_ref()
                .and_then(|aimed| targets.iter().find(|target| aim_key(target) == aimed.id))
            {
                if self.activate(hit, phrase) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if self.tracker.using_eyes() || self.gaze.wants_frame() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let gaze_id = self.gaze.id.clone();
        self.painted.clear();
        let theme = Theme::from_settings(self.session.settings_doc());
        paint_layout(
            ui.ctx(),
            &painter,
            viewport.min,
            &layout,
            &gaze_id,
            tick,
            &self.session,
            &theme,
            &mut self.icons,
            &mut self.painted,
        );
        let status = paint_status(
            &painter,
            response.rect.left_top(),
            &format!(
                "{} · {} · layers {}",
                self.status,
                self.tracker.label(),
                self.stack.layers_label(),
            ),
        );
        self.painted.push(status);
        self.paint_assist(ui, &painter, viewport);
        if response.clicked() {
            let Some(pointer) = response.interact_pointer_pos() else {
                return;
            };
            let x = f64::from(pointer.x - viewport.min.x);
            let y = f64::from(pointer.y - viewport.min.y);
            let Some(hit) = hit_board_scene(&layout.surfaces, targets, x, y) else {
                return;
            };
            if !live_target(hit, self.session.dwell_suspended()) {
                return;
            }
            if self.activate(hit, phrase) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn painted(&self) -> &[egui::Rect] {
        &self.painted
    }

    fn activate(&mut self, hit: &BoardTarget, phrase: &mut Phrase) -> bool {
        use gazer_core::page::BoardEffect;
        let mut notes = Vec::new();
        let mut quit = false;
        for effect in &hit.effects {
            let ran = match effect {
                BoardEffect::Speak => {
                    actions::speak(&phrase.text);
                    notes.push("Speaking".to_string());
                    continue;
                }
                BoardEffect::Quit => {
                    quit = true;
                    continue;
                }
                BoardEffect::Inject(name) => {
                    match inject::run(&self.profile, name) {
                        Ok(Some(summary)) => notes.push(summary),
                        Ok(None) => notes.push(name.clone()),
                        Err(error) => notes.push(error),
                    }
                    continue;
                }
                BoardEffect::ShowLayers(_)
                | BoardEffect::Open(_)
                | BoardEffect::Toggle(_)
                | BoardEffect::CloseAll
                | BoardEffect::CloseOthers
                | BoardEffect::CloseSelf
                | BoardEffect::GoBack
                | BoardEffect::Host(_)
                | BoardEffect::Scroll(_) => {
                    if let Err(error) = self.stack.effect(effect, &hit.page_id) {
                        notes.push(error);
                    }
                    continue;
                }
                BoardEffect::GazeMove | BoardEffect::GazeClick { .. } => {
                    let point = self.aim_pixels();
                    actions::at_gaze(&mut self.pointer, effect, point)
                }
                BoardEffect::ClearPhrase
                | BoardEffect::Backspace
                | BoardEffect::DeleteWord
                | BoardEffect::Shift
                | BoardEffect::Insert(_)
                | BoardEffect::Type(_)
                | BoardEffect::Click { .. }
                | BoardEffect::Nudge { .. }
                | BoardEffect::Wheel { .. }
                | BoardEffect::CycleMove
                | BoardEffect::CycleScroll
                | BoardEffect::KeyEdge { .. }
                | BoardEffect::Mod(_)
                | BoardEffect::Say(_) => {
                    actions::apply(phrase, &mut self.pointer, &mut self.mods, effect)
                }
                BoardEffect::Setting(command) => {
                    match self.session.setting(command) {
                        Ok(note) => notes.push(note),
                        Err(error) => notes.push(error),
                    }
                    continue;
                }
                BoardEffect::ToggleAssist(key) => {
                    notes.push(self.session.toggle(key));
                    continue;
                }
            };
            match ran {
                Ok(Some(note)) => notes.push(note),
                Ok(None) => {}
                Err(error) => notes.push(error),
            }
        }
        self.status = if notes.is_empty() {
            hit.label.clone()
        } else {
            format!("{} · {}", hit.label, notes.join(" · "))
        };
        quit
    }

    fn drive_assist(&mut self) {
        if self.session.follows_gaze() {
            if let Some((x, y)) = self.aim_pixels() {
                let _ = inject::move_to(x, y);
            }
        }
        if self.session.look_to_scroll() {
            if let Some((nx, ny)) = self.tracker.normalized() {
                let vertical = ((ny - 0.5) * 6.0).round() as i32;
                let horizontal = ((nx - 0.5) * 6.0).round() as i32;
                if vertical != 0 {
                    let _ = inject::wheel(vertical, false);
                }
                if horizontal != 0 {
                    let _ = inject::wheel(horizontal, true);
                }
            }
        }
    }

    fn paint_assist(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, viewport: egui::Rect) {
        if self.session.show_reticle() {
            if let Some((nx, ny)) = self.tracker.normalized() {
                let (x, y) = gaze::viewport_point(
                    nx,
                    ny,
                    f64::from(viewport.width()),
                    f64::from(viewport.height()),
                );
                let (dx, dy) = self.head.gaze_offset();
                let center = viewport.min + egui::vec2((x + dx) as f32, (y + dy) as f32);
                painter.circle_stroke(
                    center,
                    14.0,
                    egui::Stroke::new(3.0, egui::Color32::from_rgb(80, 180, 255)),
                );
                self.painted
                    .push(egui::Rect::from_center_size(center, egui::vec2(36.0, 36.0)));
            }
        }
        if self.session.show_magnifier() {
            if let Some((x, y)) = self.aim_pixels() {
                if let Some(pixels) = crate::assist::capture(x - 40, y - 40, 80, 80) {
                    let image = egui::ColorImage::from_rgba_unmultiplied([80, 80], &pixels);
                    let texture =
                        ui.ctx()
                            .load_texture("gazer-mag", image, egui::TextureOptions::LINEAR);
                    let rect = egui::Rect::from_min_size(
                        viewport.min + egui::vec2(24.0, 80.0),
                        egui::vec2(160.0, 160.0),
                    );
                    painter.image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                    self.painted.push(rect);
                }
            }
        }
    }

    fn aim_pixels(&self) -> Option<(i32, i32)> {
        if self.tracker.using_eyes() {
            let (nx, ny) = self.tracker.normalized()?;
            let (width, height) = inject::primary_pixels();
            let (x, y) = actions::gaze_pixels(nx, ny, width, height);
            let (dx, dy) = self.head.gaze_offset();
            return Some((x + dx.round() as i32, y + dy.round() as i32));
        }
        inject::cursor()
    }
}

fn shipped_profile() -> MappingProfile {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/mappings/default.json");
    load_mapping_file(&path).unwrap_or(MappingProfile {
        schema_version: 1,
        id: String::new(),
        name: String::new(),
        commands: HashMap::new(),
    })
}

struct Aimed {
    id: String,
    scan_ms: i32,
    steps: Vec<i32>,
}

impl Aimed {
    fn from_target(target: &BoardTarget, session: &Session) -> Self {
        Self {
            id: aim_key(target),
            scan_ms: target.scan_ms.unwrap_or_else(|| session.scan_ms()).max(0),
            steps: target
                .activation
                .clone()
                .filter(|steps| !steps.is_empty())
                .unwrap_or_else(|| session.dwell_steps()),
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

impl Default for GazeClock {
    fn default() -> Self {
        Self {
            id: String::new(),
            started: 0.0,
            step: 0,
            scanning: true,
        }
    }
}

struct GazeClock {
    id: String,
    started: f64,
    step: usize,
    scanning: bool,
}

impl GazeClock {
    fn poll(&mut self, aimed: Option<&Aimed>, now: f64) -> GazeTick {
        let Some(aimed) = aimed else {
            self.id.clear();
            self.step = 0;
            self.scanning = true;
            return GazeTick::Idle;
        };
        if self.id != aimed.id {
            self.id.clone_from(&aimed.id);
            self.started = now;
            self.step = 0;
            self.scanning = true;
        }
        let mut elapsed = (now - self.started) * 1000.0;
        if self.scanning {
            if elapsed < f64::from(aimed.scan_ms.max(0)) {
                return GazeTick::Waiting;
            }
            self.scanning = false;
            self.started = now;
            elapsed = 0.0;
        }
        let step_ms = f64::from(aimed.steps.get(self.step).copied().unwrap_or(0).max(0));
        if step_ms <= 0.0 || elapsed >= step_ms {
            if self.step + 1 < aimed.steps.len() {
                self.step += 1;
            }
            self.started = now;
            return GazeTick::Fire;
        }
        GazeTick::Progress((elapsed / step_ms) as f32)
    }

    fn wants_frame(&self) -> bool {
        !self.id.is_empty()
    }
}

fn aim_key(target: &BoardTarget) -> String {
    format!("{}:{}", target.page_id, target.id)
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

fn board_screen(viewport: egui::Rect) -> BoardScreen {
    let mut screen = BoardScreen::new(f64::from(viewport.width()), f64::from(viewport.height()));
    let work = crate::overlay::work_area_points();
    let local = BoardRect {
        x: work.x,
        y: work.y,
        w: work.w.min(screen.width),
        h: work.h.min(screen.height),
    };
    if local.w > 0.0 && local.h > 0.0 && (local.w < screen.width || local.h < screen.height) {
        screen = screen.with_work_area(local);
    }
    screen
}

fn live_target(target: &BoardTarget, dwell_suspended: bool) -> bool {
    target.interactive && (!dwell_suspended || target.suspend_exempt)
}

#[allow(clippy::too_many_arguments)]
fn paint_layout(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    layout: &BoardLayout,
    gaze_id: &str,
    tick: GazeTick,
    session: &Session,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
) {
    for page_id in page_paint_order(layout) {
        paint_page_layer(
            ctx, painter, origin, layout, &page_id, false, gaze_id, tick, session, theme, icons,
            painted,
        );
        paint_page_layer(
            ctx, painter, origin, layout, &page_id, true, gaze_id, tick, session, theme, icons,
            painted,
        );
    }
}

fn page_paint_order(layout: &BoardLayout) -> Vec<String> {
    let mut order = Vec::new();
    let mut note = |id: &str| {
        if !id.is_empty() && !order.iter().any(|seen| seen == id) {
            order.push(id.to_string());
        }
    };
    for surface in &layout.surfaces {
        note(&surface.page_id);
    }
    for target in &layout.targets {
        note(&target.page_id);
    }
    order
}

#[allow(clippy::too_many_arguments)]
fn paint_page_layer(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    layout: &BoardLayout,
    page_id: &str,
    shell: bool,
    gaze_id: &str,
    tick: GazeTick,
    session: &Session,
    theme: &Theme,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
) {
    let canvas = page_canvas(layout, page_id, theme);
    for surface in &layout.surfaces {
        if surface.page_id == page_id && surface.shell == shell {
            painted.push(surface_rect(origin, surface));
            paint_surface(painter, origin, surface, theme, canvas, 1.0);
        }
    }
    for target in &layout.targets {
        if target.page_id != page_id || target.shell != shell {
            continue;
        }
        painted.push(chip_rect(origin, target));
        let label = if target.setting_key.is_empty() {
            target.label.clone()
        } else {
            session.label(&target.setting_key)
        };
        let active = !target.bind.is_empty() && session.prop(&target.bind);
        let locked = session.locked(&target.bind);
        paint_target(
            ctx,
            painter,
            origin,
            target,
            1.0,
            fill_for(gaze_id, &aim_key(target), tick),
            &label,
            theme,
            canvas,
            active,
            locked,
            icons,
        );
    }
}

fn gaze_aim(
    tracker: &Tracker,
    response: &egui::Response,
    viewport: egui::Rect,
    layout: &BoardLayout,
    gaze_offset: (f64, f64),
    session: &Session,
) -> Option<Aimed> {
    let (x, y) = if tracker.using_eyes() {
        let (nx, ny) = tracker.normalized()?;
        let (x, y) = gaze::viewport_point(
            nx,
            ny,
            f64::from(viewport.width()),
            f64::from(viewport.height()),
        );
        (x + gaze_offset.0, y + gaze_offset.1)
    } else {
        let pointer = response.hover_pos()?;
        (
            f64::from(pointer.x - viewport.min.x),
            f64::from(pointer.y - viewport.min.y),
        )
    };
    hit_gaze_scene(&layout.surfaces, &layout.targets, x, y)
        .map(|target| Aimed::from_target(target, session))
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
    chip_rect_scaled(origin, target, 1.0)
}

fn chip_rect_scaled(origin: egui::Pos2, target: &BoardTarget, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(target.rect.x as f32 * scale, target.rect.y as f32 * scale),
        egui::vec2(target.rect.w as f32 * scale, target.rect.h as f32 * scale),
    )
}

fn surface_rect(origin: egui::Pos2, surface: &BoardSurface) -> egui::Rect {
    surface_rect_scaled(origin, surface, 1.0)
}

fn surface_rect_scaled(origin: egui::Pos2, surface: &BoardSurface, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(surface.rect.x as f32 * scale, surface.rect.y as f32 * scale),
        egui::vec2(surface.rect.w as f32 * scale, surface.rect.h as f32 * scale),
    )
}

fn clip_rect_scaled(origin: egui::Pos2, clip: BoardRect, scale: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(clip.x as f32 * scale, clip.y as f32 * scale),
        egui::vec2(clip.w as f32 * scale, clip.h as f32 * scale),
    )
}

fn page_canvas(layout: &BoardLayout, page_id: &str, theme: &Theme) -> Rgba {
    layout
        .surfaces
        .iter()
        .find(|surface| surface.page_id == page_id && surface.grid_id.is_empty())
        .map(|surface| theme.page_canvas(&surface.background))
        .unwrap_or(theme.bg_main)
}

fn paint_surface(
    painter: &egui::Painter,
    origin: egui::Pos2,
    surface: &BoardSurface,
    theme: &Theme,
    canvas: Rgba,
    scale: f32,
) {
    paint_chrome(
        painter,
        origin,
        surface.clip,
        surface_rect_scaled(origin, surface, scale),
        &surface.background,
        &surface.border_color,
        surface.radius.as_ref(),
        surface.thickness.as_ref(),
        surface.blur,
        theme,
        canvas,
        false,
        false,
        true,
        scale,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_target(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    target: &BoardTarget,
    scale: f32,
    progress: f32,
    caption: &str,
    theme: &Theme,
    canvas: Rgba,
    active: bool,
    locked: bool,
    icons: &mut Icons,
) {
    let painter = match target.clip {
        Some(clip) => painter.with_clip_rect(clip_rect_scaled(origin, clip, scale)),
        None => painter.clone(),
    };
    let rect = chip_rect_scaled(origin, target, scale);
    let role = target.role.trim().to_ascii_lowercase();
    let on = active && !target.bind.is_empty();
    let fill = theme.resolve_fill(&target.background, canvas, false, on || locked);
    let mut fg = theme.readable_foreground(fill, &target.foreground, canvas);
    if on || locked {
        fg = if crate::theme::contrast_ratio(theme.accent, fill) >= 4.5 {
            theme.accent
        } else {
            contrast_on(fill)
        };
    }
    match role.as_str() {
        "slider" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                false,
                false,
                scale,
            );
            paint_slider(&painter, rect, theme, caption, scale);
        }
        "scrollbar" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                false,
                false,
                scale,
            );
            paint_scrollbar(&painter, rect, theme, &target.caption, scale);
        }
        "tab" => paint_tab(
            &painter, rect, target, caption, theme, canvas, on, progress, scale,
        ),
        "swatch" | "swatchrect" => {
            paint_swatch(
                &painter,
                rect,
                target,
                theme,
                canvas,
                on,
                role == "swatchrect",
                scale,
            );
        }
        "label" | "value" | "display" | "face" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                false,
                false,
                scale,
            );
            paint_chip_content(
                ctx, &painter, icons, target, rect, caption, fg, theme, scale, false,
            );
        }
        "toggle" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                on || locked,
                true,
                scale,
            );
            paint_toggle(
                &painter,
                rect,
                caption,
                fg,
                theme,
                canvas,
                on || locked,
                scale,
            );
        }
        "choice" => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                on,
                true,
                scale,
            );
            let content = rect.with_max_x(rect.right() - control_mark(rect));
            paint_chip_content(
                ctx, &painter, icons, target, content, caption, fg, theme, scale, false,
            );
            paint_choice_radio(&painter, rect, theme, on, scale);
        }
        _ => {
            paint_chrome(
                &painter,
                origin,
                None,
                rect,
                &target.background,
                &target.border_color,
                target.radius.as_ref(),
                target.thickness.as_ref(),
                target.blur,
                theme,
                canvas,
                false,
                on || locked,
                target.interactive,
                scale,
            );
            paint_chip_content(
                ctx, &painter, icons, target, rect, caption, fg, theme, scale, false,
            );
        }
    }
    if progress > 0.0 {
        let corners = corner_radius(target.radius.as_ref(), rect, scale);
        let mut wash = theme
            .resolve_token(&target.progress_color, canvas)
            .unwrap_or(theme.progress);
        wash.a = ((f32::from(wash.a) * progress).clamp(0.0, 255.0)) as u8;
        painter.rect_filled(rect, corners, color32(wash));
    }
    if locked {
        paint_lock_radio(&painter, rect, theme.accent, scale);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_chrome(
    painter: &egui::Painter,
    origin: egui::Pos2,
    clip: Option<BoardRect>,
    rect: egui::Rect,
    background: &str,
    border: &str,
    radius: Option<&gazer_core::page::PageBox>,
    thickness: Option<&gazer_core::page::PageBox>,
    blur: Option<f64>,
    theme: &Theme,
    canvas: Rgba,
    hovered: bool,
    active: bool,
    interactive: bool,
    scale: f32,
) {
    let painter = match clip {
        Some(clip) => painter.with_clip_rect(clip_rect_scaled(origin, clip, scale)),
        None => painter.clone(),
    };
    let corners = corner_radius(radius, rect, scale);
    let mut fill = theme.resolve_fill(background, canvas, hovered, active);
    if background.trim().is_empty() && interactive {
        fill = theme.resolve_fill("", canvas, hovered, active);
    }
    if let Some(radius) = blur.filter(|value| *value > 0.0) {
        fill = frost_fill(fill, canvas, radius);
    }
    if fill.a > 0 {
        painter.rect_filled(rect, corners, color32(fill));
    }
    let mut edges = resolved_edges(thickness, if interactive { 1.0 } else { 0.0 });
    let mut stroke = theme.resolve_token(border, canvas).unwrap_or(theme.border);
    if active {
        stroke = theme.accent_hover;
        if edges[0] < 1.5 {
            edges = [1.5, 1.5, 1.5, 1.5];
        }
    } else if interactive && thickness.is_none() && background.trim().is_empty() {
        stroke = theme.border.with_alpha(theme.border.a.clamp(28, 70));
    }
    paint_edges(&painter, rect, corners, edges, stroke, scale);
}

fn frost_fill(fill: Rgba, canvas: Rgba, blur: f64) -> Rgba {
    let amount = (blur / 64.0).clamp(0.0, 1.0);
    let base = if fill.a == 0 { canvas } else { fill };
    let lifted = mix(base, Rgba::rgb(255, 255, 255), 0.08 + 0.10 * amount);
    let alpha = ((f64::from(base.a) / 255.0) * (0.72 + 0.18 * amount) * 255.0)
        .round()
        .clamp(40.0, 230.0) as u8;
    lifted.with_alpha(alpha.max(base.a.saturating_sub(20)))
}

fn paint_edges(
    painter: &egui::Painter,
    rect: egui::Rect,
    corners: egui::CornerRadius,
    edges: [f64; 4],
    color: Rgba,
    scale: f32,
) {
    if color.a == 0 {
        return;
    }
    let top = (edges[0] as f32 * scale).max(0.0);
    let right = (edges[1] as f32 * scale).max(0.0);
    let bottom = (edges[2] as f32 * scale).max(0.0);
    let left = (edges[3] as f32 * scale).max(0.0);
    if top <= 0.0 && right <= 0.0 && bottom <= 0.0 && left <= 0.0 {
        return;
    }
    let uniform =
        (top - right).abs() < 0.05 && (top - bottom).abs() < 0.05 && (top - left).abs() < 0.05;
    if uniform {
        painter.rect_stroke(
            rect,
            corners,
            egui::Stroke::new(top, color32(color)),
            egui::StrokeKind::Inside,
        );
        return;
    }
    let stroke = |width: f32| egui::Stroke::new(width, color32(color));
    if top > 0.0 {
        painter.line_segment([rect.left_top(), rect.right_top()], stroke(top));
    }
    if right > 0.0 {
        painter.line_segment([rect.right_top(), rect.right_bottom()], stroke(right));
    }
    if bottom > 0.0 {
        painter.line_segment([rect.left_bottom(), rect.right_bottom()], stroke(bottom));
    }
    if left > 0.0 {
        painter.line_segment([rect.left_top(), rect.left_bottom()], stroke(left));
    }
}

fn corner_radius(
    radius: Option<&gazer_core::page::PageBox>,
    rect: egui::Rect,
    scale: f32,
) -> egui::CornerRadius {
    let raw = resolved_corners(radius, 8.0);
    let max = (rect.width().min(rect.height()) * 0.5).max(0.0);
    let fit = |value: f64| ((value as f32) * scale).clamp(0.0, max).round() as u8;
    egui::CornerRadius {
        nw: fit(raw[0]),
        ne: fit(raw[1]),
        se: fit(raw[2]),
        sw: fit(raw[3]),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_chip_content(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    target: &BoardTarget,
    rect: egui::Rect,
    caption: &str,
    fg: Rgba,
    theme: &Theme,
    scale: f32,
    _row: bool,
) {
    let style = target.text_style.trim().to_ascii_lowercase();
    if style == "section" {
        let bar = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 10.0 * scale, rect.center().y),
            egui::vec2(4.0 * scale, 14.0 * scale),
        );
        painter.rect_filled(bar, 2.0, color32(theme.accent));
        paint_fitted_text(
            painter,
            rect.with_min_x(rect.left() + 16.0 * scale),
            caption,
            13.0 * scale,
            10.0 * scale,
            color32(theme.text),
            true,
            false,
        );
        return;
    }
    let placement = live_placement(target, rect);
    let has_icon = !target.icon.is_empty();
    let has_label = !caption.is_empty();
    if has_icon {
        let tint = if target.icon_tint.trim().is_empty() {
            fg
        } else {
            theme
                .resolve_token(&target.icon_tint, theme.bg_main)
                .unwrap_or(fg)
        };
        let icon = icons::icon_rect(rect, &placement, has_label, scale);
        icons.paint(ctx, painter, &target.icon, icon, tint);
    }
    if has_label {
        let text_box = icons::label_rect(rect, &placement, has_icon, scale);
        let (start, min, bold, mono) = type_metrics(&style, scale);
        paint_fitted_text(
            painter,
            text_box,
            caption,
            start,
            min,
            color32(
                if style == "caption" && target.foreground.trim().is_empty() {
                    theme.text_secondary
                } else {
                    fg
                },
            ),
            bold,
            mono,
        );
        if !target.caption.is_empty() && target.caption != caption {
            let cap = egui::Rect::from_min_max(
                egui::pos2(text_box.left(), text_box.center().y + 2.0 * scale),
                text_box.max,
            );
            paint_fitted_text(
                painter,
                cap,
                &target.caption,
                12.0 * scale,
                9.0 * scale,
                color32(theme.text_secondary),
                false,
                false,
            );
        } else if !target.caption.is_empty() && caption == target.label {
            let cap = egui::Rect::from_min_max(
                egui::pos2(rect.left() + 6.0 * scale, rect.bottom() - 18.0 * scale),
                egui::pos2(rect.right() - 6.0 * scale, rect.bottom() - 4.0 * scale),
            );
            paint_fitted_text(
                painter,
                cap,
                &target.caption,
                12.0 * scale,
                9.0 * scale,
                color32(theme.text_secondary),
                false,
                false,
            );
        }
    } else if !target.caption.is_empty() {
        paint_fitted_text(
            painter,
            rect.shrink(6.0 * scale),
            &target.caption,
            12.0 * scale,
            9.0 * scale,
            color32(theme.text_secondary),
            false,
            false,
        );
    }
}

fn live_placement(target: &BoardTarget, rect: egui::Rect) -> String {
    if target.icon.is_empty() {
        return String::new();
    }
    if target.label.is_empty() {
        return "center".to_string();
    }
    let style = target.text_style.trim().to_ascii_lowercase();
    if style == "row" || style == "title" {
        return "left".to_string();
    }
    if rect.height() >= 52.0 && rect.width() >= 40.0 {
        "above".to_string()
    } else {
        "left".to_string()
    }
}

fn type_metrics(style: &str, scale: f32) -> (f32, f32, bool, bool) {
    match style {
        "caption" => (12.0 * scale, 9.0 * scale, false, false),
        "body" => (18.0 * scale, 11.0 * scale, false, false),
        "subtitle" => (20.0 * scale, 11.0 * scale, true, false),
        "title" | "heading" => (24.0 * scale, 12.0 * scale, true, false),
        "key" => (22.0 * scale, 10.0 * scale, false, false),
        "mono" => (16.0 * scale, 10.0 * scale, false, true),
        "section" => (13.0 * scale, 10.0 * scale, true, false),
        _ => (14.0 * scale, 10.0 * scale, true, false),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_fitted_text(
    painter: &egui::Painter,
    rect: egui::Rect,
    text: &str,
    start: f32,
    min: f32,
    color: egui::Color32,
    _bold: bool,
    mono: bool,
) {
    if text.is_empty() || rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let font_id = |size: f32| {
        if mono {
            egui::FontId::monospace(size)
        } else {
            egui::FontId::proportional(size)
        }
    };
    let px = fit_font_px(start, min, text, rect.width(), rect.height(), |size| {
        let galley = painter.layout(text.to_owned(), font_id(size), color, rect.width());
        (galley.size().x, galley.size().y)
    });
    let galley = painter.layout(text.to_owned(), font_id(px), color, rect.width());
    let pos = egui::pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(pos, galley, color);
}

/// Shrink `start` until wrapped text fits in the box, matching Qt `fitFontPx`.
pub(crate) fn fit_font_px(
    start: f32,
    min: f32,
    _text: &str,
    width: f32,
    height: f32,
    mut measure: impl FnMut(f32) -> (f32, f32),
) -> f32 {
    let min = min.max(1.0);
    let mut lo = min;
    let mut hi = start.max(min);
    let fits = |size: f32, measure: &mut dyn FnMut(f32) -> (f32, f32)| {
        let (w, h) = measure(size);
        w <= width + 0.5 && h <= height + 0.5
    };
    if fits(hi, &mut measure) {
        return hi;
    }
    for _ in 0..12 {
        let mid = (lo + hi) * 0.5;
        if fits(mid, &mut measure) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo.max(min)
}

#[allow(clippy::too_many_arguments)]
fn paint_toggle(
    painter: &egui::Painter,
    rect: egui::Rect,
    label: &str,
    fg: Rgba,
    theme: &Theme,
    canvas: Rgba,
    on: bool,
    scale: f32,
) {
    let pad = 10.0 * scale;
    let mut h = (rect.height() * 0.42).clamp(14.0 * scale, 22.0 * scale);
    if rect.height() < h + 8.0 * scale {
        h = (rect.height() - 8.0 * scale).max(8.0 * scale);
    }
    let mut w = h * 1.8;
    let max_track = (rect.width() - pad * 2.0 - 8.0 * scale).max(0.0);
    if w > max_track {
        w = max_track;
        h = w / 1.8;
    }
    let track = egui::Rect::from_min_size(
        egui::pos2(rect.right() - pad - w, rect.center().y - h * 0.5),
        egui::vec2(w, h),
    );
    let fill = if on {
        theme.accent
    } else {
        mix(canvas, Rgba::rgb(255, 255, 255), 0.2)
    };
    painter.rect_filled(track, h * 0.5, color32(fill));
    let d = (h - 6.0 * scale).max(8.0 * scale);
    let x = if on {
        track.right() - d - 3.0 * scale
    } else {
        track.left() + 3.0 * scale
    };
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(x, track.center().y - d * 0.5), egui::vec2(d, d)),
        d * 0.5,
        color32(contrast_on(fill)),
    );
    if !label.is_empty() {
        let text = rect
            .with_max_x(track.left() - 8.0 * scale)
            .shrink(4.0 * scale);
        paint_fitted_text(
            painter,
            text,
            label,
            13.0 * scale,
            10.0 * scale,
            color32(fg),
            true,
            false,
        );
    }
}

fn paint_choice_radio(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    on: bool,
    scale: f32,
) {
    let d = (rect.width().min(rect.height()) * 0.28).clamp(12.0 * scale, 22.0 * scale);
    if rect.width() < d + 16.0 * scale {
        return;
    }
    let outer = egui::Rect::from_center_size(
        egui::pos2(rect.right() - d * 0.5 - 10.0 * scale, rect.center().y),
        egui::vec2(d, d),
    );
    let ring = if on {
        theme.accent
    } else {
        theme.text_secondary
    };
    painter.circle_stroke(
        outer.center(),
        d * 0.5,
        egui::Stroke::new(1.6 * scale, color32(ring)),
    );
    if on {
        painter.circle_filled(outer.center(), d * 0.22, color32(ring));
    }
}

fn paint_lock_radio(painter: &egui::Painter, rect: egui::Rect, color: Rgba, scale: f32) {
    let d = (rect.width().min(rect.height()) * 0.22).clamp(8.0 * scale, 16.0 * scale);
    let center = egui::pos2(
        rect.right() - d * 0.5 - 3.5 * scale,
        rect.top() + d * 0.5 + 3.5 * scale,
    );
    painter.circle_stroke(
        center,
        d * 0.5,
        egui::Stroke::new(1.3 * scale, color32(color)),
    );
    painter.circle_filled(center, d * 0.22, color32(color));
}

#[allow(clippy::too_many_arguments)]
fn paint_swatch(
    painter: &egui::Painter,
    rect: egui::Rect,
    target: &BoardTarget,
    theme: &Theme,
    canvas: Rgba,
    on: bool,
    rounded: bool,
    scale: f32,
) {
    let fill = theme
        .resolve_token(&target.background, canvas)
        .unwrap_or(theme.accent);
    let ink = contrast_on(fill);
    if rounded {
        let pad = (rect.width().min(rect.height()) * 0.06).clamp(1.5 * scale, 5.0 * scale);
        let well = rect.shrink(pad);
        let rad = (well.width().min(well.height()) * 0.28).clamp(3.0 * scale, 10.0 * scale);
        painter.rect_filled(well, rad, color32(fill));
        painter.rect_stroke(
            well,
            rad,
            egui::Stroke::new(if on { 2.4 * scale } else { 1.0 * scale }, color32(ink)),
            egui::StrokeKind::Inside,
        );
    } else {
        let pad = (rect.width().min(rect.height()) * 0.14).clamp(4.0 * scale, 16.0 * scale);
        let d = (rect.width().min(rect.height()) - 2.0 * pad).max(8.0 * scale);
        painter.circle_filled(rect.center(), d * 0.5, color32(fill));
        painter.circle_stroke(
            rect.center(),
            d * 0.5,
            egui::Stroke::new(if on { 2.4 * scale } else { 1.0 * scale }, color32(ink)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_tab(
    painter: &egui::Painter,
    rect: egui::Rect,
    target: &BoardTarget,
    caption: &str,
    theme: &Theme,
    canvas: Rgba,
    selected: bool,
    progress: f32,
    scale: f32,
) {
    let fill = theme.resolve_fill(&target.background, canvas, false, selected);
    if selected {
        painter.rect_filled(
            rect.shrink(4.0 * scale),
            corner_radius(target.radius.as_ref(), rect, scale),
            color32(fill),
        );
    }
    let fg = if selected {
        theme.readable_foreground(fill, &target.foreground, canvas)
    } else {
        theme.text_secondary
    };
    paint_fitted_text(
        painter,
        rect.shrink(8.0 * scale),
        caption,
        14.0 * scale,
        11.0 * scale,
        color32(fg),
        selected,
        false,
    );
    let bar_t = if selected { 1.0 } else { progress };
    if bar_t > 0.01 {
        let max_w = (rect.width() - 36.0 * scale).max(24.0 * scale);
        let bar_w = max_w * bar_t;
        let bar = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.bottom() - 7.0 * scale),
            egui::vec2(bar_w, if selected { 3.0 * scale } else { 2.0 * scale }),
        );
        painter.rect_filled(bar, 1.5 * scale, color32(theme.accent));
    }
}

fn paint_slider(painter: &egui::Painter, rect: egui::Rect, theme: &Theme, label: &str, scale: f32) {
    let t = label
        .trim()
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()
        .map(|n| (n / 100.0).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let track_h = (rect.height() * 0.42).clamp(10.0 * scale, 22.0 * scale);
    let track = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(rect.width() - 12.0 * scale, track_h),
    );
    painter.rect_filled(track, track_h * 0.5, color32(theme.bg_main));
    let mut filled = track;
    filled.set_right(track.left() + track.width() * t);
    painter.rect_filled(filled, track_h * 0.5, color32(theme.accent));
    let thumb_x = track.left() + track.width() * t;
    painter.circle_filled(
        egui::pos2(thumb_x, track.center().y),
        track_h * 0.55,
        color32(theme.bg_main),
    );
    painter.circle_stroke(
        egui::pos2(thumb_x, track.center().y),
        track_h * 0.55,
        egui::Stroke::new(2.0 * scale, egui::Color32::WHITE),
    );
}

fn paint_scrollbar(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: &Theme,
    caption: &str,
    scale: f32,
) {
    let parts: Vec<i32> = caption
        .split(',')
        .filter_map(|part| part.trim().parse().ok())
        .collect();
    let (offset, visible, total) = if parts.len() >= 3 {
        (parts[0], parts[1], parts[2])
    } else {
        (0, 1, 1)
    };
    let t = if total <= visible {
        0.0
    } else {
        (offset as f32 / (total - visible) as f32).clamp(0.0, 1.0)
    };
    let w = (rect.width() * 0.42).clamp(10.0 * scale, 28.0 * scale);
    let inset = (rect.height() * 0.04).clamp(6.0 * scale, 12.0 * scale);
    let track = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(w, (rect.height() - inset * 2.0).max(w)),
    );
    let frac = if total <= 0 || visible <= 0 {
        1.0
    } else {
        (visible as f32 / total as f32).clamp(0.0, 1.0)
    };
    let thumb_h = (track.height() * frac).clamp((w * 1.8).max(28.0 * scale), track.height());
    let thumb = egui::Rect::from_min_size(
        egui::pos2(track.left(), track.top() + (track.height() - thumb_h) * t),
        egui::vec2(track.width(), thumb_h),
    );
    painter.rect_filled(track, w * 0.5, color32(theme.bg_main));
    painter.rect_filled(thumb, w * 0.5, color32(theme.accent));
}

fn control_mark(rect: egui::Rect) -> f32 {
    (rect.width() * 0.22)
        .min(rect.height() * 0.85)
        .clamp(28.0, 56.0)
}

fn color32(color: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// Draw a page into `viewport`, scaled to fit, with the same surfaces and chips as the live board.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_preview(
    ctx: &egui::Context,
    painter: &egui::Painter,
    viewport: egui::Rect,
    page: &PageDocument,
    shown: &[i32],
    screen: BoardScreen,
    icons: &mut Icons,
) {
    if viewport.width() <= 0.0
        || viewport.height() <= 0.0
        || screen.width <= 0.0
        || screen.height <= 0.0
    {
        return;
    }
    let layout = layout_scene(page, screen, shown, &|_| false, false);
    let scale = ((viewport.width() as f64 / screen.width)
        .min(viewport.height() as f64 / screen.height)) as f32;
    let fitted = egui::vec2(screen.width as f32 * scale, screen.height as f32 * scale);
    let origin = egui::pos2(
        viewport.min.x + (viewport.width() - fitted.x) * 0.5,
        viewport.min.y + (viewport.height() - fitted.y) * 0.5,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(origin, fitted),
        0.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );
    let theme = Theme::default();
    for page_id in page_paint_order(&layout) {
        let canvas = page_canvas(&layout, &page_id, &theme);
        for shell in [false, true] {
            for surface in layout
                .surfaces
                .iter()
                .filter(|s| s.page_id == page_id && s.shell == shell)
            {
                paint_surface(painter, origin, surface, &theme, canvas, scale);
            }
            for target in layout
                .targets
                .iter()
                .filter(|t| t.page_id == page_id && t.shell == shell)
            {
                paint_preview_target(ctx, painter, origin, target, scale, &theme, canvas, icons);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_preview_target(
    ctx: &egui::Context,
    painter: &egui::Painter,
    origin: egui::Pos2,
    target: &BoardTarget,
    scale: f32,
    theme: &Theme,
    canvas: Rgba,
    icons: &mut Icons,
) {
    paint_target(
        ctx,
        painter,
        origin,
        target,
        scale,
        0.0,
        &target.label,
        theme,
        canvas,
        false,
        false,
        icons,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_dwell_step_is_shorter() {
        let mut clock = GazeClock::default();
        let aimed = Aimed {
            id: "a".to_string(),
            scan_ms: 0,
            steps: vec![800, 200],
        };
        clock.poll(Some(&aimed), 0.0);
        assert!(matches!(clock.poll(Some(&aimed), 0.8), GazeTick::Fire));
        assert!(matches!(
            clock.poll(Some(&aimed), 0.8),
            GazeTick::Progress(_)
        ));
        assert!(matches!(clock.poll(Some(&aimed), 1.05), GazeTick::Fire));
    }

    #[test]
    fn suspend_keeps_exempt_chips_and_blocks_the_rest() {
        let page = gazer_core::page::load_page_file(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../resources/layouts/main.xml"),
        )
        .unwrap();
        let layout = layout_scene(
            &page,
            BoardScreen::new(1920.0, 1080.0),
            &page.show_layers,
            &|_| false,
            true,
        );
        let show = layout
            .targets
            .iter()
            .find(|target| target.id == "show")
            .unwrap();
        assert!(show.suspend_exempt);
        assert!(live_target(show, true));
        let sleep = layout
            .targets
            .iter()
            .find(|target| target.id == "sleep")
            .unwrap();
        assert!(sleep.suspend_exempt);
        assert!(live_target(sleep, true));

        let keyboard = gazer_core::page::load_page_file(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../resources/layouts/qwerty_main.xml"),
        )
        .unwrap();
        let keys = layout_scene(
            &keyboard,
            BoardScreen::new(1920.0, 1080.0),
            &keyboard.show_layers,
            &|_| false,
            true,
        );
        let letter = keys
            .targets
            .iter()
            .find(|target| target.interactive || !target.suspend_exempt)
            .unwrap();
        assert!(!letter.suspend_exempt);
        assert!(!live_target(letter, true));
        assert!(!letter.interactive);
    }

    #[test]
    fn visible_when_reads_expanded_and_dwell_suspend() {
        let xml = r#"
            <Page id="when">
              <Grid id="board" rows="2" columns="2" size="400,200">
                <Button id="open" label="Open" visibleWhen="expanded"/>
                <Button id="closed" label="Closed" visibleWhen="!expanded"/>
                <Button id="paused" label="Paused" visibleWhen="dwellSuspend"/>
                <Button id="live" label="Live" visibleWhen="!dwellSuspend"/>
              </Grid>
            </Page>
        "#;
        let page = gazer_core::page::load_page_xml(xml).unwrap();
        let screen = BoardScreen::new(1920.0, 1080.0);
        let collapsed = layout_scene(&page, screen, &page.show_layers, &|key| key == "x", false);
        let ids: Vec<_> = collapsed
            .targets
            .iter()
            .map(|target| target.id.as_str())
            .collect();
        assert!(ids.contains(&"closed"));
        assert!(ids.contains(&"live"));
        assert!(!ids.contains(&"open"));
        assert!(!ids.contains(&"paused"));

        let open = layout_scene(
            &page,
            screen,
            &page.show_layers,
            &|key| key == "expanded",
            false,
        );
        let ids: Vec<_> = open
            .targets
            .iter()
            .map(|target| target.id.as_str())
            .collect();
        assert!(ids.contains(&"open"));
        assert!(!ids.contains(&"closed"));

        let paused = layout_scene(
            &page,
            screen,
            &page.show_layers,
            &|key| key == "dwellSuspend",
            false,
        );
        let ids: Vec<_> = paused
            .targets
            .iter()
            .map(|target| target.id.as_str())
            .collect();
        assert!(ids.contains(&"paused"));
        assert!(!ids.contains(&"live"));
    }

    #[test]
    fn per_corner_and_per_edge_boxes_convert() {
        let radius = gazer_core::page::PageBox {
            values: vec![900.0, 900.0, 0.0, 0.0],
        };
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 100.0));
        let corners = corner_radius(Some(&radius), rect, 1.0);
        assert_eq!(corners.nw, 50);
        assert_eq!(corners.ne, 50);
        assert_eq!(corners.se, 0);
        assert_eq!(corners.sw, 0);
        let edges = gazer_core::page::resolved_edges(
            Some(&gazer_core::page::PageBox {
                values: vec![4.0, 1.0, 0.0, 2.0],
            }),
            1.0,
        );
        assert_eq!(edges, [4.0, 1.0, 0.0, 2.0]);
    }

    #[test]
    fn fit_to_box_shrinks_until_the_label_fits() {
        let px = fit_font_px(24.0, 10.0, "Settings", 120.0, 24.0, |size| {
            (size * 8.0, size * 1.2)
        });
        assert!(px < 24.0);
        assert!(px >= 10.0);
        assert!(px * 8.0 <= 120.5);
        let clamped = fit_font_px(24.0, 10.0, "Settings", 40.0, 16.0, |size| {
            (size * 8.0, size * 1.2)
        });
        assert_eq!(clamped, 10.0);
        let roomy = fit_font_px(18.0, 10.0, "OK", 80.0, 40.0, |size| (size * 2.0, size));
        assert_eq!(roomy, 18.0);
    }
}
