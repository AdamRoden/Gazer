//! In-memory page mutations for the designer. New items start unnamed.

use std::collections::HashSet;

use gazer_core::page::{
    assign_missing_ids, ActionType, PageAction, PageAnchor, PageCell, PageChrome, PageDim,
    PageDocument, PageDwell, PageFlow, PageGrid, PageLeaf, PageZone,
};

#[path = "editor_clip.rs"]
mod clip;
#[path = "editor_layout.rs"]
mod layout;

pub(crate) use clip::*;
pub(crate) use layout::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AddKind {
    Button,
    Label,
    Toggle,
    Tab,
    Slider,
    Zone,
    Grid,
    Row,
    Column,
    Card,
    Subgrid,
}

impl AddKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Label => "label",
            Self::Toggle => "toggle",
            Self::Tab => "tab",
            Self::Slider => "slider",
            Self::Zone => "zone",
            Self::Grid => "grid",
            Self::Row => "row",
            Self::Column => "column",
            Self::Card => "card",
            Self::Subgrid => "subgrid",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Selection {
    #[default]
    Page,
    Grid(String),
    Cell(String),
    Zone(String),
    Style(String),
    Dwell(String),
}

impl Selection {
    pub(crate) fn item_id(&self) -> Option<&str> {
        match self {
            Self::Grid(id)
            | Self::Cell(id)
            | Self::Zone(id)
            | Self::Style(id)
            | Self::Dwell(id) => Some(id.as_str()),
            Self::Page => None,
        }
    }

    pub(crate) fn is_leaf(&self) -> bool {
        matches!(self, Self::Cell(_) | Self::Zone(_))
    }
}

pub(crate) fn add_item(doc: &mut PageDocument, kind: AddKind, selected: &Selection) -> Selection {
    match kind {
        AddKind::Zone => add_zone(doc),
        AddKind::Grid => insert_grid(doc, PageFlow::Mesh, false, selected),
        AddKind::Row => insert_grid(
            doc,
            PageFlow::Row,
            !selected_grid_id(doc, selected).is_empty(),
            selected,
        ),
        AddKind::Column => insert_grid(
            doc,
            PageFlow::Column,
            !selected_grid_id(doc, selected).is_empty(),
            selected,
        ),
        AddKind::Card => insert_grid(
            doc,
            PageFlow::Card,
            !selected_grid_id(doc, selected).is_empty(),
            selected,
        ),
        AddKind::Subgrid => insert_grid(doc, PageFlow::Mesh, true, selected),
        AddKind::Button | AddKind::Label | AddKind::Toggle | AddKind::Tab | AddKind::Slider => {
            add_cell(doc, kind, selected)
        }
    }
}

fn add_cell(doc: &mut PageDocument, kind: AddKind, selected: &Selection) -> Selection {
    let own_id = selected
        .item_id()
        .and_then(|id| grid_owning_cell(doc, id).map(|g| g.id.clone()));
    let grid_id = own_id.unwrap_or_else(|| selected_grid_id(doc, selected));
    ensure_primary_grid(doc);
    let (row, col) = if let Some(grid) = doc.find_grid(&grid_id) {
        find_empty_cell(grid).unwrap_or((grid.rows, 0))
    } else if let Some(grid) = primary_grid(doc) {
        find_empty_cell(grid).unwrap_or((grid.rows, 0))
    } else {
        (0, 0)
    };
    add_cell_at(doc, kind, &grid_id, row, col)
}

pub(crate) fn add_item_at(
    doc: &mut PageDocument,
    kind: AddKind,
    grid_id: &str,
    row: i32,
    col: i32,
) -> Selection {
    match kind {
        AddKind::Zone => add_zone_at(doc, 200.0, 200.0),
        AddKind::Grid | AddKind::Row | AddKind::Column | AddKind::Card | AddKind::Subgrid => {
            add_item(doc, kind, &Selection::Grid(grid_id.to_string()))
        }
        AddKind::Button | AddKind::Label | AddKind::Toggle | AddKind::Tab | AddKind::Slider => {
            add_cell_at(doc, kind, grid_id, row, col)
        }
    }
}

