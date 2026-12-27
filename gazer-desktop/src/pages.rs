//! The dock plus the pages opened on top of it.
//!
//! Open pages paint oldest first. The master dock is last, so it stays in front.
//! A grid `src` is filled from that layout file, and a Host action swaps the slot.

use std::collections::HashMap;

use gazer_core::compose_board::{stamp_compose, ComposeLive};
use gazer_core::page::{
    layout_scene, load_page_file, BoardEffect, BoardLayout, BoardScreen, NavHistory, PageDocument,
    PageGrid,
};
use gazer_core::stamp_settings;

use crate::session::SettingsStamp;

#[path = "pages_scroll.rs"]
mod settings_scroll;

#[derive(Clone)]
struct LivePage {
    doc: PageDocument,
    shown: Vec<i32>,
}

#[derive(Clone)]
struct PageSnap {
    root: Option<LivePage>,
    open: Vec<LivePage>,
}

impl PartialEq for PageSnap {
    fn eq(&self, other: &Self) -> bool {
        fn same(a: &LivePage, b: &LivePage) -> bool {
            a.doc.id == b.doc.id && a.shown == b.shown && a.doc.show_layers == b.doc.show_layers
        }
        match (&self.root, &other.root) {
            (Some(a), Some(b)) if !same(a, b) => return false,
            (None, None) | (Some(_), Some(_)) => {}
            _ => return false,
        }
        self.open.len() == other.open.len()
            && self
                .open
                .iter()
                .zip(other.open.iter())
                .all(|(a, b)| same(a, b))
    }
}

