//! Pack, align, z-order, convert, resize, and nudge.

use gazer_core::page::{PageAnchor, PageCell, PageDim, PageDocument, PageGrid, PageZone};

use super::{
    delete_selected, ensure_primary_grid, expand_for_cell, find_empty_cell, grid_owning_cell,
    primary_grid, Selection,
};

pub(crate) fn resize_zone(doc: &mut PageDocument, id: &str, x: f64, y: f64, w: f64, h: f64) {
    if let Some(zone) = doc.find_zone_mut(id) {
        zone.anchor = PageAnchor::TopLeft;
        zone.offset.x = PageDim::pixels(x);
        zone.offset.y = PageDim::pixels(y);
        zone.size.x = PageDim::pixels(w.max(16.0));
        zone.size.y = PageDim::pixels(h.max(16.0));
    }
}

pub(crate) fn resize_cell_span(
    doc: &mut PageDocument,
    id: &str,
    row: i32,
    col: i32,
    row_span: i32,
    col_span: i32,
) {
    let Some(grid_id) = grid_owning_cell(doc, id).map(|grid| grid.id.clone()) else {
        return;
    };
    if let Some(grid) = doc.find_grid_mut(&grid_id) {
        if let Some(cell) = grid.cells.iter_mut().find(|cell| cell.leaf.id == id) {
            cell.row = row.max(0);
            cell.col = col.max(0);
            cell.row_span = row_span.max(1);
            cell.col_span = col_span.max(1);
        }
        if let Some(cell) = grid.cells.iter().find(|cell| cell.leaf.id == id).cloned() {
            expand_for_cell(grid, &cell);
        }
    }
}

pub(crate) fn nudge_ids(
    doc: &mut PageDocument,
    ids: &[String],
    d_row: i32,
    d_col: i32,
    free_px: i32,
) {
    if d_row == 0 && d_col == 0 {
        return;
    }
    let px = free_px.max(1) as f64;
    for id in ids {
        if doc.find_cell(id).is_some() {
            if let Some(cell) = doc.find_cell_mut(id) {
                cell.row = (cell.row + d_row).max(0);
                cell.col = (cell.col + d_col).max(0);
            }
            if let Some(grid_id) = grid_owning_cell(doc, id).map(|grid| grid.id.clone()) {
                if let Some(grid) = doc.find_grid_mut(&grid_id) {
                    if let Some(cell) = grid.cells.iter().find(|cell| cell.leaf.id == *id).cloned()
                    {
                        expand_for_cell(grid, &cell);
                    }
                }
            }
        } else if let Some(zone) = doc.find_zone_mut(id) {
            let x = if zone.offset.x.is_set() {
                zone.offset.x.value
            } else {
                0.0
            };
            let y = if zone.offset.y.is_set() {
                zone.offset.y.value
            } else {
                0.0
            };
            zone.offset.x = PageDim::pixels(x + d_col as f64 * px);
            zone.offset.y = PageDim::pixels(y + d_row as f64 * px);
        }
    }
}

pub(crate) fn pack_grids(doc: &mut PageDocument) {
    ensure_primary_grid(doc);
    walk_grids_mut(&mut doc.grids, &mut |grid| {
        let mut max_row = 0;
        let mut max_col = 0;
        for cell in &grid.cells {
            max_row = max_row.max(cell.row + cell.row_span.max(1) - 1);
            max_col = max_col.max(cell.col + cell.col_span.max(1) - 1);
        }
        grid.rows = grid.rows.max(1).max(max_row + 1);
        grid.columns = grid.columns.max(1).max(max_col + 1);
    });
}

pub(crate) fn reset_col_spans(doc: &mut PageDocument, ids: &[String]) {
    let n = ids.iter().filter(|id| doc.find_cell(id).is_some()).count();
    if n < 2 {
        return;
    }
    for id in ids {
        if let Some(cell) = doc.find_cell_mut(id) {
            cell.col_span = 1;
        }
    }
}

pub(crate) fn align_selected_row(doc: &mut PageDocument, ids: &[String]) {
    if ids.len() < 2 {
        return;
    }
    let mut row: Option<i32> = None;
    for id in ids {
        if let Some(cell) = doc.find_cell(id) {
            row = Some(match row {
                None => cell.row,
                Some(cur) => cur.min(cell.row),
            });
        }
    }
    let Some(row) = row else {
        return;
    };
    for id in ids {
        if let Some(cell) = doc.find_cell_mut(id) {
            cell.row = row;
        }
    }
}

