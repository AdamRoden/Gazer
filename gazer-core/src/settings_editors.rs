//! Live Settings editor boards: numpad, hex, array, Harper keys, speech key, look-to.

use crate::page::{
    ActionType, PageAction, PageAnchor, PageCell, PageDim, PageDimPair, PageDocument, PageGrid,
    PageTrackSize,
};

pub const LIVE_NUMPAD: &str = "settings_numpad_live";
pub const LIVE_COLOR: &str = "settings_color_live";
pub const LIVE_HEX: &str = "settings_hex_live";
pub const LIVE_ARRAY: &str = "settings_array_live";
pub const LIVE_SPEECH_KEY: &str = "settings_speech_key_live";
pub const LIVE_SPEECH_LINK: &str = "settings_speech_link_live";
pub const LIVE_HARPER_KEYS: &str = "settings_harper_keys_live";
pub const LIVE_LOOKTO_MAP: &str = "lookto_map_live";
pub const LIVE_LOOKTO_PIE: &str = "lookto_pie_live";
pub const MAX_ARRAY_STEPS: usize = 12;
pub const ARRAY_STEP_NUDGE: i32 = 50;

/// Centered themed numpad. Sequence keys get a comma in place of the period.
#[must_use]
pub fn numpad_page(
    key: &str,
    title: &str,
    hint: &str,
    buffer: &str,
    sequence: bool,
) -> PageDocument {
    let mut doc = live_doc(LIVE_NUMPAD, title);
    let mut grid = init_grid(4, 5, 560, 700, 10, 20);
    grid.row_tracks = vec![
        PageTrackSize::star(0.7),
        PageTrackSize::star(1.0),
        PageTrackSize::star(4.0),
        PageTrackSize::star(1.0),
        PageTrackSize::star(1.0),
    ];
    let mut title_cell = label_cell("title", title, hint, 0, 0);
    title_cell.col_span = 4;
    title_cell.leaf.text_style = "title".to_string();
    grid.cells.push(title_cell);
    grid.cells.push(command_cell(
        "clear",
        "Clear",
        "settings.numpad.clear",
        0,
        1,
    ));
    let shown = if buffer.is_empty() { "0" } else { buffer };
    let mut display = label_cell("display", shown, "", 1, 1);
    display.col_span = 2;
    display.leaf.role = "value".to_string();
    grid.cells.push(display);
    grid.cells
        .push(command_cell("back", "⌫", "settings.numpad.backspace", 1, 3));

    let mut keys = nested("keys", 2, 0, 4, 3, 10);
    keys.col_span = 4;
    let digits = [
        ("d7", "7", "settings.numpad.digit.7", 0, 0),
        ("d8", "8", "settings.numpad.digit.8", 0, 1),
        ("d9", "9", "settings.numpad.digit.9", 0, 2),
        ("d4", "4", "settings.numpad.digit.4", 1, 0),
        ("d5", "5", "settings.numpad.digit.5", 1, 1),
        ("d6", "6", "settings.numpad.digit.6", 1, 2),
        ("d1", "1", "settings.numpad.digit.1", 2, 0),
        ("d2", "2", "settings.numpad.digit.2", 2, 1),
        ("d3", "3", "settings.numpad.digit.3", 2, 2),
        ("minus", "−", "settings.numpad.minus", 3, 0),
        ("d0", "0", "settings.numpad.digit.0", 3, 1),
    ];
    for (id, label, command, row, col) in digits {
        keys.cells.push(command_cell(id, label, command, row, col));
    }
    if sequence {
        keys.cells
            .push(command_cell("comma", ",", "settings.numpad.comma", 3, 2));
    } else {
        keys.cells
            .push(command_cell("period", ".", "settings.numpad.period", 3, 2));
    }
    grid.sub_grids.push(keys);
    let mut copy = command_cell("copy", "Copy", "settings.numpad.copy", 0, 3);
    copy.col_span = 2;
    grid.cells.push(copy);
    let mut paste = command_cell("paste", "Paste", "settings.numpad.paste", 2, 3);
    paste.col_span = 2;
    grid.cells.push(paste);
    let mut save = command_cell("save", "Save", "settings.numpad.save", 0, 4);
    save.col_span = 2;
    grid.cells.push(save);
    let mut cancel = command_cell("cancel", "Cancel", "settings.numpad.cancel", 2, 4);
    cancel.col_span = 2;
    grid.cells.push(cancel);
    let _ = key;
    doc.grids.push(grid);
    doc
}

