//! Stamp the live Speak board: topics rail, soundboard, predictions, phrase.
//!
//! Matches Qt `ComposeUi::decoratePage` / `fillTopicsMode` / `fillSoundboard` /
//! `layoutPredictRow` on the shipped `compose.xml` placeholders.

use crate::page::{
    ActionType, PageAction, PageBox, PageCell, PageChrome, PageDocument, PageGrid, PageTrackSize,
};
use crate::soundboard::{
    plan_button, starter_topics, Soundboard, SoundboardButton, SoundboardTopic,
};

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
    pub topics: &'a [SoundboardTopic],
    pub edit_mode: bool,
    pub speaking: bool,
    pub board_note: &'a str,
    pub sapi_fallback: bool,
    pub sel_start: i32,
    pub sel_end: i32,
    pub edit_id: &'a str,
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
            topics: &[],
            edit_mode: false,
            speaking: false,
            board_note: "",
            sapi_fallback: false,
            sel_start: -1,
            sel_end: -1,
            edit_id: "",
        }
    }
}

/// Fill rail, soundboard, predictions, phrase, and the Edit keys.
pub fn stamp_compose(doc: &mut PageDocument, live: &ComposeLive<'_>) {
    if doc.id != "compose" {
        return;
    }
    let owned;
    let topics = if live.topics.is_empty() {
        owned = starter_topics();
        owned.as_slice()
    } else {
        live.topics
    };
    stamp_phrase(doc, live);
    stamp_edit_keys(doc, live.edit_mode);
    stamp_speak_key(doc, live.speaking);
    fill_topics_mode(doc, live, topics);
    fill_predict(doc, live.predictions);
}

fn stamp_phrase(doc: &mut PageDocument, live: &ComposeLive<'_>) {
    if let Some(cell) = find_cell_mut(&mut doc.grids, "phrase") {
        cell.leaf.label = live.phrase.to_string();
        cell.leaf.caption = phrase_caption(live);
        cell.leaf.active_state = if live.sel_end > live.sel_start && live.sel_start >= 0 {
            format!("sel:{}:{}", live.sel_start, live.sel_end)
        } else {
            format!("caret:{}", live.caret_utf16)
        };
    }
}

fn phrase_caption(live: &ComposeLive<'_>) -> String {
    if live.edit_mode {
        "Dwell a phrase to edit, or an empty cell to add".to_string()
    } else if !live.board_note.is_empty() {
        live.board_note.to_string()
    } else if live.sapi_fallback {
        "Using SAPI (network)".to_string()
    } else {
        String::new()
    }
}

fn stamp_edit_keys(doc: &mut PageDocument, editing: bool) {
    for id in ["edit", "edit_sym"] {
        if let Some(cell) = find_cell_mut(&mut doc.grids, id) {
            cell.leaf.actions.clear();
            cell.leaf.active_state = "compose.editMode".to_string();
            cell.leaf.label = if editing { "Done" } else { "Edit" }.to_string();
            cell.leaf.icon = if editing { "check" } else { "edit" }.to_string();
            cell.leaf.actions.push(command_action("compose.editPins"));
            cell.leaf.style.background = if editing { "accent" } else { "bg90" }.to_string();
        }
    }
}

fn stamp_speak_key(doc: &mut PageDocument, speaking: bool) {
    if let Some(cell) = find_cell_mut(&mut doc.grids, "speak") {
        cell.leaf.icon = if speaking { "Sleep" } else { "Speak" }.to_string();
    }
}

fn fill_topics_mode(doc: &mut PageDocument, live: &ComposeLive<'_>, topics: &[SoundboardTopic]) {
    fill_rail(doc, live, topics);
    if live.board_actions && !live.edit_mode {
        if let Some(grid) = find_grid_mut(&mut doc.grids, "soundboard") {
            fill_board_actions(grid, live.edit_mode);
        }
        return;
    }
    if live.history_open && !live.edit_mode {
        if let Some(grid) = find_grid_mut(&mut doc.grids, "soundboard") {
            fill_history(grid, live.history);
        }
        return;
    }
    fill_soundboard(doc, live, topics);
}