pub(crate) fn raise_ids(doc: &mut PageDocument, ids: &[String]) {
    walk_grids_mut(&mut doc.grids, &mut |grid| {
        let mut i = grid.cells.len().saturating_sub(1);
        while i > 0 {
            i -= 1;
            if contains_id(ids, &grid.cells[i].leaf.id)
                && !contains_id(ids, &grid.cells[i + 1].leaf.id)
            {
                grid.cells.swap(i, i + 1);
            }
        }
    });
    let mut i = doc.zones.len().saturating_sub(1);
    while i > 0 {
        i -= 1;
        if contains_id(ids, &doc.zones[i].leaf.id) && !contains_id(ids, &doc.zones[i + 1].leaf.id) {
            doc.zones.swap(i, i + 1);
        }
    }
}

pub(crate) fn lower_ids(doc: &mut PageDocument, ids: &[String]) {
    walk_grids_mut(&mut doc.grids, &mut |grid| {
        for i in 1..grid.cells.len() {
            if contains_id(ids, &grid.cells[i].leaf.id)
                && !contains_id(ids, &grid.cells[i - 1].leaf.id)
            {
                grid.cells.swap(i, i - 1);
            }
        }
    });
    for i in 1..doc.zones.len() {
        if contains_id(ids, &doc.zones[i].leaf.id) && !contains_id(ids, &doc.zones[i - 1].leaf.id) {
            doc.zones.swap(i, i - 1);
        }
    }
}

pub(crate) fn convert_to_zone(doc: &mut PageDocument, ids: &[String]) -> Selection {
    let mut last = Selection::Page;
    for id in ids {
        let Some(cell) = doc.find_cell(id).cloned() else {
            continue;
        };
        let zone = zone_from_cell(&cell);
        delete_selected(doc, &Selection::Cell(id.clone()));
        let zone_id = zone.leaf.id.clone();
        doc.zones.push(zone);
        last = Selection::Zone(zone_id);
    }
    last
}

pub(crate) fn convert_to_cell(doc: &mut PageDocument, ids: &[String]) -> Selection {
    ensure_primary_grid(doc);
    let mut last = Selection::Page;
    for id in ids {
        let Some(zone) = doc.find_zone(id).cloned() else {
            continue;
        };
        let mut cell = cell_from_zone(&zone);
        let (row, col) = primary_grid(doc)
            .and_then(find_empty_cell)
            .unwrap_or((0, 0));
        cell.row = row;
        cell.col = col;
        delete_selected(doc, &Selection::Zone(id.clone()));
        if let Some(grid) = doc.grids.first_mut() {
            expand_for_cell(grid, &cell);
            grid.cells.push(cell);
            if let Some(added) = grid.cells.last() {
                last = Selection::Cell(added.leaf.id.clone());
            }
        }
    }
    last
}

#[cfg(test)]
pub(crate) fn snap_px(v: f64) -> f64 {
    (v / 8.0).round() * 8.0
}

#[cfg(test)]
pub(crate) fn move_zone_to(doc: &mut PageDocument, id: &str, x: f64, y: f64) {
    if let Some(zone) = doc.find_zone_mut(id) {
        zone.anchor = PageAnchor::TopLeft;
        zone.offset.x = PageDim::pixels(snap_px(x));
        zone.offset.y = PageDim::pixels(snap_px(y));
    }
}

fn zone_from_cell(cell: &PageCell) -> PageZone {
    let mut zone = PageZone {
        leaf: cell.leaf.clone(),
        anchor: PageAnchor::Bottom,
        ..PageZone::default()
    };
    zone.size.x = PageDim::pixels(200.0);
    zone.size.y = PageDim::pixels(120.0);
    zone.dwell_size = zone.size.clone();
    zone
}

fn cell_from_zone(zone: &PageZone) -> PageCell {
    PageCell {
        leaf: zone.leaf.clone(),
        row_span: 1,
        col_span: 1,
        ..PageCell::default()
    }
}

fn contains_id(ids: &[String], id: &str) -> bool {
    ids.iter().any(|item| item == id)
}

