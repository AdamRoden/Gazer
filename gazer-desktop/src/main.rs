//! Borderless overlay that runs the active dock and board.
//!
//! The tools drawer stays hidden until the tray, a CLI flag, a second-instance
//! wake, or a board action opens it.

mod actions;
mod assist;
mod audio_out;
mod board;
mod clipboard;
mod commands;
mod compose;
mod compose_autotype;
mod compose_borrow;
mod compose_commands;
mod crash_dump;
mod dll;
mod editor;
mod eleven_stream;
mod fonts;
mod gaze;
mod guard;
mod harper;
mod head;
mod head_preview;
mod icons;
mod inbound;
mod inject;
mod instance;
mod key_glyphs;
mod lexicon;
mod mp3;
mod overlay;
mod overlays;
mod pages;
mod paths;
mod phrase;
mod phrase_grow;
mod pixel_scroll;
mod session;
mod session_watch;
mod settings;
mod settings_defaults;
mod settings_head;
mod settings_lookto;
mod speak;
mod speech_history;
mod theme;
mod tray;
mod tts;
mod updater;
mod vigem;
mod vigem_installer;
mod voices_catalog;
mod volume;

use eframe::egui;

use crate::instance::Command;
use crate::tray::TrayEvent;

fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--guard") {
        guard::watch();
        return Ok(());
    }
    crash_dump::install();
    let _ = paths::crash_dir();
    let args: Vec<String> = std::env::args().collect();
    let action_payload = inbound::payload_from_args(args.iter().map(String::as_str));
    if !action_payload.is_empty()
        && inbound::send_to_peer(&inbound::forward_payload(args.iter().map(String::as_str))).is_ok()
    {
        return Ok(());
    }
    let startup = instance::command_from_args(args.iter().map(String::as_str));
    let host = match instance::claim(startup) {
        Ok(host) => host,
        Err(error) if instance::is_already_running(&error) => {
            if !action_payload.is_empty() {
                let _ = inbound::send_to_peer(&action_payload);
            }
            return Ok(());
        }
        Err(error) => {
            eprintln!("{error}");
            return Ok(());
        }
    };
    let inbound = inbound::Channel::listen().ok();
    let session = session_watch::Watch::start();
    guard::spawn();
    assist::remember_desktop();
    overlay::install_transparent_window();
    let (width, height) = overlay::primary_points();
    let (origin_x, origin_y) = overlay::host_origin_points();
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gazer")
            .with_position([origin_x, origin_y])
            .with_inner_size([width, height])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false),
        ..Default::default()
    };
    // A Win32 HWND swapchain cannot keep alpha. Present into a DirectComposition
    // visual on DX12 so the transparent clear shows the desktop.
    #[cfg(windows)]
    {
        options.wgpu_options.present_above_child_windows = true;
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup
        {
            setup.instance_descriptor.backends = eframe::egui_wgpu::wgpu::Backends::DX12;
        }
    }
    eframe::run_native(
        "Gazer",
        options,
        Box::new(move |cc| {
            fonts::install(&cc.egui_ctx);
            Ok(Box::new(SpeakApp::new(
                startup,
                host,
                inbound,
                session,
                action_payload,
            )))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Speak,
    Settings,
}

struct SpeakApp {
    speak: speak::SpeakPane,
    board: board::BoardView,
    surface: Surface,
    editor: editor::PageEditor,
    editor_open: bool,
    overlay: overlay::Overlay,
    tools_open: bool,
    tray: tray::Tray,
    host: instance::Host,
    inbound: Option<inbound::Channel>,
    session: session_watch::Watch,
    pending_inbound: String,
    host_monitor: usize,
}

impl SpeakApp {
    fn new(
        startup: Command,
        host: instance::Host,
        inbound: Option<inbound::Channel>,
        session: session_watch::Watch,
        pending_inbound: String,
    ) -> Self {
        let speak = speak::SpeakPane::open();
        let mut board = board::BoardView::load_dock();
        board.apply_desktop(speak.desktop());
        let mut overlay = overlay::Overlay::new();
        overlay.set_capture(capture_mode(&board));
        overlay::set_live_capture(capture_mode(&board));
        let mut app = Self {
            speak,
            board,
            surface: Surface::Speak,
            editor: editor::PageEditor::open(),
            editor_open: false,
            overlay,
            tools_open: false,
            tray: tray::Tray::start(),
            host,
            inbound,
            session,
            pending_inbound,
            host_monitor: overlay::selected_monitor().index,
        };
        app.apply_command(startup);
        app
    }

    fn apply_command(&mut self, command: Command) {
        match command {
            Command::Show => {}
            Command::Tools => {
                self.tools_open = true;
                self.surface = Surface::Speak;
            }
            Command::Editor => {
                self.editor_open = true;
            }
            Command::Settings => {
                self.tools_open = true;
                self.surface = Surface::Settings;
            }
            Command::ToggleSuspend => self.board.toggle_dwell_suspend(),
        }
    }

    fn apply_tray(&mut self, event: TrayEvent, ctx: &egui::Context) {
        match event {
            TrayEvent::ToggleSuspend => self.board.toggle_dwell_suspend(),
            TrayEvent::ToggleTools => {
                self.tools_open = !self.tools_open;
                if self.tools_open {
                    self.surface = Surface::Speak;
                }
            }
            TrayEvent::OpenEditor => {
                self.editor_open = true;
            }
            TrayEvent::OpenSettings => {
                self.tools_open = true;
                self.surface = Surface::Settings;
            }
            TrayEvent::OpenPreview => self.board.open_preview(),
            TrayEvent::OpenLogFolder => {
                let _ = crate::paths::log_dir();
                let _ = std::process::Command::new(if cfg!(windows) {
                    "explorer"
                } else {
                    "xdg-open"
                })
                .arg(crate::paths::log_dir())
                .spawn();
            }
            TrayEvent::RetryTracker => self.board.retry_eye_tracker(),
            TrayEvent::UseMouseTracker => self.board.use_mouse_tracker(),
            TrayEvent::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.tray.try_recv() {
            self.apply_tray(event, ctx);
        }
        while let Some(command) = self.host.try_recv() {
            self.apply_command(command);
        }
        while let Some((_, action)) = self.session.try_recv() {
            self.board.apply_session_action(action);
        }
        if self.session.paused() {
            self.board
                .apply_session_action(session_watch::Action::PauseInject);
        }
        if let Some(channel) = &self.inbound {
            while let Some(payload) = channel.try_recv() {
                self.board.queue_inbound(payload);
            }
        }
        if !self.pending_inbound.is_empty() {
            let payload = std::mem::take(&mut self.pending_inbound);
            self.board.queue_inbound(payload);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }

    fn sync_host_monitor(&mut self, ctx: &egui::Context) {
        let monitor = overlay::selected_monitor();
        if monitor.index == self.host_monitor {
            return;
        }
        self.host_monitor = monitor.index;
        self.overlay.clear_fit();
        let (width, height) = overlay::primary_points();
        let (origin_x, origin_y) = overlay::host_origin_points();
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
            origin_x, origin_y,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
    }

    fn show_page_editor(&mut self, ctx: &egui::Context) {
        if !self.editor_open {
            overlay::release_editor_hwnd();
            return;
        }
        let theme = self.board.theme();
        let builder = egui::ViewportBuilder::default()
            .with_title(self.editor.window_title())
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 600.0])
            .with_decorations(true)
            .with_transparent(false)
            .with_taskbar(true)
            .with_close_button(true)
            .with_window_level(egui::viewport::WindowLevel::Normal);
        let mut close = false;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("gazer-page-editor"),
            builder,
            |ui, _class| {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                        egui::viewport::WindowLevel::Normal,
                    ));
                overlay::place_editor_behind_band();
                if ui.input(|input| input.viewport().close_requested()) {
                    if self.editor.confirm_close() {
                        close = true;
                    } else {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    }
                }
                egui::CentralPanel::default().show(ui, |ui| {
                    self.editor.ui(ui, &theme);
                });
                if self.editor.take_close() {
                    close = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            },
        );
        if close {
            self.editor_open = false;
            overlay::release_editor_hwnd();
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
        self.drain_events(ui.ctx());
        self.sync_host_monitor(ui.ctx());
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) && self.tools_open {
            self.tools_open = false;
        }
        let mut tools_rect = None;
        if self.tools_open {
            let tools = egui::Window::new("Gazer")
                .default_pos([16.0, 16.0])
                .default_width(440.0)
                .resizable(true)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(self.surface == Surface::Speak, "Speak")
                            .clicked()
                        {
                            self.surface = Surface::Speak;
                        }
                        if ui
                            .selectable_label(self.surface == Surface::Settings, "Settings")
                            .clicked()
                        {
                            self.surface = Surface::Settings;
                        }
                        if ui.button("Page editor").clicked() {
                            self.editor_open = true;
                        }
                        if ui.button("Close").clicked() {
                            self.tools_open = false;
                        }
                    });
                    match self.surface {
                        Surface::Speak => self.speak.ui(ui),
                        Surface::Settings => self.speak.settings_ui(ui),
                    }
                });
            if let Some(tools) = tools {
                tools_rect = Some(tools.response.rect.expand(8.0));
            }
        }
        if self.board.take_open_editor() {
            self.editor_open = true;
        }
        self.show_page_editor(ui.ctx());
        if let Some(page) = self.editor.take_live_page() {
            self.board.load_live_page(page);
        }
        if self.board.take_open_settings() {
            self.tools_open = true;
            self.surface = Surface::Settings;
        }
        if self.surface == Surface::Settings {
            if self.speak.take_head_action() == crate::settings::HeadFormAction::Recenter {
                if let Some(head) = self.board.recenter_head() {
                    self.speak.set_head(head);
                }
            }
            self.board.apply_desktop(self.speak.desktop());
            self.overlay.set_capture(capture_mode(&self.board));
            overlay::set_live_capture(capture_mode(&self.board));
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
        if let Some(rect) = tools_rect {
            visible.push(overlay::PaintedRegion::rect(rect));
        }
        visible.extend(self.board.painted().iter().copied());
        self.overlay.apply(&visible, ui.ctx().pixels_per_point());
        if self.tools_open {
            self.overlay.fit_host_to_monitor(ui.ctx());
        } else {
            self.overlay.fit_host_window(ui.ctx(), &visible);
        }
    }
}

fn capture_mode(board: &board::BoardView) -> overlay::CaptureMode {
    overlay::CaptureMode::from_setting(&board.screen_capture())
}