fn add_cell_at(
    doc: &mut PageDocument,
    kind: AddKind,
    grid_id: &str,
    row: i32,
    col: i32,
) -> Selection {
    let cell = PageCell {
        leaf: PageLeaf {
            authored_id: false,
            label: match kind {
                AddKind::Label => "Label".to_string(),
                AddKind::Tab => "Tab".to_string(),
                AddKind::Slider => "Slider".to_string(),
                _ => "Button".to_string(),
            },
            role: match kind {
                AddKind::Label => "label".to_string(),
                AddKind::Toggle => "toggle".to_string(),
                AddKind::Tab => "tab".to_string(),
                AddKind::Slider => "slider".to_string(),
                _ => String::new(),
            },
            suspend_exempt: kind == AddKind::Toggle,
            actions: match kind {
                AddKind::Toggle => vec![command_action("toggleDwellSuspend")],
                AddKind::Label | AddKind::Tab => Vec::new(),
                _ => vec![send_letter("Button")],
            },
            ..PageLeaf::default()
        },
        row: row.max(0),
        col: col.max(0),
        ..PageCell::default()
    };
    ensure_primary_grid(doc);
    let gid = grid_id.to_string();
    {
        let Some(grid) = grid_mut_or_primary(doc, &gid) else {
            return Selection::Page;
        };
        expand_for_cell(grid, &cell);
        grid.cells.push(cell);
    }
    assign_missing_ids(doc);
    let id = if gid.is_empty() {
        primary_grid(doc)
            .and_then(|g| g.cells.last())
            .map(|c| c.leaf.id.clone())
    } else {
        doc.find_grid(&gid)
            .and_then(|g| g.cells.last())
            .map(|c| c.leaf.id.clone())
    };
    id.map(Selection::Cell).unwrap_or(Selection::Page)
}

fn add_zone(doc: &mut PageDocument) -> Selection {
    add_zone_at(doc, 200.0, 200.0)
}

pub(crate) fn add_zone_at(doc: &mut PageDocument, x: f64, y: f64) -> Selection {
    let mut zone = PageZone {
        leaf: PageLeaf {
            authored_id: false,
            label: "Zone".to_string(),
            ..PageLeaf::default()
        },
        anchor: PageAnchor::TopLeft,
        ..PageZone::default()
    };
    zone.offset.x = PageDim::pixels(x);
    zone.offset.y = PageDim::pixels(y);
    zone.size.x = PageDim::pixels(200.0);
    zone.size.y = PageDim::pixels(120.0);
    zone.dwell_size = zone.size.clone();
    doc.zones.push(zone);
    assign_missing_ids(doc);
    doc.zones
        .last()
        .map(|zone| Selection::Zone(zone.leaf.id.clone()))
        .unwrap_or(Selection::Page)
}

fn insert_grid(
    doc: &mut PageDocument,
    flow: PageFlow,
    nest: bool,
    selected: &Selection,
) -> Selection {
    let mut box_ = PageGrid {
        authored_id: false,
        flow,
        gap_px: 8,
        margin_px: 8,
        ..PageGrid::default()
    };
    match flow {
        PageFlow::Row => {
            box_.rows = 1;
            box_.columns = 3;
        }
        PageFlow::Column | PageFlow::Card => {
            box_.rows = 3;
            box_.columns = 1;
        }
        PageFlow::Mesh if nest => {
            box_.rows = 1;
            box_.columns = 2;
        }
        PageFlow::Mesh => {
            box_.rows = 1;
            box_.columns = 4;
        }
    }
    let parent_id = selected_grid_id(doc, selected);
    if nest {
        ensure_primary_grid(doc);
        {
            let Some(parent) = grid_mut_or_primary(doc, &parent_id) else {
                return Selection::Page;
            };
            let (row, col) = find_empty_cell(parent).unwrap_or((parent.rows, 0));
            if row >= parent.rows {
                parent.rows += 1;
            }
            box_.nested = true;
            box_.row = row;
            box_.col = col;
            parent.sub_grids.push(box_);
        }
        assign_missing_ids(doc);
        let id = if parent_id.is_empty() {
            primary_grid(doc)
                .and_then(|g| g.sub_grids.last())
                .map(|g| g.id.clone())
        } else {
            doc.find_grid(&parent_id)
                .and_then(|g| g.sub_grids.last())
                .map(|g| g.id.clone())
        };
        return id.map(Selection::Grid).unwrap_or(Selection::Page);
    }
    box_.nested = false;
    box_.desktop_mode = true;
    box_.anchor = PageAnchor::Bottom;
    box_.size.x = PageDim::pixels(800.0);
    box_.size.y = PageDim::pixels(280.0);
    doc.grids.push(box_);
    assign_missing_ids(doc);
    doc.grids
        .last()
        .map(|grid| Selection::Grid(grid.id.clone()))
        .unwrap_or(Selection::Page)
}

