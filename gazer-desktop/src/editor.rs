//! Page designer: toolbox, canvas, properties, and XML.
//!
//! Save of a shipped layout writes `%AppData%\Gazer\layouts` and never
//! modifies `resources/`. Test Live hands a parsed page to the overlay board.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use eframe::egui;
use gazer_core::page::{write_page_xml, PageDocument, PageGrid};

use crate::icons::Icons;
use crate::pages;

#[path = "editor_canvas.rs"]
mod canvas;
#[path = "editor_doc.rs"]
mod doc;
#[path = "editor_place.rs"]
mod place;
#[path = "editor_props.rs"]
mod props;
#[path = "editor_shell.rs"]
mod shell;
#[path = "editor_tree.rs"]
mod tree;
#[path = "editor_validate.rs"]
mod validate;

use doc::{AddKind, Selection};
use validate::{check_xml, format_issue, save_blocked, XmlCheck};

pub(super) const STARTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Page id="untitled" name="Untitled">
  <Grid id="board" rows="1" columns="2" anchor="Center" offset="0,0" size="480,120" gap="8">
    <Button id="hello" label="Hello" speak="Hello"/>
    <Button id="done" label="Done" col="1" showLayers="1"/>
  </Grid>
</Page>
"#;

/// Last successfully parsed document, kept when later XML is invalid.
#[derive(Debug, Clone, Default)]
pub(crate) struct PreviewState {
    pub preview: Option<PageDocument>,
    pub stale: bool,
}

impl PreviewState {
    pub fn apply(&mut self, xml: &str) -> XmlCheck {
        let check = check_xml(xml);
        if let Some(document) = &check.document {
            let mut filled = document.clone();
            pages::fill_document(&mut filled);
            self.preview = Some(filled);
            self.stale = false;
        } else {
            self.stale = self.preview.is_some();
        }
        check
    }
}

pub struct PageEditor {
    catalog: Vec<String>,
    stem: String,
    xml: String,
    saved_xml: String,
    path: String,
    current_path: String,
    preview: PreviewState,
    check: XmlCheck,
    shown: Vec<i32>,
    status: String,
    live_page: Option<PageDocument>,
    icons: Icons,
    pub(super) sel: Selection,
    pub(super) extra: Vec<String>,
    session: canvas::CanvasSession,
    snap_guides: Vec<canvas::Guide>,
    undo: Vec<String>,
    redo: Vec<String>,
    clip: Vec<doc::Clip>,
    code_view: bool,
    zoom: f32,
    show_grid: bool,
    test_mode: bool,
    test_hover: Option<String>,
    test_progress: f32,
    test_started: Option<std::time::Instant>,
    layer_filter: i32,
    close_prompt: bool,
    want_close: bool,
}

impl PageEditor {
    pub fn open() -> Self {
        let catalog = catalog();
        let stem = if catalog.iter().any(|stem| stem == "main") {
            "main".to_string()
        } else {
            catalog.first().cloned().unwrap_or_default()
        };
        let mut editor = Self {
            catalog,
            stem,
            xml: String::new(),
            saved_xml: String::new(),
            path: String::new(),
            current_path: String::new(),
            preview: PreviewState::default(),
            check: XmlCheck {
                document: None,
                issues: Vec::new(),
            },
            shown: vec![1],
            status: String::new(),
            live_page: None,
            icons: Icons::new(),
            sel: Selection::Page,
            extra: Vec::new(),
            session: canvas::CanvasSession::Idle,
            snap_guides: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            clip: Vec::new(),
            code_view: false,
            zoom: 1.0,
            show_grid: true,
            test_mode: false,
            test_hover: None,
            test_progress: 0.0,
            test_started: None,
            layer_filter: 0,
            close_prompt: false,
            want_close: false,
        };
        editor.load_stem();
        editor
    }

    pub fn take_live_page(&mut self) -> Option<PageDocument> {
        self.live_page.take()
    }

