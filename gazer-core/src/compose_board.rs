//! Stamp the live Speak board: rail, topics, soundboard, predictions, phrase.
//!
//! Matches Qt `ComposeUi::decoratePage` / `fillRail` / `fillSoundboard` /
//! `layoutPredictRow` on the shipped `compose.xml` placeholders.

use crate::page::{ActionType, PageAction, PageCell, PageDocument, PageGrid, PageTrackSize};

/// One starter topic, matching `SoundboardStore::starterTopics`.
#[derive(Debug, Clone, Copy)]
pub struct StarterTopic {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub phrases: &'static [&'static str],
}

pub const STARTER_TOPICS: &[StarterTopic] = &[
    StarterTopic {
        id: "starter-everyday",
        name: "Everyday",
        icon: "chat",
        phrases: &["Hello", "Yes", "No", "Please", "Thank you", "I need help"],
    },
    StarterTopic {
        id: "starter-needs",
        name: "Needs",
        icon: "ideas",
        phrases: &["Water", "Bathroom", "Hungry", "Pain", "Tired", "Break"],
    },
    StarterTopic {
        id: "starter-feelings",
        name: "Feelings",
        icon: "palette",
        phrases: &["Happy", "Sad", "Okay", "Frustrated", "Love you", "Wait"],
    },
];

const RAIL: &[(&str, &str, &str)] = &[
    ("compose.openHistory", "History", "history"),
    ("compose.openVoices", "Voice", "recordVoiceOver"),
    ("compose.openStyles", "Style", "palette"),
    ("compose.openTags", "Tag", "sell"),
    ("compose.pin", "Edit", "edit"),
];

/// Live compose fields stamped onto the page before layout.
#[derive(Debug, Clone)]
pub struct ComposeLive<'a> {
    pub phrase: &'a str,
    pub caret_utf16: i32,
    pub predictions: &'a [String],
    pub topic_id: &'a str,
    pub board_actions: bool,
    pub history_open: bool,
    pub history: &'a [String],
}

impl Default for ComposeLive<'_> {
    fn default() -> Self {
        Self {
            phrase: "",
            caret_utf16: 0,
            predictions: &[],
            topic_id: "starter-everyday",
            board_actions: false,
            history_open: false,
            history: &[],
        }
    }
}

/// Fill rail, soundboard, predictions, and the phrase display.
pub fn stamp_compose(doc: &mut PageDocument, live: &ComposeLive<'_>) {
    if doc.id != "compose" {
        return;
    }
    stamp_phrase(doc, live.phrase, live.caret_utf16);
    fill_rail(doc);
    fill_topics_and_board(doc, live);
    fill_predict(doc, live.predictions);
}

fn stamp_phrase(doc: &mut PageDocument, phrase: &str, caret_utf16: i32) {
    if let Some(cell) = find_cell_mut(&mut doc.grids, "phrase") {
        cell.leaf.label = phrase.to_string();
        // Empty role keeps the display interactive so gaze can place the caret.
        cell.leaf.role.clear();
        cell.leaf.caption = format!("caret:{caret_utf16}");
    }
}

fn fill_rail(doc: &mut PageDocument) {
    let Some(grid) = find_grid_mut(&mut doc.grids, "rail") else {
        return;
    };
    grid.cells.clear();
    grid.rows = 8;
    grid.columns = 1;
    for (slot, (command, label, icon)) in RAIL.iter().enumerate() {
        let mut cell = button(&format!("fav_{slot}"), label, icon, command, slot as i32, 0);
        if *command == "compose.openHistory" {
            cell.leaf.active_state = "compose.history".to_string();
        }
        grid.cells.push(cell);
    }
    for slot in RAIL.len()..8 {
        let mut empty = PageCell::default();
        empty.leaf.id = format!("fav_empty_{slot}");
        empty.leaf.role = "label".to_string();
        empty.row = slot as i32;
        grid.cells.push(empty);
    }
}

