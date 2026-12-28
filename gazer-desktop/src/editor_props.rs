//! Property inspector for the selected page, grid, cell, or zone.

use eframe::egui;
use gazer_core::page::{ActionType, NavScope, PageAction, PageDocument, PageFlow, PageLeaf};

use super::doc::{self, Selection};
use super::place::{self, flow_name, labeled_int, labeled_text, ROLES, TEXT_STYLES, VISIBLE_WHEN};
use super::PageEditor;

impl PageEditor {
    pub(super) fn props_pane(&mut self, ui: &mut egui::Ui) {
        ui.label("Properties");
        egui::ScrollArea::vertical()
            .id_salt("page-props")
            .show(ui, |ui| {
                self.page_fields(ui);
                ui.separator();
                match self.sel.clone() {
                    Selection::Grid(id) => self.grid_fields(ui, &id),
                    Selection::Cell(id) => self.cell_fields(ui, &id),
                    Selection::Zone(id) => self.zone_fields(ui, &id),
                    Selection::Style(id) => self.style_fields(ui, &id),
                    Selection::Dwell(id) => self.dwell_fields(ui, &id),
                    Selection::Page => {
                        ui.label("Select a cell, zone, or grid on the canvas.");
                    }
                }
            });
    }

    fn page_fields(&mut self, ui: &mut egui::Ui) {
        ui.strong("Page");
        let Some((id, name, layers, mut master, mut auto_close, style, scan, activation)) =
            self.check.document.as_ref().map(|page| {
                (
                    page.id.clone(),
                    page.name.clone(),
                    doc::layers_csv(&page.show_layers),
                    page.master,
                    page.auto_close,
                    page.style.clone(),
                    page.dwell.scan_grace.unwrap_or(-1),
                    page.dwell
                        .activation
                        .as_ref()
                        .map(|steps| {
                            steps
                                .iter()
                                .map(|step| step.to_string())
                                .collect::<Vec<_>>()
                                .join(",")
                        })
                        .unwrap_or_default(),
                )
            })
        else {
            return;
        };
        if let Some(id) = labeled_text(ui, "Id", &id) {
            self.mutate(|doc| doc.id = id.trim().to_string());
        }
        if let Some(name) = labeled_text(ui, "Name", &name) {
            self.mutate(|doc| doc.name = name);
        }
        if let Some(layers) = labeled_text(ui, "Show layers", &layers) {
            self.mutate(|doc| doc.show_layers = doc::parse_layers(&layers));
        }
        if ui.checkbox(&mut master, "Process-lifetime root").changed() {
            self.mutate(|doc| doc.master = master);
        }
        if ui
            .checkbox(&mut auto_close, "Auto-close when idle")
            .changed()
        {
            self.mutate(|doc| doc.auto_close = auto_close);
        }
        self.page_chrome(ui, &style);
        if let Some(ms) = labeled_int(ui, "Scan ms (-1 default)", scan, -1, 5000) {
            self.mutate(|doc| {
                doc.dwell.scan_grace = if ms < 0 { None } else { Some(ms) };
            });
        }
        if let Some(next) = labeled_text(ui, "Dwell sequence", &activation) {
            self.mutate(|doc| {
                let steps: Vec<i32> = next
                    .split(|ch: char| ch == ',' || ch.is_whitespace())
                    .filter_map(|part| part.trim().parse().ok())
                    .collect();
                doc.dwell.activation = if steps.is_empty() { None } else { Some(steps) };
            });
        }
    }