fn fill_rail(doc: &mut PageDocument, live: &ComposeLive<'_>, topics: &[SoundboardTopic]) {
    let Some(grid) = find_grid_mut(&mut doc.grids, "rail") else {
        return;
    };
    grid.cells.clear();
    grid.rows = 8;
    grid.columns = 1;
    if live.edit_mode {
        grid.style.border = "accent".to_string();
        grid.style.thickness = Some(PageBox { values: vec![3.0] });
    } else {
        grid.style.border.clear();
        grid.style.thickness = Some(PageBox { values: vec![0.0] });
    }
    let n = topics.len().min(8);
    for (slot, topic) in topics.iter().take(n).enumerate() {
        let mut cell = button(
            &format!("topic_{slot}"),
            &topic.name,
            &topic.icon,
            if live.edit_mode {
                format!("soundboard.editTopic.{}", topic.id)
            } else {
                format!("soundboard.topic.{}", topic.id)
            }
            .as_str(),
            slot as i32,
            0,
        );
        cell.leaf.role = "choice".to_string();
        let selected = live.edit_mode && topic.id == live.edit_id;
        let on = selected || (!live.edit_mode && topic.id == live.topic_id);
        cell.leaf.active_state = if selected {
            "compose.editMode".to_string()
        } else {
            format!("soundboard.topic.{}", topic.id)
        };
        paint_face(&mut cell, &topic.color, &topic.border_color, on);
        grid.cells.push(cell);
    }
    for slot in n..8 {
        let mut empty = PageCell::default();
        empty.leaf.id = format!("topic_{slot}");
        empty.row = slot as i32;
        empty.leaf.style.background = "bgMain".to_string();
        if live.edit_mode {
            empty.leaf.icon = "add".to_string();
            empty
                .leaf
                .actions
                .push(command_action("soundboard.newTopic"));
        } else {
            empty.leaf.role = "label".to_string();
        }
        grid.cells.push(empty);
    }
}

fn fill_soundboard(doc: &mut PageDocument, live: &ComposeLive<'_>, topics: &[SoundboardTopic]) {
    let Some(grid) = find_grid_mut(&mut doc.grids, "soundboard") else {
        return;
    };
    let topic = topics
        .iter()
        .find(|topic| topic.id == live.topic_id)
        .or_else(|| topics.first());
    let Some(topic) = topic else {
        return;
    };
    grid.cells.clear();
    grid.sub_grids.clear();
    grid.columns = topic.grid_cols.max(1);
    if live.edit_mode {
        grid.style.border = "accent".to_string();
        grid.style.thickness = Some(PageBox { values: vec![3.0] });
    } else {
        grid.style.border.clear();
        grid.style.thickness = Some(PageBox { values: vec![0.0] });
    }
    let placing = live.edit_mode;
    let mut rows = topic.grid_rows.max(1);
    if placing && rows < crate::soundboard::MAX_ROWS {
        rows += 1;
    }
    let layers = grid.layers.clone();
    for row in 0..rows {
        for col in 0..topic.grid_cols.max(1) {
            if let Some(button) = Soundboard::button_at(topic, row, col) {
                grid.sub_grids
                    .push(soundboard_slot(button, row, col, live, &layers));
                continue;
            }
            let mut cell = PageCell::default();
            cell.leaf.id = format!("sb_{row}_{col}");
            cell.row = row;
            cell.col = col;
            cell.leaf.style.background = "bgMain".to_string();
            if placing {
                cell.leaf.label = "+".to_string();
                cell.leaf
                    .actions
                    .push(command_action(&format!("soundboard.assign.sb_{row}_{col}")));
            } else {
                cell.leaf.role = "label".to_string();
            }
            grid.cells.push(cell);
        }
    }
    grid.row_tracks.clear();
    for _ in 0..rows {
        grid.row_tracks
            .push(PageTrackSize::from_dim(crate::page::PageDim::pixels(80.0)));
    }
    grid.row_tracks.push(PageTrackSize::star(1.0));
    grid.rows = rows + 1;
}