/// Hex keypad with Copy and Paste.
#[must_use]
pub fn hex_page(buffer: &str) -> PageDocument {
    let mut doc = live_doc(LIVE_HEX, "Hex color");
    let mut grid = init_grid(4, 7, 560, 760, 10, 16);
    grid.cells
        .push(command_cell("clear", "Clear", "settings.hex.clear", 0, 0));
    let shown = if buffer.is_empty() {
        "#".to_string()
    } else {
        format!("#{buffer}")
    };
    let mut display = label_cell("display", &shown, "", 0, 1);
    display.col_span = 2;
    display.leaf.role = "value".to_string();
    grid.cells.push(display);
    grid.cells
        .push(command_cell("back", "⌫", "settings.hex.backspace", 0, 3));
    let keys = [
        "1", "2", "3", "A", "4", "5", "6", "B", "7", "8", "9", "C", "0", "D", "E", "F",
    ];
    for (index, key) in keys.iter().enumerate() {
        let row = 1 + (index / 4) as i32;
        let col = (index % 4) as i32;
        grid.cells.push(command_cell(
            &format!("h_{key}"),
            key,
            &format!("settings.hex.digit.{key}"),
            row,
            col,
        ));
    }
    let mut copy = command_cell("copy", "Copy", "settings.hex.copy", 0, 5);
    copy.col_span = 2;
    grid.cells.push(copy);
    let mut paste = command_cell("paste", "Paste", "settings.hex.paste", 2, 5);
    paste.col_span = 2;
    grid.cells.push(paste);
    let mut save = command_cell("save", "Save", "settings.hex.save", 0, 6);
    save.col_span = 2;
    grid.cells.push(save);
    let mut cancel = command_cell("cancel", "Cancel", "settings.hex.cancel", 2, 6);
    cancel.col_span = 2;
    grid.cells.push(cancel);
    doc.grids.push(grid);
    doc
}

/// Dwell sequence editor with add, remove, and per-step nudge.
#[must_use]
pub fn array_page(title: &str, steps: &[i32]) -> PageDocument {
    let n = steps.len().clamp(1, MAX_ARRAY_STEPS);
    let mut doc = live_doc(LIVE_ARRAY, title);
    let mut grid = init_grid(5, n as i32 + 2, 920, 200 + (n as i32 + 2) * 68, 10, 20);
    for (index, ms) in steps.iter().take(n).enumerate() {
        let row = index as i32;
        grid.cells.push(command_cell(
            &format!("dec_{index}"),
            "−",
            &format!("settings.array.nudge.{index}.dec"),
            row,
            0,
        ));
        let mut val = label_cell(&format!("val_{index}"), &format!("{ms} ms"), "", row, 1);
        val.leaf.role = "value".to_string();
        grid.cells.push(val);
        grid.cells.push(command_cell(
            &format!("inc_{index}"),
            "+",
            &format!("settings.array.nudge.{index}.inc"),
            row,
            2,
        ));
        let mut edit = command_cell(
            &format!("edit_{index}"),
            "Edit",
            &format!("settings.array.edit.{index}"),
            row,
            3,
        );
        edit.leaf.icon = "editSquare".to_string();
        grid.cells.push(edit);
        let mut del = command_cell(
            &format!("del_{index}"),
            "Trash",
            &format!("settings.array.del.{index}"),
            row,
            4,
        );
        del.leaf.icon = "delete".to_string();
        grid.cells.push(del);
    }
    let bar = n as i32;
    grid.cells.push(command_cell(
        "decAll",
        "− all",
        "settings.array.decAll",
        bar,
        0,
    ));
    grid.cells.push(command_cell(
        "reset",
        "Reset",
        "settings.array.reset",
        bar,
        1,
    ));
    grid.cells.push(command_cell(
        "incAll",
        "+ all",
        "settings.array.incAll",
        bar,
        2,
    ));
    let mut add = command_cell("add", "Add", "settings.array.add", bar, 3);
    add.col_span = 2;
    grid.cells.push(add);
    let foot = bar + 1;
    let mut save = command_cell("save", "Save", "settings.array.save", foot, 0);
    save.col_span = 3;
    grid.cells.push(save);
    let mut cancel = command_cell("cancel", "Cancel", "settings.array.cancel", foot, 3);
    cancel.col_span = 2;
    grid.cells.push(cancel);
    doc.grids.push(grid);
    doc
}

