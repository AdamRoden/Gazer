//! Live Settings editor boards: numpad, hex, array, Harper keys, speech key, look-to.

use crate::assist::{
    look_to_pie_preview_caption, look_to_speed_text, LookToDest, LookToMapSettings,
    LOOK_TO_PIE_CATALOG, LOOK_TO_PIE_PLACES,
};
use crate::page::{
    ActionType, PageAction, PageAnchor, PageBox, PageCell, PageChrome, PageDim, PageDimPair,
    PageDocument, PageGrid, PageTrackSize,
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

/// Look-to map editor, 1080×900. Matches Qt `buildLookToEditor`.
#[must_use]
pub fn lookto_map_page(dest: &str, settings: &LookToMapSettings) -> PageDocument {
    let dest_id = LookToDest::from_id(dest);
    let title = dest_id.label();
    let enable = dest_id.command();
    let mut doc = live_doc(LIVE_LOOKTO_MAP, title);
    add_look_to_chrome(&mut doc);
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
    title_cell.leaf.style_id = "plain".to_string();
    grid.cells.push(title_cell);
    let mut done = command_cell("done", "Done", "lookTo.map.done", 14, 0);
    done.col_span = 2;
    done.leaf.icon = "check".to_string();
    grid.cells.push(done);

    let mut body = nested("body", 1, 0, 1, 2, 16);
    body.col_span = 16;

    let mut map_rows = vec![
        labeled_row(
            "en",
            0,
            "Enable",
            "Place origin, then look to drive this map.",
            one_toggle("en_t", "On", enable, enable),
        ),
        labeled_row(
            "prev",
            1,
            "Preview",
            "Draw analog rings at the origin.",
            one_toggle(
                "prev_t",
                "On",
                "lookTo.map.preview.toggle",
                "lookTo.map.preview",
            ),
        ),
        labeled_row(
            "hub",
            2,
            "Hub",
            "Center pie of command buttons.",
            one_toggle("hub_t", "On", "lookTo.map.hub.toggle", "lookTo.map.hub"),
        ),
        labeled_row(
            "hubd",
            3,
            "Hub dwell",
            "Dwell the hub to open the pie.",
            stepper(
                "hubd_s",
                &format!("{} ms", settings.center_dwell_ms),
                "lookTo.map.nudge.centerDwell.dec",
                "lookTo.map.nudge.centerDwell.inc",
                "lookTo.map.edit.centerDwell",
            ),
        ),
        labeled_row(
            "dials",
            4,
            "Dials",
            &format!("{} buttons, clockwise from 12 o'clock.", settings.pie.count),
            one_button(
                "dials_t",
                "Edit layout",
                "lookTo.map.pie.edit",
                "editSquare",
            ),
        ),
    ];
    let mut map_group = group_box("sec_map", "Map", 0, 0, map_rows.len() as i32, 1);
    for (index, row) in map_rows.iter_mut().enumerate() {
        row.row = index as i32 + 1;
        row.col = 0;
    }
    map_group.sub_grids.append(&mut map_rows);

    let mut out_rows = vec![
        labeled_row(
            "spd",
            0,
            "Speed",
            "Peak at 100%.",
            stepper(
                "spd_s",
                &look_to_speed_text(dest_id, settings.max_speed),
                "lookTo.map.nudge.speed.dec",
                "lookTo.map.nudge.speed.inc",
                "lookTo.map.edit.speed",
            ),
        ),
        labeled_row(
            "dir",
            1,
            "Direction",
            "Lock to one axis, or both.",
            choice_row(
                "mode",
                &[("vertical", "V"), ("horizontal", "H"), ("both", "Both")],
                "lookTo.map.mode.",
            ),
        ),
        labeled_row(
            "accel",
            2,
            "Accel / s",
            "Grows while that axis is engaged.",
            stepper(
                "accel_s",
                &format!("{:.1} /s", settings.accel_per_sec),
                "lookTo.map.nudge.accel.dec",
                "lookTo.map.nudge.accel.inc",
                "lookTo.map.edit.accel",
            ),
        ),
    ];
    let mut out_group = group_box("sec_out", "Output", 1, 0, out_rows.len() as i32, 1);
    for (index, row) in out_rows.iter_mut().enumerate() {
        row.row = index as i32 + 1;
        row.col = 0;
    }
    out_group.sub_grids.append(&mut out_rows);

    let mut left = nested("left", 0, 0, 2, 1, 6);
    left.row_tracks = vec![PageTrackSize::star(11.0), PageTrackSize::star(7.0)];
    left.sub_grids.push(map_group);
    left.sub_grids.push(out_group);

    let mut ring_rows = vec![
        labeled_row(
            "hubr",
            0,
            "Hub",
            "Center pie radius. Stays inside the deadzone.",
            stepper(
                "hub_s",
                &format!("{} px", settings.hub_px),
                "lookTo.map.nudge.hub.dec",
                "lookTo.map.nudge.hub.inc",
                "lookTo.map.edit.hub",
            ),
        ),
        labeled_row(
            "dz",
            1,
            "Deadzone",
            "Inner circle. Output is 0.",
            stepper(
                "dz_s",
                &format!("{} px", settings.deadzone_px),
                "lookTo.map.nudge.deadzone.dec",
                "lookTo.map.nudge.deadzone.inc",
                "lookTo.map.edit.deadzone",
            ),
        ),
        labeled_row(
            "max",
            2,
            "Max",
            "Output reaches 100% here and stays there outside it.",
            stepper(
                "max_s",
                &format!("{} px", settings.max_px),
                "lookTo.map.nudge.max.dec",
                "lookTo.map.nudge.max.inc",
                "lookTo.map.edit.max",
            ),
        ),
        labeled_row(
            "outer",
            3,
            "Outer deadzone",
            "Past this edge, output drops to 0.",
            one_toggle(
                "outer_t",
                "On",
                "lookTo.map.outerDeadzone.toggle",
                "lookTo.map.outerDeadzone",
            ),
        ),
        labeled_row(
            "outerr",
            4,
            "Outer radius",
            "Outer deadzone radius.",
            stepper(
                "outer_s",
                &format!("{} px", settings.outer_deadzone_px),
                "lookTo.map.nudge.outer.dec",
                "lookTo.map.nudge.outer.inc",
                "lookTo.map.edit.outer",
            ),
        ),
    ];
    let mut ring_group = group_box("sec_rings", "Rings", 0, 0, ring_rows.len() as i32, 1);
    for (index, row) in ring_rows.iter_mut().enumerate() {
        row.row = index as i32 + 1;
        row.col = 0;
    }
    ring_group.sub_grids.append(&mut ring_rows);

    let mut style_rows = vec![
        labeled_row(
            "border",
            0,
            "Draw border",
            "Outline pause, inner, max, and outer.",
            part_toggles("border", true),
        ),
        labeled_row(
            "fill",
            1,
            "Fill background",
            "Fill pause, inner, max, and outer.",
            part_toggles("fill", false),
        ),
    ];
    let mut style_group = group_box("sec_style", "Style", 1, 0, style_rows.len() as i32, 1);
    for (index, row) in style_rows.iter_mut().enumerate() {
        row.row = index as i32 + 1;
        row.col = 0;
    }
    style_group.sub_grids.append(&mut style_rows);

    let mut right = nested("right", 0, 1, 2, 1, 6);
    right.row_tracks = vec![PageTrackSize::star(11.0), PageTrackSize::star(5.0)];
    right.sub_grids.push(ring_group);
    right.sub_grids.push(style_group);

    body.sub_grids.push(left);
    body.sub_grids.push(right);
    grid.sub_grids.push(body);
    doc.grids.push(grid);
    doc
}

/// Look-to pie / dial editor. Matches Qt `buildLookToPieEditor`.
#[must_use]
pub fn lookto_pie_page(settings: &LookToMapSettings, place: &str, slot: i32) -> PageDocument {
    let count = settings.pie.count as i32;
    let picked = slot >= 0 && slot < count;
    let mut doc = live_doc(LIVE_LOOKTO_PIE, "Dial buttons");
    add_look_to_chrome(&mut doc);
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
    title.leaf.text_style = "title".to_string();
    title.leaf.style_id = "plain".to_string();
    grid.cells.push(title);
    let mut done = command_cell("done", "Done", "lookTo.map.pie.done", 10, 0);
    done.col_span = 2;
    done.leaf.icon = "check".to_string();
    grid.cells.push(done);

    let mut left = nested("left", 0, 0, 3, 1, 8);
    left.col_span = 7;
    left.row_tracks = vec![
        PageTrackSize::from_dim(PageDim::pixels(44.0)),
        PageTrackSize::from_dim(PageDim::pixels(264.0)),
        PageTrackSize::star(1.0),
    ];
    let mut where_cell = label_cell(
        "where",
        "On screen",
        "Each edge and corner draws a different pie.",
        0,
        0,
    );
    where_cell.leaf.text_style = "section".to_string();
    where_cell.leaf.style_id = "plain".to_string();
    left.cells.push(where_cell);
    let mut places = nested("places", 1, 0, 3, 3, 8);
    places.style_id = "row".to_string();
    for (index, (id, label)) in LOOK_TO_PIE_PLACES.iter().enumerate() {
        let mut cell = command_cell(
            &format!("place_{id}"),
            label,
            &format!("lookTo.map.pie.place.{id}"),
            (index % 3) as i32,
            (index / 3) as i32,
        );
        cell.leaf.active_state = format!("lookTo.map.pie.place.{id}");
        cell.leaf.style_id = "button".to_string();
        places.cells.push(cell);
    }
    left.sub_grids.push(places);
    let mut preview_host = nested("preview_host", 2, 0, 1, 1, 0);
    preview_host.style_id = "group".to_string();
    preview_host.margin_px = 8;
    let mut preview = label_cell("pie_view", "", "", 0, 0);
    preview.leaf.role = "piepreview".to_string();
    preview.leaf.style_id = "plain".to_string();
    preview.leaf.caption = look_to_pie_preview_caption(
        place,
        if picked { slot } else { -1 },
        &settings.pie,
        settings.axis_mode,
    );
    preview_host.cells.push(preview);
    left.sub_grids.push(preview_host);

    let counts = ["3", "4", "5", "6", "7"];
    let mut count_group = group_box("sec_count", "Buttons", 0, 0, 1, 1);
    let mut count_row = choice_row("count_r", &counts.map(|n| (n, n)), "lookTo.map.pie.count.");
    count_row.row = 1;
    count_group.sub_grids.push(count_row);

    let assign_title = if picked {
        format!("Assign  ·  {}", settings.pie.buttons[slot as usize].label())
    } else {
        "Assign".to_string()
    };
    let assign_rows = if picked {
        LOOK_TO_PIE_CATALOG.len().div_ceil(2) as i32
    } else {
        1
    };
    let mut assign_group = group_box("sec_assign", &assign_title, 1, 0, assign_rows, 1);
    if picked {
        const COLS: usize = 2;
        for (row, chunk) in LOOK_TO_PIE_CATALOG.chunks(COLS).enumerate() {
            let mut rowg = nested(
                &format!("asgn_r{row}"),
                row as i32 + 1,
                0,
                1,
                chunk.len() as i32,
                8,
            );
            rowg.style_id = "row".to_string();
            for (col, action) in chunk.iter().enumerate() {
                let mut btn = command_cell(
                    &format!("asgn_{}", action.id()),
                    action.label(),
                    &format!("lookTo.map.pie.assign.{}", action.id()),
                    col as i32,
                    0,
                );
                btn.leaf.role = "choice".to_string();
                btn.leaf.icon = action.icon(settings.axis_mode).to_string();
                btn.leaf.active_state = format!("lookTo.map.pie.action.{}", action.id());
                btn.leaf.text_style = "row".to_string();
                btn.leaf.style_id = segment_style(col as i32, chunk.len() as i32).to_string();
                rowg.cells.push(btn);
            }
            assign_group.sub_grids.push(rowg);
        }
    } else {
        let mut hint = nested("asgn_hint", 1, 0, 1, 1, 0);
        hint.style_id = "row".to_string();
        let mut lab = label_cell("asgn_hint_l", "Dwell a slice on the pie.", "", 0, 0);
        lab.leaf.style_id = "plain".to_string();
        hint.cells.push(lab);
        assign_group.sub_grids.push(hint);
    }

    let mut reset_row = nested("reset_row", 2, 0, 1, 1, 0);
    reset_row.style_id = "row".to_string();
    let mut reset = command_cell("reset", "Reset", "lookTo.map.pie.reset", 0, 0);
    reset.leaf.icon = "cycle".to_string();
    reset.leaf.text_style = "row".to_string();
    reset.leaf.style_id = "button".to_string();
    reset_row.cells.push(reset);

    let mut right = nested("right", 0, 7, 3, 1, 8);
    right.col_span = 5;
    right.row_tracks = vec![
        PageTrackSize::from_dim(PageDim::pixels(168.0)),
        PageTrackSize::star(1.0),
        PageTrackSize::from_dim(PageDim::pixels(96.0)),
    ];
    right.sub_grids.push(count_group);
    right.sub_grids.push(assign_group);
    right.sub_grids.push(reset_row);

    let mut body = nested("body", 1, 0, 1, 12, 12);
    body.col_span = 12;
    body.sub_grids.push(left);
    body.sub_grids.push(right);
    grid.sub_grids.push(body);
    doc.grids.push(grid);
    doc
}

fn group_box(id: &str, title: &str, row: i32, col: i32, rows: i32, columns: i32) -> PageGrid {
    let mut grid = nested(id, row, col, rows.max(1) + 1, columns.max(1), 6);
    grid.style_id = "group".to_string();
    grid.margin_px = 6;
    let mut tracks = vec![PageTrackSize::star(1.0)];
    for _ in 0..rows.max(1) {
        tracks.push(PageTrackSize::star(2.0));
    }
    grid.row_tracks = tracks;
    let mut header = label_cell(&format!("{id}_h"), title, "", 0, 0);
    header.col_span = columns.max(1);
    header.leaf.text_style = "section".to_string();
    header.leaf.style_id = "plain".to_string();
    grid.cells.push(header);
    grid
}

fn labeled_row(id: &str, row: i32, label: &str, caption: &str, mut control: PageGrid) -> PageGrid {
    let mut grid = nested(id, row, 0, 1, 2, 6);
    grid.style_id = "row".to_string();
    let mut lab = label_cell(&format!("{id}_l"), label, caption, 0, 0);
    lab.leaf.style_id = "plain".to_string();
    grid.cells.push(lab);
    control.row = 0;
    control.col = 1;
    grid.sub_grids.push(control);
    grid
}

fn one_toggle(id: &str, label: &str, command: &str, active: &str) -> PageGrid {
    let mut grid = nested(id, 0, 0, 1, 1, 0);
    grid.style_id = "row".to_string();
    let mut cell = command_cell(&format!("{id}_t"), label, command, 0, 0);
    cell.leaf.role = "toggle".to_string();
    cell.leaf.active_state = active.to_string();
    cell.leaf.style_id = "button".to_string();
    grid.cells.push(cell);
    grid
}

fn one_button(id: &str, label: &str, command: &str, icon: &str) -> PageGrid {
    let mut grid = nested(id, 0, 0, 1, 1, 0);
    grid.style_id = "row".to_string();
    let mut cell = command_cell(&format!("{id}_t"), label, command, 0, 0);
    cell.leaf.icon = icon.to_string();
    cell.leaf.style_id = "button".to_string();
    grid.cells.push(cell);
    grid
}

fn stepper(id: &str, value: &str, dec: &str, inc: &str, edit: &str) -> PageGrid {
    let mut grid = nested(id, 0, 0, 1, 9, 0);
    grid.style_id = "row".to_string();
    let mut dec_cell = command_cell(&format!("{id}_dec"), "−", dec, 0, 0);
    dec_cell.col_span = 2;
    dec_cell.leaf.style_id = "joinLeft".to_string();
    let mut val = label_cell(&format!("{id}_val"), value, "", 2, 0);
    val.col_span = 3;
    val.leaf.role = "value".to_string();
    val.leaf.style_id = "join".to_string();
    let mut inc_cell = command_cell(&format!("{id}_inc"), "+", inc, 5, 0);
    inc_cell.col_span = 2;
    inc_cell.leaf.style_id = "join".to_string();
    let mut edit_cell = command_cell(&format!("{id}_edit"), "Edit…", edit, 7, 0);
    edit_cell.col_span = 2;
    edit_cell.leaf.icon = "editSquare".to_string();
    edit_cell.leaf.style_id = "joinRight".to_string();
    grid.cells.extend([dec_cell, val, inc_cell, edit_cell]);
    grid
}

fn choice_row(id: &str, items: &[(&str, &str)], prefix: &str) -> PageGrid {
    let count = items.len() as i32;
    let mut grid = nested(id, 0, 0, 1, count.max(1), 0);
    grid.style_id = "row".to_string();
    for (index, (token, label)) in items.iter().enumerate() {
        let command = format!("{prefix}{token}");
        let mut cell = command_cell(&format!("{id}_{token}"), label, &command, index as i32, 0);
        cell.leaf.role = "choice".to_string();
        cell.leaf.active_state = command;
        cell.leaf.style_id = segment_style(index as i32, count).to_string();
        grid.cells.push(cell);
    }
    grid
}

fn part_toggles(id: &str, border: bool) -> PageGrid {
    let parts = [
        ("pause", "Pause"),
        ("inner", "Inner"),
        ("max", "Max"),
        ("outer", "Outer"),
    ];
    let kind = if border { "border" } else { "fill" };
    let mut grid = nested(id, 0, 0, 1, parts.len() as i32, 0);
    grid.style_id = "row".to_string();
    for (index, (token, label)) in parts.iter().enumerate() {
        let state = format!("lookTo.map.{kind}.{token}");
        let mut cell = command_cell(
            &format!("{id}_{token}"),
            label,
            &format!("{state}.toggle"),
            index as i32,
            0,
        );
        cell.leaf.role = "toggle".to_string();
        cell.leaf.active_state = state;
        cell.leaf.style_id = segment_style(index as i32, parts.len() as i32).to_string();
        grid.cells.push(cell);
    }
    grid
}

fn segment_style(index: i32, count: i32) -> &'static str {
    if count <= 1 {
        "button"
    } else if index == 0 {
        "joinLeft"
    } else if index == count - 1 {
        "joinRight"
    } else {
        "join"
    }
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

fn add_look_to_chrome(doc: &mut PageDocument) {
    let put = |doc: &mut PageDocument, id: &str, bg: &str, radius: Vec<f64>| {
        doc.styles.push((
            id.to_string(),
            PageChrome {
                background: bg.to_string(),
                thickness: Some(PageBox { values: vec![0.0] }),
                radius: Some(PageBox { values: radius }),
                ..PageChrome::default()
            },
        ));
    };
    put(doc, "group", "bg95", vec![16.0]);
    put(doc, "row", "transparent", vec![0.0]);
    put(doc, "plain", "transparent", vec![0.0]);
    put(doc, "join", "transparent", vec![0.0]);
    put(doc, "joinLeft", "transparent", vec![10.0, 0.0, 0.0, 10.0]);
    put(doc, "joinRight", "transparent", vec![0.0, 10.0, 10.0, 0.0]);
    put(doc, "button", "transparent", vec![10.0]);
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
        let look = lookto_map_page("scroll", &LookToMapSettings::for_dest(LookToDest::Scroll));
        assert_eq!(look.grids[0].size.x.value, 1080.0);
        assert_eq!(look.grids[0].size.y.value, 900.0);
        assert!(look
            .styles
            .iter()
            .any(|(id, chrome)| id == "group" && chrome.background == "bg95"));
        assert!(look.styles.iter().any(|(id, chrome)| id == "joinLeft"
            && chrome.radius.as_ref().map(|box_| box_.values.as_slice())
                == Some(&[10.0, 0.0, 0.0, 10.0][..])));
        let look_ids = collect_ids(&look);
        for id in [
            "en_t_t",
            "prev_t_t",
            "hub_t_t",
            "hubd_s_val",
            "dials_t_t",
            "spd_s_val",
            "mode_both",
            "accel_s_val",
            "hub_s_val",
            "dz_s_val",
            "max_s_val",
            "outer_t_t",
            "outer_s_val",
            "border_pause",
            "fill_max",
        ] {
            assert!(look_ids.iter().any(|item| item == id), "missing {id}");
        }
        let settings = LookToMapSettings::for_dest(LookToDest::Scroll);
        let pie = lookto_pie_page(&settings, "c", -1);
        assert_eq!(pie.id, LIVE_LOOKTO_PIE);
        let pie_ids = collect_ids(&pie);
        assert!(pie_ids.iter().any(|id| id == "place_tl"));
        assert!(pie_ids.iter().any(|id| id == "place_full"));
        assert!(pie_ids.iter().any(|id| id == "place_top"));
        assert!(pie_ids.iter().any(|id| id == "count_r_5"));
        assert!(pie_ids.iter().any(|id| id == "asgn_hint_l"));
        assert!(pie_ids.iter().any(|id| id == "reset"));
        let preview = pie.grids.iter().find_map(|grid| {
            fn find<'a>(grid: &'a PageGrid, id: &str) -> Option<&'a PageCell> {
                grid.cells
                    .iter()
                    .find(|cell| cell.leaf.id == id)
                    .or_else(|| grid.sub_grids.iter().find_map(|child| find(child, id)))
            }
            find(grid, "pie_view")
        });
        let caption = preview.map(|cell| cell.leaf.caption.as_str()).unwrap_or("");
        assert!(caption.starts_with("full|-1|"), "preview caption {caption}");
        let assigned = lookto_pie_page(&settings, "tl", 0);
        let assigned_ids = collect_ids(&assigned);
        assert!(assigned_ids.iter().any(|id| id == "asgn_faster"));
        assert!(assigned_ids.iter().any(|id| id == "asgn_edit"));
    }

    fn collect_ids(doc: &PageDocument) -> Vec<String> {
        fn walk(grid: &PageGrid, out: &mut Vec<String>) {
            for cell in &grid.cells {
                out.push(cell.leaf.id.clone());
            }
            for child in &grid.sub_grids {
                walk(child, out);
            }
        }
        let mut ids = Vec::new();
        for grid in &doc.grids {
            walk(grid, &mut ids);
        }
        ids
    }
}
