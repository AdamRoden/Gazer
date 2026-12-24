//! Builtin command dispatch for the egui board.
//!
//! Recognition lives in `gazer_core::commands`. This module runs the live
//! side effects: settings, theme, compose, dwell, volume, and the editor.

use gazer_core::page::{ActionType, PageAction, PageCell, PageDocument, PageGrid};
use gazer_core::{is_builtin, recognizes};

use crate::phrase::apply_chip;
use crate::session::Session;

/// True when the shipped catalog or a live prefix knows `name`.
pub fn known(name: &str) -> bool {
    recognizes(name)
}

/// True when mapping inject should not swallow `name`.
pub fn builtin(name: &str) -> bool {
    is_builtin(name)
}

/// Outcome the board applies after a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOut {
    Note(String),
    Quit,
    OpenEditor,
    OpenSettings,
    OpenPage(String),
    Speak,
    ClearPhrase,
    Backspace,
    DeleteWord,
    Insert(String),
    ReplacePhrase { text: String, caret: i32 },
    Rescue,
    RecenterHead,
    Scroll(i32),
    AssistTool(String),
    Inject,
}

/// Classify a command that is not already a `BoardEffect`.
pub fn classify(session: &mut Session, phrase_text: &str, caret: i32, name: &str) -> CommandOut {
    let name = name.trim();
    if !recognizes(name) {
        return CommandOut::Inject;
    }
    match name {
        "quitApp" => CommandOut::Quit,
        "lookToScroll" | "toggleLookToScroll" => CommandOut::Note(session.toggle("lookToScroll")),
        "lookToMouse" => CommandOut::Note(session.toggle("lookToMouse")),
        "lookToLeftStick" => CommandOut::Note(session.toggle("lookToLeftStick")),
        "lookToRightStick" => CommandOut::Note(session.toggle("lookToRightStick")),
        "toggleComboMouse" => CommandOut::Note(session.toggle("comboMouse")),
        "toggleMagnifier" => CommandOut::Note(session.toggle("magnifier")),
        "toggleGazeReticle" => CommandOut::Note(session.toggle("gazeReticle")),
        "toggleGazeMouseFollow" => CommandOut::Note(session.toggle("gazeMouseFollow")),
        "toggleMouseMoveMagPick" => CommandOut::Note(session.toggle("mouseMoveMagPick")),
        "mouseLeftDrag"
        | "mouseMoveToGaze"
        | "mouseMoveToGazeClickLoop"
        | "mouseLeftClickAtGaze"
        | "mouseMiddleClickAtGaze"
        | "mouseRightClickAtGaze"
        | "stopAllActionLoops" => CommandOut::AssistTool(name.to_string()),
        other
            if other.starts_with("lts.")
                || other.starts_with("lookTo.scroll.")
                || other.starts_with("lookTo.mouse.")
                || other.starts_with("lookTo.leftStick.")
                || other.starts_with("lookTo.rightStick.") =>
        {
            CommandOut::AssistTool(other.to_string())
        }
        "openPageEditor" => CommandOut::OpenEditor,
        "openSettings" => CommandOut::OpenSettings,
        "rescue.reset" => CommandOut::Rescue,
        "compose.speak" | "speech.preview" => CommandOut::Speak,
        "compose.clear" => CommandOut::ClearPhrase,
        "compose.backspace" => CommandOut::Backspace,
        "compose.deleteWord" => CommandOut::DeleteWord,
        "compose.undo" | "compose.redo" => CommandOut::Note(session.compose_history(name)),
        "suspendDwell" => {
            session.set_dwell_suspend(true);
            CommandOut::Note("Dwell suspended".to_string())
        }
        "resumeDwell" => {
            session.set_dwell_suspend(false);
            CommandOut::Note("Dwell resumed".to_string())
        }
        "toggleDwell" | "toggleDwellSuspend" => {
            let on = !session.dwell_suspended();
            session.set_dwell_suspend(on);
            CommandOut::Note(if on {
                "Dwell suspended".to_string()
            } else {
                "Dwell resumed".to_string()
            })
        }
        "volume.dec" | "compose.volume.dec" => CommandOut::Note(nudge_volume(-1)),
        "volume.inc" | "compose.volume.inc" => CommandOut::Note(nudge_volume(1)),
        "volume.mute" => CommandOut::Note(mute_volume()),
        "volume.set" => CommandOut::Note("Volume".to_string()),
        "headPose.recenter" => CommandOut::RecenterHead,
        "settings.scroll.up" => CommandOut::Scroll(-96),
        "settings.scroll.down" => CommandOut::Scroll(96),
        other if other.starts_with("compose.acceptPrediction.") => {
            let index = other
                .trim_start_matches("compose.acceptPrediction.")
                .parse::<usize>()
                .unwrap_or(0);
            if let Some(word) = session.prediction(index) {
                let (text, next) = apply_chip(phrase_text, caret, &word);
                session.remember_phrase(phrase_text);
                CommandOut::ReplacePhrase { text, caret: next }
            } else {
                CommandOut::Note("No prediction".to_string())
            }
        }
        other
            if other.starts_with("soundboard.play.") || other.starts_with("soundboard.insert.") =>
        {
            let id = other.rsplit('.').next().unwrap_or("");
            if let Some(text) = gazer_core::starter_phrase(session.compose_topic(), id) {
                if other.starts_with("soundboard.insert.") {
                    CommandOut::Insert(text.to_string())
                } else {
                    crate::tts::speak(text);
                    CommandOut::Note(text.to_string())
                }
            } else {
                CommandOut::Note(other.to_string())
            }
        }
        other if other.starts_with("soundboard.topic.") => {
            let id = other.trim_start_matches("soundboard.topic.");
            session.set_compose_topic(id);
            CommandOut::Note(id.to_string())
        }
        "soundboard.newTopic" | "soundboard.loadStarters" => {
            session.set_compose_topic("starter-everyday");
            CommandOut::Note("Everyday".to_string())
        }
        "compose.toggleBoardActions" => {
            session.toggle_board_actions();
            CommandOut::Note("Actions".to_string())
        }
        "compose.openHistory" => {
            session.set_history_open(true);
            CommandOut::Note("History".to_string())
        }
        "compose.openVoices" | "compose.openStyles" | "compose.openTags" | "compose.pin" => {
            CommandOut::Note(name.to_string())
        }
        other if other.starts_with("history.speak.") => {
            let index = other
                .trim_start_matches("history.speak.")
                .parse::<usize>()
                .unwrap_or(0);
            if let Some(text) = session.spoken_line(index) {
                crate::tts::speak(&text);
                CommandOut::Note(text)
            } else {
                CommandOut::Note("No history".to_string())
            }
        }
        "compose.open" => CommandOut::OpenPage("compose".to_string()),
        other => match session.setting(other) {
            Ok(note) => {
                if session.take_recenter() {
                    CommandOut::RecenterHead
                } else if session.take_open_editor() {
                    CommandOut::OpenEditor
                } else if let Some(delta) = session.take_scroll() {
                    CommandOut::Scroll(delta)
                } else {
                    CommandOut::Note(note)
                }
            }
            Err(error) => CommandOut::Note(error),
        },
    }
}