    fn grid_fields(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(grid) = self
            .check
            .document
            .as_ref()
            .and_then(|page| page.find_grid(id))
            .cloned()
        else {
            ui.label("Grid is gone.");
            return;
        };
        ui.strong(flow_name(grid.flow));
        let shown_id = if grid.authored_id {
            grid.id.clone()
        } else {
            String::new()
        };
        if let Some(next) = labeled_text(ui, "Id", &shown_id) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    doc::set_grid_id(grid, next);
                }
            });
        }
        let mut flow = grid.flow;
        egui::ComboBox::from_id_salt("grid-flow")
            .selected_text(flow_name(flow))
            .show_ui(ui, |ui| {
                for (name, value) in [
                    ("Grid", PageFlow::Mesh),
                    ("Row", PageFlow::Row),
                    ("Column", PageFlow::Column),
                    ("Card", PageFlow::Card),
                ] {
                    ui.selectable_value(&mut flow, value, name);
                }
            });
        if flow != grid.flow {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.flow = flow;
                }
            });
        }
        if let Some(src) = labeled_text(ui, "Source page", &grid.src) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.src = src.trim().to_string();
                    if !grid.src.is_empty() {
                        grid.cells.clear();
                        grid.sub_grids.clear();
                    }
                }
            });
        }
        if let Some(src_grid) = labeled_text(ui, "Source grid", &grid.src_grid) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.src_grid = src_grid.trim().to_string();
                }
            });
        }
        if let Some(rows) = labeled_int(ui, "Rows", grid.rows, 1, 48) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.rows = rows;
                }
            });
        }
        if let Some(cols) = labeled_int(ui, "Columns", grid.columns, 1, 48) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.columns = cols;
                }
            });
        }
        if let Some(gap) = labeled_int(ui, "Gap px", grid.gap_px, 0, 64) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.gap_px = gap;
                }
            });
        }
        if let Some(layers) = labeled_text(ui, "Layers", &doc::layers_csv(&grid.layers)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.layers = doc::parse_layers(&layers);
                }
            });
        }
        let mut shell = grid.shell;
        if ui.checkbox(&mut shell, "Shell (always on top)").changed() {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.shell = shell;
                }
            });
        }
        let mut auto_close = grid.auto_close;
        if ui
            .checkbox(&mut auto_close, "Auto-close when idle")
            .changed()
        {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.auto_close = auto_close;
                }
            });
        }
        self.grid_placement(ui, id, &grid);
        self.grid_chrome(ui, id, &grid.style);
    }

    fn cell_fields(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(cell) = self
            .check
            .document
            .as_ref()
            .and_then(|page| page.find_cell(id))
            .cloned()
        else {
            ui.label("Cell is gone.");
            return;
        };
        ui.strong("Cell");
        self.leaf_fields(ui, id, &cell.leaf);
        if let Some(row) = labeled_int(ui, "Row", cell.row, 0, 64) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(cell) = doc.find_cell_mut(&id) {
                    cell.row = row;
                }
            });
        }
        if let Some(col) = labeled_int(ui, "Column", cell.col, 0, 64) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(cell) = doc.find_cell_mut(&id) {
                    cell.col = col;
                }
            });
        }
        if let Some(span) = labeled_int(ui, "Row span", cell.row_span, 1, 16) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(cell) = doc.find_cell_mut(&id) {
                    cell.row_span = span;
                }
            });
        }
        if let Some(span) = labeled_int(ui, "Column span", cell.col_span, 1, 16) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(cell) = doc.find_cell_mut(&id) {
                    cell.col_span = span;
                }
            });
        }
        self.leaf_chrome(ui, id, &cell.leaf.style);
        self.action_fields(ui, id, &cell.leaf);
    }

    fn zone_fields(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(zone) = self
            .check
            .document
            .as_ref()
            .and_then(|page| page.find_zone(id))
            .cloned()
        else {
            ui.label("Zone is gone.");
            return;
        };
        ui.strong("Zone");
        self.leaf_fields(ui, id, &zone.leaf);
        if let Some(layers) = labeled_text(ui, "Layers", &doc::layers_csv(&zone.layers)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.layers = doc::parse_layers(&layers);
                }
            });
        }
        self.zone_placement(ui, id, &zone);
        self.leaf_chrome(ui, id, &zone.leaf.style);
        self.action_fields(ui, id, &zone.leaf);
    }

    fn style_fields(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(chrome) = self.check.document.as_ref().and_then(|page| {
            page.styles
                .iter()
                .find(|(style, _)| style == id)
                .map(|(_, chrome)| chrome.clone())
        }) else {
            ui.label("Style is gone.");
            return;
        };
        ui.strong("Named style");
        if let Some(next) = labeled_text(ui, "Id", id) {
            let id = id.to_string();
            let trimmed = next.trim().to_string();
            self.mutate(|doc| {
                if let Some(row) = doc.styles.iter_mut().find(|(style, _)| style == &id) {
                    row.0.clone_from(&trimmed);
                }
            });
            if !trimmed.is_empty() {
                self.sel = Selection::Style(trimmed);
            }
        }
        self.style_chrome(ui, id, &chrome);
    }

    fn dwell_fields(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(dwell) = self.check.document.as_ref().and_then(|page| {
            page.dwells
                .iter()
                .find(|(name, _)| name == id)
                .map(|(_, dwell)| dwell.clone())
        }) else {
            ui.label("Dwell is gone.");
            return;
        };
        ui.strong("Named dwell");
        if let Some(next) = labeled_text(ui, "Id", id) {
            let id = id.to_string();
            let trimmed = next.trim().to_string();
            self.mutate(|doc| {
                if let Some(row) = doc.dwells.iter_mut().find(|(name, _)| name == &id) {
                    row.0.clone_from(&trimmed);
                }
            });
            if !trimmed.is_empty() {
                self.sel = Selection::Dwell(trimmed);
            }
        }
        let scan = dwell.scan_grace.unwrap_or(-1);
        if let Some(ms) = labeled_int(ui, "Scan ms (-1 default)", scan, -1, 5000) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some((_, dwell)) = doc.dwells.iter_mut().find(|(name, _)| name == &id) {
                    dwell.scan_grace = if ms < 0 { None } else { Some(ms) };
                }
            });
        }
        let activation = dwell
            .activation
            .as_ref()
            .map(|steps| {
                steps
                    .iter()
                    .map(|step| step.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        if let Some(next) = labeled_text(ui, "Dwell sequence", &activation) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some((_, dwell)) = doc.dwells.iter_mut().find(|(name, _)| name == &id) {
                    let steps: Vec<i32> = next
                        .split(|ch: char| ch == ',' || ch.is_whitespace())
                        .filter_map(|part| part.trim().parse().ok())
                        .collect();
                    dwell.activation = if steps.is_empty() { None } else { Some(steps) };
                }
            });
        }
    }

    fn leaf_fields(&mut self, ui: &mut egui::Ui, id: &str, leaf: &PageLeaf) {
        let shown_id = if leaf.authored_id {
            leaf.id.clone()
        } else {
            String::new()
        };
        if let Some(next) = labeled_text(ui, "Id", &shown_id) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    doc::set_leaf_id(leaf, next);
                }
            });
        }
        if let Some(label) = labeled_text(ui, "Label", &leaf.label) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.label = label;
                }
            });
        }
        if let Some(caption) = labeled_text(ui, "Caption", &leaf.caption) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.caption = caption;
                }
            });
        }
        if let Some(icon) = labeled_text(ui, "Icon", &leaf.icon) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.icon = icon.trim().to_string();
                }
            });
        }
        if let Some(role) =
            place::labeled_combo(ui, format!("role-{id}"), "Role", &leaf.role, ROLES)
        {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.role = role;
                }
            });
        }
        if let Some(visible) = place::labeled_combo(
            ui,
            format!("when-{id}"),
            "Visible when",
            &leaf.visible_when,
            VISIBLE_WHEN,
        ) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.visible_when = visible;
                }
            });
        }
        if let Some(style) = place::labeled_combo(
            ui,
            format!("text-style-{id}"),
            "Text style",
            &leaf.text_style,
            TEXT_STYLES,
        ) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.text_style = style;
                }
            });
        }
        if let Some(key) = labeled_text(ui, "Setting key", &leaf.setting_key) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.setting_key = key.trim().to_string();
                }
            });
        }
        if let Some(style_id) = labeled_text(ui, "Style id", &leaf.style_id) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.style_id = style_id.trim().to_string();
                }
            });
        }
        if let Some(dwell_id) = labeled_text(ui, "Dwell id", &leaf.dwell_id) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.dwell_id = dwell_id.trim().to_string();
                }
            });
        }
        let scan = leaf.dwell.scan_grace.unwrap_or(-1);
        if let Some(ms) = labeled_int(ui, "Scan ms (-1 default)", scan, -1, 5000) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.dwell.scan_grace = if ms < 0 { None } else { Some(ms) };
                }
            });
        }
        let dwell_grace = leaf.dwell.dwell_grace.unwrap_or(-1);
        if let Some(ms) = labeled_int(ui, "Dwell grace ms (-1 default)", dwell_grace, -1, 5000) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.dwell.dwell_grace = if ms < 0 { None } else { Some(ms) };
                }
            });
        }
        let activation = leaf
            .dwell
            .activation
            .as_ref()
            .map(|steps| {
                steps
                    .iter()
                    .map(|step| step.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        if let Some(next) = labeled_text(ui, "Dwell sequence", &activation) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    let steps: Vec<i32> = next
                        .split(|ch: char| ch == ',' || ch.is_whitespace())
                        .filter_map(|part| part.trim().parse().ok())
                        .collect();
                    leaf.dwell.activation = if steps.is_empty() { None } else { Some(steps) };
                }
            });
        }
        let mut exempt = leaf.suspend_exempt;
        if ui
            .checkbox(&mut exempt, "Exempt from dwell suspend")
            .changed()
        {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.suspend_exempt = exempt;
                }
            });
        }
        let mut looped = leaf.action_loop;
        if ui.checkbox(&mut looped, "Loop actions").changed() {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(leaf) = doc.find_leaf_mut(&id) {
                    leaf.action_loop = looped;
                }
            });
        }
    }

    fn action_fields(&mut self, ui: &mut egui::Ui, id: &str, leaf: &PageLeaf) {
        ui.separator();
        ui.strong("Action");
        let action = leaf.actions.first();
        let mut kind = action_kind(action);
        egui::ComboBox::from_id_salt(format!("act-kind-{id}"))
            .selected_text(kind_label(kind))
            .show_ui(ui, |ui| {
                for option in ACTION_KINDS {
                    ui.selectable_value(&mut kind, *option, kind_label(*option));
                }
            });
        if kind != action_kind(action) {
            let id = id.to_string();
            self.mutate(|doc| set_action_kind(doc, &id, kind));
        }
        let value = action_value(action);
        if let Some(kind) = kind {
            if let Some(next) = labeled_text(ui, "Value", &value) {
                let id = id.to_string();
                self.mutate(|doc| set_action_value(doc, &id, kind, next));
            }
        }
    }
}