/// ElevenLabs key board: Paste, Create key, Clear, Save, Cancel.
#[must_use]
pub fn speech_key_page(buffer: &str) -> PageDocument {
    let mut doc = live_doc(LIVE_SPEECH_KEY, "ElevenLabs key");
    let mut grid = init_grid(6, 3, 900, 360, 10, 16);
    let shown = mask_key(buffer);
    let mut display = label_cell("display", &shown, "", 0, 0);
    display.col_span = 6;
    display.leaf.role = "value".to_string();
    grid.cells.push(display);
    let mut paste = command_cell("paste", "Paste", "settings.speech.key.paste", 1, 0);
    paste.col_span = 3;
    paste.leaf.icon = "contentPaste".to_string();
    grid.cells.push(paste);
    let mut create = command_cell("create", "Create key", "settings.speech.linkKey", 1, 3);
    create.col_span = 3;
    grid.cells.push(create);
    let mut clear = command_cell("clear", "Clear", "settings.speech.key.clear", 2, 0);
    clear.col_span = 2;
    grid.cells.push(clear);
    let mut save = command_cell("save", "Save", "settings.speech.key.save", 2, 2);
    save.col_span = 2;
    grid.cells.push(save);
    let mut cancel = command_cell("cancel", "Cancel", "settings.speech.key.cancel", 2, 4);
    cancel.col_span = 2;
    grid.cells.push(cancel);
    doc.grids.push(grid);
    doc
}

/// Click / Cancel strip after Create key opens the ElevenLabs page.
#[must_use]
pub fn speech_link_page(status: &str) -> PageDocument {
    let mut doc = live_doc(LIVE_SPEECH_LINK, "Create key");
    let mut grid = init_grid(2, 2, 720, 220, 10, 16);
    let shown = if status.is_empty() {
        "Dwell Click, then Authorize in the browser"
    } else {
        status
    };
    let mut display = label_cell("link_status", shown, "", 0, 0);
    display.col_span = 2;
    display.leaf.role = "value".to_string();
    grid.cells.push(display);
    grid.cells.push(command_cell(
        "link_click",
        "Click",
        "mouseLeftClickAtGaze",
        0,
        1,
    ));
    grid.cells.push(command_cell(
        "link_cancel",
        "Cancel",
        "settings.speech.linkCancel",
        1,
        1,
    ));
    doc.grids.push(grid);
    doc
}

