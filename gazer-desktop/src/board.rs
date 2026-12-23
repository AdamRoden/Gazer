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
use crate::icons::Icons;
use crate::inject;
use crate::pages::PageStack;
use crate::session::Session;

<<<<<<< HEAD
use gazer_core::page::{
    hit_board_scene, hit_gaze_scene, layout_scene, BoardLayout, BoardRect, BoardScreen,
    BoardSurface, BoardTarget, PageDocument,
};
=======
use gazer_core::page::{hit_board, hit_gaze, layout_page, BoardScreen, BoardTarget, PageDocument};
>>>>>>> origin/master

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
<<<<<<< HEAD
        paint_layout(
            ui,
            &painter,
            viewport.min,
            &layout,
            &gaze_id,
            tick,
            &self.session,
            &mut self.icons,
            &mut self.painted,
        );
=======
        for target in &targets {
            self.painted.push(chip_rect(viewport.min, target));
            let mut label = if target.setting_key.is_empty() {
                target.label.clone()
            } else {
                self.session.label(&target.setting_key)
            };
            if !target.bind.is_empty() && self.session.prop(&target.bind) {
                label = format!("● {label}");
            }
            paint_target(
                &painter,
                viewport.min,
                target,
                1.0,
                fill_for(&gaze_id, &aim_key(target), tick),
                &label,
            );
            if !target.icon.is_empty() {
                let chip = chip_rect(viewport.min, target);
                paint_icon(ui.ctx(), &painter, &mut self.icons, target, chip, 1.0);
            }
        }
>>>>>>> origin/master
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