const ACTION_KINDS: &[Option<ActionType>] = &[
    None,
    Some(ActionType::Command),
    Some(ActionType::Speak),
    Some(ActionType::Nav),
    Some(ActionType::HostPage),
    Some(ActionType::GoBack),
    Some(ActionType::ShowLayers),
    Some(ActionType::Send),
    Some(ActionType::Click),
];

fn action_kind(action: Option<&PageAction>) -> Option<ActionType> {
    match action.map(|action| action.ty) {
        Some(
            ty @ (ActionType::Command
            | ActionType::Speak
            | ActionType::Nav
            | ActionType::HostPage
            | ActionType::GoBack
            | ActionType::ShowLayers
            | ActionType::Send
            | ActionType::Click),
        ) => Some(ty),
        _ => None,
    }
}

fn kind_label(kind: Option<ActionType>) -> &'static str {
    match kind {
        Some(ActionType::Command) => "command",
        Some(ActionType::Speak) => "speak",
        Some(ActionType::Nav) => "nav",
        Some(ActionType::HostPage) => "hostPage",
        Some(ActionType::GoBack) => "goBack",
        Some(ActionType::ShowLayers) => "showLayers",
        Some(ActionType::Send) => "send",
        Some(ActionType::Click) => "click",
        _ => "(none)",
    }
}

