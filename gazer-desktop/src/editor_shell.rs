//! Menus, toolbar, shortcuts, and the add palette.

use eframe::egui;

use super::doc::{self, AddKind, Selection};
use super::tree;
use super::{page_layers, PageEditor, STARTER_XML};

impl PageEditor {
    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    self.new_page();
                    ui.close();
                }
                if ui.button("Open…").clicked() {
                    self.open_catalog_or_path();
                    ui.close();
                }
                if ui.button("Save").clicked() {
                    self.save(false);
                    ui.close();
                }
                if ui.button("Save As…").clicked() {
                    self.save(true);
                    ui.close();
                }
                if ui.button("Import…").clicked() {
                    self.import_path();
                    ui.close();
                }
                if ui.button("Export…").clicked() {
                    self.export_path();
                    ui.close();
                }
                if ui.button("Close").clicked() {
                    if self.confirm_close() {
                        self.want_close = true;
                    }
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                    .clicked()
                {
                    self.undo_edit();
                    ui.close();
                }
                if ui
                    .add_enabled(!self.redo.is_empty(), egui::Button::new("Redo"))
                    .clicked()
                {
                    self.redo_edit();
                    ui.close();
                }
                if ui.button("Cut").clicked() {
                    self.cut_sel();
                    ui.close();
                }
                if ui.button("Copy").clicked() {
                    self.copy_sel();
                    ui.close();
                }
                if ui
                    .add_enabled(!self.clip.is_empty(), egui::Button::new("Paste"))
                    .clicked()
                {
                    self.paste_sel();
                    ui.close();
                }
                if ui.button("Duplicate").clicked() {
                    self.duplicate_sel();
                    ui.close();
                }
                if ui.button("Delete").clicked() {
                    self.delete_sel();
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                if ui.checkbox(&mut self.show_grid, "Show grid").changed() {
                    ui.close();
                }
                if ui.checkbox(&mut self.test_mode, "Test on canvas").changed() {
                    self.test_hover = None;
                    self.test_progress = 0.0;
                    self.test_started = None;
                    ui.close();
                }
                if ui.button("Fit grid").clicked() {
                    self.fit_grid();
                    ui.close();
                }
                if ui.button("Fit screen").clicked() {
                    self.zoom = 1.0;
                    ui.close();
                }
                if ui.button("Zoom in").clicked() {
                    self.zoom = (self.zoom * 1.15).min(4.0);
                    ui.close();
                }
                if ui.button("Zoom out").clicked() {
                    self.zoom = (self.zoom / 1.15).max(0.25);
                    ui.close();
                }
                if ui.checkbox(&mut self.code_view, "Code view").changed() {
                    ui.close();
                }
                if ui.button("Format XML").clicked() {
                    self.format();
                    ui.close();
                }
            });
            ui.menu_button("Layout", |ui| {
                for (label, kind) in add_kinds() {
                    if ui.button(format!("Add {label}")).clicked() {
                        self.add_kind(kind);
                        ui.close();
                    }
                }
                if ui.button("Add named style").clicked() {
                    self.add_named_style();
                    ui.close();
                }
                if ui.button("Add named dwell").clicked() {
                    self.add_named_dwell();
                    ui.close();
                }
                ui.separator();
                if ui.button("Add row").clicked() {
                    self.add_row();
                    ui.close();
                }
                if ui.button("Add column").clicked() {
                    self.add_column();
                    ui.close();
                }
                if ui.button("Pack grid").clicked() {
                    self.pack_grid();
                    ui.close();
                }
                if ui.button("Reset column spans").clicked() {
                    self.reset_spans();
                    ui.close();
                }
                if ui.button("Align to row").clicked() {
                    self.align_row();
                    ui.close();
                }
                if ui.button("Bring forward").clicked() {
                    self.raise_sel();
                    ui.close();
                }
                if ui.button("Send backward").clicked() {
                    self.lower_sel();
                    ui.close();
                }
                if ui.button("Convert to zone").clicked() {
                    self.convert_sel_to_zone();
                    ui.close();
                }
                if ui.button("Convert to cell").clicked() {
                    self.convert_sel_to_cell();
                    ui.close();
                }
                ui.separator();
                if ui.button("Page properties").clicked() {
                    self.sel = Selection::Page;
                    self.extra.clear();
                    ui.close();
                }
                if ui.button("Edit grid").clicked() {
                    self.select_grid();
                    ui.close();
                }
                if ui.button("Edit dwell").clicked() {
                    self.select_dwell();
                    ui.close();
                }
            });
        });
    }

    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("New").clicked() {
                self.new_page();
            }
            let mut pick = self.stem.clone();
            let picked = egui::ComboBox::from_id_salt("page-layout")
                .selected_text(if pick.is_empty() { "Open…" } else { &pick })
                .show_ui(ui, |ui| {
                    let mut changed = false;
                    for stem in &self.catalog {
                        if ui.selectable_value(&mut pick, stem.clone(), stem).changed() {
                            changed = true;
                        }
                    }
                    changed
                })
                .inner
                .unwrap_or(false);
            if picked {
                self.stem = pick;
                self.load_stem();
            }
            if ui.button("Save").clicked() {
                self.save(false);
            }
            ui.separator();
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                .clicked()
            {
                self.undo_edit();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("Redo"))
                .clicked()
            {
                self.redo_edit();
            }
            ui.separator();
            if ui.button("Test Live").clicked() {
                self.test_live();
            }
            ui.toggle_value(&mut self.test_mode, "Canvas");
            if ui.button("Fit grid").clicked() {
                self.fit_grid();
            }
            if ui.button("Fit").clicked() {
                self.zoom = 1.0;
            }
            if ui.button("−").clicked() {
                self.zoom = (self.zoom / 1.15).max(0.25);
            }
            if ui.button("+").clicked() {
                self.zoom = (self.zoom * 1.15).min(4.0);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
            ui.checkbox(&mut self.show_grid, "Grid");
            self.layer_combo(ui);
            ui.toggle_value(&mut self.code_view, "Code");
        });
        ui.horizontal(|ui| {
            ui.label("Path");
            ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(360.0));
            if ui.button("Open").clicked() {
                self.open_path();
            }
            if ui.button("Save As").clicked() {
                self.save(true);
            }
            if ui.button("Import").clicked() {
                self.import_path();
            }
            if ui.button("Export").clicked() {
                self.export_path();
            }
        });
    }

    fn layer_combo(&mut self, ui: &mut egui::Ui) {
        let layers = self
            .preview
            .preview
            .as_ref()
            .map(page_layers)
            .unwrap_or_else(|| vec![1]);
        let label = if self.layer_filter <= 0 {
            "Shown".to_string()
        } else {
            format!("Layer {}", self.layer_filter)
        };
        egui::ComboBox::from_id_salt("editor-layer")
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.layer_filter, 0, "Shown");
                for layer in layers {
                    ui.selectable_value(&mut self.layer_filter, layer, format!("Layer {layer}"));
                }
            });
    }

    pub(super) fn toolbox(&mut self, ui: &mut egui::Ui) {
        ui.strong("Items");
        ui.horizontal_wrapped(|ui| {
            for (label, kind) in [
                ("Button", AddKind::Button),
                ("Label", AddKind::Label),
                ("Toggle", AddKind::Toggle),
                ("Tab", AddKind::Tab),
                ("Slider", AddKind::Slider),
                ("Zone", AddKind::Zone),
            ] {
                let armed =
                    matches!(self.session, super::canvas::CanvasSession::Place(k) if k == kind);
                if ui.selectable_label(armed, label).clicked() {
                    self.add_kind(kind);
                }
            }
        });
        ui.strong("Structure");
        ui.horizontal_wrapped(|ui| {
            for (label, kind) in [
                ("Grid", AddKind::Grid),
                ("Row", AddKind::Row),
                ("Column", AddKind::Column),
                ("Card", AddKind::Card),
                ("Subgrid", AddKind::Subgrid),
            ] {
                if ui.button(label).clicked() {
                    self.add_kind(kind);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Style").clicked() {
                self.add_named_style();
            }
            if ui.button("Dwell").clicked() {
                self.add_named_dwell();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Cut").clicked() {
                self.cut_sel();
            }
            if ui.button("Copy").clicked() {
                self.copy_sel();
            }
            if ui
                .add_enabled(!self.clip.is_empty(), egui::Button::new("Paste"))
                .clicked()
            {
                self.paste_sel();
            }
            if ui.button("Duplicate").clicked() {
                self.duplicate_sel();
            }
            if ui.button("Delete").clicked() {
                self.delete_sel();
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("editor-tree")
            .show(ui, |ui| {
                tree::tree(ui, self);
            });
    }

    pub(super) fn item_context_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Duplicate").clicked() {
            self.duplicate_sel();
            ui.close();
        }
        if ui.button("Delete").clicked() {
            self.delete_sel();
            ui.close();
        }
        if ui.button("Convert to zone").clicked() {
            self.convert_sel_to_zone();
            ui.close();
        }
        if ui.button("Convert to cell").clicked() {
            self.convert_sel_to_cell();
            ui.close();
        }
        if ui.button("Bring forward").clicked() {
            self.raise_sel();
            ui.close();
        }
        if ui.button("Send backward").clicked() {
            self.lower_sel();
            ui.close();
        }
    }

    pub(super) fn new_page(&mut self) {
        self.load_text(STARTER_XML.to_string(), String::new());
        self.stem.clear();
        self.status = "New page".to_string();
    }

    fn open_catalog_or_path(&mut self) {
        if self.path.trim().is_empty() {
            if let Some(stem) = self.catalog.first().cloned() {
                self.stem = stem;
                self.load_stem();
            }
        } else {
            self.open_path();
        }
    }

    pub(super) fn undo_edit(&mut self) {
        let Some(prev) = self.undo.pop() else {
            return;
        };
        self.redo.push(self.xml.clone());
        self.xml = prev;
        self.revalidate();
        self.status = "Undo".to_string();
    }

    fn redo_edit(&mut self) {
        let Some(next) = self.redo.pop() else {
            return;
        };
        self.undo.push(self.xml.clone());
        self.xml = next;
        self.revalidate();
        self.status = "Redo".to_string();
    }

    fn duplicate_sel(&mut self) {
        let sel = self.sel.clone();
        if matches!(sel, Selection::Page) {
            self.status = "Select a cell or zone to duplicate.".to_string();
            return;
        }
        let mut next = sel.clone();
        self.mutate(|doc| {
            next = doc::duplicate_selected(doc, &sel);
        });
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Duplicated".to_string();
        }
    }

    fn copy_sel(&mut self) {
        let Some(page) = self.check.document.as_ref() else {
            self.status = "Cannot copy: the XML has parse errors.".to_string();
            return;
        };
        let mut clips = Vec::new();
        for id in self.leaf_ids() {
            let sel = if page.find_cell(&id).is_some() {
                Selection::Cell(id)
            } else {
                Selection::Zone(id)
            };
            if let Some(clip) = doc::copy_selected(page, &sel) {
                clips.push(clip);
            }
        }
        if clips.is_empty() {
            self.status = "Select a cell or zone to copy.".to_string();
            return;
        }
        self.clip = clips;
        self.status = "Copied".to_string();
    }

    fn cut_sel(&mut self) {
        self.copy_sel();
        if !self.clip.is_empty() {
            self.delete_sel();
            if self.status == "Deleted" {
                self.status = "Cut".to_string();
            }
        }
    }

    fn paste_sel(&mut self) {
        if self.clip.is_empty() {
            self.status = "Clipboard is empty.".to_string();
            return;
        }
        let clips = self.clip.clone();
        let mut next = Selection::Page;
        self.mutate(|doc| {
            for clip in &clips {
                next = doc::paste_clip(doc, clip);
            }
        });
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Pasted".to_string();
        }
    }

    fn add_named_style(&mut self) {
        let mut next = Selection::Page;
        self.mutate(|doc| next = doc::add_named_style(doc));
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Added style".to_string();
        }
    }

    fn add_named_dwell(&mut self) {
        let mut next = Selection::Page;
        self.mutate(|doc| next = doc::add_named_dwell(doc));
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Added dwell".to_string();
        }
    }

    fn add_row(&mut self) {
        let sel = self.sel.clone();
        self.mutate(|doc| doc::add_grid_row(doc, &sel));
        self.status = "Added row".to_string();
    }

    fn add_column(&mut self) {
        let sel = self.sel.clone();
        self.mutate(|doc| doc::add_grid_column(doc, &sel));
        self.status = "Added column".to_string();
    }

    fn pack_grid(&mut self) {
        self.mutate(doc::pack_grids);
        self.status = "Packed grid".to_string();
    }

    fn reset_spans(&mut self) {
        let ids = self.leaf_ids();
        self.mutate(|doc| doc::reset_col_spans(doc, &ids));
        self.status = "Reset column spans".to_string();
    }

    fn align_row(&mut self) {
        let ids = self.leaf_ids();
        self.mutate(|doc| doc::align_selected_row(doc, &ids));
        self.status = "Aligned row".to_string();
    }

    fn raise_sel(&mut self) {
        let ids = self.leaf_ids();
        self.mutate(|doc| doc::raise_ids(doc, &ids));
        self.status = "Brought forward".to_string();
    }

    fn lower_sel(&mut self) {
        let ids = self.leaf_ids();
        self.mutate(|doc| doc::lower_ids(doc, &ids));
        self.status = "Sent backward".to_string();
    }

    fn convert_sel_to_zone(&mut self) {
        let ids = self.leaf_ids();
        let mut next = Selection::Page;
        self.mutate(|doc| next = doc::convert_to_zone(doc, &ids));
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Converted to zone".to_string();
        }
    }

    fn convert_sel_to_cell(&mut self) {
        let ids = self.leaf_ids();
        let mut next = Selection::Page;
        self.mutate(|doc| next = doc::convert_to_cell(doc, &ids));
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Converted to cell".to_string();
        }
    }

    fn nudge(&mut self, d_row: i32, d_col: i32, free_px: i32) {
        let ids = self.leaf_ids();
        if ids.is_empty() {
            return;
        }
        self.mutate(|doc| doc::nudge_ids(doc, &ids, d_row, d_col, free_px));
        self.status = "Nudged".to_string();
    }

    fn select_grid(&mut self) {
        if matches!(self.sel, Selection::Grid(_)) {
            return;
        }
        if let Some(id) = self
            .check
            .document
            .as_ref()
            .and_then(|page| page.grids.first())
            .map(|grid| grid.id.clone())
        {
            self.sel = Selection::Grid(id);
            self.extra.clear();
        }
    }

    fn select_dwell(&mut self) {
        if let Some(id) = self
            .check
            .document
            .as_ref()
            .and_then(|page| page.dwells.first())
            .map(|(id, _)| id.clone())
        {
            self.sel = Selection::Dwell(id);
        } else {
            self.sel = Selection::Page;
        }
        self.extra.clear();
    }

    pub(super) fn shortcuts(&mut self, ui: &egui::Ui) {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.session = super::canvas::CanvasSession::Idle;
        }
        if !ui.ctx().egui_wants_keyboard_input() {
            let step = if ui.input(|input| input.modifiers.shift) {
                16
            } else {
                1
            };
            if ui.input(|input| input.key_pressed(egui::Key::ArrowLeft)) {
                self.nudge(0, -1, step);
            }
            if ui.input(|input| input.key_pressed(egui::Key::ArrowRight)) {
                self.nudge(0, 1, step);
            }
            if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) {
                self.nudge(-1, 0, step);
            }
            if ui.input(|input| input.key_pressed(egui::Key::ArrowDown)) {
                self.nudge(1, 0, step);
            }
        }
        if ui.input(|input| input.key_pressed(egui::Key::F5)) {
            self.test_live();
        }
        if ui.input(|input| input.key_pressed(egui::Key::F6)) {
            self.test_mode = !self.test_mode;
            self.test_hover = None;
            self.test_progress = 0.0;
            self.test_started = None;
        }
        if ui.input(|input| input.key_pressed(egui::Key::Delete)) {
            self.delete_sel();
        }
        let ctrl = ui.input(|input| input.modifiers.command);
        if !ctrl {
            return;
        }
        let shift = ui.input(|input| input.modifiers.shift);
        if ui.input(|input| input.key_pressed(egui::Key::S)) {
            self.save(shift);
        }
        if ui.input(|input| input.key_pressed(egui::Key::Z)) {
            if shift {
                self.redo_edit();
            } else {
                self.undo_edit();
            }
        }
        if ui.input(|input| input.key_pressed(egui::Key::Y)) {
            self.redo_edit();
        }
        if ui.input(|input| input.key_pressed(egui::Key::N)) {
            self.new_page();
        }
        if ui.input(|input| input.key_pressed(egui::Key::D)) {
            self.duplicate_sel();
        }
        if !ui.ctx().egui_wants_keyboard_input() {
            if ui.input(|input| input.key_pressed(egui::Key::C)) {
                self.copy_sel();
            }
            if ui.input(|input| input.key_pressed(egui::Key::X)) {
                self.cut_sel();
            }
            if ui.input(|input| input.key_pressed(egui::Key::V)) {
                self.paste_sel();
            }
        }
        if ui.input(|input| input.key_pressed(egui::Key::E)) {
            self.code_view = !self.code_view;
        }
        if ui.input(|input| input.key_pressed(egui::Key::Num0)) {
            self.zoom = 1.0;
        }
        if ui.input(|input| {
            input.key_pressed(egui::Key::Equals) || input.key_pressed(egui::Key::Plus)
        }) {
            self.zoom = (self.zoom * 1.15).min(4.0);
        }
        if ui.input(|input| input.key_pressed(egui::Key::Minus)) {
            self.zoom = (self.zoom / 1.15).max(0.25);
        }
        if ui.input(|input| input.key_pressed(egui::Key::CloseBracket)) {
            self.raise_sel();
        }
        if ui.input(|input| input.key_pressed(egui::Key::OpenBracket)) {
            self.lower_sel();
        }
        if ui.input(|input| input.key_pressed(egui::Key::O)) {
            self.open_catalog_or_path();
        }
        if ui.input(|input| input.key_pressed(egui::Key::Num1)) {
            self.fit_grid();
        }
    }
}

fn add_kinds() -> [(&'static str, AddKind); 11] {
    [
        ("button", AddKind::Button),
        ("label", AddKind::Label),
        ("toggle", AddKind::Toggle),
        ("tab", AddKind::Tab),
        ("slider", AddKind::Slider),
        ("zone", AddKind::Zone),
        ("grid", AddKind::Grid),
        ("row", AddKind::Row),
        ("column", AddKind::Column),
        ("card", AddKind::Card),
        ("subgrid", AddKind::Subgrid),
    ]
}
