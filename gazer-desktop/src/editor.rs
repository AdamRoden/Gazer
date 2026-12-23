//! Load a shipped page, edit its name and a label, and save through the Rust writer.
//!
//! Save refuses `resources/` and `%AppData%\Gazer`. The Qt designer still owns the
//! shipped editor and still writes user layouts.

use std::fs;
use std::path::{Component, Path, PathBuf};

use eframe::egui;
use gazer_core::page::{load_page_file, write_page_xml, PageDocument, PageGrid, PageLeaf};

#[derive(Clone, PartialEq)]
enum Spot {
    Zone(usize),
    Cell { grids: Vec<usize>, cell: usize },
}

pub struct PageEditor {
    catalog: Vec<String>,
    stem: String,
    page: Option<PageDocument>,
    spot: Option<Spot>,
    save_path: String,
    status: String,
    dirty: bool,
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
            page: None,
            spot: None,
            save_path: String::new(),
            status: String::new(),
            dirty: false,
        };
        editor.load_stem();
        editor
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Page editor");
        ui.label("Qt still has the page designer. This view loads a shipped layout, edits the page name and one label, and saves with the Rust writer.");
        let mut pick = self.stem.clone();
        let picked = egui::ComboBox::from_id_salt("page-layout")
            .selected_text(&pick)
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

        let mut name = self.page.as_ref().map(|page| page.name.clone());
        if let Some(name) = &mut name {
            ui.label("Page name");
            if ui.text_edit_singleline(name).changed() {
                if let Some(page) = &mut self.page {
                    page.name.clone_from(name);
                    self.dirty = true;
                }
            }
        }

        let rows = self.rows();
        let mut chosen = self.spot.clone();
        ui.label("Cells and zones");
        egui::ScrollArea::vertical()
            .id_salt("page-leaves")
            .max_height(240.0)
            .show(ui, |ui| {
                for (spot, caption) in &rows {
                    if ui
                        .selectable_label(chosen.as_ref() == Some(spot), caption)
                        .clicked()
                    {
                        chosen = Some(spot.clone());
                    }
                }
            });
        self.spot = chosen;

        if let Some(mut label) = self.current_label() {
            ui.label("Label");
            let salt = format!("leaf-label-{}", self.spot_key());
            if ui
                .add(egui::TextEdit::singleline(&mut label).id_salt(salt))
                .changed()
            {
                self.set_label(label);
            }
        }

        ui.label(if self.dirty { "Edited" } else { "Unchanged" });
        ui.label("Save path");
        ui.text_edit_singleline(&mut self.save_path);
        if ui.button("Save").clicked() {
            self.save();
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }

        if let Some(page) = &self.page {
            ui.label("Preview");
            let size = egui::vec2(ui.available_width(), 280.0);
            let (response, painter) = ui.allocate_painter(size, egui::Sense::hover());
            let screen = gazer_core::page::BoardScreen::new(
                f64::from(response.rect.width()),
                f64::from(response.rect.height()),
            );
            crate::board::paint_preview(ui, &painter, response.rect.min, page, screen);
        }
    }

    fn load_stem(&mut self) {
        self.spot = None;
        self.dirty = false;
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../resources/layouts")
            .join(format!("{}.xml", self.stem));
        match load_page_file(&path) {
            Ok(page) => {
                self.status = page.name.clone();
                self.page = Some(page);
            }
            Err(error) => {
                self.page = None;
                self.status = error;
            }
        }
    }

    fn rows(&self) -> Vec<(Spot, String)> {
        let Some(page) = &self.page else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for (index, zone) in page.zones.iter().enumerate() {
            rows.push((Spot::Zone(index), caption("zone", &zone.leaf)));
        }
        for (index, grid) in page.grids.iter().enumerate() {
            walk_grid(grid, vec![index], &mut rows);
        }
        rows
    }

    fn current_label(&self) -> Option<String> {
        let page = self.page.as_ref()?;
        let spot = self.spot.as_ref()?;
        Some(leaf(page, spot)?.label.clone())
    }

    fn set_label(&mut self, label: String) {
        let Some(spot) = self.spot.clone() else {
            return;
        };
        let Some(page) = self.page.as_mut() else {
            return;
        };
        let Some(leaf) = leaf_mut(page, &spot) else {
            return;
        };
        leaf.label = label;
        self.dirty = true;
    }

    fn spot_key(&self) -> String {
        match &self.spot {
            Some(Spot::Zone(index)) => format!("z{index}"),
            Some(Spot::Cell { grids, cell }) => {
                let path = grids
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(".");
                format!("c{path}.{cell}")
            }
            None => "none".to_string(),
        }
    }

    fn save(&mut self) {
        let Some(page) = &self.page else {
            self.status = "No page is open.".to_string();
            return;
        };
        let path = PathBuf::from(self.save_path.trim());
        if let Some(reason) = reject_save(&path) {
            self.status = reason;
            return;
        }
        let xml = write_page_xml(page);
        match fs::write(&path, &xml) {
            Ok(()) => {
                self.dirty = false;
                self.status = format!("Saved {}", path.display());
            }
            Err(error) => self.status = error.to_string(),
        }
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

fn walk_grid(grid: &PageGrid, path: Vec<usize>, rows: &mut Vec<(Spot, String)>) {
    for (index, cell) in grid.cells.iter().enumerate() {
        rows.push((
            Spot::Cell {
                grids: path.clone(),
                cell: index,
            },
            caption("cell", &cell.leaf),
        ));
    }
    for (index, sub) in grid.sub_grids.iter().enumerate() {
        let mut child = path.clone();
        child.push(index);
        walk_grid(sub, child, rows);
    }
}

fn caption(kind: &str, leaf: &PageLeaf) -> String {
    let id = if leaf.id.is_empty() {
        "(unnamed)"
    } else {
        &leaf.id
    };
    if leaf.label.is_empty() {
        format!("{kind} {id}")
    } else {
        format!("{kind} {id}  {label}", label = leaf.label)
    }
}

fn leaf<'a>(page: &'a PageDocument, spot: &Spot) -> Option<&'a PageLeaf> {
    match spot {
        Spot::Zone(index) => page.zones.get(*index).map(|zone| &zone.leaf),
        Spot::Cell { grids, cell } => grid_at(&page.grids, grids)?
            .cells
            .get(*cell)
            .map(|cell| &cell.leaf),
    }
}

