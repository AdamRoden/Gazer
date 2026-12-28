//! Placement, chrome, and closed-list property widgets.

use eframe::egui;
use gazer_core::page::{
    anchor_name, pair_token, parse_pair, parse_track_list, track_list_token, PageAnchor, PageBox,
    PageChrome, PageDocument, PageFlow, PageGrid, PageZone, ProgressStyle,
};

use super::PageEditor;

const ANCHORS: &[PageAnchor] = &[
    PageAnchor::TopLeft,
    PageAnchor::Top,
    PageAnchor::TopRight,
    PageAnchor::Left,
    PageAnchor::Center,
    PageAnchor::Right,
    PageAnchor::BottomLeft,
    PageAnchor::Bottom,
    PageAnchor::BottomRight,
];

pub(super) const ROLES: &[&str] = &[
    "",
    "label",
    "value",
    "tab",
    "toggle",
    "choice",
    "swatch",
    "swatchrect",
    "slider",
    "preview",
    "scrollbar",
    "scrollUp",
    "scrollDown",
];

pub(super) const TEXT_STYLES: &[&str] = &["", "caption", "body", "title", "section", "key"];

pub(super) const VISIBLE_WHEN: &[&str] = &[
    "",
    "expanded",
    "!expanded",
    "dwellSuspend",
    "!dwellSuspend",
    "hover_custom",
    "flash_custom",
];