    pub fn window_title(&self) -> String {
        let name = self
            .check
            .document
            .as_ref()
            .map(|page| {
                if page.name.trim().is_empty() {
                    page.id.clone()
                } else {
                    page.name.clone()
                }
            })
            .filter(|name| !name.is_empty())
            .or_else(|| {
                if self.stem.is_empty() {
                    None
                } else {
                    Some(self.stem.clone())
                }
            });
        let mut title = crate::overlay::EDITOR_WINDOW_TITLE.to_string();
        if name.is_none() && self.current_path.is_empty() {
            return title;
        }
        title.push_str(" \u{2014} ");
        if let Some(name) = name {
            title.push_str(&name);
        }
        if !self.current_path.is_empty() {
            title.push_str(" [");
            title.push_str(&self.current_path);
            title.push(']');
        }
        if self.dirty() {
            title.push_str(" *");
        }
        if !self.current_path.is_empty() {
            if is_shipped(Path::new(&self.current_path)) {
                title.push_str(" shipped");
            } else {
                title.push_str(" user");
            }
        }
        title
    }

    pub fn confirm_close(&mut self) -> bool {
        if !self.dirty() {
            true
        } else {
            self.close_prompt = true;
            false
        }
    }

    pub fn take_close(&mut self) -> bool {
        let close = self.want_close;
        self.want_close = false;
        close
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, theme: &crate::theme::Theme) {
        self.shortcuts(ui);
        self.menu_bar(ui);
        self.toolbar(ui);
        if self.close_prompt {
            ui.horizontal(|ui| {
                ui.colored_label(egui::Color32::from_rgb(230, 190, 80), "Save changes?");
                if ui.button("Save").clicked() {
                    self.save(false);
                    if !self.dirty() {
                        self.close_prompt = false;
                        self.want_close = true;
                    }
                }
                if ui.button("Discard").clicked() {
                    self.close_prompt = false;
                    self.want_close = true;
                }
                if ui.button("Cancel").clicked() {
                    self.close_prompt = false;
                }
            });
        }
        let body = (ui.available_height() - 28.0).max(240.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(220.0, body),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.toolbox(ui),
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2((ui.available_width() - 280.0).max(240.0), body),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if self.code_view {
                        self.xml_pane(ui);
                    } else {
                        self.preview_pane(ui, theme);
                    }
                },
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), body),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.props_pane(ui),
            );
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(&self.status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.badge(ui);
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                match &self.sel {
                    Selection::Page => ui.label("Page"),
                    Selection::Grid(id) => ui.label(format!("Grid {id}")),
                    Selection::Cell(id) => ui.label(format!("Cell {id}")),
                    Selection::Zone(id) => ui.label(format!("Zone {id}")),
                    Selection::Style(id) => ui.label(format!("Style {id}")),
                    Selection::Dwell(id) => ui.label(format!("Dwell {id}")),
                };
                if !self.extra.is_empty() {
                    ui.label(format!("+{}", self.extra.len()));
                }
            });
        });
    }

    fn badge(&self, ui: &mut egui::Ui) {
        let errors = self.check.error_count();
        let warnings = self.check.warning_count();
        if errors == 0 && warnings == 0 && self.check.parse_ok() {
            ui.colored_label(egui::Color32::from_rgb(80, 180, 120), "Valid");
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(220, 120, 80),
                format!("{errors} errors, {warnings} warnings"),
            );
        }
    }

    fn xml_pane(&mut self, ui: &mut egui::Ui) {
        ui.label("XML");
        let editor_height = (ui.available_height() - 140.0).max(180.0);
        let response = egui::ScrollArea::vertical()
            .id_salt("page-xml")
            .max_height(editor_height)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.xml)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .desired_rows(18)
                        .code_editor(),
                )
            })
            .inner;
        if response.changed() {
            self.revalidate();
        }
        ui.separator();
        ui.label("Issues");
        egui::ScrollArea::vertical()
            .id_salt("page-issues")
            .max_height(120.0)
            .show(ui, |ui| {
                if self.check.issues.is_empty() {
                    ui.label("No issues");
                }
                for issue in &self.check.issues {
                    ui.label(format_issue(issue));
                }
            });
    }

    fn dirty(&self) -> bool {
        self.xml != self.saved_xml
    }

    fn load_stem(&mut self) {
        let path = crate::paths::layout_file(&self.stem);
        match fs::read_to_string(&path) {
            Ok(xml) => {
                self.load_text(xml, path.display().to_string());
                self.status = format!("Loaded {}", self.stem);
            }
            Err(error) => {
                self.status = error.to_string();
            }
        }
    }

    fn open_path(&mut self) {
        let path = PathBuf::from(self.path.trim());
        match fs::read_to_string(&path) {
            Ok(xml) => {
                self.stem.clear();
                self.load_text(xml, path.display().to_string());
                self.status = format!("Opened {}", path.display());
            }
            Err(error) => self.status = format!("Cannot open {}: {error}", path.display()),
        }
    }

    pub(super) fn load_text(&mut self, xml: String, current_path: String) {
        self.xml = xml;
        self.saved_xml = self.xml.clone();
        self.current_path = current_path;
        if !self.current_path.is_empty() {
            self.path.clone_from(&self.current_path);
        }
        self.sel = Selection::Page;
        self.extra.clear();
        self.session = canvas::CanvasSession::Idle;
        self.snap_guides.clear();
        self.undo.clear();
        self.redo.clear();
        self.close_prompt = false;
        self.preview = PreviewState::default();
        self.revalidate();
        if let Some(page) = &self.preview.preview {
            self.shown = if page.show_layers.is_empty() {
                vec![1]
            } else {
                page.show_layers.clone()
            };
        }
    }

    fn revalidate(&mut self) {
        self.check = self.preview.apply(&self.xml);
        if let Some(page) = &self.preview.preview {
            let layers = page_layers(page);
            self.shown.retain(|layer| layers.contains(layer));
            if self.shown.is_empty() {
                self.shown = if page.show_layers.is_empty() {
                    vec![1]
                } else {
                    page.show_layers.clone()
                };
            }
        }
    }

    fn format(&mut self) {
        if !self.check.parse_ok() {
            self.status = "Cannot format: the XML has parse errors.".to_string();
            return;
        }
        let Some(page) = &self.check.document else {
            self.status = "Cannot format: the XML has parse errors.".to_string();
            return;
        };
        self.xml = write_page_xml(page);
        self.revalidate();
        self.status = "Formatted".to_string();
    }

    fn test_live(&mut self) {
        let Some(page) = self.check.document.clone() else {
            self.status = "Cannot test live: the XML has parse errors.".to_string();
            return;
        };
        self.live_page = Some(page);
        self.status = "Sent page to the live board".to_string();
    }

    fn save(&mut self, save_as: bool) {
        if let Some(reason) = save_blocked(&self.xml) {
            self.status = reason;
            return;
        }
        let dest = if save_as || self.current_path.is_empty() {
            let typed = self.path.trim().to_string();
            if typed.is_empty() {
                self.default_save_path()
            } else {
                PathBuf::from(typed)
            }
        } else {
            PathBuf::from(&self.current_path)
        };
        let path = redirect_shipped(&dest);
        if let Some(reason) = reject_save(&path) {
            self.status = reason;
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(&path, &self.xml) {
            Ok(()) => {
                let redirected = lexical(&path) != lexical(&dest);
                self.current_path = path.display().to_string();
                self.path.clone_from(&self.current_path);
                self.saved_xml = self.xml.clone();
                self.status = if redirected {
                    format!(
                        "Saved user copy {} (shipped file unchanged)",
                        path.display()
                    )
                } else {
                    format!("Saved {}", path.display())
                };
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    fn default_save_path(&self) -> PathBuf {
        let stem = if !self.stem.is_empty() {
            self.stem.clone()
        } else if let Some(page) = &self.check.document {
            let id = page.id.trim();
            if id.is_empty() {
                "untitled".to_string()
            } else {
                id.to_string()
            }
        } else {
            "untitled".to_string()
        };
        crate::paths::user_layouts_dir().join(format!("{stem}.xml"))
    }

    pub(super) fn mutate<F: FnOnce(&mut PageDocument)>(&mut self, f: F) {
        let Some(mut doc) = self.check.document.clone() else {
            self.status = "Cannot edit: the XML has parse errors.".to_string();
            return;
        };
        let before = self.xml.clone();
        f(&mut doc);
        gazer_core::page::assign_missing_ids(&mut doc);
        self.xml = write_page_xml(&doc);
        if self.xml != before {
            self.undo.push(before);
            self.redo.clear();
        }
        self.revalidate();
    }

    fn add_kind(&mut self, kind: AddKind) {
        if matches!(
            kind,
            AddKind::Button
                | AddKind::Label
                | AddKind::Toggle
                | AddKind::Tab
                | AddKind::Slider
                | AddKind::Zone
        ) {
            self.session = canvas::CanvasSession::Place(kind);
            self.status = format!("Click the canvas to place a {}", kind.label());
            return;
        }
        let sel = self.sel.clone();
        let mut next = Selection::Page;
        self.mutate(|doc| {
            next = doc::add_item(doc, kind, &sel);
        });
        if self.check.parse_ok() {
            self.sel = next;
            self.extra.clear();
            self.status = "Added".to_string();
        }
    }

    fn delete_sel(&mut self) {
        let ids = self.leaf_ids();
        if ids.is_empty() {
            let sel = self.sel.clone();
            if matches!(sel, Selection::Page) {
                self.status = "Select a cell, zone, or grid first.".to_string();
                return;
            }
            self.mutate(|doc| {
                doc::delete_selected(doc, &sel);
            });
        } else {
            self.mutate(|doc| {
                for id in &ids {
                    if doc.find_cell(id).is_some() {
                        doc::delete_selected(doc, &Selection::Cell(id.clone()));
                    } else {
                        doc::delete_selected(doc, &Selection::Zone(id.clone()));
                    }
                }
            });
        }
        self.sel = Selection::Page;
        self.extra.clear();
        self.status = "Deleted".to_string();
    }

    pub(super) fn drop_onto(&mut self, from: &str, onto: &str) {
        let from = from.to_string();
        let onto = onto.to_string();
        self.mutate(|doc| doc::drop_cell(doc, &from, &onto));
        self.sel = Selection::Cell(from);
        self.extra.clear();
        self.status = "Moved".to_string();
    }

    fn import_path(&mut self) {
        let typed = self.path.trim().to_string();
        if typed.is_empty() {
            self.status = "Type a path to import.".to_string();
            return;
        }
        let path = PathBuf::from(&typed);
        match fs::read_to_string(&path) {
            Ok(xml) => {
                self.stem.clear();
                self.load_text(xml, String::new());
                self.saved_xml.clear();
                self.status = format!("Imported {}", path.display());
            }
            Err(error) => self.status = format!("Cannot import {}: {error}", path.display()),
        }
    }

    fn export_path(&mut self) {
        if let Some(reason) = save_blocked(&self.xml) {
            self.status = reason;
            return;
        }
        let typed = self.path.trim().to_string();
        if typed.is_empty() {
            self.status = "Type a path to export.".to_string();
            return;
        }
        let dest = PathBuf::from(typed);
        if let Some(reason) = reject_save(&dest) {
            self.status = reason;
            return;
        }
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(&dest, &self.xml) {
            Ok(()) => self.status = format!("Exported {}", dest.display()),
            Err(error) => self.status = error.to_string(),
        }
    }
}

pub(super) fn page_layers(page: &PageDocument) -> Vec<i32> {
    let mut layers = HashSet::new();
    for layer in &page.show_layers {
        layers.insert(*layer);
    }
    for zone in &page.zones {
        for layer in &zone.layers {
            layers.insert(*layer);
        }
    }
    collect_grid_layers(&page.grids, &mut layers);
    let mut out: Vec<i32> = layers.into_iter().filter(|layer| *layer >= 1).collect();
    out.sort_unstable();
    if out.is_empty() {
        out.push(1);
    }
    out
}

fn collect_grid_layers(grids: &[PageGrid], layers: &mut HashSet<i32>) {
    for grid in grids {
        for layer in &grid.layers {
            layers.insert(*layer);
        }
        collect_grid_layers(&grid.sub_grids, layers);
    }
}

fn catalog() -> Vec<String> {
    let mut by_key: BTreeMap<String, String> = BTreeMap::new();
    ingest_catalog(crate::paths::layouts_dir(), &mut by_key);
    ingest_catalog(crate::paths::user_layouts_dir(), &mut by_key);
    let listed: HashSet<String> = by_key.values().cloned().collect();
    by_key
        .into_values()
        .filter(|stem| !is_layer_split_stem(stem, &listed))
        .collect()
}

fn ingest_catalog(dir: PathBuf, names: &mut BTreeMap<String, String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            names.insert(stem.to_ascii_lowercase(), stem.to_string());
        }
    }
}

fn is_layer_split_stem(stem: &str, listed: &HashSet<String>) -> bool {
    for suffix in ["_sym_shift", "_shift", "_sym"] {
        if let Some(base) = stem.strip_suffix(suffix) {
            if listed.contains(base) {
                return true;
            }
        }
    }
    false
}

/// Shipped `resources/` paths write to `%AppData%\Gazer\layouts\{stem}.xml`.
pub(crate) fn redirect_shipped(path: &Path) -> PathBuf {
    if is_shipped(path) {
        let name = path
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("untitled.xml"));
        crate::paths::user_layouts_dir().join(name)
    } else {
        path.to_path_buf()
    }
}