pub(crate) fn delete_selected(doc: &mut PageDocument, selected: &Selection) -> Selection {
    match selected {
        Selection::Cell(id) => {
            remove_cell(&mut doc.grids, id);
        }
        Selection::Zone(id) => {
            doc.zones.retain(|zone| zone.leaf.id != *id);
        }
        Selection::Grid(id) => {
            if !remove_grid(&mut doc.grids, id) {
                doc.grids.retain(|grid| grid.id != *id);
            }
        }
        Selection::Style(id) => {
            doc.styles.retain(|(style, _)| style != id);
        }
        Selection::Dwell(id) => {
            doc.dwells.retain(|(dwell, _)| dwell != id);
        }
        Selection::Page => {}
    }
    Selection::Page
}

pub(crate) fn move_cell(doc: &mut PageDocument, item_id: &str, row: i32, col: i32, grid_id: &str) {
    let Some(src_id) = grid_owning_cell(doc, item_id).map(|g| g.id.clone()) else {
        return;
    };
    let dst_id = if grid_id.is_empty() {
        src_id.clone()
    } else {
        grid_id.to_string()
    };
    if dst_id == src_id {
        if let Some(grid) = doc.find_grid_mut(&src_id) {
            if let Some(cell) = grid.cells.iter_mut().find(|cell| cell.leaf.id == item_id) {
                cell.row = row;
                cell.col = col;
            }
            if let Some(cell) = grid
                .cells
                .iter()
                .find(|cell| cell.leaf.id == item_id)
                .cloned()
            {
                expand_for_cell(grid, &cell);
            }
        }
        return;
    }
    let Some(src) = doc.find_grid_mut(&src_id) else {
        return;
    };
    let Some(index) = src.cells.iter().position(|cell| cell.leaf.id == item_id) else {
        return;
    };
    let mut moved = src.cells.remove(index);
    moved.row = row;
    moved.col = col;
    let Some(dst) = doc.find_grid_mut(&dst_id) else {
        if let Some(src) = doc.find_grid_mut(&src_id) {
            src.cells.push(moved);
        }
        return;
    };
    expand_for_cell(dst, &moved);
    dst.cells.push(moved);
}

/// Drop `from` onto `onto`. Occupied slots swap row/col.
pub(crate) fn drop_cell(doc: &mut PageDocument, from: &str, onto: &str) {
    if from == onto {
        return;
    }
    let Some(dest) = doc.find_cell(onto) else {
        return;
    };
    let row = dest.row;
    let col = dest.col;
    let Some(grid_id) = grid_owning_cell(doc, onto).map(|g| g.id.clone()) else {
        return;
    };
    if let Some(src) = doc.find_cell(from) {
        let src_row = src.row;
        let src_col = src.col;
        let src_grid = grid_owning_cell(doc, from)
            .map(|g| g.id.clone())
            .unwrap_or_default();
        if src_grid == grid_id {
            if let Some(grid) = doc.find_grid_mut(&grid_id) {
                if let Some(cell) = grid.cells.iter_mut().find(|cell| cell.leaf.id == onto) {
                    cell.row = src_row;
                    cell.col = src_col;
                }
            }
        }
    }
    move_cell(doc, from, row, col, &grid_id);
}

pub(crate) fn set_leaf_id(leaf: &mut PageLeaf, id: String) {
    let trimmed = id.trim().to_string();
    if trimmed.is_empty() {
        leaf.authored_id = false;
    } else {
        leaf.id = trimmed;
        leaf.authored_id = true;
    }
}

pub(crate) fn set_grid_id(grid: &mut PageGrid, id: String) {
    let trimmed = id.trim().to_string();
    if trimmed.is_empty() {
        grid.authored_id = false;
    } else {
        grid.id = trimmed;
        grid.authored_id = true;
    }
}

pub(crate) fn parse_layers(text: &str) -> Vec<i32> {
    let layers: Vec<i32> = text
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter_map(|part| part.trim().parse().ok())
        .filter(|layer| *layer >= 1)
        .collect();
    if layers.is_empty() {
        vec![1]
    } else {
        layers
    }
}

