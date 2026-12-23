//! Split layout editor: live board preview beside the page XML.
//!
//! Drag-and-drop canvas editing stays deferred. Save refuses `resources/` and
//! `%AppData%\Gazer`. Test Live hands a parsed page to the overlay board.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use eframe::egui;
use gazer_core::page::{
    load_page_xml, write_page_xml, ActionType, BoardScreen, NavScope, PageAction, PageDocument,
    PageGrid, PageLeaf,
};

use crate::board;
use crate::icons::Icons;
use crate::pages;

const STARTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Page id="untitled" name="Untitled">
  <Grid id="board" rows="1" columns="2" anchor="Center" offset="0,0" size="480,120" gap="8">
    <Button id="hello" label="Hello" speak="Hello"/>
    <Button id="done" label="Done" col="1" showLayers="1"/>
  </Grid>
</Page>
"#;

const PREVIEW_WIDTH: f64 = 1920.0;
const PREVIEW_HEIGHT: f64 = 1080.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issue {
    pub severity: Severity,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub(crate) struct XmlCheck {
    pub document: Option<PageDocument>,
    pub issues: Vec<Issue>,
}

impl XmlCheck {
    pub fn parse_ok(&self) -> bool {
        self.document.is_some()
    }

    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Warning)
            .count()
    }
}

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
            self.preview = Some(document.clone());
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
        };
        editor.load_stem();
        editor
    }

    pub fn take_live_page(&mut self) -> Option<PageDocument> {
        self.live_page.take()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(860.0);
        ui.heading("Page editor");
        ui.label("Live preview and XML. Canvas drag, toolbox, and property panels stay deferred.");
        self.toolbar(ui);
        ui.separator();
        let body = ui.available_height().max(360.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width() * 0.48, body),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.preview_pane(ui),
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), body),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.xml_pane(ui),
            );
        });
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let mut pick = self.stem.clone();
            let picked = egui::ComboBox::from_id_salt("page-layout")
                .selected_text(if pick.is_empty() { "(catalog)" } else { &pick })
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
            if ui.button("New").clicked() {
                self.load_text(STARTER_XML.to_string(), String::new());
                self.stem.clear();
                self.status = "New page".to_string();
            }
            if ui.button("Format").clicked() {
                self.format();
            }
            if ui.button("Test Live").clicked() {
                self.test_live();
            }
            ui.label(if self.dirty() { "Edited" } else { "Unchanged" });
            self.badge(ui);
        });
        ui.horizontal(|ui| {
            ui.label("Path");
            ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(360.0));
            if ui.button("Open").clicked() {
                self.open_path();
            }
            if ui.button("Save").clicked() {
                self.save(false);
            }
            if ui.button("Save As").clicked() {
                self.save(true);
            }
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

    fn preview_pane(&mut self, ui: &mut egui::Ui) {
        ui.label("Preview");
        if self.preview.stale {
            ui.colored_label(
                egui::Color32::from_rgb(230, 190, 80),
                "Showing last valid preview",
            );
        }
        let layers = self
            .preview
            .preview
            .as_ref()
            .map(page_layers)
            .unwrap_or_default();
        if layers.len() > 1 {
            ui.horizontal(|ui| {
                ui.label("Layers");
                for layer in layers {
                    let mut on = self.shown.contains(&layer);
                    if ui.checkbox(&mut on, layer.to_string()).changed() {
                        if on {
                            if !self.shown.contains(&layer) {
                                self.shown.push(layer);
                                self.shown.sort_unstable();
                            }
                        } else {
                            self.shown.retain(|shown| *shown != layer);
                            if self.shown.is_empty() {
                                self.shown.push(layer);
                            }
                        }
                    }
                }
            });
        }
        let size = ui.available_size();
        let (response, painter) = ui.allocate_painter(size, egui::Sense::hover());
        painter.rect_filled(response.rect, 4.0, egui::Color32::from_rgb(18, 18, 22));
        let Some(page) = self.preview.preview.clone() else {
            painter.text(
                response.rect.center(),
                egui::Align2::CENTER_CENTER,
                "No valid page to preview",
                egui::FontId::proportional(14.0),
                egui::Color32::LIGHT_GRAY,
            );
            return;
        };
        let mut filled = page;
        pages::fill_document(&mut filled);
        board::paint_preview(
            ui.ctx(),
            &painter,
            response.rect,
            &filled,
            &self.shown,
            BoardScreen {
                width: PREVIEW_WIDTH,
                height: PREVIEW_HEIGHT,
            },
            &mut self.icons,
        );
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
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../resources/layouts")
            .join(format!("{}.xml", self.stem));
        match fs::read_to_string(&path) {
            Ok(xml) => {
                self.load_text(xml, String::new());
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

    fn load_text(&mut self, xml: String, current_path: String) {
        self.xml = xml;
        self.saved_xml = self.xml.clone();
        self.current_path = current_path;
        if !self.current_path.is_empty() {
            self.path.clone_from(&self.current_path);
        }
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
            self.path.trim().to_string()
        } else {
            self.current_path.clone()
        };
        let path = PathBuf::from(dest.trim());
        if let Some(reason) = reject_save(&path) {
            self.status = reason;
            return;
        }
        match fs::write(&path, &self.xml) {
            Ok(()) => {
                self.current_path = path.display().to_string();
                self.path.clone_from(&self.current_path);
                self.saved_xml = self.xml.clone();
                self.status = format!("Saved {}", path.display());
            }
            Err(error) => self.status = error.to_string(),
        }
    }
}

pub(crate) fn check_xml(xml: &str) -> XmlCheck {
    match load_page_xml(xml) {
        Ok(document) => {
            let issues = validate_page(&document);
            XmlCheck {
                document: Some(document),
                issues,
            }
        }
        Err(error) => XmlCheck {
            document: None,
            issues: vec![issue_from_parse_error(&error)],
        },
    }
}

pub(crate) fn save_blocked(xml: &str) -> Option<String> {
    if load_page_xml(xml).is_err() {
        Some("Cannot save: the XML has parse errors.".to_string())
    } else {
        None
    }
}

pub(crate) fn validate_page(page: &PageDocument) -> Vec<Issue> {
    let mut issues = Vec::new();
    if page.id.trim().is_empty() {
        issues.push(error("Page id is empty"));
    }
    if page.name.trim().is_empty() {
        issues.push(error("Page name is empty"));
    }
    let mut zone_ids: HashMap<String, usize> = HashMap::new();
    let mut grid_ids: HashMap<String, usize> = HashMap::new();
    let mut cell_ids: HashMap<String, usize> = HashMap::new();
    for zone in &page.zones {
        note_explicit_id(&mut zone_ids, &zone.leaf);
        check_leaf_actions(&zone.leaf, &mut issues);
        if zone.leaf.label.trim().is_empty()
            && zone.leaf.icon.trim().is_empty()
            && zone.leaf.is_interactive()
        {
            issues.push(warning(format!(
                "Zone '{}' has no label or icon",
                zone.leaf.id
            )));
        }
    }
    for grid in &page.grids {
        check_grid(grid, None, &mut grid_ids, &mut cell_ids, &mut issues);
    }
    flag_duplicates(&zone_ids, "zone", &mut issues);
    flag_duplicates(&grid_ids, "grid", &mut issues);
    flag_duplicates(&cell_ids, "cell", &mut issues);
    issues
}

fn flag_duplicates(ids: &HashMap<String, usize>, kind: &str, issues: &mut Vec<Issue>) {
    for (id, count) in ids {
        if *count > 1 {
            issues.push(error(format!("Duplicate {kind} id '{id}'")));
        }
    }
}

fn check_grid(
    grid: &PageGrid,
    parent: Option<&PageGrid>,
    grid_ids: &mut HashMap<String, usize>,
    cell_ids: &mut HashMap<String, usize>,
    issues: &mut Vec<Issue>,
) {
    if grid.authored_id && !grid.id.is_empty() {
        *grid_ids.entry(grid.id.clone()).or_insert(0) += 1;
    }
    if grid.rows == 0 || grid.columns == 0 {
        issues.push(error(format!(
            "Grid '{}' has invalid dimensions {}x{}",
            grid_name(grid),
            grid.rows,
            grid.columns
        )));
    }
    if let Some(parent) = parent {
        check_slot(
            &format!("Grid '{}'", grid_name(grid)),
            grid.row,
            grid.col,
            grid.row_span,
            grid.col_span,
            parent.rows,
            parent.columns,
            issues,
        );
    }
    for cell in &grid.cells {
        note_explicit_id(cell_ids, &cell.leaf);
        check_leaf_actions(&cell.leaf, issues);
        check_slot(
            &format!("Cell '{}'", leaf_name(&cell.leaf)),
            cell.row,
            cell.col,
            cell.row_span,
            cell.col_span,
            grid.rows,
            grid.columns,
            issues,
        );
        if cell.leaf.label.trim().is_empty()
            && cell.leaf.icon.trim().is_empty()
            && cell.leaf.is_interactive()
        {
            issues.push(warning(format!(
                "Cell '{}' has no label or icon",
                leaf_name(&cell.leaf)
            )));
        }
    }
    for sub in &grid.sub_grids {
        check_grid(sub, Some(grid), grid_ids, cell_ids, issues);
    }
}

#[allow(clippy::too_many_arguments)]
fn check_slot(
    name: &str,
    row: i32,
    col: i32,
    row_span: i32,
    col_span: i32,
    rows: i32,
    cols: i32,
    issues: &mut Vec<Issue>,
) {
    if row_span == 0 || col_span == 0 {
        issues.push(error(format!("{name} has an invalid span")));
    }
    if row < 0
        || col < 0
        || row_span < 0
        || col_span < 0
        || (rows > 0 && row_span > 0 && row + row_span > rows)
        || (cols > 0 && col_span > 0 && col + col_span > cols)
    {
        issues.push(error(format!("{name} is out of grid bounds")));
    }
}

fn check_leaf_actions(leaf: &PageLeaf, issues: &mut Vec<Issue>) {
    for action in &leaf.actions {
        check_action(leaf, action, issues);
    }
    for phase in &leaf.phases {
        for action in &phase.actions {
            check_action(leaf, action, issues);
        }
    }
}

fn check_action(leaf: &PageLeaf, action: &PageAction, issues: &mut Vec<Issue>) {
    let owner = leaf_name(leaf);
    match action.ty {
        ActionType::Nav
            if action.target_scope == NavScope::Id && action.target_id.trim().is_empty() =>
        {
            issues.push(error(format!("'{owner}' has an empty page target")));
        }
        ActionType::HostPage if action.target_id.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty host target")));
        }
        ActionType::Command if action.command.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty command")));
        }
        ActionType::Send if action.send_key.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty send key")));
        }
        ActionType::Run if action.run_file.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty run file")));
        }
        ActionType::ShowLayers if action.layers.is_empty() => {
            issues.push(error(format!("'{owner}' has an empty layer target")));
        }
        _ => {}
    }
}