fn action_value(action: Option<&PageAction>) -> String {
    let Some(action) = action else {
        return String::new();
    };
    match action.ty {
        ActionType::Command => action.command.clone(),
        ActionType::Speak => action.speak_text.clone(),
        ActionType::Nav => action.target_id.clone(),
        ActionType::HostPage => action.host_id.clone(),
        ActionType::GoBack => String::new(),
        ActionType::ShowLayers => super::doc::layers_csv(&action.layers),
        ActionType::Send => action.send_key.clone(),
        ActionType::Click => action.button.clone(),
        _ => action.value.clone(),
    }
}

fn set_action_kind(doc: &mut PageDocument, id: &str, kind: Option<ActionType>) {
    let Some(leaf) = doc.find_leaf_mut(id) else {
        return;
    };
    let Some(ty) = kind else {
        leaf.actions.clear();
        return;
    };
    let mut action = leaf.actions.first().cloned().unwrap_or_default();
    action.ty = ty;
    if ty == ActionType::Nav {
        action.target_scope = NavScope::Id;
    }
    if leaf.actions.is_empty() {
        leaf.actions.push(action);
    } else {
        leaf.actions[0] = action;
    }
}

fn set_action_value(doc: &mut PageDocument, id: &str, kind: ActionType, value: String) {
    let empty = doc
        .find_leaf(id)
        .map(|leaf| leaf.actions.is_empty())
        .unwrap_or(true);
    if empty {
        set_action_kind(doc, id, Some(kind));
    }
    let Some(leaf) = doc.find_leaf_mut(id) else {
        return;
    };
    let Some(action) = leaf.actions.first_mut() else {
        return;
    };
    match kind {
        ActionType::Command => action.command = value.trim().to_string(),
        ActionType::Speak => action.speak_text = value,
        ActionType::Nav => action.target_id = value.trim().to_string(),
        ActionType::HostPage => action.host_id = value.trim().to_string(),
        ActionType::ShowLayers => action.layers = doc::parse_layers(&value),
        ActionType::Send => action.send_key = value.trim().to_string(),
        ActionType::Click => action.button = value.trim().to_string(),
        _ => {}
    }
}