/// On-screen QWERTY for Harper dictionary words and abbreviations.
#[must_use]
pub fn harper_keys_page(title: &str, draft: &str, shift: bool) -> PageDocument {
    let mut doc = live_doc(LIVE_HARPER_KEYS, title);
    let mut grid = init_grid(10, 6, 1080, 720, 8, 12);
    let mut title_cell = label_cell("harper_title", title, "", 0, 0);
    title_cell.col_span = 10;
    grid.cells.push(title_cell);
    let shown = if draft.is_empty() {
        "Type, then Save"
    } else {
        draft
    };
    let mut draft_cell = label_cell("harper_draft", shown, "", 0, 1);
    draft_cell.col_span = 10;
    draft_cell.leaf.role = "display".to_string();
    grid.cells.push(draft_cell);
    let top = "qwertyuiop";
    for (index, letter) in top.chars().enumerate() {
        let shown = if shift {
            letter.to_ascii_uppercase()
        } else {
            letter
        };
        grid.cells.push(command_cell(
            &format!("hk_{letter}"),
            &shown.to_string(),
            &format!("settings.harper.key.{letter}"),
            index as i32,
            2,
        ));
    }
    let home = "asdfghjkl";
    for (index, letter) in home.chars().enumerate() {
        let shown = if shift {
            letter.to_ascii_uppercase()
        } else {
            letter
        };
        grid.cells.push(command_cell(
            &format!("hk_{letter}"),
            &shown.to_string(),
            &format!("settings.harper.key.{letter}"),
            index as i32,
            3,
        ));
    }
    grid.cells.push(command_cell(
        "hk_apos",
        "'",
        "settings.harper.key.apostrophe",
        9,
        3,
    ));
    grid.cells.push(command_cell(
        "hk_shift",
        if shift { "Shift on" } else { "Shift" },
        "settings.harper.key.shift",
        0,
        4,
    ));
    let bottom = "zxcvbnm";
    for (index, letter) in bottom.chars().enumerate() {
        let shown = if shift {
            letter.to_ascii_uppercase()
        } else {
            letter
        };
        grid.cells.push(command_cell(
            &format!("hk_{letter}"),
            &shown.to_string(),
            &format!("settings.harper.key.{letter}"),
            index as i32 + 1,
            4,
        ));
    }
    grid.cells.push(command_cell(
        "hk_hyphen",
        "-",
        "settings.harper.key.hyphen",
        8,
        4,
    ));
    grid.cells.push(command_cell(
        "hk_bs",
        "Back",
        "settings.harper.key.backspace",
        9,
        4,
    ));
    let mut space = command_cell("hk_space", "Space", "settings.harper.key.space", 0, 5);
    space.col_span = 6;
    grid.cells.push(space);
    let mut save = command_cell("hk_save", "Save", "settings.harper.key.save", 6, 5);
    save.col_span = 2;
    grid.cells.push(save);
    let mut cancel = command_cell("hk_cancel", "Cancel", "settings.harper.key.cancel", 8, 5);
    cancel.col_span = 2;
    grid.cells.push(cancel);
    doc.grids.push(grid);
    doc
}

/// Look-to map editor, 1080×900.
#[must_use]
pub fn lookto_map_page(dest: &str, hub: i32, deadzone: i32, max: i32, speed: f64) -> PageDocument {
    let title = lookto_title(dest);
    let mut doc = live_doc(LIVE_LOOKTO_MAP, title);
    let mut grid = init_grid(16, 2, 1080, 900, 6, 12);
    grid.row_tracks = vec![PageTrackSize::star(1.0), PageTrackSize::star(8.0)];
    let mut title_cell = label_cell(
        "title",
        title,
        "Preview draws rings at the origin. The live tool stretches the inner deadzone.",
        0,
        0,
    );
    title_cell.col_span = 14;
    title_cell.leaf.text_style = "title".to_string();
    grid.cells.push(title_cell);
    let mut done = command_cell("done", "Done", "lookTo.map.done", 14, 0);
    done.col_span = 2;
    done.leaf.icon = "check".to_string();
    grid.cells.push(done);

    let mut body = nested("body", 1, 0, 1, 2, 16);
    body.col_span = 16;
    let mut left = nested("left", 0, 0, 6, 1, 8);
    left.cells.push(command_cell(
        "en_t",
        "Enable",
        lookto_enable_command(dest),
        0,
        0,
    ));
    left.cells
        .push(stepper_row("hubd", "Hub dwell", "700 ms", "centerDwell", 1));
    left.cells.push(command_cell(
        "dials_t",
        "Edit layout",
        "lookTo.map.pie.edit",
        0,
        2,
    ));
    left.cells
        .push(label_cell("spd", &format!("Speed {speed:.0}"), "", 0, 3));
    left.cells.push(command_cell(
        "spd_dec",
        "−",
        "lookTo.map.nudge.speed.dec",
        0,
        4,
    ));
    left.cells.push(command_cell(
        "spd_inc",
        "+",
        "lookTo.map.nudge.speed.inc",
        0,
        5,
    ));
    body.sub_grids.push(left);
    let mut right = nested("right", 0, 1, 6, 1, 8);
    right
        .cells
        .push(label_cell("hubr", &format!("Hub {hub} px"), "", 0, 0));
    right.cells.push(command_cell(
        "hub_dec",
        "−",
        "lookTo.map.nudge.hub.dec",
        0,
        1,
    ));
    right.cells.push(command_cell(
        "hub_inc",
        "+",
        "lookTo.map.nudge.hub.inc",
        0,
        2,
    ));
    right.cells.push(label_cell(
        "dz",
        &format!("Deadzone {deadzone} px"),
        "",
        0,
        3,
    ));
    right
        .cells
        .push(label_cell("max", &format!("Max {max} px"), "", 0, 4));
    right.cells.push(command_cell(
        "dz_edit",
        "Edit…",
        "lookTo.map.edit.deadzone",
        0,
        5,
    ));
    body.sub_grids.push(right);
    grid.sub_grids.push(body);
    doc.grids.push(grid);
    doc
}

