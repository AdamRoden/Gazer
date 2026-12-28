//! In-session clipboard of a cell or zone, matching Qt `EditorClip`.

use gazer_core::page::{assign_missing_ids, PageCell, PageDim, PageDocument, PageZone};

use super::{expand_for_cell, find_empty_cell, grid_mut_or_primary, grid_owning_cell, Selection};

#[derive(Debug, Clone)]
pub(crate) enum Clip {
    Cell {
        cell: Box<PageCell>,
        grid_id: String,
    },
    Zone(Box<PageZone>),
}

pub(crate) fn copy_selected(doc: &PageDocument, selected: &Selection) -> Option<Clip> {
    match selected {
        Selection::Cell(id) => {
            let cell = doc.find_cell(id)?.clone();
            let grid_id = grid_owning_cell(doc, id)
                .map(|grid| grid.id.clone())
                .unwrap_or_default();
            Some(Clip::Cell {
                cell: Box::new(cell),
                grid_id,
            })
        }
        Selection::Zone(id) => doc.find_zone(id).cloned().map(Box::new).map(Clip::Zone),
        _ => None,
    }
}

pub(crate) fn paste_clip(doc: &mut PageDocument, clip: &Clip) -> Selection {
    match clip {
        Clip::Cell { cell, grid_id } => {
            let mut copy = cell.as_ref().clone();
            copy.leaf.authored_id = false;
            copy.leaf.id.clear();
            let (row, col) = doc
                .find_grid(grid_id)
                .and_then(find_empty_cell)
                .unwrap_or((copy.row + copy.row_span, copy.col));
            copy.row = row;
            copy.col = col;
            {
                let Some(grid) = grid_mut_or_primary(doc, grid_id) else {
                    return Selection::Page;
                };
                expand_for_cell(grid, &copy);
                grid.cells.push(copy);
            }
            assign_missing_ids(doc);
            doc.find_grid(grid_id)
                .and_then(|grid| grid.cells.last())
                .map(|cell| Selection::Cell(cell.leaf.id.clone()))
                .unwrap_or(Selection::Page)
        }
        Clip::Zone(zone) => {
            let mut copy = zone.as_ref().clone();
            copy.leaf.authored_id = false;
            copy.leaf.id.clear();
            copy.offset.x = PageDim::pixels(copy.offset.x.value + 24.0);
            copy.offset.y = PageDim::pixels(copy.offset.y.value + 24.0);
            doc.zones.push(copy);
            assign_missing_ids(doc);
            doc.zones
                .last()
                .map(|zone| Selection::Zone(zone.leaf.id.clone()))
                .unwrap_or(Selection::Page)
        }
    }
}

pub(crate) fn duplicate_selected(doc: &mut PageDocument, selected: &Selection) -> Selection {
    let Some(clip) = copy_selected(doc, selected) else {
        return selected.clone();
    };
    paste_clip(doc, &clip)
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
    fn duplicate_selected_clones_the_cell_into_the_next_slot() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.grids[0].columns = 3;
        let sel = duplicate_selected(&mut doc, &Selection::Cell("hello".to_string()));
        let Selection::Cell(id) = sel else {
            panic!("{sel:?}");
        };
        assert_ne!(id, "hello");
        assert_eq!(doc.find_cell(&id).unwrap().leaf.label, "Hello");
        assert_eq!(doc.find_cell(&id).unwrap().col, 2);
    }

    #[test]
    fn paste_clip_inserts_a_copy_of_the_cell() {
        let mut doc = load_page_xml(STARTER).unwrap();
        doc.grids[0].columns = 3;
        let clip = copy_selected(&doc, &Selection::Cell("hello".to_string())).unwrap();
        let sel = paste_clip(&mut doc, &clip);
        let Selection::Cell(id) = sel else {
            panic!("{sel:?}");
        };
        assert_ne!(id, "hello");
        assert_eq!(doc.find_cell(&id).unwrap().leaf.label, "Hello");
        assert!(doc.find_cell("hello").is_some());
    }
}
