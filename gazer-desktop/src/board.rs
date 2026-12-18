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

use crate::actions::{self, Phrase, Pointer};
use crate::gaze::{self, Tracker};
use crate::icons::Icons;
use crate::inject;
use crate::pages::PageStack;

use gazer_core::page::{hit_board, hit_gaze, BoardScreen, BoardTarget};

pub struct BoardView {
    stack: PageStack,
    status: String,
    gaze: GazeClock,
    tracker: Tracker,
    painted: Vec<egui::Rect>,
    profile: MappingProfile,
    icons: Icons,
    phrase: Phrase,
    pointer: Pointer,
}

impl BoardView {
    pub fn load_dock() -> Self {
        Self {
            stack: PageStack::load_main(),
            status: "Dock".to_string(),
            gaze: GazeClock::default(),
            tracker: Tracker::start(),
            painted: Vec::new(),
            profile: shipped_profile(),
            icons: Icons::new(),
            phrase: Phrase::new(),
            pointer: Pointer::default(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let viewport = ui.ctx().content_rect();
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click());
        let screen = BoardScreen {
            width: f64::from(viewport.width()),
            height: f64::from(viewport.height()),
        };
        if let Some(error) = self.stack.error() {
            self.painted.clear();
            self.painted
                .push(paint_status(&painter, response.rect.left_top(), error));
            return;
        }
        let phrase = self.phrase.text.clone();
        let targets = self.stack.targets(screen, &phrase);
        let now = ui.input(|input| input.time);
        let aimed = gaze_aim(&self.tracker, &response, viewport, &targets);
        let tick = self.gaze.poll(aimed.as_ref(), now);
        if matches!(tick, GazeTick::Fire) {
            if let Some(hit) = aimed.as_ref().and_then(|aimed| {
                targets.iter().find(|target| aim_key(target) == aimed.id)
            }) {
                if self.activate(hit) {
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
        for target in &targets {
            self.painted.push(chip_rect(viewport.min, target));
            paint_target(
                &painter,
                viewport.min,
                target,
                fill_for(&gaze_id, &aim_key(target), tick),
                &target.label,
            );
            if !target.icon.is_empty() {
                let chip = chip_rect(viewport.min, target);
                let icon_rect = if target.label.is_empty() {
                    chip.shrink(10.0)
                } else {
                    chip.with_max_y(chip.center().y)
                };
                self.icons.paint(ui.ctx(), &painter, &target.icon, icon_rect);
            }
        }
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
        if response.clicked() {
            let Some(pointer) = response.interact_pointer_pos() else {
                return;
            };
            let x = f64::from(pointer.x - viewport.min.x);
            let y = f64::from(pointer.y - viewport.min.y);
            let Some(hit) = hit_board(&targets, x, y) else {
                return;
            };
            if self.activate(hit) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn painted(&self) -> &[egui::Rect] {
        &self.painted
    }

    fn activate(&mut self, hit: &BoardTarget) -> bool {
        use gazer_core::page::BoardEffect;
        let mut notes = Vec::new();
        let mut quit = false;
        for effect in &hit.effects {
            let ran = match effect {
                BoardEffect::Speak => {
                    speak_aloud(&self.phrase.text);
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
                | BoardEffect::CycleScroll => {
                    actions::apply(&mut self.phrase, &mut self.pointer, effect)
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

    fn aim_pixels(&self) -> Option<(i32, i32)> {
        if self.tracker.using_eyes() {
            let (nx, ny) = self.tracker.normalized()?;
            let (width, height) = inject::primary_pixels();
            return Some(actions::gaze_pixels(nx, ny, width, height));
        }
        inject::cursor()
    }
}

fn speak_aloud(text: &str) {
    let text = text.trim().to_string();
    if text.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let mut child = match std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Speak([Console]::In.ReadToEnd())",
            ])
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(_) => return,
        };
        if let Some(stdin) = child.stdin.as_mut() {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    });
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
            id: aim_key(target),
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

fn paint_target(
    painter: &egui::Painter,
    origin: egui::Pos2,
    target: &BoardTarget,
    progress: f32,
    caption: &str,
) {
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
            egui::FontId::proportional(14.0),
            text_color(&target.foreground),
        );
    }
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
