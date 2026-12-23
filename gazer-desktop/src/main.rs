//! Scratch Speak surface for the Qt-to-egui move.
//!
//! The shipped Windows app is still Qt. This binary calls the shared crates
//! directly, with no cxx bridge.

mod actions;
mod assist;
mod board;
mod commands;
mod dll;
mod editor;
mod gaze;
mod guard;
mod harper;
mod head;
mod icons;
mod inject;
mod lexicon;
mod overlay;
mod overlays;
mod pages;
mod phrase;
mod session;
mod settings;
mod speak;
mod theme;
mod tts;
mod vigem;

use eframe::egui;

fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--guard") {
        guard::watch();
        return Ok(());
    }
    guard::spawn();
    let (width, height) = overlay::primary_points();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gazer")
            .with_position([0.0, 0.0])
            .with_inner_size([width, height])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top(),
        ..Default::default()
    };
    eframe::run_native(
        "Gazer",
        options,
        Box::new(|_cc| Ok(Box::new(SpeakApp::new()))),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Speak,
    Editor,
    Settings,
}

struct SpeakApp {
    speak: speak::SpeakPane,
    board: board::BoardView,
    surface: Surface,
    editor: editor::PageEditor,
    overlay: overlay::Overlay,
}

impl SpeakApp {
    fn new() -> Self {
        let speak = speak::SpeakPane::open();
        let mut board = board::BoardView::load_dock();
        board.apply_desktop(speak.desktop());
        Self {
            speak,
            board,
            surface: Surface::Speak,
            editor: editor::PageEditor::open(),
            overlay: overlay::Overlay::new(),
        }
    }
}

impl Drop for SpeakApp {
    fn drop(&mut self) {
        crate::guard::clear();
    }
}

impl eframe::App for SpeakApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let editor = self.surface == Surface::Editor;
        let mut tools_window = egui::Window::new("Gazer")
            .default_pos([16.0, 16.0])
            .default_width(if editor { 980.0 } else { 440.0 })
            .resizable(true);
        if editor {
            tools_window = tools_window.min_width(860.0).min_height(560.0);
        }
        let tools = tools_window.show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.surface == Surface::Speak, "Speak")
                    .clicked()
                {
                    self.surface = Surface::Speak;
                }
                if ui
                    .selectable_label(self.surface == Surface::Editor, "Editor")
                    .clicked()
                {
                    self.surface = Surface::Editor;
                }
                if ui
                    .selectable_label(self.surface == Surface::Settings, "Settings")
                    .clicked()
                {
                    self.surface = Surface::Settings;
                }
                if ui.button("Close").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            match self.surface {
                Surface::Speak => self.speak.ui(ui),
                Surface::Editor => self.editor.ui(ui),
                Surface::Settings => self.speak.settings_ui(ui),
            }
        });
        if let Some(page) = self.editor.take_live_page() {
            self.board.load_live_page(page);
            self.surface = Surface::Speak;
        }
        if self.board.take_open_editor() {
            self.surface = Surface::Editor;
        }
        if self.surface == Surface::Settings {
            if self.speak.take_head_action() == crate::settings::HeadFormAction::Recenter {
                if let Some(head) = self.board.recenter_head() {
                    self.speak.set_head(head);
                }
            }
            self.board.apply_desktop(self.speak.desktop());
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let now = ui.input(|input| input.time);
                let spans = self.speak.lint_spans(now);
                self.board.set_lint_spans(spans);
                let phrase = self.speak.phrase_mut();
                self.board.ui(ui, phrase);
            });
        let mut visible = Vec::new();
        if let Some(tools) = tools {
            visible.push(tools.response.rect.expand(8.0));
        }
        visible.extend(self.board.painted().iter().copied());
        self.overlay.apply(&visible, ui.ctx().pixels_per_point());
    }
}