pub struct PageStack {
    root: Option<LivePage>,
    open: Vec<LivePage>,
    error: Option<String>,
    crumbs: NavHistory<PageSnap>,
    compose_caret: i32,
    compose_predictions: Vec<String>,
    compose_topic: String,
    compose_actions: bool,
    compose_history: bool,
    compose_history_lines: Vec<String>,
    compose_topics: Vec<gazer_core::SoundboardTopic>,
    compose_edit: bool,
    compose_speaking: bool,
    compose_note: String,
    compose_edit_id: String,
    compose_sel_start: i32,
    compose_sel_end: i32,
    compose_sapi_fallback: bool,
    settings: SettingsStamp,
    auto_collapse_main: bool,
    /// Per-fragment settings scroll, matching Qt `m_settingsScroll` keyed by page id.
    scroll: HashMap<String, i32>,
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
        self.crumbs.clear();
        self.error = None;
    }

    pub fn load_main() -> Self {
        let mut stack = Self {
            root: None,
            open: Vec::new(),
            error: None,
            crumbs: NavHistory::default(),
            compose_caret: 0,
            compose_predictions: Vec::new(),
            compose_topic: "starter-everyday".to_string(),
            compose_actions: false,
            compose_history: false,
            compose_history_lines: Vec::new(),
            compose_topics: gazer_core::starter_topics(),
            compose_edit: false,
            compose_speaking: false,
            compose_note: String::new(),
            compose_edit_id: String::new(),
            compose_sel_start: -1,
            compose_sel_end: -1,
            compose_sapi_fallback: false,
            settings: SettingsStamp::default(),
            auto_collapse_main: true,
            scroll: HashMap::new(),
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

    pub fn layout(
        &mut self,
        screen: BoardScreen,
        phrase: &str,
        props: &dyn Fn(&str) -> bool,
        dwell_suspended: bool,
    ) -> BoardLayout {
        self.stamp_phrase(phrase);
        self.stamp_settings_pages();
        let Some(root) = &self.root else {
            return BoardLayout::default();
        };
        let mut all = BoardLayout::default();
        for page in &self.open {
            let piece = layout_scene(&page.doc, screen, &page.shown, props, dwell_suspended);
            all.surfaces.extend(piece.surfaces);
            all.targets.extend(piece.targets);
            all.page_canvases.extend(piece.page_canvases);
        }
        let master = layout_scene(&root.doc, screen, &root.shown, props, dwell_suspended);
        all.surfaces.extend(master.surfaces);
        all.targets.extend(master.targets);
        all.page_canvases.extend(master.page_canvases);
        self.clamp_settings_scroll(&all);
        all
    }

    /// Layout with a temporary master `shown` set, used while the drawer dismisses.
    pub fn layout_with_root_shown(
        &mut self,
        screen: BoardScreen,
        phrase: &str,
        props: &dyn Fn(&str) -> bool,
        dwell_suspended: bool,
        root_shown: &[i32],
    ) -> BoardLayout {
        self.stamp_phrase(phrase);
        self.stamp_settings_pages();
        let Some(root) = &self.root else {
            return BoardLayout::default();
        };
        let mut all = BoardLayout::default();
        for page in &self.open {
            let piece = layout_scene(&page.doc, screen, &page.shown, props, dwell_suspended);
            all.surfaces.extend(piece.surfaces);
            all.targets.extend(piece.targets);
            all.page_canvases.extend(piece.page_canvases);
        }
        let master = layout_scene(&root.doc, screen, root_shown, props, dwell_suspended);
        all.surfaces.extend(master.surfaces);
        all.targets.extend(master.targets);
        all.page_canvases.extend(master.page_canvases);
        self.clamp_settings_scroll(&all);
        all
    }

    pub fn root_shown(&self) -> Vec<i32> {
        self.root
            .as_ref()
            .map(|page| page.shown.clone())
            .unwrap_or_default()
    }

    /// Identity of the frosted chrome: root layers plus open page ids.
    #[must_use]
    pub fn frost_key(&self) -> String {
        let mut key = self
            .root_shown()
            .iter()
            .map(|layer| layer.to_string())
            .collect::<Vec<_>>()
            .join(",");
        for page in &self.open {
            key.push('|');
            key.push_str(&page.doc.id);
        }
        key
    }

    /// Catalog id of the docked master page.
    #[must_use]
    pub fn root_id(&self) -> &str {
        self.root
            .as_ref()
            .map(|page| page.doc.id.as_str())
            .unwrap_or("")
    }

    /// True when `id` is the root or an open page.
    #[must_use]
    pub fn page_open(&self, id: &str) -> bool {
        self.root.as_ref().is_some_and(|page| page.doc.id == id)
            || self.open.iter().any(|page| page.doc.id == id)
    }

    /// Docked master is layer 1. Expanded drawer is layer 2.
    pub fn apply_start_docked(&mut self, start_docked: bool) {
        let layers = if start_docked { vec![1] } else { vec![2] };
        let _ = self.effect(&BoardEffect::ShowLayers(layers), "main");
    }

    pub fn set_auto_collapse_main(&mut self, on: bool) {
        self.auto_collapse_main = on;
    }

    /// Collapse the master drawer after a page opens, matching Qt `autoCollapseMain`.
    pub fn collapse_main_if(&mut self, auto_collapse: bool) {
        if auto_collapse && !self.open.is_empty() {
            self.hide_root_auto_close();
        }
    }

    pub fn drawer_motion_shown_in(&self, shown: &[i32]) -> bool {
        let Some(root) = &self.root else {
            return false;
        };
        root.doc
            .grids
            .iter()
            .any(|grid| grid.drawer_motion && layers_visible(&grid.layers, shown))
    }

    pub fn drawer_motion_shown(&self) -> bool {
        self.drawer_motion_shown_in(&self.root_shown())
    }

    pub fn auto_close_page_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if let Some(root) = &self.root {
            let hide_root = root
                .doc
                .grids
                .iter()
                .any(|grid| grid.auto_close && layers_visible(&grid.layers, &root.shown));
            if hide_root && !root.doc.id.is_empty() {
                ids.push(root.doc.id.clone());
            }
        }
        for page in &self.open {
            let opted = page.doc.auto_close || page.doc.grids.iter().any(|grid| grid.auto_close);
            if opted && !page.doc.id.is_empty() {
                ids.push(page.doc.id.clone());
            }
        }
        ids
    }

    pub fn close_auto_close_pages(&mut self) {
        self.open.retain(|page| {
            !(page.doc.auto_close || page.doc.grids.iter().any(|grid| grid.auto_close))
        });
    }

    pub fn hide_root_auto_close(&mut self) {
        let Some(root) = self.root.as_mut() else {
            return;
        };
        let mut drop = Vec::new();
        for grid in &root.doc.grids {
            if grid.auto_close && layers_visible(&grid.layers, &root.shown) {
                for layer in &grid.layers {
                    if !drop.contains(layer) {
                        drop.push(*layer);
                    }
                }
            }
        }
        if drop.is_empty() {
            return;
        }
        root.shown.retain(|layer| !drop.contains(layer));
        if root.shown.is_empty() {
            root.shown.push(1);
        }
    }

    /// True while a master grid is shown or a page is open.
    pub fn expanded(&self) -> bool {
        if !self.open.is_empty() {
            return true;
        }
        let Some(root) = &self.root else {
            return false;
        };
        root.doc
            .grids
            .iter()
            .any(|grid| layers_visible(&grid.layers, &root.shown))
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
            BoardEffect::GoBack => self.go_back(),
            BoardEffect::Host(fragment) => self.host(source, fragment),
            BoardEffect::Scroll(delta) => {
                self.scroll(source, *delta);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_compose_live(
        &mut self,
        caret: i32,
        predictions: Vec<String>,
        topic: &str,
        board_actions: bool,
        history: bool,
        history_lines: Vec<String>,
        compose: &crate::compose::ComposeState,
        speaking: bool,
        sel_start: i32,
        sel_end: i32,
        sapi_fallback: bool,
    ) {
        self.compose_caret = caret;
        self.compose_predictions = predictions;
        if !topic.is_empty() {
            self.compose_topic = topic.to_string();
        }
        self.compose_actions = board_actions;
        self.compose_history = history;
        self.compose_history_lines = history_lines;
        self.compose_topics = compose.board.topics.clone();
        self.compose_edit = compose.edit_mode;
        self.compose_speaking = speaking;
        self.compose_note = compose.board_note.clone();
        self.compose_edit_id = compose.edit_id.clone();
        self.compose_sel_start = sel_start;
        self.compose_sel_end = sel_end;
        self.compose_sapi_fallback = sapi_fallback;
    }

    pub fn open_document(&mut self, mut doc: PageDocument) {
        fill_document(&mut doc);
        let shown = if doc.show_layers.is_empty() {
            vec![1]
        } else {
            doc.show_layers.clone()
        };
        if let Some(index) = self.open.iter().position(|page| page.doc.id == doc.id) {
            self.open.remove(index);
        }
        self.open.push(LivePage { doc, shown });
    }

    pub fn set_settings_stamp(&mut self, stamp: SettingsStamp) {
        let prev_query = self.settings.defaults_query.clone();
        let prev_filter = json_text(&self.settings.doc, "defaultsFilter");
        let next_filter = json_text(&stamp.doc, "defaultsFilter");
        if prev_query != stamp.defaults_query || prev_filter != next_filter {
            self.scroll.insert("main_settings_defaults".to_string(), 0);
        }
        self.settings = stamp;
    }

    pub fn close_live_editors(&mut self) {
        for id in crate::session::LIVE_EDITOR_IDS {
            self.close_id(id);
        }
    }

    pub fn close_page(&mut self, id: &str) {
        self.close_id(id);
    }

    fn stamp_settings_pages(&mut self) {
        {
            let live = self.settings.live();
            if let Some(root) = self.root.as_mut() {
                stamp_settings(&mut root.doc, &live);
                self.settings.stamp_defaults(&mut root.doc);
            }
            for page in &mut self.open {
                stamp_settings(&mut page.doc, &live);
                self.settings.stamp_defaults(&mut page.doc);
            }
        }
        self.restamp_settings_scroll();
    }

    fn stamp_phrase(&mut self, phrase: &str) {
        let live = ComposeLive {
            phrase,
            caret_utf16: self.compose_caret,
            predictions: &self.compose_predictions,
            topic_id: &self.compose_topic,
            board_actions: self.compose_actions,
            history_open: self.compose_history,
            history: &self.compose_history_lines,
            topics: &self.compose_topics,
            edit_mode: self.compose_edit,
            speaking: self.compose_speaking,
            board_note: &self.compose_note,
            sapi_fallback: self.compose_sapi_fallback,
            sel_start: self.compose_sel_start,
            sel_end: self.compose_sel_end,
            edit_id: &self.compose_edit_id,
        };
        if let Some(page) = self.open.iter_mut().find(|page| page.doc.id == "compose") {
            stamp_compose(&mut page.doc, &live);
        }
    }

    #[cfg(test)]
    pub fn has_open_pages(&self) -> bool {
        !self.open.is_empty()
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
        self.collapse_main_if(self.auto_collapse_main);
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

    pub fn push_breadcrumb(&mut self) {
        self.crumbs.push(self.capture());
    }

    pub fn go_back(&mut self) -> Result<(), String> {
        let snap = self
            .crumbs
            .pop()
            .ok_or_else(|| "No page breadcrumb to go back to".to_string())?;
        self.root = snap.root;
        self.open = snap.open;
        Ok(())
    }

    fn capture(&self) -> PageSnap {
        PageSnap {
            root: self.root.clone(),
            open: self.open.clone(),
        }
    }

    fn page_mut(&mut self, id: &str) -> Option<&mut LivePage> {
        if self.root.as_ref().is_some_and(|page| page.doc.id == id) {
            return self.root.as_mut();
        }
        self.open.iter_mut().find(|page| page.doc.id == id)
    }

    fn page(&self, id: &str) -> Option<&LivePage> {
        if self.root.as_ref().is_some_and(|page| page.doc.id == id) {
            return self.root.as_ref();
        }
        self.open.iter().find(|page| page.doc.id == id)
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
    let path = crate::paths::layout_file(id);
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
                    grid.scroll = sourced.scroll;
                    grid.scroll_offset = sourced.scroll_offset;
                    grid.cells = sourced.cells.clone();
                    grid.sub_grids = sourced.sub_grids.clone();
                }
            }
        }
        fill_grids(&mut grid.sub_grids, stack);
    }
}