/// Build a live numpad page for `settings.edit.<key>`.
pub fn numpad_page(key: &str, buffer: &str) -> PageDocument {
    let mut doc = PageDocument {
        id: "settings_numpad".to_string(),
        name: format!("Edit {key}"),
        show_layers: vec![1],
        ..PageDocument::default()
    };
    let mut grid = PageGrid {
        id: "board".to_string(),
        rows: 5,
        columns: 4,
        desktop_mode: true,
        ..PageGrid::default()
    };
    let keys = [
        ("n_clear", "Clear", "settings.numpad.clear", 0, 0),
        ("n_value", buffer, "", 0, 1),
        ("n_back", "⌫", "settings.numpad.backspace", 0, 3),
        ("n_7", "7", "settings.numpad.digit.7", 1, 0),
        ("n_8", "8", "settings.numpad.digit.8", 1, 1),
        ("n_9", "9", "settings.numpad.digit.9", 1, 2),
        ("n_minus", "−", "settings.numpad.minus", 1, 3),
        ("n_4", "4", "settings.numpad.digit.4", 2, 0),
        ("n_5", "5", "settings.numpad.digit.5", 2, 1),
        ("n_6", "6", "settings.numpad.digit.6", 2, 2),
        ("n_reset", "Reset", "settings.numpad.reset", 2, 3),
        ("n_1", "1", "settings.numpad.digit.1", 3, 0),
        ("n_2", "2", "settings.numpad.digit.2", 3, 1),
        ("n_3", "3", "settings.numpad.digit.3", 3, 2),
        ("n_cancel", "Cancel", "settings.numpad.cancel", 3, 3),
        ("n_0", "0", "settings.numpad.digit.0", 4, 0),
        ("n_dot", ".", "settings.numpad.period", 4, 1),
        ("n_save", "Save", "settings.numpad.save", 4, 2),
    ];
    for (id, label, command, row, col) in keys {
        grid.cells.push(command_cell(id, label, command, row, col));
    }
    if let Some(value) = grid.cells.iter_mut().find(|cell| cell.leaf.id == "n_value") {
        value.leaf.role = "value".to_string();
        value.col_span = 2;
        value.leaf.actions.clear();
    }
    doc.grids.push(grid);
    doc
}