pub(crate) fn layers_csv(layers: &[i32]) -> String {
    layers
        .iter()
        .map(|layer| layer.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn send_letter(label: &str) -> PageAction {
    PageAction {
        ty: ActionType::Send,
        send_key: if label.eq_ignore_ascii_case("button") {
            String::new()
        } else {
            label.to_ascii_lowercase()
        },
        ..PageAction::default()
    }
}

fn command_action(name: &str) -> PageAction {
    PageAction {
        ty: ActionType::Command,
        command: name.to_string(),
        ..PageAction::default()
    }
}

fn selected_grid_id(doc: &PageDocument, selected: &Selection) -> String {
    match selected {
        Selection::Grid(id) => id.clone(),
        Selection::Cell(id) => grid_owning_cell(doc, id)
            .map(|g| g.id.clone())
            .unwrap_or_default(),
        _ => primary_grid(doc).map(|g| g.id.clone()).unwrap_or_default(),
    }
}

pub(crate) fn ensure_primary_grid(doc: &mut PageDocument) {
    if doc.grids.is_empty() {
        let mut grid = PageGrid {
            authored_id: false,
            rows: 1,
            columns: 4,
            gap_px: 8,
            margin_px: 8,
            desktop_mode: true,
            anchor: PageAnchor::Bottom,
            ..PageGrid::default()
        };
        grid.size.x = PageDim::pixels(800.0);
        grid.size.y = PageDim::pixels(280.0);
        doc.grids.push(grid);
        assign_missing_ids(doc);
    }
}

pub(crate) fn primary_grid(doc: &PageDocument) -> Option<&PageGrid> {
    doc.grids.first()
}

pub(crate) fn grid_mut_or_primary<'a>(
    doc: &'a mut PageDocument,
    id: &str,
) -> Option<&'a mut PageGrid> {
    if id.is_empty() || doc.find_grid(id).is_none() {
        doc.grids.first_mut()
    } else {
        doc.find_grid_mut(id)
    }
}

pub(crate) fn grid_owning_cell<'a>(doc: &'a PageDocument, id: &str) -> Option<&'a PageGrid> {
    owning_cell(&doc.grids, id)
}

fn owning_cell<'a>(grids: &'a [PageGrid], id: &str) -> Option<&'a PageGrid> {
    for grid in grids {
        if grid.cells.iter().any(|cell| cell.leaf.id == id) {
            return Some(grid);
        }
        if let Some(found) = owning_cell(&grid.sub_grids, id) {
            return Some(found);
        }
    }
    None
}

fn occupies(row: i32, col: i32, row_span: i32, col_span: i32, at_row: i32, at_col: i32) -> bool {
    at_row >= row
        && at_row < row + row_span.max(1)
        && at_col >= col
        && at_col < col + col_span.max(1)
}

fn slot_taken(grid: &PageGrid, row: i32, col: i32) -> bool {
    grid.cells
        .iter()
        .any(|cell| occupies(cell.row, cell.col, cell.row_span, cell.col_span, row, col))
        || grid
            .sub_grids
            .iter()
            .any(|sub| occupies(sub.row, sub.col, sub.row_span, sub.col_span, row, col))
}

pub(crate) fn find_empty_cell(grid: &PageGrid) -> Option<(i32, i32)> {
    for row in 0..grid.rows.max(0) {
        for col in 0..grid.columns.max(0) {
            if !slot_taken(grid, row, col) {
                return Some((row, col));
            }
        }
    }
    None
}

pub(crate) fn unique_id(doc: &PageDocument, stem: &str) -> String {
    let mut base: String = stem
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if base.is_empty() {
        base = "item".to_string();
    }
    let taken = all_ids(doc);
    if !taken.contains(&base) {
        return base;
    }
    for n in 2..10_000 {
        let id = format!("{base}_{n}");
        if !taken.contains(&id) {
            return id;
        }
    }
    format!("{base}_x")
}

fn all_ids(doc: &PageDocument) -> HashSet<String> {
    let mut ids = HashSet::new();
    ids.insert(doc.id.clone());
    collect_grid_ids(&doc.grids, &mut ids);
    for zone in &doc.zones {
        ids.insert(zone.leaf.id.clone());
    }
    for (id, _) in &doc.styles {
        ids.insert(id.clone());
    }
    for (id, _) in &doc.dwells {
        ids.insert(id.clone());
    }
    ids
}

fn collect_grid_ids(grids: &[PageGrid], ids: &mut HashSet<String>) {
    for grid in grids {
        ids.insert(grid.id.clone());
        for cell in &grid.cells {
            ids.insert(cell.leaf.id.clone());
        }
        collect_grid_ids(&grid.sub_grids, ids);
    }
}

pub(crate) fn add_named_style(doc: &mut PageDocument) -> Selection {
    let id = unique_id(doc, "style");
    doc.styles.push((id.clone(), PageChrome::default()));
    Selection::Style(id)
}

pub(crate) fn add_named_dwell(doc: &mut PageDocument) -> Selection {
    let id = unique_id(doc, "dwell");
    doc.dwells.push((id.clone(), PageDwell::default()));
    Selection::Dwell(id)
}