fn note_explicit_id(ids: &mut HashMap<String, usize>, leaf: &PageLeaf) {
    if leaf.authored_id && !leaf.id.is_empty() {
        *ids.entry(leaf.id.clone()).or_insert(0) += 1;
    }
}

fn page_layers(page: &PageDocument) -> Vec<i32> {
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

fn issue_from_parse_error(error: &str) -> Issue {
    let (line, column, message) = split_parse_error(error);
    Issue {
        severity: Severity::Error,
        line,
        column,
        message,
    }
}

fn split_parse_error(error: &str) -> (Option<usize>, Option<usize>, String) {
    let trimmed = error.trim();
    if let Some(rest) = trimmed.strip_prefix("error at ") {
        if let Some((loc, message)) = rest.split_once(':') {
            if let Some((line, column)) = parse_line_col(loc) {
                return (Some(line), Some(column), message.trim().to_string());
            }
        }
    }
    if let Some((loc, message)) = trimmed.split_once(' ') {
        if let Some((line, column)) = parse_line_col(loc.trim_end_matches(':')) {
            return (Some(line), Some(column), message.trim().to_string());
        }
    }
    if let Some(at) = trimmed.rfind(" at ") {
        if let Some((line, column)) = parse_line_col(trimmed[at + 4..].trim()) {
            return (Some(line), Some(column), trimmed[..at].trim().to_string());
        }
    }
    if let Some(start) = trimmed.rfind("(line ") {
        if let Some(end) = trimmed[start + 6..].find(')') {
            if let Ok(line) = trimmed[start + 6..start + 6 + end].trim().parse::<usize>() {
                let message = trimmed[..start].trim().to_string();
                return (Some(line), None, message);
            }
        }
    }
    (None, None, trimmed.to_string())
}

fn parse_line_col(token: &str) -> Option<(usize, usize)> {
    let (line, column) = token.split_once(':')?;
    Some((line.parse().ok()?, column.parse().ok()?))
}

fn format_issue(issue: &Issue) -> String {
    let kind = match issue.severity {
        Severity::Error => "Error",
        Severity::Warning => "Warning",
    };
    match (issue.line, issue.column) {
        (Some(line), Some(column)) => format!("{kind} {line}:{column}: {}", issue.message),
        (Some(line), None) => format!("{kind} line {line}: {}", issue.message),
        _ => format!("{kind}: {}", issue.message),
    }
}

fn error(message: impl Into<String>) -> Issue {
    Issue {
        severity: Severity::Error,
        line: None,
        column: None,
        message: message.into(),
    }
}

fn warning(message: impl Into<String>) -> Issue {
    Issue {
        severity: Severity::Warning,
        line: None,
        column: None,
        message: message.into(),
    }
}

fn grid_name(grid: &PageGrid) -> &str {
    if grid.id.is_empty() {
        "(grid)"
    } else {
        &grid.id
    }
}

fn leaf_name(leaf: &PageLeaf) -> &str {
    if leaf.id.is_empty() {
        "(unnamed)"
    } else {
        &leaf.id
    }
}

fn catalog() -> Vec<String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts");
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                names.push(stem.to_string());
            }
        }
    }
    names.sort();
    names
}

