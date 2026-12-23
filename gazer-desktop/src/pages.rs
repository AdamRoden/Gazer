//! The dock plus the pages opened on top of it.
//!
//! Newest open page is last, so it is hit first. A grid `src` is filled from
//! that layout file, and a Host action swaps the slot.

use std::path::PathBuf;

use gazer_core::page::{
    load_page_file, BoardEffect, BoardScreen, BoardTarget, PageCell, PageDocument, PageGrid,
};

struct LivePage {
    doc: PageDocument,
    shown: Vec<i32>,
}

pub struct PageStack {
    root: Option<LivePage>,
    open: Vec<LivePage>,
    error: Option<String>,
}

impl PageStack {
    pub fn load_live_page(&mut self, mut doc: PageDocument) {
        fill_document(&mut doc);
        let shown = if doc.show_layers.is_empty() {
            vec![1]
        } else {
            doc.show_layers.clone()
        };
        self.root = Some(LivePage { doc, shown });
        self.open.clear();
        self.error = None;
    }

    pub fn load_main() -> Self {
        let mut stack = Self {
            root: None,
            open: Vec::new(),
            error: None,
        };
        match load_filled("main") {
            Ok(doc) => {
                let shown = doc.show_layers.clone();
                stack.root = Some(LivePage { doc, shown });
            }
            Err(error) => stack.error = Some(error),
        }
        stack
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn layers_label(&self) -> String {
        let Some(root) = &self.root else {
            return String::new();
        };
        let layers = root
            .shown
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        if self.open.is_empty() {
            return layers;
        }
        let names = self
            .open
            .iter()
            .map(|page| page.doc.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        format!("{layers} · {names}")
    }

    pub fn targets(
        &mut self,
        screen: BoardScreen,
        phrase: &str,
        props: &dyn Fn(&str) -> bool,
    ) -> Vec<BoardTarget> {
        use gazer_core::page::layout_with;
        self.stamp_phrase(phrase);
        let Some(root) = &self.root else {
            return Vec::new();
        };
        let mut all = layout_with(&root.doc, screen, &root.shown, props);
        for page in &self.open {
            all.extend(layout_with(&page.doc, screen, &page.shown, props));
        }
        all
    }

    /// Page effects from one cell. Phrase, speech, and injection stay with the window.
    pub fn effect(&mut self, effect: &BoardEffect, source: &str) -> Result<(), String> {
        match effect {
            BoardEffect::ShowLayers(layers) => {
                if let Some(page) = self.page_mut(source) {
                    page.shown.clone_from(layers);
                }
                Ok(())
            }
            BoardEffect::Open(id) => self.open_page(id),
            BoardEffect::Toggle(id) => {
                if self.open.iter().any(|page| page.doc.id == *id) {
                    self.close_id(id);
                    Ok(())
                } else {
                    self.open_page(id)
                }
            }
            BoardEffect::CloseAll => {
                self.open.clear();
                Ok(())
            }
            BoardEffect::CloseOthers => {
                self.open.retain(|page| page.doc.id == source);
                Ok(())
            }
            BoardEffect::CloseSelf => {
                self.close_id(source);
                Ok(())
            }
            BoardEffect::GoBack => {
                self.open.pop();
                Ok(())
            }
            BoardEffect::Host(fragment) => self.host(source, fragment),
            BoardEffect::Scroll(delta) => {
                self.scroll(source, *delta);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn stamp_phrase(&mut self, phrase: &str) {
        let Some(page) = self.page_mut("compose") else {
            return;
        };
        if let Some(cell) = find_cell(&mut page.doc.grids, "phrase") {
            cell.leaf.label = phrase.to_string();
        }
    }

    pub fn scroll(&mut self, page_id: &str, delta: i32) {
        let Some(page) = self.page_mut(page_id) else {
            return;
        };
        shift_scroll(&mut page.doc.grids, delta);
    }

    pub fn open_page(&mut self, id: &str) -> Result<(), String> {
        if self.root.as_ref().is_some_and(|page| page.doc.id == id) {
            return Ok(());
        }
        if let Some(index) = self.open.iter().position(|page| page.doc.id == id) {
            let page = self.open.remove(index);
            self.open.push(page);
            return Ok(());
        }
        let doc = load_filled(id)?;
        let shown = doc.show_layers.clone();
        self.open.push(LivePage { doc, shown });
        Ok(())
    }

    fn close_id(&mut self, id: &str) {
        self.open.retain(|page| page.doc.id != id);
    }

    fn host(&mut self, host_id: &str, fragment: &str) -> Result<(), String> {
        {
            let page = self
                .page_mut(host_id)
                .ok_or_else(|| format!("No host page {host_id}"))?;
            let slot = find_src_slot(&mut page.doc.grids)
                .ok_or_else(|| format!("Page '{host_id}' has no src slot"))?;
            slot.src = fragment.to_string();
        }
        let page = self
            .page_mut(host_id)
            .ok_or_else(|| format!("No host page {host_id}"))?;
        let mut stack = vec![host_id.to_string()];
        fill_grids(&mut page.doc.grids, &mut stack);
        Ok(())
    }

    fn page_mut(&mut self, id: &str) -> Option<&mut LivePage> {
        if self.root.as_ref().is_some_and(|page| page.doc.id == id) {
            return self.root.as_mut();
        }
        self.open.iter_mut().find(|page| page.doc.id == id)
    }
}

pub fn fill_document(doc: &mut PageDocument) {
    let mut stack = if doc.id.is_empty() {
        Vec::new()
    } else {
        vec![doc.id.clone()]
    };
    fill_grids(&mut doc.grids, &mut stack);
}

fn load_filled(id: &str) -> Result<PageDocument, String> {
    let mut stack = Vec::new();
    load_filled_in(id, &mut stack)
}

fn load_filled_in(id: &str, stack: &mut Vec<String>) -> Result<PageDocument, String> {
    if stack.iter().any(|open| open == id) {
        return Err(format!("src cycle involving {id}"));
    }
    stack.push(id.to_string());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../resources/layouts")
        .join(format!("{id}.xml"));
    let mut doc = load_page_file(&path)?;
    fill_grids(&mut doc.grids, stack);
    stack.pop();
    Ok(doc)
}

fn fill_grids(grids: &mut [PageGrid], stack: &mut Vec<String>) {
    for grid in grids {
        if !grid.src.is_empty() {
            if let Ok(frag) = load_filled_in(&grid.src, stack) {
                let sourced = if grid.src_grid.is_empty() {
                    frag.grids.first()
                } else {
                    frag.find_grid(&grid.src_grid)
                };
                if let Some(sourced) = sourced {
                    grid.rows = sourced.rows;
                    grid.columns = sourced.columns;
                    grid.gap_px = sourced.gap_px;
                    grid.margin_px = sourced.margin_px;
                    grid.row_tracks = sourced.row_tracks.clone();
                    grid.column_tracks = sourced.column_tracks.clone();
                    grid.flow = sourced.flow;
                    grid.cells = sourced.cells.clone();
                    grid.sub_grids = sourced.sub_grids.clone();
                }
            }
        }
        fill_grids(&mut grid.sub_grids, stack);
    }
}

fn shift_scroll(grids: &mut [PageGrid], delta: i32) {
    for grid in grids {
        if grid.scroll {
            grid.scroll_offset = (grid.scroll_offset + delta).max(0);
        }
        shift_scroll(&mut grid.sub_grids, delta);
    }
}

fn find_cell<'a>(grids: &'a mut [PageGrid], id: &str) -> Option<&'a mut PageCell> {
    for grid in grids {
        if let Some(cell) = grid.cells.iter_mut().find(|cell| cell.leaf.id == id) {
            return Some(cell);
        }
        if let Some(cell) = find_cell(&mut grid.sub_grids, id) {
            return Some(cell);
        }
    }
    None
}

fn find_src_slot(grids: &mut [PageGrid]) -> Option<&mut PageGrid> {
    for grid in grids {
        if !grid.src.is_empty() {
            return Some(grid);
        }
        if let Some(found) = find_src_slot(&mut grid.sub_grids) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> BoardScreen {
        BoardScreen {
            width: 1920.0,
            height: 1080.0,
        }
    }

    #[test]
    fn the_keyboard_opens_in_front_and_close_all_removes_it() {
        let mut stack = PageStack::load_main();
        stack.open_page("qwerty_main").unwrap();
        let targets = stack.targets(screen(), "", &|_| false);
        assert!(targets.iter().any(|target| {
            target.page_id == "qwerty_main"
                && target.effects.iter().any(
                    |effect| matches!(effect, BoardEffect::Inject(name) if name == "backspace"),
                )
        }));
        stack.effect(&BoardEffect::CloseAll, "main").unwrap();
        assert!(stack
            .targets(screen(), "", &|_| false)
            .iter()
            .all(|target| target.page_id != "qwerty_main"));
    }

    #[test]
    fn settings_hosts_dwell_then_speak() {
        let mut stack = PageStack::load_main();
        stack.open_page("main_settings_host").unwrap();
        let dwell = stack.targets(screen(), "", &|_| false);
        assert!(dwell.iter().any(|target| target.label == "Dwell"));
        stack
            .effect(
                &BoardEffect::Host("main_settings_speak".into()),
                "main_settings_host",
            )
            .unwrap();
        let speak = stack.targets(screen(), "", &|_| false);
        assert!(speak.iter().any(|target| target.label == "Speech"));
        assert!(speak.iter().all(|target| target.label != "Presets"));
    }

    #[test]
    fn a_live_page_replaces_the_dock() {
        let mut stack = PageStack::load_main();
        let xml = r#"<Page id="live" name="Live"><Grid rows="1" columns="1"><Button id="go" label="Go"/></Grid></Page>"#;
        let page = gazer_core::page::load_page_xml(xml).unwrap();
        stack.load_live_page(page);
        let targets = stack.targets(screen(), "", &|_| false);
        assert!(targets
            .iter()
            .any(|target| target.page_id == "live" && target.label == "Go"));
        assert!(targets.iter().all(|target| target.page_id != "main"));
    }
}