fn fill_topics_and_board(doc: &mut PageDocument, live: &ComposeLive<'_>) {
    if live.board_actions {
        if let Some(grid) = find_grid_mut(&mut doc.grids, "soundboard") {
            fill_board_actions(grid);
        }
        return;
    }
    if live.history_open {
        if let Some(grid) = find_grid_mut(&mut doc.grids, "soundboard") {
            fill_history(grid, live.history);
        }
        return;
    }
    let topic = STARTER_TOPICS
        .iter()
        .find(|topic| topic.id == live.topic_id)
        .unwrap_or(&STARTER_TOPICS[0]);
    let Some(grid) = find_grid_mut(&mut doc.grids, "soundboard") else {
        return;
    };
    grid.cells.clear();
    grid.sub_grids.clear();
    grid.columns = 4;
    grid.rows = 3;
    for (index, phrase) in topic.phrases.iter().enumerate() {
        let row = (index / 4) as i32;
        let col = (index % 4) as i32;
        let id = format!("sb_{row}_{col}");
        let mut cell = button(&id, phrase, "", &format!("soundboard.play.{id}"), row, col);
        cell.leaf.caption = (*phrase).to_string();
        grid.cells.push(cell);
    }
}

fn fill_history(grid: &mut PageGrid, history: &[String]) {
    grid.cells.clear();
    grid.sub_grids.clear();
    grid.columns = 2;
    grid.rows = 4;
    if history.is_empty() {
        let mut empty = PageCell::default();
        empty.leaf.id = "hist_empty".to_string();
        empty.leaf.label = "No history".to_string();
        empty.leaf.role = "label".to_string();
        grid.cells.push(empty);
        return;
    }
    for (index, line) in history.iter().take(8).enumerate() {
        let row = (index / 2) as i32;
        let col = (index % 2) as i32;
        let id = format!("hist_{index}");
        grid.cells.push(button(
            &id,
            line,
            "",
            &format!("history.speak.{index}"),
            row,
            col,
        ));
    }
}

fn fill_board_actions(grid: &mut PageGrid) {
    grid.cells.clear();
    grid.sub_grids.clear();
    grid.columns = 7;
    grid.rows = 4;
    let faces = [
        ("act_undo", "Undo", "undo", "compose.undo", 1, 0),
        ("act_redo", "Redo", "redo", "compose.redo", 1, 1),
        (
            "act_select",
            "Select all",
            "check",
            "compose.selectAll",
            1,
            2,
        ),
        (
            "act_deselect",
            "Deselect",
            "close",
            "compose.deselect",
            1,
            3,
        ),
        ("act_cut", "Cut", "contentCut", "compose.cut", 1, 4),
        ("act_copy", "Copy", "contentCopy", "compose.copy", 1, 5),
        ("act_paste", "Paste", "contentPaste", "compose.paste", 1, 6),
        ("act_edit", "Edit", "edit", "compose.pin", 2, 0),
        ("act_tag", "Tag", "sell", "compose.openTags", 2, 1),
        ("act_style", "Style", "palette", "compose.openStyles", 2, 2),
        (
            "act_voice",
            "Voice",
            "recordVoiceOver",
            "compose.openVoices",
            2,
            3,
        ),
        (
            "act_history",
            "History",
            "history",
            "compose.openHistory",
            2,
            4,
        ),
        ("act_import", "Import", "folder", "compose.importFile", 2, 5),
        (
            "act_export",
            "Export",
            "description",
            "compose.exportFile",
            2,
            6,
        ),
        (
            "act_close",
            "Close",
            "close",
            "compose.toggleBoardActions",
            3,
            0,
        ),
        ("act_vol_down", "", "ArrowLeft", "volume.dec", 3, 1),
        ("act_vol_up", "", "ArrowRight", "volume.inc", 3, 6),
    ];
    for (id, label, icon, command, row, col) in faces {
        grid.cells.push(button(id, label, icon, command, row, col));
    }
}

fn fill_predict(doc: &mut PageDocument, predictions: &[String]) {
    let Some(grid) = find_grid_mut(&mut doc.grids, "predict") else {
        return;
    };
    grid.cells.clear();
    grid.column_tracks.clear();
    grid.rows = 1;
    grid.columns = 0;
    push_predict_button(grid, "pred_undo", "undo", "", "compose.undo");
    push_predict_button(grid, "pred_redo", "redo", "", "compose.redo");
    grid.column_tracks.push(PageTrackSize::star(1.0));
    grid.columns += 1;
    for (index, word) in predictions.iter().take(5).enumerate() {
        push_predict_button(
            grid,
            &format!("pred_{index}"),
            "",
            word,
            &format!("compose.acceptPrediction.{index}"),
        );
    }
    if !predictions.is_empty() {
        grid.column_tracks.push(PageTrackSize::star(1.0));
        grid.columns += 1;
    }
}