/// Build a live color page for `settings.edit.color.<key>`.
pub fn color_page(key: &str, hex: &str) -> PageDocument {
    let draft = crate::theme::parse_css_color(hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
    let alpha = draft.a;
    let hex_shown = format!("#{:02X}{:02X}{:02X}", draft.r, draft.g, draft.b);
    let opacity = ((f32::from(alpha) * 100.0) / 255.0).round() as i32;
    let mut doc = PageDocument {
        id: "settings_color".to_string(),
        name: format!("Color {key}"),
        show_layers: vec![1],
        ..PageDocument::default()
    };
    let mut grid = PageGrid {
        id: "board".to_string(),
        rows: 2,
        columns: 2,
        desktop_mode: true,
        column_tracks: vec![star(1.0), star(2.0)],
        gap_px: 12,
        ..PageGrid::default()
    };

    let mut left = nested("picker", 0, 0, 5, 10, 6);
    left.row_tracks = vec![star(6.5), star(1.0), star(0.9), star(0.9), star(0.8)];

    let mut hsv = nested("hsv", 0, 0, 3, 3, 6);
    hsv.col_span = 10;
    hsv.row_tracks = vec![star(0.9), star(6.0), star(0.9)];
    hsv.column_tracks = vec![star(0.9), star(8.0), star(0.9)];
    hsv.cells.push(command_cell(
        "field_up",
        "↑",
        "settings.color.field.up",
        0,
        1,
    ));
    hsv.cells.push(command_cell(
        "field_left",
        "←",
        "settings.color.field.left",
        1,
        0,
    ));
    let mut field = command_cell("colorfield", "", "", 1, 1);
    field.leaf.role = "colorfield".to_string();
    field.leaf.caption = crate::theme::hex_of(draft);
    hsv.cells.push(field);
    hsv.cells.push(command_cell(
        "field_right",
        "→",
        "settings.color.field.right",
        1,
        2,
    ));
    hsv.cells.push(command_cell(
        "field_down",
        "↓",
        "settings.color.field.down",
        2,
        1,
    ));
    left.sub_grids.push(hsv);

    left.cells.push(command_cell(
        "dec_h",
        "",
        "settings.color.nudge.h.dec",
        2,
        0,
    ));
    let mut hue = command_cell("track_h", "Hue", "", 2, 1);
    hue.leaf.role = "slider".to_string();
    hue.leaf.caption = "h".to_string();
    hue.col_span = 8;
    left.cells.push(hue);
    left.cells.push(command_cell(
        "inc_h",
        "",
        "settings.color.nudge.h.inc",
        2,
        9,
    ));

    left.cells.push(command_cell(
        "dec_a",
        "",
        "settings.color.nudge.a.dec",
        3,
        0,
    ));
    let mut alpha_track = command_cell("track_a", "Opacity", "", 3, 1);
    alpha_track.leaf.role = "slider".to_string();
    alpha_track.leaf.caption = "a".to_string();
    alpha_track.col_span = 8;
    left.cells.push(alpha_track);
    left.cells.push(command_cell(
        "inc_a",
        "",
        "settings.color.nudge.a.inc",
        3,
        9,
    ));

    let mut hex_cell = command_cell("hex", &hex_shown, "settings.color.editHex", 4, 0);
    hex_cell.col_span = 6;
    hex_cell.leaf.style.background = crate::theme::hex_of(draft);
    hex_cell.leaf.caption = crate::theme::hex_of(draft);
    left.cells.push(hex_cell);
    let mut preview = command_cell("preview", "", "", 1, 0);
    preview.leaf.role = "preview".to_string();
    preview.col_span = 10;
    preview.leaf.caption = crate::theme::hex_of(draft);
    left.cells.push(preview);
    let mut opacity_label = command_cell(
        "opacity_label",
        &format!("{opacity}%"),
        "settings.color.edit.a",
        4,
        6,
    );
    opacity_label.col_span = 4;
    opacity_label.leaf.role = "value".to_string();
    left.cells.push(opacity_label);
    grid.sub_grids.push(left);

    let mut right = nested("swatches", 0, 1, 2, 1, 6);
    right.row_tracks = vec![star(11.0), star(1.1)];
    let mut palette = nested(
        "palette",
        0,
        0,
        crate::theme::picker_palette_count() as i32 / 18,
        18,
        4,
    );
    palette.rows = 11;
    palette.columns = 18;
    for index in 0..crate::theme::picker_palette_count() {
        let Some((col, row)) = crate::theme::picker_palette_row_col(index) else {
            continue;
        };
        let color = crate::theme::picker_palette_color(index, alpha)
            .unwrap_or(crate::theme::Rgba::rgb(0, 0, 0));
        let mut cell = command_cell(
            &format!("palette_{index}"),
            "",
            &format!("settings.color.palette.{index}"),
            row as i32,
            col as i32,
        );
        cell.leaf.role = "swatchrect".to_string();
        cell.leaf.style.background = crate::theme::hex_of(color);
        palette.cells.push(cell);
    }
    right.sub_grids.push(palette);

    let mut actions = nested("actions", 1, 0, 1, 2, 6);
    actions
        .cells
        .push(command_cell("save", "Save", "settings.color.save", 0, 0));
    actions.cells.push(command_cell(
        "cancel",
        "Cancel",
        "settings.color.cancel",
        0,
        1,
    ));
    right.sub_grids.push(actions);
    grid.sub_grids.push(right);
    doc.grids.push(grid);
    doc
}

fn nested(id: &str, row: i32, col: i32, rows: i32, columns: i32, gap: i32) -> PageGrid {
    PageGrid {
        id: id.to_string(),
        nested: true,
        row,
        col,
        rows,
        columns,
        gap_px: gap,
        ..PageGrid::default()
    }
}

fn star(weight: f64) -> gazer_core::page::PageTrackSize {
    gazer_core::page::PageTrackSize {
        kind: gazer_core::page::TrackKind::Star,
        star: weight,
        dim: gazer_core::page::PageDim::default(),
    }
}

fn command_cell(id: &str, label: &str, command: &str, row: i32, col: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    if !command.is_empty() {
        cell.leaf.actions.push(PageAction {
            ty: ActionType::Command,
            command: command.to_string(),
            ..PageAction::default()
        });
    }
    cell.row = row;
    cell.col = col;
    cell
}

fn nudge_volume(dir: i32) -> String {
    send_volume_key(if dir < 0 { 0xAE } else { 0xAF });
    if dir < 0 {
        "Volume down".to_string()
    } else {
        "Volume up".to_string()
    }
}

fn mute_volume() -> String {
    send_volume_key(0xAD);
    "Volume mute".to_string()
}

#[cfg(windows)]
fn send_volume_key(vk: u8) {
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    unsafe {
        keybd_event(vk, 0, 0, 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
    }
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
}

#[cfg(not(windows))]
fn send_volume_key(_vk: u8) {}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::commands_in_xml;
    use std::fs;

    #[test]
    fn every_layout_command_is_recognized() {
        let dir = crate::paths::layouts_dir();
        let mut missing = Vec::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
                continue;
            }
            let xml = fs::read_to_string(&path).unwrap();
            for name in commands_in_xml(&xml) {
                if !known(&name) {
                    missing.push(name);
                }
            }
        }
        assert!(missing.is_empty(), "unknown: {missing:?}");
    }

    #[test]
    fn classify_covers_dwell_theme_and_compose() {
        let mut session = Session::blank();
        assert_eq!(
            classify(&mut session, "", 0, "suspendDwell"),
            CommandOut::Note("Dwell suspended".to_string())
        );
        assert!(session.dwell_suspended());
        let theme = classify(&mut session, "", 0, "theme.light");
        assert!(matches!(theme, CommandOut::Note(_)));
        assert_eq!(
            gazer_core::setting_prop(session.settings_doc(), "theme.light"),
            Some(true)
        );
        session.set_predictions(vec!["hello".to_string()]);
        match classify(&mut session, "he", 2, "compose.acceptPrediction.0") {
            CommandOut::ReplacePhrase { text, .. } => assert!(text.contains("hello")),
            other => panic!("{other:?}"),
        }
        session.remember_spoken("Hello there");
        assert_eq!(
            classify(&mut session, "", 0, "compose.openHistory"),
            CommandOut::Note("History".to_string())
        );
        assert!(session.history_open());
        assert_eq!(session.spoken_line(0).as_deref(), Some("Hello there"));
        assert_eq!(
            classify(&mut session, "", 0, "compose.open"),
            CommandOut::OpenPage("compose".to_string())
        );
    }

    #[test]
    fn color_page_builds_the_full_tailwind_palette() {
        let page = color_page("customPrimaryColor", "#1E97F3");
        let palette = page.grids[0]
            .sub_grids
            .iter()
            .find(|grid| grid.id == "swatches")
            .unwrap()
            .sub_grids
            .iter()
            .find(|grid| grid.id == "palette")
            .unwrap();
        assert_eq!(palette.cells.len(), 198);
        assert_eq!(palette.rows, 11);
        assert_eq!(palette.columns, 18);
        assert!(page.grids[0]
            .sub_grids
            .iter()
            .any(|grid| grid.id == "picker"
                && grid
                    .sub_grids
                    .iter()
                    .any(|hsv| hsv.cells.iter().any(|cell| cell.leaf.role == "colorfield"))));
    }
}