fn is_shipped(path: &Path) -> bool {
    let path = lexical(path);
    let resources = lexical(&crate::paths::resource_root());
    path.starts_with(&resources)
}

/// `Some` when this path must not be written. Empty, relative, and `resources/` are refused.
pub(crate) fn reject_save(path: &Path) -> Option<String> {
    if path.as_os_str().is_empty() {
        return Some("Choose a full path.".to_string());
    }
    if !path.is_absolute() {
        return Some("Use a full path.".to_string());
    }
    if is_shipped(path) {
        return Some("That path is inside resources/.".to_string());
    }
    None
}

fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::page::{load_page_file, load_page_xml};
    use validate::{validate_page, Severity};

    fn shipped(stem: &str) -> PathBuf {
        crate::paths::layouts_dir().join(format!("{stem}.xml"))
    }

    fn safe_user_path() -> PathBuf {
        #[cfg(windows)]
        {
            PathBuf::from(r"C:\Users\Public\gazer-page.xml")
        }
        #[cfg(not(windows))]
        {
            std::env::temp_dir().join("gazer-page.xml")
        }
    }

    #[test]
    fn malformed_xml_reports_error_blocks_save_and_keeps_preview() {
        let valid = fs::read_to_string(shipped("main")).unwrap();
        let mut preview = PreviewState::default();
        let first = preview.apply(&valid);
        assert!(first.parse_ok());
        assert!(preview.preview.is_some());
        let broken = preview.apply("not xml");
        assert!(!broken.parse_ok());
        assert_eq!(broken.error_count(), 1);
        assert_eq!(broken.issues[0].line, Some(1));
        assert_eq!(broken.issues[0].column, Some(1));
        assert!(broken.issues[0].message.contains("unknown token"));
        assert!(save_blocked("not xml").is_some());
        assert!(save_blocked("<Page id=\"main\"").is_some());
        assert!(preview.stale);
        assert_eq!(preview.preview.as_ref().unwrap().id, "main");
        assert!(save_blocked(&valid).is_none());
    }

    #[test]
    fn shipped_main_layout_has_no_errors() {
        let page = load_page_file(&shipped("main")).unwrap();
        let issues = validate_page(&page);
        let errors: Vec<_> = issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn shipped_catalog_layouts_have_no_errors() {
        for stem in catalog() {
            let page = load_page_file(&crate::paths::layout_file(&stem)).unwrap();
            let issues = validate_page(&page);
            let errors: Vec<_> = issues
                .iter()
                .filter(|issue| issue.severity == Severity::Error)
                .collect();
            assert!(errors.is_empty(), "{stem}: {errors:?}");
        }
    }

    #[test]
    fn window_title_names_the_file_and_marks_dirty() {
        let mut editor = PageEditor::open();
        editor.load_text(
            STARTER_XML.to_string(),
            r"C:\Users\Public\gazer-page.xml".to_string(),
        );
        let title = editor.window_title();
        assert!(title.starts_with("Gazer Page Editor"));
        assert!(title.contains("Untitled"));
        assert!(title.contains("user"));
        editor.mutate(|doc| doc.name = "Dock".to_string());
        assert!(editor.window_title().contains('*'));
        editor.undo_edit();
        assert_eq!(editor.check.document.as_ref().unwrap().name, "Untitled");
        assert!(!editor.window_title().contains('*'));
    }

    #[test]
    fn mutate_writes_authored_src_not_filled_cells() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Page id="host" name="Host">
  <Grid id="slot" src="main" rows="1" columns="1" size="480,120"/>
</Page>
"#;
        let mut editor = PageEditor::open();
        editor.load_text(xml.to_string(), String::new());
        let filled = editor.preview.preview.as_ref().unwrap();
        assert!(
            !filled.grids[0].cells.is_empty(),
            "preview should inline the src page"
        );
        editor.mutate(|doc| doc.name = "Renamed".to_string());
        let written = load_page_xml(&editor.xml).unwrap();
        assert_eq!(written.name, "Renamed");
        assert_eq!(written.grids[0].src, "main");
        assert!(
            written.grids[0].cells.is_empty(),
            "save must not bake inlined src cells"
        );
    }

    #[test]
    fn format_round_trip_keeps_the_document() {
        let xml = fs::read_to_string(shipped("main")).unwrap();
        let page = load_page_xml(&xml).unwrap();
        let formatted = write_page_xml(&page);
        let again = load_page_xml(&formatted).unwrap();
        assert_eq!(again, page);
        let mut edited = page.clone();
        edited.name = "Renamed dock".to_string();
        edited.zones[0].leaf.label = "Opened".to_string();
        let round = load_page_xml(&write_page_xml(&edited)).unwrap();
        assert_eq!(round.name, "Renamed dock");
        assert_eq!(round.zones[0].leaf.label, "Opened");
    }

    #[test]
    fn save_refuses_resources_and_redirects_to_user_layouts() {
        let shipped = shipped("main");
        assert!(reject_save(&shipped).is_some());
        assert!(reject_save(Path::new("main.xml")).is_some());
        assert!(reject_save(Path::new("")).is_some());
        let nested = crate::paths::layouts_dir().join("../layouts/main.xml");
        assert!(reject_save(&nested).is_some());
        let user = crate::paths::user_layouts_dir().join("main.xml");
        assert!(reject_save(&user).is_none());
        assert_eq!(redirect_shipped(&shipped), user);
        assert!(reject_save(&safe_user_path()).is_none());
    }

    #[test]
    fn import_marks_dirty_and_export_keeps_the_open_path() {
        let mut editor = PageEditor::open();
        let dir = std::env::temp_dir();
        let imported = dir.join("gazer-import-page.xml");
        fs::write(&imported, STARTER_XML).unwrap();
        editor.path = imported.display().to_string();
        editor.import_path();
        assert!(editor.current_path.is_empty());
        assert!(editor.dirty());
        assert!(editor.xml.contains("Untitled"));
        let exported = dir.join("gazer-export-page.xml");
        editor.path = exported.display().to_string();
        editor.export_path();
        assert!(editor.current_path.is_empty());
        assert_eq!(fs::read_to_string(&exported).unwrap(), editor.xml);
        let _ = fs::remove_file(&imported);
        let _ = fs::remove_file(&exported);
    }
}