fn json_text(doc: &serde_json::Value, key: &str) -> String {
    doc.get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn layers_visible(item: &[i32], shown: &[i32]) -> bool {
    let item = if item.is_empty() { &[1][..] } else { item };
    let shown = if shown.is_empty() { &[1][..] } else { shown };
    item.iter().any(|layer| shown.contains(layer))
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
        BoardScreen::new(1920.0, 1080.0)
    }

    #[test]
    fn the_keyboard_opens_and_close_all_removes_it() {
        let mut stack = PageStack::load_main();
        stack.open_page("qwerty_main").unwrap();
        let targets = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(targets.iter().any(|target| {
            target.page_id == "qwerty_main"
                && target.effects.iter().any(
                    |effect| matches!(effect, BoardEffect::Inject(name) if name == "backspace"),
                )
        }));
        stack.effect(&BoardEffect::CloseAll, "main").unwrap();
        assert!(stack
            .layout(screen(), "", &|_| false, false)
            .targets
            .iter()
            .all(|target| target.page_id != "qwerty_main"));
    }

    #[test]
    fn the_master_dock_paints_last_and_wins_the_overlap() {
        use gazer_core::page::hit_board_scene;
        let mut stack = PageStack::load_main();
        stack.open_page("qwerty_main").unwrap();
        let layout = stack.layout(screen(), "", &|_| false, false);
        let last_page = layout
            .targets
            .last()
            .map(|target| target.page_id.as_str())
            .unwrap();
        assert_eq!(last_page, "main");
        let show = layout
            .targets
            .iter()
            .find(|target| target.id == "show")
            .unwrap();
        let hit = hit_board_scene(
            &layout.surfaces,
            &layout.targets,
            show.rect.x + show.rect.w / 2.0,
            show.rect.y + show.rect.h / 2.0,
        )
        .unwrap();
        assert_eq!(hit.page_id, "main");
        assert_eq!(hit.id, "show");
        let first_open = layout
            .targets
            .iter()
            .position(|target| target.page_id == "qwerty_main")
            .unwrap();
        let first_main = layout
            .targets
            .iter()
            .position(|target| target.page_id == "main")
            .unwrap();
        assert!(first_open < first_main);
    }

    #[test]
    fn expanded_is_true_for_the_drawer_or_an_open_page() {
        let mut stack = PageStack::load_main();
        assert!(!stack.expanded());
        stack
            .effect(&BoardEffect::ShowLayers(vec![2]), "main")
            .unwrap();
        assert!(stack.expanded());
        stack
            .effect(&BoardEffect::ShowLayers(vec![1]), "main")
            .unwrap();
        stack.open_page("qwerty_main").unwrap();
        assert!(stack.expanded());
    }

    #[test]
    fn settings_pages_stamp_head_harper_and_defaults() {
        let mut stack = PageStack::load_main();
        stack.set_settings_stamp(crate::session::SettingsStamp {
            doc: serde_json::json!({
                "headPoseMaps": [{
                    "id": "yaw1",
                    "source": "yaw",
                    "dest": "mouseX",
                    "enabled": true,
                    "points": [[-30.0, -600.0], [30.0, 600.0]]
                }],
                "harperReplacements": [{"from": "brb", "to": "be right back"}],
                "harperDictionary": ["gazer"],
                "scanGraceMs": 180,
                "defaultsFilter": "Dwell"
            }),
            defaults_picked: vec!["scanGraceMs".to_string()],
            devices: crate::audio_out::playback_devices(),
            api_key: "sk_test_abcd".to_string(),
            vigem_caption: "Ready — virtual Xbox pad available".to_string(),
            ..crate::session::SettingsStamp::default()
        });
        stack.open_page("main_settings_head_pose").unwrap();
        let head = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(head.iter().any(|target| target.label == "Edit"));
        assert!(head.iter().any(|target| target.label == "Duplicate"));
        stack.open_page("main_settings_language").unwrap();
        let language = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(language
            .iter()
            .any(|target| target.label == "Abbreviations"));
        assert!(language
            .iter()
            .any(|target| target.label == "Ignored words"));
        assert!(language
            .iter()
            .any(|target| target.effects.iter().any(|effect| {
                matches!(effect, BoardEffect::Setting(name) if name == "settings.harper.dict.add")
            })));
        stack.open_page("main_settings_defaults").unwrap();
        let defaults = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(defaults.iter().any(|target| target.label == "Scan grace"));
        assert!(defaults.iter().any(|target| target.label == "180 ms"));
        stack.open_page("main_settings_speak").unwrap();
        let speak = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(speak.iter().any(|target| target.label.contains("Key set")));
        stack.open_page("main_settings_setup").unwrap();
        let setup = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(setup.iter().any(
            |target| target.caption.contains("virtual Xbox") || target.label.contains("ViGEm")
        ));
    }

    #[test]
    fn settings_hosts_dwell_then_speak() {
        let mut stack = PageStack::load_main();
        stack.open_page("main_settings_host").unwrap();
        let dwell = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(dwell.iter().any(|target| target.label == "Dwell"));
        stack
            .effect(
                &BoardEffect::Host("main_settings_speak".into()),
                "main_settings_host",
            )
            .unwrap();
        let speak = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(speak.iter().any(|target| target.label == "Speech"));
        assert!(speak.iter().all(|target| target.label != "Presets"));
    }

    #[test]
    fn settings_host_stamps_the_head_column() {
        let mut stack = PageStack::load_main();
        stack.set_settings_stamp(crate::session::SettingsStamp {
            doc: serde_json::json!({
                "headPoseMaps": [{
                    "id": "yaw1",
                    "source": "yaw",
                    "dest": "mouseX",
                    "enabled": true,
                    "points": [[-30.0, -600.0], [30.0, 600.0]]
                }]
            }),
            ..crate::session::SettingsStamp::default()
        });
        stack.open_page("main_settings_host").unwrap();
        stack
            .effect(
                &BoardEffect::Host("main_settings_head_pose".into()),
                "main_settings_host",
            )
            .unwrap();
        let head = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(stack.shows_settings_face("main_settings_head_pose"));
        assert!(head.iter().any(|target| target.label == "Edit"));
        assert!(head.iter().any(|target| target.label == "Duplicate"));
        assert!(head
            .iter()
            .any(|target| target.role.eq_ignore_ascii_case("curvefield")));
    }

    #[test]
    fn settings_scroll_keeps_offset_after_a_head_stamp() {
        let mut stack = PageStack::load_main();
        stack.open_page("main_settings_host").unwrap();
        assert!(stack.set_settings_scroll("main_settings_host", 96));
        assert_eq!(stack.settings_scroll_offset("main_settings_host"), 96);
        let _ = stack.layout(screen(), "", &|_| false, false);
        let kept = stack.settings_scroll_offset("main_settings_host");
        let _ = stack.layout(screen(), "", &|_| false, false);
        assert_eq!(stack.settings_scroll_offset("main_settings_host"), kept);
    }

    #[test]
    fn a_live_page_replaces_the_dock() {
        let mut stack = PageStack::load_main();
        let xml = r#"<Page id="live" name="Live"><Grid rows="1" columns="1"><Button id="go" label="Go"/></Grid></Page>"#;
        let page = gazer_core::page::load_page_xml(xml).unwrap();
        stack.load_live_page(page);
        let targets = stack.layout(screen(), "", &|_| false, false).targets;
        assert!(targets
            .iter()
            .any(|target| target.page_id == "live" && target.label == "Go"));
        assert!(targets.iter().all(|target| target.page_id != "main"));
    }

    #[test]
    fn go_back_restores_the_prior_layers_and_open_pages() {
        let mut stack = PageStack::load_main();
        stack
            .effect(&BoardEffect::ShowLayers(vec![2]), "main")
            .unwrap();
        stack.push_breadcrumb();
        stack.open_page("qwerty_main").unwrap();
        stack
            .effect(&BoardEffect::ShowLayers(vec![1]), "main")
            .unwrap();
        stack.go_back().unwrap();
        assert_eq!(stack.root_shown(), vec![2]);
        assert!(stack
            .layout(screen(), "", &|_| false, false)
            .targets
            .iter()
            .all(|target| target.page_id != "qwerty_main"));
        assert_eq!(
            stack.go_back().unwrap_err(),
            "No page breadcrumb to go back to"
        );
    }

    #[test]
    fn compose_open_loads_the_speak_page() {
        let mut stack = PageStack::load_main();
        stack.open_page("compose").unwrap();
        let layout = stack.layout(screen(), "", &|_| false, false);
        assert!(layout
            .targets
            .iter()
            .any(|target| target.page_id == "compose"));
        assert_eq!(
            layout
                .page_canvases
                .iter()
                .find(|(id, _)| id == "main")
                .map(|(_, token)| token.as_str()),
            Some("#aa000000")
        );
        assert!(layout
            .surfaces
            .iter()
            .all(|surface| surface.page_id != "main" || !surface.grid_id.is_empty()));
    }

    #[test]
    fn compose_stamps_topics_insert_chips_and_caret_keys() {
        let mut stack = PageStack::load_main();
        stack.open_page("compose").unwrap();
        let compose = crate::compose::ComposeState::default();
        stack.set_compose_live(
            0,
            vec!["hello".to_string()],
            compose.topic_id(),
            false,
            false,
            Vec::new(),
            &compose,
            true,
            -1,
            -1,
            false,
        );
        let layout = stack.layout(screen(), "Hi", &|_| false, false);
        assert!(layout.targets.iter().any(|target| {
            target.id == "topic_0"
                && target
                    .actions
                    .iter()
                    .any(|action| action.command.starts_with("soundboard.topic."))
        }));
        assert!(layout.targets.iter().any(|target| {
            target.id.starts_with("sb_ins_")
                && target
                    .actions
                    .iter()
                    .any(|action| action.command.starts_with("soundboard.insert."))
        }));
        assert!(layout.targets.iter().any(|target| {
            target.id == "edit"
                && target
                    .actions
                    .iter()
                    .any(|action| action.command == "compose.editPins")
        }));
        assert!(layout.targets.iter().any(|target| target.id == "pred_home"));
        assert!(layout
            .targets
            .iter()
            .any(|target| { target.id == "speak" && target.icon == "Sleep" }));
    }

    #[test]
    fn start_docked_and_auto_collapse_match_qt_layers() {
        let mut stack = PageStack::load_main();
        stack.apply_start_docked(true);
        assert_eq!(stack.root_shown(), vec![1]);
        stack.apply_start_docked(false);
        assert_eq!(stack.root_shown(), vec![2]);
        stack.set_auto_collapse_main(true);
        stack.open_page("qwerty_main").unwrap();
        assert_eq!(stack.root_shown(), vec![1]);
    }
}
