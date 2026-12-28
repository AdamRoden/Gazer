//! Fill ids the loader needs for dwell. Authored ids stay as written.

use std::collections::HashSet;

use super::types::{PageDocument, PageGrid};

/// Fill blank zone, grid, and cell ids. Authored ids stay as written.
pub fn assign_missing_ids(doc: &mut PageDocument) {
    let mut used = HashSet::new();
    if !doc.id.is_empty() {
        used.insert(doc.id.clone());
    }
    for zone in &doc.zones {
        if !zone.leaf.id.is_empty() {
            used.insert(zone.leaf.id.clone());
        }
    }
    for grid in &doc.grids {
        collect_ids(grid, &mut used);
    }
    for zone in &mut doc.zones {
        if zone.leaf.id.is_empty() {
            zone.leaf.id = take_free(&mut used, "zone");
            zone.leaf.authored_id = false;
        }
    }
    for (index, grid) in doc.grids.iter_mut().enumerate() {
        assign_grid(grid, &format!("g{index}"), &mut used);
    }
}

fn collect_ids(grid: &PageGrid, used: &mut HashSet<String>) {
    if !grid.id.is_empty() {
        used.insert(grid.id.clone());
    }
    for cell in &grid.cells {
        if !cell.leaf.id.is_empty() {
            used.insert(cell.leaf.id.clone());
        }
    }
    for sub in &grid.sub_grids {
        collect_ids(sub, used);
    }
}

fn take_free(used: &mut HashSet<String>, base: &str) -> String {
    let base = if base.is_empty() { "item" } else { base };
    let mut id = base.to_string();
    let mut n = 2i32;
    while used.contains(&id) {
        id = format!("{base}{n}");
        n += 1;
    }
    used.insert(id.clone());
    id
}

fn assign_grid(grid: &mut PageGrid, fallback: &str, used: &mut HashSet<String>) {
    if grid.id.is_empty() {
        grid.id = take_free(used, fallback);
        grid.authored_id = false;
    }
    for cell in &mut grid.cells {
        if cell.leaf.id.is_empty() {
            let base = format!("{}/{},{}", grid.id, cell.row, cell.col);
            cell.leaf.id = take_free(used, &base);
            cell.leaf.authored_id = false;
        }
    }
    for sub in &mut grid.sub_grids {
        let fallback = format!("{}/{},{}", grid.id, sub.row, sub.col);
        assign_grid(sub, &fallback, used);
    }
}