impl PageEditor {
    pub(super) fn grid_placement(&mut self, ui: &mut egui::Ui, id: &str, grid: &PageGrid) {
        if grid.nested {
            ui.strong("Cell slot");
            if let Some(row) = labeled_int(ui, "Row", grid.row, 0, 64) {
                let id = id.to_string();
                self.mutate(|doc| {
                    if let Some(grid) = doc.find_grid_mut(&id) {
                        grid.row = row;
                    }
                });
            }
            if let Some(col) = labeled_int(ui, "Column", grid.col, 0, 64) {
                let id = id.to_string();
                self.mutate(|doc| {
                    if let Some(grid) = doc.find_grid_mut(&id) {
                        grid.col = col;
                    }
                });
            }
            if let Some(span) = labeled_int(ui, "Row span", grid.row_span, 1, 16) {
                let id = id.to_string();
                self.mutate(|doc| {
                    if let Some(grid) = doc.find_grid_mut(&id) {
                        grid.row_span = span;
                    }
                });
            }
            if let Some(span) = labeled_int(ui, "Column span", grid.col_span, 1, 16) {
                let id = id.to_string();
                self.mutate(|doc| {
                    if let Some(grid) = doc.find_grid_mut(&id) {
                        grid.col_span = span;
                    }
                });
            }
            return;
        }
        ui.strong("Placement");
        let mut desktop = grid.desktop_mode;
        if ui.checkbox(&mut desktop, "Desktop work area").changed() {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.desktop_mode = desktop;
                }
            });
        }
        if let Some(anchor) = labeled_anchor(ui, id, grid.anchor) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.anchor = anchor;
                }
            });
        }
        if let Some(offset) = labeled_pair(ui, "Offset", &pair_token(&grid.offset)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.offset = offset;
                }
            });
        }
        if let Some(size) = labeled_pair(ui, "Size", &pair_token(&grid.size)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.size = size;
                }
            });
        }
        let mut drawer = grid.drawer_motion;
        if ui.checkbox(&mut drawer, "Drawer motion").changed() {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.drawer_motion = drawer;
                }
            });
        }
        if let Some(pad) = labeled_int(ui, "Padding", grid.margin_px, 0, 200) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(grid) = doc.find_grid_mut(&id) {
                    grid.margin_px = pad;
                }
            });
        }
        if let Some(tracks) = labeled_text(ui, "Row heights", &track_list_token(&grid.row_tracks)) {
            if let Ok(parsed) = parse_track_list(&tracks) {
                let id = id.to_string();
                self.mutate(|doc| {
                    if let Some(grid) = doc.find_grid_mut(&id) {
                        grid.row_tracks = parsed;
                    }
                });
            }
        }
        if let Some(tracks) =
            labeled_text(ui, "Column widths", &track_list_token(&grid.column_tracks))
        {
            if let Ok(parsed) = parse_track_list(&tracks) {
                let id = id.to_string();
                self.mutate(|doc| {
                    if let Some(grid) = doc.find_grid_mut(&id) {
                        grid.column_tracks = parsed;
                    }
                });
            }
        }
    }

    pub(super) fn zone_placement(&mut self, ui: &mut egui::Ui, id: &str, zone: &PageZone) {
        ui.strong("Placement");
        let mut desktop = zone.desktop_mode;
        if ui.checkbox(&mut desktop, "Desktop work area").changed() {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.desktop_mode = desktop;
                }
            });
        }
        if let Some(anchor) = labeled_anchor(ui, id, zone.anchor) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.anchor = anchor;
                }
            });
        }
        if let Some(offset) = labeled_pair(ui, "Offset", &pair_token(&zone.offset)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.offset = offset;
                }
            });
        }
        if let Some(size) = labeled_pair(ui, "Size", &pair_token(&zone.size)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.size = size;
                }
            });
        }
        ui.strong("Dwell zone");
        if let Some(offset) = labeled_pair(ui, "Dwell offset", &pair_token(&zone.dwell_offset)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.dwell_offset = offset;
                }
            });
        }
        if let Some(size) = labeled_pair(ui, "Dwell size", &pair_token(&zone.dwell_size)) {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.dwell_size = size;
                }
            });
        }
        let mut shell = zone.shell;
        if ui.checkbox(&mut shell, "Shell (always on top)").changed() {
            let id = id.to_string();
            self.mutate(|doc| {
                if let Some(zone) = doc.find_zone_mut(&id) {
                    zone.shell = shell;
                }
            });
        }
    }

    pub(super) fn page_chrome(&mut self, ui: &mut egui::Ui, chrome: &PageChrome) {
        ui.strong("Look");
        self.chrome_fields(ui, chrome, |doc| Some(&mut doc.style));
    }

    pub(super) fn grid_chrome(&mut self, ui: &mut egui::Ui, id: &str, chrome: &PageChrome) {
        ui.strong("Look");
        let id = id.to_string();
        self.chrome_fields(ui, chrome, move |doc| {
            doc.find_grid_mut(&id).map(|grid| &mut grid.style)
        });
    }

    pub(super) fn leaf_chrome(&mut self, ui: &mut egui::Ui, id: &str, chrome: &PageChrome) {
        ui.strong("Look");
        let id = id.to_string();
        self.chrome_fields(ui, chrome, move |doc| {
            doc.find_leaf_mut(&id).map(|leaf| &mut leaf.style)
        });
    }

    pub(super) fn style_chrome(&mut self, ui: &mut egui::Ui, id: &str, chrome: &PageChrome) {
        let id = id.to_string();
        self.chrome_fields(ui, chrome, move |doc| {
            doc.styles
                .iter_mut()
                .find(|(style, _)| style == &id)
                .map(|(_, chrome)| chrome)
        });
    }

    fn chrome_fields(
        &mut self,
        ui: &mut egui::Ui,
        chrome: &PageChrome,
        locate: impl Fn(&mut PageDocument) -> Option<&mut PageChrome>,
    ) {
        if let Some(background) = labeled_text(ui, "Background", &chrome.background) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    chrome.background = background.trim().to_string();
                }
            });
        }
        if let Some(foreground) = labeled_text(ui, "Foreground", &chrome.foreground) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    chrome.foreground = foreground.trim().to_string();
                }
            });
        }
        if let Some(border) = labeled_text(ui, "Border", &chrome.border) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    chrome.border = border.trim().to_string();
                }
            });
        }
        let thickness = chrome
            .thickness
            .as_ref()
            .map(PageBox::to_token)
            .unwrap_or_default();
        if let Some(next) = labeled_text(ui, "Thickness", &thickness) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    let trimmed = next.trim();
                    chrome.thickness = if trimmed.is_empty() {
                        None
                    } else {
                        Some(PageBox::from_token(trimmed))
                    };
                }
            });
        }
        let radius = chrome
            .radius
            .as_ref()
            .map(PageBox::to_token)
            .unwrap_or_default();
        if let Some(next) = labeled_text(ui, "Radius", &radius) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    let trimmed = next.trim();
                    chrome.radius = if trimmed.is_empty() {
                        None
                    } else {
                        Some(PageBox::from_token(trimmed))
                    };
                }
            });
        }
        let blur = chrome
            .blur
            .map(|value| format!("{value}"))
            .unwrap_or_default();
        if let Some(next) = labeled_text(ui, "Frosted blur", &blur) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    let trimmed = next.trim();
                    chrome.blur = if trimmed.is_empty() {
                        None
                    } else {
                        trimmed.parse().ok()
                    };
                }
            });
        }
        let progress = chrome
            .progress_style
            .map(ProgressStyle::to_csv)
            .unwrap_or_default();
        if let Some(next) = labeled_text(ui, "Progress style", &progress) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    let trimmed = next.trim();
                    chrome.progress_style = if trimmed.is_empty() {
                        None
                    } else {
                        Some(ProgressStyle::from_csv(trimmed))
                    };
                }
            });
        }
        if let Some(color) = labeled_text(ui, "Progress color", &chrome.progress_color) {
            self.mutate(|doc| {
                if let Some(chrome) = locate(doc) {
                    chrome.progress_color = color.trim().to_string();
                }
            });
        }
    }
}