/// Look-to pie / dial editor.
#[must_use]
pub fn lookto_pie_page(count: i32) -> PageDocument {
    let mut doc = live_doc(LIVE_LOOKTO_PIE, "Dial buttons");
    let mut grid = init_grid(12, 2, 1080, 900, 6, 12);
    grid.row_tracks = vec![PageTrackSize::star(1.0), PageTrackSize::star(8.0)];
    let mut title = label_cell(
        "title",
        "Dial buttons",
        "Pick where the pie sits, then dwell a slice.",
        0,
        0,
    );
    title.col_span = 10;
    grid.cells.push(title);
    let mut done = command_cell("done", "Done", "lookTo.map.pie.done", 10, 0);
    done.col_span = 2;
    grid.cells.push(done);
    let places = [
        ("tl", "Top left"),
        ("t", "Top"),
        ("tr", "Top right"),
        ("l", "Left"),
        ("c", "Center"),
        ("r", "Right"),
        ("bl", "Bottom left"),
        ("b", "Bottom"),
        ("br", "Bottom right"),
    ];
    for (index, (id, label)) in places.iter().enumerate() {
        grid.cells.push(command_cell(
            &format!("place_{id}"),
            label,
            &format!("lookTo.map.pie.place.{id}"),
            (index % 3) as i32,
            1,
        ));
    }
    for n in 3..=7 {
        grid.cells.push(command_cell(
            &format!("count_{n}"),
            &n.to_string(),
            &format!("lookTo.map.pie.count.{n}"),
            n - 3,
            1,
        ));
    }
    let mut preview = label_cell("pie_view", &format!("{count} buttons"), "", 0, 1);
    preview.leaf.role = "piepreview".to_string();
    grid.cells.push(preview);
    doc.grids.push(grid);
    doc
}

fn lookto_title(dest: &str) -> &'static str {
    match dest {
        "mouse" => "Look to mouse",
        "leftStick" => "Look to left stick",
        "rightStick" => "Look to right stick",
        _ => "Look to scroll",
    }
}

fn lookto_enable_command(dest: &str) -> &'static str {
    match dest {
        "mouse" => "lookToMouse",
        "leftStick" => "lookToLeftStick",
        "rightStick" => "lookToRightStick",
        _ => "lookToScroll",
    }
}

fn stepper_row(id: &str, label: &str, value: &str, field: &str, row: i32) -> PageCell {
    let _ = (value, field);
    label_cell(id, label, value, 0, row)
}

fn mask_key(buffer: &str) -> String {
    if buffer.is_empty() {
        return "No API key".to_string();
    }
    let chars: Vec<char> = buffer.chars().collect();
    let mut shown = "•".repeat(chars.len());
    if chars.len() >= 4 {
        let last: String = chars[chars.len() - 4..].iter().collect();
        let keep = shown
            .char_indices()
            .nth(chars.len() - 4)
            .map(|(index, _)| index)
            .unwrap_or(0);
        shown.replace_range(keep.., &last);
    }
    shown
}

fn live_doc(id: &str, name: &str) -> PageDocument {
    PageDocument {
        id: id.to_string(),
        name: name.to_string(),
        show_layers: vec![1],
        ..PageDocument::default()
    }
}

