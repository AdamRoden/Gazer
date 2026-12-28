//! Element tree for the designer toolbox.

use eframe::egui;
use gazer_core::page::{PageDocument, PageGrid};

use super::doc::Selection;
use super::place::flow_name;
use super::PageEditor;

struct Snapshot {
    page_label: String,
    grids: Vec<GridNode>,
    zones: Vec<(String, String)>,
    styles: Vec<String>,
    dwells: Vec<String>,
}

struct GridNode {
    id: String,
    label: String,
    cells: Vec<(String, String)>,
    sub: Vec<GridNode>,
}

pub(super) fn tree(ui: &mut egui::Ui, editor: &mut PageEditor) {
    ui.strong("Elements");
    let Some(snapshot) = editor.check.document.as_ref().map(collect) else {
        ui.label("No page");
        return;
    };
    pick(ui, editor, &Selection::Page, &snapshot.page_label);
    walk_grids(ui, editor, &snapshot.grids);
    if !snapshot.zones.is_empty() {
        ui.label("Zones");
        for (id, label) in snapshot.zones {
            pick(ui, editor, &Selection::Zone(id), &label);
        }
    }
    if !snapshot.styles.is_empty() {
        ui.label("Styles");
        for id in snapshot.styles {
            pick(
                ui,
                editor,
                &Selection::Style(id.clone()),
                &format!("Style {id}"),
            );
        }
    }
    if !snapshot.dwells.is_empty() {
        ui.label("Dwells");
        for id in snapshot.dwells {
            pick(
                ui,
                editor,
                &Selection::Dwell(id.clone()),
                &format!("Dwell {id}"),
            );
        }
    }
}

fn collect(page: &PageDocument) -> Snapshot {
    Snapshot {
        page_label: if page.name.is_empty() {
            format!("Page {}", page.id)
        } else {
            format!("Page {}", page.name)
        },
        grids: collect_grids(&page.grids),
        zones: page
            .zones
            .iter()
            .map(|zone| {
                let id = zone.leaf.id.clone();
                let label = if zone.leaf.label.is_empty() {
                    format!("Zone {id}")
                } else {
                    format!("{}  {id}", zone.leaf.label)
                };
                (id, label)
            })
            .collect(),
        styles: page.styles.iter().map(|(id, _)| id.clone()).collect(),
        dwells: page.dwells.iter().map(|(id, _)| id.clone()).collect(),
    }
}

fn collect_grids(grids: &[PageGrid]) -> Vec<GridNode> {
    grids
        .iter()
        .map(|grid| GridNode {
            id: grid.id.clone(),
            label: format!("{}  {}", flow_name(grid.flow), grid.id),
            cells: grid
                .cells
                .iter()
                .map(|cell| {
                    let id = cell.leaf.id.clone();
                    let label = if cell.leaf.label.is_empty() {
                        id.clone()
                    } else {
                        format!("{}  {id}", cell.leaf.label)
                    };
                    (id, label)
                })
                .collect(),
            sub: collect_grids(&grid.sub_grids),
        })
        .collect()
}

fn walk_grids(ui: &mut egui::Ui, editor: &mut PageEditor, grids: &[GridNode]) {
    for grid in grids {
        pick(ui, editor, &Selection::Grid(grid.id.clone()), &grid.label);
        ui.indent(format!("tree-{}", grid.id), |ui| {
            for (id, label) in &grid.cells {
                pick(ui, editor, &Selection::Cell(id.clone()), label);
            }
            walk_grids(ui, editor, &grid.sub);
        });
    }
}

fn pick(ui: &mut egui::Ui, editor: &mut PageEditor, this: &Selection, label: &str) {
    let on = editor.sel == *this
        || this
            .item_id()
            .is_some_and(|id| editor.extra.iter().any(|item| item == id));
    let response = ui.selectable_label(on, label);
    if response.clicked() {
        editor.sel = this.clone();
        editor.extra.clear();
    }
    if response.secondary_clicked() {
        editor.sel = this.clone();
        editor.extra.clear();
    }
    response.context_menu(|ui| editor.item_context_menu(ui));
}
