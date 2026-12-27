//! Per-fragment settings scroll, matching Qt `m_settingsScroll`.

use std::collections::HashMap;

use gazer_core::page::{BoardLayout, PageDocument, PageGrid, ScrollBarSpec};

use super::{LivePage, PageStack};

impl PageStack {
    /// True when `id` is showing as its own page or as the hosted settings fragment.
    ///
    /// Matches Qt `PageSession::showsPage` for `main_settings_head_pose` inside
    /// `main_settings_host`.
    #[must_use]
    pub fn shows_settings_face(&self, id: &str) -> bool {
        if self.page_open(id) {
            return true;
        }
        self.root
            .as_ref()
            .filter(|page| page.doc.id.starts_with("main_settings"))
            .and_then(|page| hosted_src(&page.doc))
            .is_some_and(|src| src == id)
            || self.open.iter().any(|page| {
                page.doc.id.starts_with("main_settings")
                    && hosted_src(&page.doc).is_some_and(|src| src == id)
            })
    }

    pub fn scroll(&mut self, page_id: &str, delta: i32) {
        let key = self.scroll_key(page_id);
        if key.starts_with("main_settings") {
            let current = self.scroll.get(&key).copied().unwrap_or(0);
            let next = (current + delta).max(0);
            self.scroll.insert(key, next);
            if let Some(page) = self.page_mut(page_id) {
                stamp_offset(&mut page.doc.grids, next);
            }
            return;
        }
        let Some(page) = self.page_mut(page_id) else {
            return;
        };
        shift_scroll(&mut page.doc.grids, delta);
    }

    /// Gaze thumb on a settings scrollbar. Returns true when the offset changed.
    pub fn set_settings_scroll(&mut self, page_id: &str, offset: i32) -> bool {
        let key = self.scroll_key(page_id);
        if !key.starts_with("main_settings") {
            return false;
        }
        let offset = offset.max(0);
        if self.scroll.get(&key).copied() == Some(offset) {
            return false;
        }
        self.scroll.insert(key, offset);
        if let Some(page) = self.page_mut(page_id) {
            stamp_offset(&mut page.doc.grids, offset);
        }
        true
    }

    fn scroll_key(&self, page_id: &str) -> String {
        let Some(page) = self.page(page_id) else {
            return page_id.to_string();
        };
        hosted_src(&page.doc).unwrap_or_else(|| page.doc.id.clone())
    }

    pub(super) fn restamp_settings_scroll(&mut self) {
        if let Some(root) = self.root.as_mut() {
            stamp_page_scroll(&self.scroll, root);
        }
        for page in &mut self.open {
            stamp_page_scroll(&self.scroll, page);
        }
    }

    pub(super) fn clamp_settings_scroll(&mut self, layout: &BoardLayout) {
        for target in layout.targets.iter().rev() {
            if !target.role.eq_ignore_ascii_case("scrollbar") {
                continue;
            }
            if !target.page_id.starts_with("main_settings") {
                continue;
            }
            let spec = ScrollBarSpec::parse(&target.caption);
            let key = self.scroll_key(&target.page_id);
            self.scroll
                .insert(key, spec.offset.clamp(0, spec.max_offset()));
            break;
        }
    }

    #[cfg(test)]
    pub fn settings_scroll_offset(&self, page_id: &str) -> i32 {
        self.scroll
            .get(&self.scroll_key(page_id))
            .copied()
            .unwrap_or(0)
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

fn stamp_offset(grids: &mut [PageGrid], offset: i32) {
    for grid in grids {
        if grid.scroll {
            grid.scroll_offset = offset.max(0);
        }
        stamp_offset(&mut grid.sub_grids, offset);
    }
}

fn hosted_src(doc: &PageDocument) -> Option<String> {
    src_id(&doc.grids).map(str::to_string)
}

fn src_id(grids: &[PageGrid]) -> Option<&str> {
    for grid in grids {
        if !grid.src.is_empty() {
            return Some(grid.src.as_str());
        }
        if let Some(found) = src_id(&grid.sub_grids) {
            return Some(found);
        }
    }
    None
}

fn stamp_page_scroll(map: &HashMap<String, i32>, page: &mut LivePage) {
    if !page.doc.id.starts_with("main_settings") {
        return;
    }
    let key = hosted_src(&page.doc).unwrap_or_else(|| page.doc.id.clone());
    let offset = map.get(&key).copied().unwrap_or(0);
    stamp_offset(&mut page.doc.grids, offset);
}