fn soundboard_slot(
    button: &SoundboardButton,
    row: i32,
    col: i32,
    live: &ComposeLive<'_>,
    layers: &[i32],
) -> PageGrid {
    let plan = plan_button(button);
    let chip = plan.insert;
    let mut slot = PageGrid {
        id: format!("sb_slot_{row}_{col}"),
        nested: true,
        row,
        col,
        rows: 1,
        columns: if chip { 2 } else { 1 },
        layers: layers.to_vec(),
        ..PageGrid::default()
    };
    if chip {
        slot.column_tracks = vec![
            PageTrackSize::star(1.0),
            PageTrackSize::from_dim(crate::page::PageDim::pixels(96.0)),
        ];
    }
    let mut cell = PageCell::default();
    cell.leaf.id = format!("sb_{row}_{col}");
    cell.leaf.label = button.label.clone();
    cell.leaf.icon = button.icon.clone();
    cell.row = 0;
    cell.col = 0;
    let selected = live.edit_mode && button.id == live.edit_id;
    if selected {
        cell.leaf.style.background = "accent".to_string();
        cell.leaf.active_state = "compose.editMode".to_string();
    } else {
        paint_face(&mut cell, &button.color, &button.border_color, false);
    }
    let command = if live.edit_mode {
        format!("soundboard.edit.{}", button.id)
    } else {
        format!("soundboard.play.{}", button.id)
    };
    cell.leaf.actions.push(command_action(&command));
    slot.cells.push(cell);
    if chip {
        let mut plus = PageCell::default();
        plus.leaf.id = format!("sb_ins_{row}_{col}");
        plus.row = 0;
        plus.col = 1;
        plus.leaf.label = "+".to_string();
        plus.leaf.style = PageChrome {
            background: "#00000000".to_string(),
            border: if button.border_color.is_empty() {
                button.color.clone()
            } else {
                button.border_color.clone()
            },
            thickness: Some(PageBox { values: vec![3.0] }),
            radius: Some(PageBox {
                values: vec![0.0, 10.0, 10.0, 0.0],
            }),
            ..PageChrome::default()
        };
        plus.leaf
            .actions
            .push(command_action(&format!("soundboard.insert.{}", button.id)));
        slot.cells.push(plus);
    }
    slot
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

fn fill_board_actions(grid: &mut PageGrid, editing: bool) {
    grid.cells.clear();
    grid.sub_grids.clear();
    grid.columns = 7;
    grid.rows = 4;
    grid.row_tracks.clear();
    grid.row_tracks.push(PageTrackSize::star(1.0));
    for _ in 0..3 {
        grid.row_tracks
            .push(PageTrackSize::from_dim(crate::page::PageDim::pixels(80.0)));
    }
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
        let mut cell = button(id, label, icon, command, row, col);
        if id == "act_edit" {
            cell.leaf.active_state = "compose.editMode".to_string();
            if editing {
                cell.leaf.label = "Done".to_string();
                cell.leaf.icon = "check".to_string();
                cell.leaf.style.background = "accent".to_string();
            }
        }
        grid.cells.push(cell);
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
    push_predict_icon(grid, "pred_undo", "undo", "compose.undo");
    push_predict_icon(grid, "pred_redo", "redo", "compose.redo");
    grid.column_tracks.push(PageTrackSize::star(1.0));
    grid.columns += 1;
    if !predictions.is_empty() {
        for (index, word) in predictions.iter().take(5).enumerate() {
            push_predict_word(
                grid,
                &format!("pred_{index}"),
                word,
                &format!("compose.acceptPrediction.{index}"),
            );
        }
        grid.column_tracks.push(PageTrackSize::star(1.0));
        grid.columns += 1;
    }
    push_predict_icon(grid, "pred_home", "alignLeft", "home");
    push_predict_icon(grid, "pred_left", "arrowWest", "arrowLeft");
    push_predict_icon(grid, "pred_right", "arrowEast", "arrowRight");
    push_predict_icon(grid, "pred_end", "alignRight", "end");
    grid.columns = grid.column_tracks.len() as i32;
}

fn push_predict_icon(grid: &mut PageGrid, id: &str, icon: &str, command: &str) {
    let col = grid.columns;
    grid.columns += 1;
    grid.cells.push(button(id, "", icon, command, 0, col));
    grid.column_tracks
        .push(PageTrackSize::from_dim(crate::page::PageDim::pixels(72.0)));
}

fn push_predict_word(grid: &mut PageGrid, id: &str, label: &str, command: &str) {
    let col = grid.columns;
    grid.columns += 1;
    grid.cells.push(button(id, label, "", command, 0, col));
    let width = ((label.chars().count() as f64) * 12.0 + 32.0).clamp(72.0, 280.0);
    grid.column_tracks
        .push(PageTrackSize::from_dim(crate::page::PageDim::pixels(width)));
}

fn paint_face(cell: &mut PageCell, color: &str, border: &str, on: bool) {
    if on {
        cell.leaf.style.background = "accent".to_string();
        return;
    }
    if !color.is_empty() {
        cell.leaf.style.background = color.to_string();
    }
    if !border.is_empty() {
        cell.leaf.style.border = border.to_string();
        cell.leaf.style.foreground = border.to_string();
        cell.leaf.style.thickness = Some(PageBox { values: vec![2.0] });
    }
    cell.leaf.style.radius = Some(PageBox { values: vec![12.0] });
}

fn button(id: &str, label: &str, icon: &str, command: &str, row: i32, col: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    cell.leaf.icon = icon.to_string();
    if !command.is_empty() {
        cell.leaf.actions.push(command_action(command));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::load_page_file;
    use crate::soundboard::{starter_phrase, starter_topics};
    use std::path::PathBuf;

    fn compose_doc() -> PageDocument {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts/compose.xml");
        load_page_file(&path).expect("compose")
    }

    #[test]
    fn stamp_fills_topics_rail_predictions_and_caret_keys() {
        let mut doc = compose_doc();
        let predictions = vec!["hello".to_string(), "help".to_string()];
        let topics = starter_topics();
        stamp_compose(
            &mut doc,
            &ComposeLive {
                phrase: "Hi",
                caret_utf16: 1,
                predictions: &predictions,
                topic_id: "starter-needs",
                topics: &topics,
                ..ComposeLive::default()
            },
        );
        let phrase = doc.find_cell("phrase").unwrap();
        assert_eq!(phrase.leaf.label, "Hi");
        assert_eq!(phrase.leaf.role, "display");
        assert_eq!(phrase.leaf.text_style, "body");
        assert_eq!(doc.find_cell("topic_0").unwrap().leaf.label, "Everyday");
        assert_eq!(
            doc.find_cell("topic_1").unwrap().leaf.actions[0].command,
            "soundboard.topic.starter-needs"
        );
        assert_eq!(doc.find_cell("topic_1").unwrap().leaf.icon, "ideas");
        assert_eq!(doc.find_cell("pred_0").unwrap().leaf.label, "hello");
        assert_eq!(
            doc.find_cell("pred_home").unwrap().leaf.actions[0].command,
            "home"
        );
        assert_eq!(
            doc.find_cell("pred_left").unwrap().leaf.actions[0].command,
            "arrowLeft"
        );
        assert_eq!(
            doc.find_cell("pred_end").unwrap().leaf.actions[0].command,
            "end"
        );
        assert_eq!(doc.find_cell("sb_0_0").unwrap().leaf.label, "Water");
        assert_eq!(
            doc.find_cell("sb_ins_0_0").unwrap().leaf.actions[0].command,
            "soundboard.insert.n1"
        );
        assert_eq!(
            starter_phrase("starter-needs", "sb_0_0").as_deref(),
            Some("Water")
        );
        assert_eq!(
            doc.find_cell("edit").unwrap().leaf.actions[0].command,
            "compose.editPins"
        );
        assert_eq!(doc.find_cell("edit_sym").unwrap().leaf.label, "Edit");
        let mut fallback = compose_doc();
        stamp_compose(
            &mut fallback,
            &ComposeLive {
                sapi_fallback: true,
                topics: &topics,
                ..ComposeLive::default()
            },
        );
        assert_eq!(
            fallback.find_cell("phrase").unwrap().leaf.caption,
            "Using SAPI (network)"
        );
        let empty = doc.find_cell("sb_1_2").expect("unassigned soundboard slot");
        assert_eq!(empty.leaf.role, "label");
        assert!(empty.leaf.label.is_empty());
        assert!(empty.leaf.actions.is_empty());
        let layout = crate::page::layout_scene(
            &doc,
            crate::page::BoardScreen::new(1920.0, 1080.0),
            &doc.show_layers,
            &|_| false,
            false,
        );
        let painted = layout
            .targets
            .iter()
            .find(|target| target.id == "sb_1_2")
            .expect("empty slot is laid out");
        assert!(
            painted.label.is_empty(),
            "unassigned slots must not paint their id"
        );
        assert!(!painted.interactive);
    }

    #[test]
    fn edit_mode_stamps_done_insert_row_and_topic_plus() {
        let mut doc = compose_doc();
        let topics = starter_topics();
        stamp_compose(
            &mut doc,
            &ComposeLive {
                topics: &topics,
                topic_id: "starter-everyday",
                edit_mode: true,
                speaking: true,
                ..ComposeLive::default()
            },
        );
        assert_eq!(doc.find_cell("edit").unwrap().leaf.label, "Done");
        assert_eq!(doc.find_cell("edit_sym").unwrap().leaf.icon, "check");
        assert_eq!(
            doc.find_cell("topic_3").unwrap().leaf.actions[0].command,
            "soundboard.newTopic"
        );
        assert_eq!(
            doc.find_cell("sb_0_0").unwrap().leaf.actions[0].command,
            "soundboard.edit.e1"
        );
        assert_eq!(doc.find_cell("sb_3_0").unwrap().leaf.label, "+");
        assert_eq!(doc.find_cell("speak").unwrap().leaf.icon, "Sleep");
        assert_eq!(
            doc.find_cell("phrase").unwrap().leaf.caption,
            "Dwell a phrase to edit, or an empty cell to add"
        );
        assert_eq!(doc.find_cell("phrase").unwrap().leaf.role, "display");
    }

    #[test]
    fn stamp_phrase_keeps_display_role() {
        let mut doc = compose_doc();
        stamp_compose(
            &mut doc,
            &ComposeLive {
                phrase: "Hello",
                caret_utf16: 5,
                ..ComposeLive::default()
            },
        );
        let phrase = doc.find_cell("phrase").unwrap();
        assert_eq!(phrase.leaf.role, "display");
        assert_eq!(phrase.leaf.text_style, "body");
        assert_eq!(phrase.leaf.label, "Hello");
    }
}