fn init_grid(columns: i32, rows: i32, width: i32, height: i32, gap: i32, margin: i32) -> PageGrid {
    PageGrid {
        id: "board".to_string(),
        desktop_mode: true,
        anchor: PageAnchor::Center,
        size: PageDimPair {
            x: PageDim::pixels(f64::from(width)),
            y: PageDim::pixels(f64::from(height)),
        },
        rows,
        columns,
        gap_px: gap,
        margin_px: margin,
        style: crate::page::PageChrome {
            background: "bgMain".to_string(),
            radius: Some(crate::page::PageBox { values: vec![16.0] }),
            thickness: Some(crate::page::PageBox { values: vec![1.0] }),
            ..crate::page::PageChrome::default()
        },
        ..PageGrid::default()
    }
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

fn command_cell(id: &str, label: &str, command: &str, col: i32, row: i32) -> PageCell {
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

fn label_cell(id: &str, label: &str, caption: &str, col: i32, row: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    cell.leaf.caption = caption.to_string();
    cell.leaf.role = "label".to_string();
    cell.row = row;
    cell.col = col;
    cell
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{layout_scene, BoardScreen};

    #[test]
    fn numpad_is_centered_560_by_700_with_copy_paste_and_comma() {
        let page = numpad_page(
            "dwellSequence",
            "Standard dwell",
            "Comma-separated steps",
            "800, 700",
            true,
        );
        assert_eq!(page.id, LIVE_NUMPAD);
        let grid = &page.grids[0];
        assert_eq!(grid.anchor, PageAnchor::Center);
        assert_eq!(grid.size.x.value, 560.0);
        assert_eq!(grid.size.y.value, 700.0);
        assert_eq!(grid.style.background, "bgMain");
        assert!(grid.cells.iter().any(|cell| cell.leaf.label == "Copy"));
        assert!(grid.cells.iter().any(|cell| cell.leaf.label == "Paste"));
        assert!(grid.sub_grids[0]
            .cells
            .iter()
            .any(|cell| cell.leaf.label == ","));
        let layout = layout_scene(
            &page,
            BoardScreen::new(1920.0, 1080.0),
            &[1],
            &|_| false,
            false,
        );
        let board = layout
            .surfaces
            .iter()
            .find(|surface| surface.grid_id == "board")
            .unwrap();
        assert!((board.rect.w - 560.0).abs() < 1.0);
        assert!((board.rect.h - 700.0).abs() < 1.0);
        assert!((board.rect.x - (1920.0 - 560.0) / 2.0).abs() < 1.0);
    }

    #[test]
    fn hex_array_harper_speech_and_lookto_boards_build() {
        let hex = hex_page("1E97F3");
        assert_eq!(hex.id, LIVE_HEX);
        assert!(hex.grids[0].cells.iter().any(|cell| cell.leaf.label == "A"));
        let array = array_page("Standard dwell", &[800, 700, 600]);
        assert_eq!(array.id, LIVE_ARRAY);
        assert!(array.grids[0].cells.iter().any(|cell| cell
            .leaf
            .actions
            .iter()
            .any(|action| action.command == "settings.array.add")));
        let harper = harper_keys_page("Dictionary word", "gazer", false);
        assert_eq!(harper.id, LIVE_HARPER_KEYS);
        assert!(harper.grids[0]
            .cells
            .iter()
            .any(|cell| cell.leaf.label == "q"));
        let key = speech_key_page("sk_abcd1234");
        assert!(key.grids[0]
            .cells
            .iter()
            .any(|cell| cell.leaf.label == "Paste"));
        assert!(key.grids[0]
            .cells
            .iter()
            .any(|cell| cell.leaf.label == "Create key"));
        let link = speech_link_page("");
        assert_eq!(link.id, LIVE_SPEECH_LINK);
        assert!(link.grids[0]
            .cells
            .iter()
            .any(|cell| cell.leaf.label == "Click"));
        assert!(link.grids[0].cells.iter().any(|cell| cell
            .leaf
            .actions
            .iter()
            .any(|action| action.command == "settings.speech.linkCancel")));
        let look = lookto_map_page("scroll", 40, 80, 380, 1.0);
        assert_eq!(look.grids[0].size.x.value, 1080.0);
        assert_eq!(look.grids[0].size.y.value, 900.0);
        let pie = lookto_pie_page(5);
        assert_eq!(pie.id, LIVE_LOOKTO_PIE);
    }
}