fn walk_grids_mut(grids: &mut [PageGrid], visit: &mut impl FnMut(&mut PageGrid)) {
    for grid in grids {
        visit(grid);
        walk_grids_mut(&mut grid.sub_grids, visit);
    }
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
    fn pack_grid_grows_to_fit_cells() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.grids[0].rows = 1;
        doc.grids[0].columns = 1;
        doc.find_cell_mut("done").unwrap().col = 3;
        pack_grids(&mut doc);
        assert!(doc.grids[0].columns >= 4);
        assert!(doc.grids[0].rows >= 1);
    }

    #[test]
    fn convert_cell_to_zone_and_back() {
        let mut doc = load_page_xml(STARTER).unwrap();
        let sel = convert_to_zone(&mut doc, &["hello".to_string()]);
        assert!(doc.find_cell("hello").is_none());
        let Selection::Zone(id) = sel else {
            panic!("{sel:?}");
        };
        assert_eq!(id, "hello");
        assert_eq!(doc.find_zone("hello").unwrap().leaf.label, "Hello");
        let sel = convert_to_cell(&mut doc, &["hello".to_string()]);
        let Selection::Cell(id) = sel else {
            panic!("{sel:?}");
        };
        assert_eq!(id, "hello");
        assert!(doc.find_zone("hello").is_none());
        assert_eq!(doc.find_cell("hello").unwrap().leaf.label, "Hello");
    }

    #[test]
    fn raise_selected_moves_the_cell_later() {
        let mut doc = load_page_xml(STARTER).unwrap();
        assert_eq!(doc.grids[0].cells[0].leaf.id, "hello");
        raise_ids(&mut doc, &["hello".to_string()]);
        assert_eq!(doc.grids[0].cells[1].leaf.id, "hello");
        lower_ids(&mut doc, &["hello".to_string()]);
        assert_eq!(doc.grids[0].cells[0].leaf.id, "hello");
    }

    #[test]
    fn align_selected_row_uses_the_min_row() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.grids[0].rows = 3;
        doc.find_cell_mut("hello").unwrap().row = 2;
        doc.find_cell_mut("done").unwrap().row = 1;
        align_selected_row(&mut doc, &["hello".to_string(), "done".to_string()]);
        assert_eq!(doc.find_cell("hello").unwrap().row, 1);
        assert_eq!(doc.find_cell("done").unwrap().row, 1);
    }

    #[test]
    fn reset_col_spans_needs_two_cells() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.find_cell_mut("hello").unwrap().col_span = 2;
        reset_col_spans(&mut doc, &["hello".to_string()]);
        assert_eq!(doc.find_cell("hello").unwrap().col_span, 2);
        reset_col_spans(&mut doc, &["hello".to_string(), "done".to_string()]);
        assert_eq!(doc.find_cell("hello").unwrap().col_span, 1);
    }

    #[test]
    fn resize_and_nudge_write_span_and_offset() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.grids[0].rows = 2;
        doc.grids[0].columns = 2;
        let sel = super::super::add_zone_at(&mut doc, 40.0, 80.0);
        let Selection::Zone(id) = sel else {
            panic!("{sel:?}");
        };
        resize_zone(&mut doc, &id, 10.0, 20.0, 300.0, 160.0);
        let zone = doc.find_zone(&id).unwrap();
        assert_eq!(zone.size.x.value, 300.0);
        assert_eq!(zone.size.y.value, 160.0);
        resize_cell_span(&mut doc, "hello", 0, 0, 2, 2);
        let cell = doc.find_cell("hello").unwrap();
        assert_eq!(cell.row_span, 2);
        assert_eq!(cell.col_span, 2);
        nudge_ids(&mut doc, &["done".to_string()], 1, 0, 1);
        assert_eq!(doc.find_cell("done").unwrap().row, 1);
        assert_eq!(snap_px(13.0), 16.0);
        assert_eq!(snap_px(10.0), 8.0);
        convert_to_zone(&mut doc, &["hello".to_string()]);
        move_zone_to(&mut doc, "hello", 13.0, 10.0);
        let zone = doc.find_zone("hello").unwrap();
        assert_eq!(zone.offset.x.value, 16.0);
        assert_eq!(zone.offset.y.value, 8.0);
    }
}