/// Paint one page's surfaces and chips. The editor preview uses the same path.
pub(crate) fn paint_preview(
    ui: &egui::Ui,
    painter: &egui::Painter,
    origin: egui::Pos2,
    page: &PageDocument,
    screen: BoardScreen,
) {
    let layout = layout_scene(page, screen, &page.show_layers, &|_| false, false);
    let session = Session::load();
    let mut icons = Icons::new();
    let mut painted = Vec::new();
    paint_layout(
        ui,
        painter,
        origin,
        &layout,
        "",
        GazeTick::Idle,
        &session,
        &mut icons,
        &mut painted,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_layout(
    ui: &egui::Ui,
    painter: &egui::Painter,
    origin: egui::Pos2,
    layout: &BoardLayout,
    gaze_id: &str,
    tick: GazeTick,
    session: &Session,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
) {
    for page_id in page_paint_order(layout) {
        paint_page_layer(
            ui, painter, origin, layout, &page_id, false, gaze_id, tick, session, icons, painted,
        );
        paint_page_layer(
            ui, painter, origin, layout, &page_id, true, gaze_id, tick, session, icons, painted,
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
    ui: &egui::Ui,
    painter: &egui::Painter,
    origin: egui::Pos2,
    layout: &BoardLayout,
    page_id: &str,
    shell: bool,
    gaze_id: &str,
    tick: GazeTick,
    session: &Session,
    icons: &mut Icons,
    painted: &mut Vec<egui::Rect>,
) {
    for surface in &layout.surfaces {
        if surface.page_id == page_id && surface.shell == shell {
            painted.push(surface_rect(origin, surface));
            paint_surface(painter, origin, surface);
        }
    }
    for target in &layout.targets {
        if target.page_id != page_id || target.shell != shell {
            continue;
        }
        painted.push(chip_rect(origin, target));
        let mut label = if target.setting_key.is_empty() {
            target.label.clone()
        } else {
            session.label(&target.setting_key)
        };
        if !target.bind.is_empty() && session.prop(&target.bind) {
            label = format!("● {label}");
        }
        paint_target(
            painter,
            origin,
            target,
            fill_for(gaze_id, &aim_key(target), tick),
            &label,
        );
        if !target.icon.is_empty() {
            let chip = chip_rect(origin, target);
            let icon_rect = if target.label.is_empty() {
                chip.shrink(10.0)
            } else {
                chip.with_max_y(chip.center().y)
            };
            icons.paint(ui.ctx(), painter, &target.icon, icon_rect);
        }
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
    egui::Rect::from_min_size(
        origin + egui::vec2(surface.rect.x as f32, surface.rect.y as f32),
        egui::vec2(surface.rect.w as f32, surface.rect.h as f32),
    )
}

fn clip_rect(origin: egui::Pos2, clip: BoardRect) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(clip.x as f32, clip.y as f32),
        egui::vec2(clip.w as f32, clip.h as f32),
    )
}

fn paint_surface(painter: &egui::Painter, origin: egui::Pos2, surface: &BoardSurface) {
    let painter = match surface.clip {
        Some(clip) => painter.with_clip_rect(clip_rect(origin, clip)),
        None => painter.clone(),
    };
    let rect = surface_rect(origin, surface);
    let radius = corner_radius(surface.radius.as_ref());
    if !surface.background.is_empty() {
        painter.rect_filled(rect, radius, fill_color(&surface.background));
    }
    let thickness = surface
        .thickness
        .as_ref()
        .and_then(|box_| box_.values.first().copied())
        .unwrap_or(0.0) as f32;
    if thickness > 0.0 {
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(thickness, fill_color(&surface.border_color)),
            egui::StrokeKind::Inside,
        );
    }
}

fn paint_target(
    painter: &egui::Painter,
    origin: egui::Pos2,
    target: &BoardTarget,
    scale: f32,
    progress: f32,
    caption: &str,
) {
<<<<<<< HEAD
    let painter = match target.clip {
        Some(clip) => painter.with_clip_rect(clip_rect(origin, clip)),
        None => painter.clone(),
    };
    let rect = chip_rect(origin, target);
    painter.rect_filled(rect, 8.0, fill_color(&target.background));
=======
    let rect = chip_rect_scaled(origin, target, scale);
    let radius = 8.0 * scale;
    painter.rect_filled(rect, radius, fill_color(&target.background));
>>>>>>> origin/master
    if progress > 0.0 {
        let alpha = (progress * 120.0).clamp(0.0, 120.0) as u8;
        painter.rect_filled(rect, radius, egui::Color32::from_white_alpha(alpha));
    }
    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, egui::Color32::from_white_alpha(40)),
        egui::StrokeKind::Inside,
    );
    if !caption.is_empty() {
        let at = if target.icon.is_empty() {
            rect.center()
        } else {
            rect.center() + egui::vec2(0.0, rect.height() * 0.22)
        };
        painter.text(
            at,
            egui::Align2::CENTER_CENTER,
            caption,
            egui::FontId::proportional((14.0 * scale).max(8.0)),
            text_color(&target.foreground),
        );
    }
}

<<<<<<< HEAD
fn corner_radius(radius: Option<&gazer_core::page::PageBox>) -> f32 {
    radius
        .and_then(|box_| box_.values.first().copied())
        .unwrap_or(8.0) as f32
=======
fn paint_icon(
    ctx: &egui::Context,
    painter: &egui::Painter,
    icons: &mut Icons,
    target: &BoardTarget,
    chip: egui::Rect,
    scale: f32,
) {
    let icon_rect = if target.label.is_empty() {
        chip.shrink(10.0 * scale)
    } else {
        chip.with_max_y(chip.center().y)
    };
    icons.paint(ctx, painter, &target.icon, icon_rect);
}

/// Draw a page into `viewport`, scaled to fit, with the same chips as the live board.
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
    let targets = layout_page(page, screen, shown);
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
    for target in &targets {
        paint_target(painter, origin, target, scale, 0.0, &target.label);
        if !target.icon.is_empty() {
            let chip = chip_rect_scaled(origin, target, scale);
            paint_icon(ctx, painter, icons, target, chip, scale);
        }
    }
>>>>>>> origin/master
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
}