fn leaf_mut<'a>(page: &'a mut PageDocument, spot: &Spot) -> Option<&'a mut PageLeaf> {
    match spot {
        Spot::Zone(index) => page.zones.get_mut(*index).map(|zone| &mut zone.leaf),
        Spot::Cell { grids, cell } => grid_at_mut(&mut page.grids, grids)?
            .cells
            .get_mut(*cell)
            .map(|cell| &mut cell.leaf),
    }
}

fn grid_at<'a>(grids: &'a [PageGrid], path: &[usize]) -> Option<&'a PageGrid> {
    let (&first, rest) = path.split_first()?;
    let grid = grids.get(first)?;
    if rest.is_empty() {
        Some(grid)
    } else {
        grid_at(&grid.sub_grids, rest)
    }
}

fn grid_at_mut<'a>(grids: &'a mut [PageGrid], path: &[usize]) -> Option<&'a mut PageGrid> {
    let (&first, rest) = path.split_first()?;
    let grid = grids.get_mut(first)?;
    if rest.is_empty() {
        Some(grid)
    } else {
        grid_at_mut(&mut grid.sub_grids, rest)
    }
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
    use gazer_core::page::load_page_xml;

    #[test]
    fn a_name_and_label_edit_round_trip() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts/main.xml");
        let mut page = load_page_file(&path).unwrap();
        page.name = "Renamed dock".to_string();
        page.zones[0].leaf.label = "Opened".to_string();
        let again = load_page_xml(&write_page_xml(&page)).unwrap();
        assert_eq!(again.name, "Renamed dock");
        assert_eq!(again.zones[0].leaf.label, "Opened");
    }

    #[test]
    fn save_refuses_resources_and_appdata() {
        let shipped =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts/main.xml");
        assert!(reject_save(&shipped).is_some());
        assert!(reject_save(Path::new("main.xml")).is_some());
        assert!(reject_save(Path::new("")).is_some());
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let user = PathBuf::from(appdata)
                .join("Gazer")
                .join("layouts")
                .join("main.xml");
            assert!(reject_save(&user).is_some());
        }
        assert!(reject_save(Path::new(r"C:\Users\Public\gazer-page.xml")).is_none());
    }
}