/// `Some` when this path must not be written. Empty and relative paths are refused.
pub(crate) fn reject_save(path: &Path) -> Option<String> {
    if path.as_os_str().is_empty() {
        return Some("Choose a full path outside resources and AppData.".to_string());
    }
    if !path.is_absolute() {
        return Some("Use a full path.".to_string());
    }
    let path = lexical(path);
    let resources = lexical(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources"));
    if path.starts_with(&resources) {
        return Some("That path is inside resources/.".to_string());
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let gazer = lexical(&PathBuf::from(appdata).join("Gazer"));
        if path.starts_with(&gazer) {
            return Some("That path is under %AppData%\\Gazer.".to_string());
        }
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
    use gazer_core::page::{load_page_file, PageCell};

    fn shipped(stem: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../resources/layouts")
            .join(format!("{stem}.xml"))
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
            let page = load_page_file(&shipped(&stem)).unwrap();
            let issues = validate_page(&page);
            let errors: Vec<_> = issues
                .iter()
                .filter(|issue| issue.severity == Severity::Error)
                .collect();
            assert!(errors.is_empty(), "{stem}: {errors:?}");
        }
    }

    #[test]
    fn validation_flags_duplicate_ids_bounds_and_zero_size() {
        let mut page = load_page_xml(STARTER_XML).unwrap();
        page.grids[0].cells[1].leaf.id = "hello".to_string();
        page.grids[0].cells[1].leaf.authored_id = true;
        let duplicate = validate_page(&page);
        assert!(duplicate
            .iter()
            .any(|issue| issue.message.contains("Duplicate cell id 'hello'")));

        let mut page = load_page_xml(STARTER_XML).unwrap();
        page.grids[0].cells[0].col = 4;
        let bounds = validate_page(&page);
        assert!(bounds
            .iter()
            .any(|issue| issue.message.contains("out of grid bounds")));

        let mut page = load_page_xml(STARTER_XML).unwrap();
        page.grids[0].cells[0].col_span = 0;
        let span = validate_page(&page);
        assert!(span
            .iter()
            .any(|issue| issue.message.contains("invalid span")));

        let mut page = load_page_xml(STARTER_XML).unwrap();
        page.grids[0].rows = 0;
        page.grids[0].columns = 0;
        let size = validate_page(&page);
        assert!(size
            .iter()
            .any(|issue| issue.message.contains("invalid dimensions")));

        let mut page = load_page_xml(STARTER_XML).unwrap();
        page.name.clear();
        let name = validate_page(&page);
        assert!(name
            .iter()
            .any(|issue| issue.message.contains("Page name is empty")));

        let mut page = load_page_xml(STARTER_XML).unwrap();
        page.grids[0].cells[0].leaf.actions[0].speak_text.clear();
        page.grids[0].cells.push(PageCell {
            leaf: PageLeaf {
                id: "open".to_string(),
                authored_id: true,
                label: "Open".to_string(),
                actions: vec![PageAction {
                    ty: ActionType::Nav,
                    target_scope: NavScope::Id,
                    ..PageAction::default()
                }],
                ..PageLeaf::default()
            },
            row: 0,
            col: 0,
            row_span: 1,
            col_span: 1,
        });
        let target = validate_page(&page);
        assert!(target
            .iter()
            .any(|issue| issue.message.contains("empty page target")));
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
    fn save_refuses_resources_and_appdata() {
        let shipped = shipped("main");
        assert!(reject_save(&shipped).is_some());
        assert!(reject_save(Path::new("main.xml")).is_some());
        assert!(reject_save(Path::new("")).is_some());
        let nested = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../resources/layouts/../layouts/main.xml");
        assert!(reject_save(&nested).is_some());
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let user = PathBuf::from(appdata)
                .join("Gazer")
                .join("layouts")
                .join("main.xml");
            assert!(reject_save(&user).is_some());
        }
        assert!(reject_save(&safe_user_path()).is_none());
    }
}