fn push_predict_button(grid: &mut PageGrid, id: &str, icon: &str, label: &str, command: &str) {
    let col = grid.columns;
    grid.columns += 1;
    grid.cells.push(button(id, label, icon, command, 0, col));
    let width = if label.is_empty() {
        72.0
    } else {
        ((label.chars().count() as f64) * 12.0 + 32.0).clamp(72.0, 280.0)
    };
    grid.column_tracks
        .push(PageTrackSize::from_dim(crate::page::PageDim::pixels(width)));
}

fn button(id: &str, label: &str, icon: &str, command: &str, row: i32, col: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    cell.leaf.icon = icon.to_string();
    cell.leaf.actions.push(command_action(command));
    cell.row = row;
    cell.col = col;
    cell
}

fn command_action(name: &str) -> PageAction {
    PageAction {
        ty: ActionType::Command,
        command: name.to_string(),
        ..PageAction::default()
    }
}

fn find_grid_mut<'a>(grids: &'a mut [PageGrid], id: &str) -> Option<&'a mut PageGrid> {
    for grid in grids {
        if grid.id == id {
            return Some(grid);
        }
        if let Some(found) = find_grid_mut(&mut grid.sub_grids, id) {
            return Some(found);
        }
    }
    None
}

fn find_cell_mut<'a>(grids: &'a mut [PageGrid], id: &str) -> Option<&'a mut PageCell> {
    for grid in grids {
        if let Some(cell) = grid.cells.iter_mut().find(|cell| cell.leaf.id == id) {
            return Some(cell);
        }
        if let Some(cell) = find_cell_mut(&mut grid.sub_grids, id) {
            return Some(cell);
        }
    }
    None
}

/// Phrase a starter soundboard cell speaks.
#[must_use]
pub fn starter_phrase(topic_id: &str, cell_id: &str) -> Option<&'static str> {
    let topic = STARTER_TOPICS
        .iter()
        .find(|topic| topic.id == topic_id)
        .unwrap_or(&STARTER_TOPICS[0]);
    let rest = cell_id.strip_prefix("sb_")?;
    let mut parts = rest.split('_');
    let row: usize = parts.next()?.parse().ok()?;
    let col: usize = parts.next()?.parse().ok()?;
    topic.phrases.get(row * 4 + col).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::load_page_file;
    use std::path::PathBuf;

    #[test]
    fn stamp_fills_rail_predictions_and_caret() {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts/compose.xml");
        let mut doc = load_page_file(&path).expect("compose");
        let predictions = vec!["hello".to_string(), "help".to_string()];
        stamp_compose(
            &mut doc,
            &ComposeLive {
                phrase: "Hi",
                caret_utf16: 1,
                predictions: &predictions,
                topic_id: "starter-needs",
                board_actions: false,
                history_open: false,
                history: &[],
            },
        );
        let phrase = doc.find_cell("phrase").unwrap();
        assert_eq!(phrase.leaf.label, "Hi");
        assert_eq!(phrase.leaf.caption, "caret:1");
        assert!(phrase.leaf.role.is_empty());
        assert_eq!(doc.find_cell("fav_0").unwrap().leaf.label, "History");
        assert_eq!(doc.find_cell("pred_0").unwrap().leaf.label, "hello");
        assert_eq!(
            doc.find_cell("pred_0").unwrap().leaf.actions[0].command,
            "compose.acceptPrediction.0"
        );
        assert_eq!(doc.find_cell("sb_0_0").unwrap().leaf.label, "Water");
        assert_eq!(starter_phrase("starter-needs", "sb_0_0"), Some("Water"));

        let history = vec!["Hello there".to_string()];
        stamp_compose(
            &mut doc,
            &ComposeLive {
                phrase: "Hi",
                caret_utf16: 1,
                predictions: &predictions,
                topic_id: "starter-needs",
                board_actions: false,
                history_open: true,
                history: &history,
            },
        );
        assert_eq!(doc.find_cell("hist_0").unwrap().leaf.label, "Hello there");
        assert_eq!(
            doc.find_cell("hist_0").unwrap().leaf.actions[0].command,
            "history.speak.0"
        );
    }
}