pub(super) fn labeled_combo(
    ui: &mut egui::Ui,
    salt: String,
    label: &str,
    value: &str,
    options: &[&str],
) -> Option<String> {
    let mut next = value.to_string();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(salt)
            .selected_text(if next.is_empty() { "(none)" } else { &next })
            .show_ui(ui, |ui| {
                for option in options {
                    let shown = if option.is_empty() { "(none)" } else { option };
                    if ui.selectable_label(*option == value, shown).clicked() {
                        next = (*option).to_string();
                        changed = true;
                    }
                }
                if !value.is_empty() && !options.contains(&value) {
                    let _ = ui.selectable_label(true, value);
                }
            });
    });
    changed.then_some(next)
}

fn labeled_anchor(ui: &mut egui::Ui, salt: &str, value: PageAnchor) -> Option<PageAnchor> {
    let mut next = value;
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Anchor");
        egui::ComboBox::from_id_salt(format!("anchor-{salt}"))
            .selected_text(anchor_name(next))
            .show_ui(ui, |ui| {
                for anchor in ANCHORS {
                    if ui
                        .selectable_value(&mut next, *anchor, anchor_name(*anchor))
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
    });
    changed.then_some(next)
}

fn labeled_pair(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
) -> Option<gazer_core::page::PageDimPair> {
    labeled_text(ui, label, value).and_then(|text| parse_pair(&text).ok())
}

pub(super) fn flow_name(flow: PageFlow) -> &'static str {
    match flow {
        PageFlow::Mesh => "Grid",
        PageFlow::Row => "Row",
        PageFlow::Column => "Column",
        PageFlow::Card => "Card",
    }
}

pub(super) fn labeled_text(ui: &mut egui::Ui, label: &str, value: &str) -> Option<String> {
    let mut edit = value.to_string();
    let response = ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::TextEdit::singleline(&mut edit).desired_width(160.0))
    });
    if response.inner.lost_focus() && edit != value {
        Some(edit)
    } else {
        None
    }
}

pub(super) fn labeled_int(
    ui: &mut egui::Ui,
    label: &str,
    value: i32,
    min: i32,
    max: i32,
) -> Option<i32> {
    let mut edit = value;
    let response = ui
        .horizontal(|ui| {
            ui.label(label);
            ui.add(egui::DragValue::new(&mut edit).range(min..=max))
        })
        .inner;
    let commit =
        (response.drag_stopped() || (response.changed() && !response.dragged())) && edit != value;
    if commit {
        Some(edit)
    } else {
        None
    }
}