pub(crate) fn add_grid_row(doc: &mut PageDocument, selected: &Selection) {
    ensure_primary_grid(doc);
    let gid = selected_grid_id(doc, selected);
    if let Some(grid) = grid_mut_or_primary(doc, &gid) {
        grid.rows += 1;
    }
}

pub(crate) fn add_grid_column(doc: &mut PageDocument, selected: &Selection) {
    ensure_primary_grid(doc);
    let gid = selected_grid_id(doc, selected);
    if let Some(grid) = grid_mut_or_primary(doc, &gid) {
        grid.columns += 1;
    }
}

pub(crate) fn expand_for_cell(grid: &mut PageGrid, cell: &PageCell) {
    let need_rows = cell.row.saturating_add(cell.row_span.max(1));
    let need_cols = cell.col.saturating_add(cell.col_span.max(1));
    if need_rows > grid.rows {
        grid.rows = need_rows;
    }
    if need_cols > grid.columns {
        grid.columns = need_cols;
    }
}

fn remove_cell(grids: &mut [PageGrid], id: &str) -> bool {
    for grid in grids.iter_mut() {
        if let Some(index) = grid.cells.iter().position(|cell| cell.leaf.id == id) {
            grid.cells.remove(index);
            return true;
        }
        if remove_cell(&mut grid.sub_grids, id) {
            return true;
        }
    }
    false
}

fn remove_grid(grids: &mut Vec<PageGrid>, id: &str) -> bool {
    if let Some(index) = grids.iter().position(|grid| grid.id == id) {
        grids.remove(index);
        return true;
    }
    for grid in grids.iter_mut() {
        if remove_grid(&mut grid.sub_grids, id) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::page::load_page_xml;

    const STARTER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Page id="untitled" name="Untitled">
  <Grid id="board" rows="1" columns="2" anchor="Center" offset="0,0" size="480,120" gap="8">
    <Button id="hello" label="Hello" speak="Hello"/>
    <Button id="done" label="Done" col="1" showLayers="1"/>
  </Grid>
</Page>
"#;

    #[test]
    fn add_button_fills_the_next_empty_cell() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.grids[0].columns = 3;
        let sel = add_item(&mut doc, AddKind::Button, &Selection::Page);
        let Selection::Cell(id) = sel else {
            panic!("{sel:?}");
        };
        let cell = doc.find_cell(&id).unwrap();
        assert_eq!(cell.row, 0);
        assert_eq!(cell.col, 2);
        assert!(!cell.leaf.authored_id);
        assert_eq!(cell.leaf.label, "Button");
    }

    #[test]
    fn move_cell_rewrites_the_slot_and_swap_drop_exchanges() {
        let mut doc = load_page_xml(STARTER).unwrap();
        move_cell(&mut doc, "hello", 0, 1, "board");
        assert_eq!(doc.find_cell("hello").unwrap().col, 1);
        let mut doc = load_page_xml(STARTER).unwrap();
        drop_cell(&mut doc, "hello", "done");
        assert_eq!(doc.find_cell("hello").unwrap().col, 1);
        assert_eq!(doc.find_cell("done").unwrap().col, 0);
    }

    #[test]
    fn delete_selected_drops_the_cell() {
        let mut doc = load_page_xml(STARTER).unwrap();
        delete_selected(&mut doc, &Selection::Cell("hello".to_string()));
        assert!(doc.find_cell("hello").is_none());
        assert!(doc.find_cell("done").is_some());
    }

    #[test]
    fn add_named_style_uses_a_unique_id() {
        let mut doc = load_page_xml(STARTER).unwrap();
        let Selection::Style(id) = add_named_style(&mut doc) else {
            panic!("style");
        };
        assert_eq!(id, "style");
        let Selection::Style(second) = add_named_style(&mut doc) else {
            panic!("style");
        };
        assert_eq!(second, "style_2");
    }

    #[test]
    fn add_item_at_uses_the_clicked_slot() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.grids[0].rows = 2;
        doc.grids[0].columns = 2;
        let sel = add_item_at(&mut doc, AddKind::Button, "board", 1, 1);
        let Selection::Cell(id) = sel else {
            panic!("{sel:?}");
        };
        let cell = doc.find_cell(&id).unwrap();
        assert_eq!(cell.row, 1);
        assert_eq!(cell.col, 1);
        let sel = add_zone_at(&mut doc, 40.0, 80.0);
        let Selection::Zone(id) = sel else {
            panic!("{sel:?}");
        };
        let zone = doc.find_zone(&id).unwrap();
        assert_eq!(zone.offset.x.value, 40.0);
        assert_eq!(zone.offset.y.value, 80.0);
    }
}
