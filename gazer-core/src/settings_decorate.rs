//! Stamp live Settings boards, matching Qt `SettingsUi::decoratePage`.

use serde_json::Value;

use crate::commands::head_pose_command_catalog;
use crate::head_pose::{
    axis_label, curve_caption, curve_view, dest_chip_icon, dest_chip_label, dest_summary,
    dest_unit, encode_cmd, format_axis_value, source_unit,
};
use crate::page::{
    ActionType, PageAction, PageBox, PageCell, PageDim, PageDocument, PageGrid, PageTrackSize,
};
use crate::settings_catalog::{
    catalog_entry_visible, catalog_factory_text, catalog_value_text, SETTINGS_CATALOG,
    SETTINGS_DEFAULTS_PAGES,
};

const AXES: &[(&str, &str)] = &[
    ("yaw", "Yaw"),
    ("pitch", "Pitch"),
    ("roll", "Roll"),
    ("x", "X"),
    ("y", "Y"),
    ("z", "Z"),
];

const DESTS: &[(&str, &str)] = &[
    ("mouseX", "Mouse H"),
    ("mouseY", "Mouse V"),
    ("scrollV", "Scroll V"),
    ("scrollH", "Scroll H"),
    ("gazeX", "Gaze H"),
    ("gazeY", "Gaze V"),
    ("joyLX", "Left X"),
    ("joyLY", "Left Y"),
    ("joyRX", "Right X"),
    ("joyRY", "Right Y"),
    ("command", "Command"),
];

/// One playback device row for the Speak output list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaybackDevice {
    pub key: String,
    pub name: String,
    pub is_default: bool,
}

/// Live fields the Settings pages stamp before layout.
#[derive(Debug, Clone)]
pub struct SettingsLive<'a> {
    pub doc: &'a Value,
    pub defaults_query: &'a str,
    pub defaults_picked: &'a [String],
    pub head_edit_id: &'a str,
    pub head_column: &'a str,
    pub head_cmd_page: usize,
    pub api_key: &'a str,
    pub vigem_caption: &'a str,
    pub devices: &'a [PlaybackDevice],
    pub update_status: &'a str,
    pub update_note: &'a str,
    pub update_title: &'a str,
    pub update_now: &'a str,
}

impl Default for SettingsLive<'_> {
    fn default() -> Self {
        Self {
            doc: &Value::Null,
            defaults_query: "",
            defaults_picked: &[],
            head_edit_id: "",
            head_column: "axes",
            head_cmd_page: 0,
            api_key: "",
            vigem_caption: "Not installed. Dwell Install to download the official setup.",
            devices: &[],
            update_status: "Gazer",
            update_note: "",
            update_title: "Update available",
            update_now: "Close",
        }
    }
}

/// Fill Head axes, Harper lists, Defaults rows, Speak devices, and status labels.
///
/// Hosted fragments keep `src` on the body slot. Stamp those faces as well so
/// Head / Language / Speak / Setup fill when `main_settings_host` is showing.
pub fn stamp_settings(doc: &mut PageDocument, live: &SettingsLive<'_>) {
    if doc.id == "main_update" {
        decorate_update(doc, live);
        return;
    }
    if !doc.id.starts_with("main_settings") {
        return;
    }
    let faces = settings_faces(doc);
    if has_face(&faces, "main_settings_speak") {
        decorate_speech_output(doc, live);
    }
    if has_face(&faces, "main_settings_speak") || has_face(&faces, "main_settings_setup") {
        stamp_status_labels(doc, live);
    }
    if has_face(&faces, "main_settings_language") {
        decorate_language(doc, live.doc);
    }
    if has_face(&faces, "main_settings_head_pose") {
        decorate_head_pose(doc, live);
    }
    if has_face(&faces, "main_settings_defaults") {
        decorate_defaults(doc, live);
    }
    if has_face(&faces, "main_settings_setup") {
        stamp_setup_update(doc, live);
    }
}

fn settings_faces(doc: &PageDocument) -> Vec<String> {
    let mut ids = vec![doc.id.clone()];
    collect_src_ids(&doc.grids, &mut ids);
    ids
}

fn collect_src_ids(grids: &[PageGrid], ids: &mut Vec<String>) {
    for grid in grids {
        if !grid.src.is_empty() && !ids.iter().any(|id| id == &grid.src) {
            ids.push(grid.src.clone());
        }
        collect_src_ids(&grid.sub_grids, ids);
    }
}

fn has_face(faces: &[String], id: &str) -> bool {
    faces.iter().any(|face| face == id)
}

fn stamp_status_labels(doc: &mut PageDocument, live: &SettingsLive<'_>) {
    if let Some(cell) = find_cell_mut(&mut doc.grids, "key_status") {
        cell.leaf.label = key_status_label(live.api_key);
    }
    if let Some(cell) = find_cell_mut(&mut doc.grids, "vigem_status") {
        cell.leaf.caption = live.vigem_caption.to_string();
    }
}

fn decorate_update(doc: &mut PageDocument, live: &SettingsLive<'_>) {
    if let Some(body) = find_cell_mut(&mut doc.grids, "update_body") {
        body.leaf.label = live.update_status.to_string();
        body.leaf.caption = live.update_note.to_string();
    }
    if let Some(title) = find_cell_mut(&mut doc.grids, "update_title") {
        title.leaf.label = live.update_title.to_string();
    }
    if let Some(now) = find_cell_mut(&mut doc.grids, "update_now") {
        now.leaf.label = live.update_now.to_string();
    }
}

fn stamp_setup_update(doc: &mut PageDocument, live: &SettingsLive<'_>) {
    if let Some(status) = find_cell_mut(&mut doc.grids, "update_status") {
        status.leaf.caption = live.update_status.to_string();
    }
    if !live.update_note.is_empty() {
        if let Some(note) = find_cell_mut(&mut doc.grids, "update_note") {
            note.leaf.caption = live.update_note.to_string();
        }
    }
}

fn key_status_label(api_key: &str) -> String {
    let key = api_key.trim();
    if key.is_empty() {
        return "No API key".to_string();
    }
    let last = if key.len() >= 4 {
        &key[key.len() - 4..]
    } else {
        key
    };
    format!("Key set (••••{last})")
}

fn decorate_speech_output(doc: &mut PageDocument, live: &SettingsLive<'_>) {
    let output_id = json_str_or(live.doc, "speechOutputId", "");
    let output_name = json_str_or(live.doc, "speechOutputName", "");
    if let Some(header) = find_cell_mut(&mut doc.grids, "h_output") {
        header.leaf.caption = output_caption(output_id, output_name, live.devices);
    }
    if let Some(list) = find_grid_mut(&mut doc.grids, "out_list") {
        fill_speech_output_list(list, output_id, output_name, live.devices);
    }
}

fn output_caption(id: &str, name: &str, devices: &[PlaybackDevice]) -> String {
    if id.is_empty() {
        let default_name = devices
            .iter()
            .find(|device| device.is_default)
            .map(|device| device.name.as_str())
            .or_else(|| devices.first().map(|device| device.name.as_str()))
            .unwrap_or("");
        if default_name.is_empty() {
            return "Follows the Windows default.".to_string();
        }
        return format!("Follows Windows ({default_name}).");
    }
    if let Some(device) = devices.iter().find(|device| device.key == id) {
        return device.name.clone();
    }
    let saved = if name.is_empty() {
        "Saved device"
    } else {
        name
    };
    format!("{saved} is not connected. Using the Windows default for now.")
}

fn fill_speech_output_list(
    host: &mut PageGrid,
    output_id: &str,
    output_name: &str,
    devices: &[PlaybackDevice],
) {
    host.cells.clear();
    host.sub_grids.clear();
    host.row_tracks.clear();
    host.column_tracks.clear();
    host.columns = 1;
    host.gap_px = 6;
    let mut rows: Vec<(String, String, String, String)> = Vec::new();
    let default_name = devices
        .iter()
        .find(|device| device.is_default)
        .map(|device| device.name.clone())
        .or_else(|| devices.first().map(|device| device.name.clone()))
        .unwrap_or_else(|| "No playback device found.".to_string());
    rows.push((
        String::new(),
        "System default".to_string(),
        default_name,
        "out_default".to_string(),
    ));
    let mut saw = output_id.is_empty();
    for (index, device) in devices.iter().enumerate() {
        if device.key == output_id {
            saw = true;
        }
        rows.push((
            device.key.clone(),
            device.name.clone(),
            if device.is_default {
                "Windows default".to_string()
            } else {
                String::new()
            },
            format!("out_{index}"),
        ));
    }
    if !saw {
        rows.push((
            output_id.to_string(),
            if output_name.is_empty() {
                "Saved device".to_string()
            } else {
                output_name.to_string()
            },
            "Not connected".to_string(),
            "out_missing".to_string(),
        ));
    }
    host.rows = rows.len() as i32;
    for (index, (key, label, caption, id)) in rows.into_iter().enumerate() {
        host.row_tracks
            .push(PageTrackSize::from_dim(PageDim::pixels(96.0)));
        let cmd = format!("settings.speech.output.{}", encode_id(&key));
        let mut cell = command_cell(&id, &label, &cmd, index as i32, 0);
        cell.leaf.caption = caption;
        cell.leaf.role = "choice".to_string();
        cell.leaf.active_state = cmd;
        cell.leaf.style_id = "button".to_string();
        host.cells.push(cell);
    }
}

fn decorate_language(doc: &mut PageDocument, settings: &Value) {
    let replacements = harper_replacements(settings);
    let dictionary = harper_dictionary(settings);
    if let Some(list) = find_grid_mut(&mut doc.grids, "harper_repl") {
        fill_harper_replace_list(list, &replacements);
    } else if let Some(list) = find_grid_mut(&mut doc.grids, "harper_replace") {
        fill_harper_replace_list(list, &replacements);
    }
    if let Some(list) = find_grid_mut(&mut doc.grids, "harper_dict") {
        fill_harper_dict_list(list, &dictionary);
    }
    resize_harper_card(doc, "sec_abbr", replacements.len().max(1) as i32);
    resize_harper_card(doc, "sec_dict", dictionary.len().max(1) as i32);
}

fn fill_harper_replace_list(host: &mut PageGrid, rules: &[(String, String)]) {
    clear_list(host);
    if rules.is_empty() {
        host.rows = 1;
        host.row_tracks
            .push(PageTrackSize::from_dim(PageDim::pixels(72.0)));
        host.cells.push(label_cell(
            "abbr_empty",
            "None yet",
            "Add a short form, then what it expands to.",
            0,
            0,
        ));
        return;
    }
    host.rows = rules.len() as i32;
    for (index, (from, to)) in rules.iter().enumerate() {
        host.row_tracks
            .push(PageTrackSize::from_dim(PageDim::pixels(72.0)));
        host.sub_grids.push(harper_list_row(
            &format!("abbr_{index}"),
            index as i32,
            from,
            to,
            &format!("settings.harper.replace.remove.{index}"),
        ));
    }
}

fn fill_harper_dict_list(host: &mut PageGrid, words: &[String]) {
    clear_list(host);
    if words.is_empty() {
        host.rows = 1;
        host.row_tracks
            .push(PageTrackSize::from_dim(PageDim::pixels(72.0)));
        host.cells.push(label_cell(
            "dict_empty",
            "None yet",
            "Ignored words are treated as spelled correctly.",
            0,
            0,
        ));
        return;
    }
    host.rows = words.len() as i32;
    for (index, word) in words.iter().enumerate() {
        host.row_tracks
            .push(PageTrackSize::from_dim(PageDim::pixels(72.0)));
        host.sub_grids.push(harper_list_row(
            &format!("dict_{index}"),
            index as i32,
            word,
            "",
            &format!("settings.harper.dict.remove.{index}"),
        ));
    }
}

fn harper_list_row(id: &str, row: i32, label: &str, caption: &str, command: &str) -> PageGrid {
    let mut line = nested(id, row, 0, 1, 2, 6);
    line.column_tracks = vec![
        PageTrackSize::star(1.0),
        PageTrackSize::from_dim(PageDim::pixels(140.0)),
    ];
    line.cells
        .push(label_cell(&format!("{id}_l"), label, caption, 0, 0));
    let mut trash = command_cell(&format!("{id}_x"), "Trash", command, 0, 1);
    trash.leaf.icon = "delete".to_string();
    line.cells.push(trash);
    line
}

fn resize_harper_card(doc: &mut PageDocument, card_id: &str, list_rows: i32) {
    let list_px = (list_rows * 78).max(72);
    if let Some(card) = find_grid_mut(&mut doc.grids, card_id) {
        if card.row_tracks.len() >= 2 {
            card.row_tracks[1] = PageTrackSize::from_dim(PageDim::pixels(f64::from(list_px)));
        }
        let row = card.row;
        if let Some(scroller) = find_grid_mut(&mut doc.grids, "scroller") {
            if row >= 0 && (row as usize) < scroller.row_tracks.len() {
                scroller.row_tracks[row as usize] =
                    PageTrackSize::from_dim(PageDim::pixels(f64::from(96 + list_px + 16)));
            }
        }
    }
}

fn decorate_head_pose(doc: &mut PageDocument, live: &SettingsLive<'_>) {
    if let Some(rec) = find_cell_mut(&mut doc.grids, "hp_recenter") {
        rec.leaf.caption =
            if live.doc.get("headPoseOriginSet").and_then(Value::as_bool) == Some(true) {
                "Zeroed yaw, pitch, roll, x, y, z".to_string()
            } else {
                "Zero all six axes at current pose".to_string()
            };
    }
    if let Some(curve) = find_cell_mut(&mut doc.grids, "pose_curve") {
        let view = curve_view(live.doc, 0);
        curve.leaf.caption = curve_caption(&view.points);
        curve.leaf.label = format!("{} in → out", axis_label(&view.source));
        if live.head_edit_id.is_empty() {
            curve.leaf.actions.clear();
        } else if !curve
            .leaf
            .actions
            .iter()
            .any(|action| action.command == "headPose.map.curve.scrub")
        {
            curve.leaf.actions.push(PageAction {
                ty: ActionType::Command,
                command: "headPose.map.curve.scrub".to_string(),
                ..PageAction::default()
            });
        }
    }
    if let Some(maps) = find_grid_mut(&mut doc.grids, "sec_maps") {
        fill_head_pose_column(maps, live);
    }
}

fn fill_head_pose_column(host: &mut PageGrid, live: &SettingsLive<'_>) {
    host.cells.clear();
    host.sub_grids.clear();
    host.columns = 1;
    host.column_tracks.clear();
    host.gap_px = 6;
    if live.head_edit_id.is_empty() {
        fill_head_pose_axis_list(host, live.doc);
        return;
    }
    match live.head_column {
        "outputs" => fill_head_pose_output_list(host, live.doc, live.head_edit_id),
        "commands" => fill_head_pose_command_column(host, live),
        _ => fill_head_pose_editor_column(host, live.doc, live.head_edit_id),
    }
}

fn fill_head_pose_axis_list(host: &mut PageGrid, settings: &Value) {
    struct Row {
        axis: &'static str,
        name: &'static str,
        mapped: bool,
        id: String,
        caption: String,
    }
    let maps = head_maps(settings);
    let mut rows = Vec::new();
    for (axis, name) in AXES {
        let mut any = false;
        for map in &maps {
            if map.source != *axis {
                continue;
            }
            rows.push(Row {
                axis,
                name,
                mapped: true,
                id: map.id.clone(),
                caption: map_status_caption(map),
            });
            any = true;
        }
        if !any {
            rows.push(Row {
                axis,
                name,
                mapped: false,
                id: (*axis).to_string(),
                caption: "Not mapped".to_string(),
            });
        }
    }
    host.rows = rows.len() as i32;
    host.row_tracks.clear();
    for (index, row) in rows.iter().enumerate() {
        let mut nest = nested(&format!("ax_{}", row.id), index as i32, 0, 1, 3, 6);
        nest.column_tracks = vec![
            PageTrackSize::star(4.2),
            PageTrackSize::star(1.45),
            PageTrackSize::star(1.45),
        ];
        if !row.mapped {
            let axis_cmd = format!("headPose.chart.axis.{}", row.axis);
            let mut name = command_cell(&format!("name_{}", row.id), row.name, &axis_cmd, 0, 0);
            name.leaf.role = "choice".to_string();
            name.leaf.caption = row.caption.clone();
            name.leaf.active_state = axis_cmd;
            round_cell(&mut name, 10.0);
            nest.cells.push(name);
            let mut add = command_cell(
                &format!("add_{}", row.id),
                "Add",
                &format!("headPose.axis.{}.add", row.axis),
                0,
                1,
            );
            add.col_span = 2;
            add.leaf.icon = "add".to_string();
            round_cell(&mut add, 10.0);
            nest.cells.push(add);
        } else {
            let map_cmd = format!("headPose.chart.map.{}", row.id);
            let mut name = command_cell(&format!("name_{}", row.id), row.name, &map_cmd, 0, 0);
            name.leaf.role = "choice".to_string();
            name.leaf.caption = row.caption.clone();
            name.leaf.active_state = map_cmd;
            round_cell(&mut name, 10.0);
            nest.cells.push(name);
            let mut edit = command_cell(
                &format!("edit_{}", row.id),
                "Edit",
                &format!("headPose.edit.{}", row.id),
                0,
                1,
            );
            edit.leaf.icon = "editSquare".to_string();
            round_cell(&mut edit, 10.0);
            nest.cells.push(edit);
            let mut dup = command_cell(
                &format!("dup_{}", row.id),
                "Duplicate",
                &format!("headPose.duplicate.{}", row.id),
                0,
                2,
            );
            dup.leaf.icon = "contentCopy".to_string();
            round_cell(&mut dup, 10.0);
            nest.cells.push(dup);
        }
        host.sub_grids.push(nest);
    }
}

fn fill_head_pose_editor_column(host: &mut PageGrid, settings: &Value, edit_id: &str) {
    let Some(map) = head_maps(settings)
        .into_iter()
        .find(|map| map.id == edit_id)
    else {
        fill_head_pose_axis_list(host, settings);
        return;
    };
    let n = map.points.len();
    host.rows = n as i32 + 3;
    let mut weights = vec![1.15, 1.25];
    weights.extend(std::iter::repeat(1.0).take(n));
    weights.push(1.05);
    host.row_tracks = star_tracks(&weights);

    let mut act = row_grid("act_row", 0, 3, 6);
    let mut enable = command_cell("act_en", "Enable", "headPose.map.enabled.toggle", 0, 0);
    enable.leaf.role = "toggle".to_string();
    enable.leaf.active_state = "headPose.map.enabled".to_string();
    round_cell(&mut enable, 10.0);
    act.cells.push(enable);
    let mut del = command_cell("act_del", "Delete", "headPose.map.delete", 0, 1);
    del.leaf.icon = "delete".to_string();
    round_cell(&mut del, 10.0);
    act.cells.push(del);
    let mut done = command_cell("act_done", "Done", "headPose.map.done", 0, 2);
    done.leaf.icon = "check".to_string();
    round_cell(&mut done, 10.0);
    act.cells.push(done);
    host.sub_grids.push(act);

    if !map.dest.eq_ignore_ascii_case("command") {
        let mut out = row_grid("out_row", 1, 3, 6);
        out.column_tracks = star_tracks(&[4.0, 1.45, 1.45]);
        let mut name = label_cell("out_name", dest_chip_label(&map.dest), "", 0, 0);
        name.leaf.icon = dest_chip_icon(&map.dest).to_string();
        name.leaf.text_style = "title".to_string();
        round_cell(&mut name, 10.0);
        out.cells.push(name);
        let mut pick = command_cell("out_pick", "Output", "headPose.map.pickOutput", 0, 1);
        round_cell(&mut pick, 10.0);
        out.cells.push(pick);
        let mut invert = command_cell("out_invert", "Invert", "headPose.map.invert", 0, 2);
        round_cell(&mut invert, 10.0);
        out.cells.push(invert);
        host.sub_grids.push(out);
    } else {
        let mut out = row_grid("out_row", 1, 6, 4);
        out.column_tracks = star_tracks(&[2.2, 0.75, 1.15, 0.75, 1.25, 1.25]);
        let shown = if map.command.is_empty() {
            "Command"
        } else {
            map.command.as_str()
        };
        let mut name = command_cell("out_name", shown, "headPose.map.pickCommand", 0, 0);
        name.leaf.text_style = "title".to_string();
        if map.command.is_empty() {
            name.leaf.caption = "Choose a command".to_string();
        }
        round_cell(&mut name, 10.0);
        out.cells.push(name);
        let mut dec = command_cell("at_dec", "−", "headPose.map.commandAt.dec", 0, 1);
        round_cell(&mut dec, 10.0);
        out.cells.push(dec);
        let mut val = label_cell(
            "at_val",
            &format_axis_value(map.command_at, source_unit(&map.source)),
            "Trigger",
            0,
            2,
        );
        val.leaf.role = "value".to_string();
        round_cell(&mut val, 10.0);
        out.cells.push(val);
        let mut inc = command_cell("at_inc", "+", "headPose.map.commandAt.inc", 0, 3);
        round_cell(&mut inc, 10.0);
        out.cells.push(inc);
        let mut pick = command_cell("out_pick", "Output", "headPose.map.pickOutput", 0, 4);
        round_cell(&mut pick, 10.0);
        out.cells.push(pick);
        let mut invert = command_cell("out_invert", "Invert", "headPose.map.invert", 0, 5);
        round_cell(&mut invert, 10.0);
        out.cells.push(invert);
        host.sub_grids.push(out);
    }

    let in_unit = source_unit(&map.source);
    let out_unit = dest_unit(&map.dest);
    for (index, (input, output)) in map.points.iter().enumerate() {
        let mut row = row_grid(&format!("pt_{index}"), index as i32 + 2, 3, 6);
        row.column_tracks = star_tracks(&[4.2, 4.2, 0.9]);
        row.sub_grids.push(point_cluster(
            &format!("p{index}_in"),
            0,
            index,
            "in",
            format_axis_value(*input, in_unit),
            "Input",
        ));
        row.sub_grids.push(point_cluster(
            &format!("p{index}_out"),
            1,
            index,
            "out",
            format_axis_value(*output, out_unit),
            "Output",
        ));
        let mut trash = command_cell(
            &format!("p{index}_del"),
            "",
            &format!("headPose.map.point.{index}.del"),
            0,
            2,
        );
        trash.leaf.icon = "delete".to_string();
        round_cell(&mut trash, 10.0);
        row.cells.push(trash);
        host.sub_grids.push(row);
    }
    let mut add_row = row_grid("add_row", n as i32 + 2, 1, 0);
    let mut add = command_cell("act_add", "Add", "headPose.map.point.add", 0, 0);
    add.leaf.icon = "add".to_string();
    round_cell(&mut add, 10.0);
    add_row.cells.push(add);
    host.sub_grids.push(add_row);
}

fn point_cluster(
    id: &str,
    col: i32,
    index: usize,
    op: &str,
    value: String,
    caption: &str,
) -> PageGrid {
    let mut grid = nested(id, 0, col, 1, 4, 0);
    grid.style_id = "row".to_string();
    grid.column_tracks = star_tracks(&[0.8, 1.45, 0.8, 1.15]);
    let base = format!("headPose.map.point.{index}.{op}");
    let mut dec = command_cell(&format!("{id}_dec"), "−", &format!("{base}.dec"), 0, 0);
    join_cell(&mut dec, "joinLeft");
    grid.cells.push(dec);
    let mut val = label_cell(&format!("{id}_val"), &value, caption, 0, 1);
    val.leaf.role = "value".to_string();
    join_cell(&mut val, "join");
    grid.cells.push(val);
    let mut inc = command_cell(&format!("{id}_inc"), "+", &format!("{base}.inc"), 0, 2);
    join_cell(&mut inc, "join");
    grid.cells.push(inc);
    let mut edit = command_cell(&format!("{id}_edit"), "Edit", &format!("{base}.edit"), 0, 3);
    edit.leaf.icon = "editSquare".to_string();
    join_cell(&mut edit, "joinRight");
    grid.cells.push(edit);
    grid
}

fn fill_head_pose_output_list(host: &mut PageGrid, _settings: &Value, _edit_id: &str) {
    host.rows = 12;
    host.row_tracks.clear();
    let mut title = row_grid("out_head", 0, 2, 6);
    title.column_tracks = star_tracks(&[4.2, 1.45]);
    let mut heading = label_cell("out_title", "Output", "", 0, 0);
    heading.leaf.text_style = "section".to_string();
    round_cell(&mut heading, 10.0);
    title.cells.push(heading);
    let mut back = command_cell("out_back", "Back", "headPose.map.outputs.back", 0, 1);
    back.leaf.icon = "ArrowLeft".to_string();
    round_cell(&mut back, 10.0);
    title.cells.push(back);
    host.sub_grids.push(title);
    for (index, (id, _)) in DESTS.iter().enumerate() {
        let cmd = if id.eq_ignore_ascii_case("command") {
            "headPose.map.pickCommand".to_string()
        } else {
            format!("headPose.map.dest.{id}")
        };
        let mut cell = command_cell(
            &format!("dst_{id}"),
            dest_chip_label(id),
            &cmd,
            index as i32 + 1,
            0,
        );
        cell.leaf.icon = dest_chip_icon(id).to_string();
        cell.leaf.role = "choice".to_string();
        cell.leaf.active_state = format!("headPose.map.dest.{id}");
        round_cell(&mut cell, 10.0);
        host.cells.push(cell);
    }
}

fn fill_head_pose_command_column(host: &mut PageGrid, live: &SettingsLive<'_>) {
    const PAGE: usize = 8;
    let names = head_pose_command_catalog();
    let pages = names.len().div_ceil(PAGE).max(1);
    let page = live.head_cmd_page.min(pages - 1);
    let start = page * PAGE;
    let page_rows = if names.is_empty() { 1 } else { PAGE };
    host.rows = page_rows as i32 + 1;
    host.row_tracks.clear();
    if names.is_empty() {
        let mut empty = label_cell("cmd_empty", "No commands", "", 0, 0);
        round_cell(&mut empty, 10.0);
        host.cells.push(empty);
    } else {
        for i in 0..PAGE {
            let idx = start + i;
            if idx >= names.len() {
                let mut blank = label_cell(&format!("cmd_{i}"), "", "", i as i32, 0);
                round_cell(&mut blank, 10.0);
                host.cells.push(blank);
                continue;
            }
            let name = names[idx];
            let enc = encode_cmd(name);
            let mut cell = command_cell(
                &format!("cmd_{i}"),
                name,
                &format!("headPose.cmd.{enc}"),
                i as i32,
                0,
            );
            cell.leaf.active_state = format!("headPose.map.command.{enc}");
            round_cell(&mut cell, 10.0);
            host.cells.push(cell);
        }
    }
    let mut nav = row_grid("cmd_nav", page_rows as i32, 4, 6);
    nav.column_tracks = star_tracks(&[1.4, 1.0, 1.4, 1.3]);
    let mut prev = command_cell("cmd_prev", "Previous", "headPose.cmdList.prev", 0, 0);
    prev.leaf.icon = "ArrowLeft".to_string();
    round_cell(&mut prev, 10.0);
    nav.cells.push(prev);
    let mut pg = label_cell("cmd_pg", &format!("{} / {pages}", page + 1), "", 0, 1);
    pg.leaf.role = "value".to_string();
    round_cell(&mut pg, 10.0);
    nav.cells.push(pg);
    let mut next = command_cell("cmd_next", "Next", "headPose.cmdList.next", 0, 2);
    next.leaf.icon = "ArrowRight".to_string();
    round_cell(&mut next, 10.0);
    nav.cells.push(next);
    let mut back = command_cell("cmd_back", "Back", "headPose.cmdList.cancel", 0, 3);
    round_cell(&mut back, 10.0);
    nav.cells.push(back);
    host.sub_grids.push(nav);
}

fn decorate_defaults(doc: &mut PageDocument, live: &SettingsLive<'_>) {
    let filter = json_str_or(live.doc, "defaultsFilter", "All");
    let menu = live.doc.get("defaultsFilterMenu").and_then(Value::as_bool) == Some(true);
    doc.show_layers = if menu { vec![1, 2] } else { vec![1] };
    if let Some(search) = find_cell_mut(&mut doc.grids, "def_search") {
        search.leaf.caption = if live.defaults_query.is_empty() {
            "Name, description, or page".to_string()
        } else {
            live.defaults_query.to_string()
        };
    }
    if let Some(filter_cell) = find_cell_mut(&mut doc.grids, "def_filter") {
        filter_cell.leaf.label = filter.to_string();
    }
    if let Some(list) = find_grid_mut(&mut doc.grids, "scroller") {
        fill_defaults_list(list, live, filter);
    }
}

fn fill_defaults_list(host: &mut PageGrid, live: &SettingsLive<'_>, filter: &str) {
    host.cells.clear();
    host.sub_grids.clear();
    host.columns = 1;
    host.column_tracks.clear();
    host.gap_px = 12;
    host.margin_px = 0;
    host.row_tracks.clear();
    let mut sections: Vec<(&str, Vec<&crate::settings_catalog::SettingsCatalogEntry>)> = Vec::new();
    for page in SETTINGS_DEFAULTS_PAGES {
        if *page == "All" {
            continue;
        }
        if filter != "All" && filter != *page {
            continue;
        }
        let rows: Vec<_> = SETTINGS_CATALOG
            .iter()
            .filter(|entry| {
                entry.page == *page && catalog_entry_visible(entry, filter, live.defaults_query)
            })
            .collect();
        if !rows.is_empty() {
            sections.push((*page, rows));
        }
    }
    if sections.is_empty() {
        host.rows = 1;
        host.row_tracks.push(PageTrackSize::star(1.0));
        let mut card = nested("def_sec_empty", 0, 0, 1, 1, 0);
        card.style_id = "group".to_string();
        card.row_tracks
            .push(PageTrackSize::from_dim(PageDim::pixels(72.0)));
        card.cells
            .push(label_cell("def_empty", "Nothing matches", "", 0, 0));
        host.sub_grids.push(card);
        return;
    }
    host.rows = sections.len() as i32;
    for (section_index, (page, rows)) in sections.iter().enumerate() {
        host.row_tracks.push(PageTrackSize::star(1.0));
        let mut card = nested(
            &format!("def_sec_{page}"),
            section_index as i32,
            0,
            rows.len() as i32 + 1,
            1,
            8,
        );
        card.style_id = "group".to_string();
        card.margin_px = 8;
        card.row_tracks
            .push(PageTrackSize::from_dim(PageDim::pixels(48.0)));
        let mut header = label_cell(&format!("def_h_{page}"), page, "", 0, 0);
        header.leaf.text_style = "section".to_string();
        card.cells.push(header);
        for (index, entry) in rows.iter().enumerate() {
            card.row_tracks
                .push(PageTrackSize::from_dim(PageDim::pixels(72.0)));
            card.sub_grids
                .push(defaults_row(entry, index as i32 + 1, live));
        }
        host.sub_grids.push(card);
    }
}

fn defaults_row(
    entry: &crate::settings_catalog::SettingsCatalogEntry,
    row: i32,
    live: &SettingsLive<'_>,
) -> PageGrid {
    let mut grid = nested(&format!("def_row_{}", entry.id), row, 0, 1, 5, 6);
    grid.column_tracks = vec![
        PageTrackSize::star(5.0),
        PageTrackSize::star(3.0),
        PageTrackSize::star(3.0),
        PageTrackSize::star(2.0),
        PageTrackSize::star(2.0),
    ];
    grid.cells.push(label_cell(
        &format!("def_n_{}", entry.id),
        entry.title,
        entry.description,
        0,
        0,
    ));
    grid.cells.push(label_cell(
        &format!("def_d_{}", entry.id),
        &catalog_factory_text(entry.id),
        "",
        0,
        1,
    ));
    grid.cells.push(label_cell(
        &format!("def_c_{}", entry.id),
        &catalog_value_text(live.doc, entry.id),
        "",
        0,
        2,
    ));
    let mut edit = command_cell(
        &format!("def_e_{}", entry.id),
        "Edit",
        &format!("settings.defaults.edit.{}", entry.id),
        0,
        3,
    );
    edit.leaf.icon = "edit".to_string();
    grid.cells.push(edit);
    let pick = format!("settings.defaults.pick.{}", entry.id);
    let mut select = command_cell(&format!("def_p_{}", entry.id), "Select", &pick, 0, 4);
    select.leaf.role = "toggle".to_string();
    select.leaf.active_state = pick;
    if live.defaults_picked.iter().any(|id| id == entry.id) {
        select.leaf.caption = "Selected".to_string();
    }
    grid.cells.push(select);
    grid
}

struct HeadMap {
    id: String,
    enabled: bool,
    source: String,
    dest: String,
    command: String,
    command_at: f64,
    points: Vec<(f64, f64)>,
}

fn head_maps(doc: &Value) -> Vec<HeadMap> {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    let id = item.get("id")?.as_str()?.to_string();
                    Some(HeadMap {
                        id,
                        enabled: item.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                        source: item
                            .get("source")
                            .and_then(Value::as_str)
                            .unwrap_or("yaw")
                            .to_string(),
                        dest: item
                            .get("dest")
                            .and_then(Value::as_str)
                            .unwrap_or("mouseX")
                            .to_string(),
                        command: item
                            .get("command")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        command_at: item.get("commandAt").and_then(Value::as_f64).unwrap_or(0.0),
                        points: item
                            .get("points")
                            .and_then(Value::as_array)
                            .map(|points| {
                                points
                                    .iter()
                                    .filter_map(|point| {
                                        let pair = point.as_array()?;
                                        Some((pair.first()?.as_f64()?, pair.get(1)?.as_f64()?))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn map_status_caption(map: &HeadMap) -> String {
    let mut caption = dest_summary(&map.dest, &map.command, map.command_at, &map.source);
    if !map.enabled {
        caption.push_str(" · off");
    }
    caption
}

pub(crate) fn harper_dictionary(doc: &Value) -> Vec<String> {
    doc.get("harperDictionary")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn harper_replacements(doc: &Value) -> Vec<(String, String)> {
    doc.get("harperReplacements")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    if let Some(object) = item.as_object() {
                        let from = object.get("from")?.as_str()?.to_string();
                        let to = object.get("to")?.as_str()?.to_string();
                        Some((from, to))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn encode_id(key: &str) -> String {
    if key.is_empty() {
        return "default".to_string();
    }
    key.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch.to_string()
            } else {
                format!("_{:02X}", ch as u32)
            }
        })
        .collect()
}

fn json_str_or<'a>(doc: &'a Value, key: &str, default: &'a str) -> &'a str {
    doc.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(default)
}

fn clear_list(host: &mut PageGrid) {
    host.cells.clear();
    host.sub_grids.clear();
    host.row_tracks.clear();
    host.columns = 1;
    host.column_tracks.clear();
    host.gap_px = 6;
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

fn round_cell(cell: &mut PageCell, radius: f64) {
    cell.leaf.style_id = "plain".to_string();
    cell.leaf.style.thickness = Some(PageBox { values: vec![0.0] });
    cell.leaf.style.radius = Some(PageBox {
        values: vec![radius],
    });
}

fn star_tracks(weights: &[f64]) -> Vec<PageTrackSize> {
    weights.iter().map(|w| PageTrackSize::star(*w)).collect()
}

fn row_grid(id: &str, row: i32, cols: i32, gap: i32) -> PageGrid {
    let mut grid = nested(id, row, 0, 1, cols, gap);
    grid.style_id = "row".to_string();
    grid
}

fn join_cell(cell: &mut PageCell, style: &str) {
    cell.leaf.style_id = style.to_string();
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

fn label_cell(id: &str, label: &str, caption: &str, row: i32, col: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    cell.leaf.caption = caption.to_string();
    cell.leaf.role = "label".to_string();
    cell.row = row;
    cell.col = col;
    cell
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
        if let Some(found) = find_cell_mut(&mut grid.sub_grids, id) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::load_page_xml;
    use serde_json::json;

    fn load(name: &str) -> PageDocument {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("resources")
            .join("layouts")
            .join(name);
        let xml = std::fs::read_to_string(path).unwrap();
        load_page_xml(&xml).unwrap()
    }

    #[test]
    fn head_axes_column_stamps_add_or_edit_rows() {
        let mut doc = load("main_settings_head_pose.xml");
        let settings = json!({
            "headPoseMaps": [{
                "id": "yaw1",
                "source": "yaw",
                "dest": "mouseX",
                "enabled": true,
                "points": [[-30.0, -600.0], [30.0, 600.0]]
            }]
        });
        stamp_settings(
            &mut doc,
            &SettingsLive {
                doc: &settings,
                ..SettingsLive::default()
            },
        );
        let maps = doc.find_grid("sec_maps").unwrap();
        assert!(maps.sub_grids.iter().any(|row| row.id == "ax_yaw1"));
        let yaw = maps
            .sub_grids
            .iter()
            .find(|row| row.id == "ax_yaw1")
            .unwrap();
        assert!(yaw.cells.iter().any(|cell| cell.leaf.label == "Edit"));
        assert!(yaw.cells.iter().any(|cell| cell.leaf.label == "Duplicate"));
        let pitch = maps
            .sub_grids
            .iter()
            .find(|row| row.id == "ax_pitch")
            .unwrap();
        assert!(pitch.cells.iter().any(|cell| cell.leaf.label == "Add"));
        assert_eq!(
            pitch
                .cells
                .iter()
                .find(|cell| cell.leaf.id == "name_pitch")
                .unwrap()
                .leaf
                .caption,
            "Not mapped"
        );
        let curve = doc.find_cell("pose_curve").unwrap();
        assert_eq!(curve.leaf.caption, "-30.00,-600.00;30.00,600.00");
        assert_eq!(curve.leaf.label, "Yaw in → out");
        assert!(curve.leaf.actions.is_empty());
    }

    #[test]
    fn head_editor_stamps_qt_chrome_units_and_curve_scrub() {
        let mut doc = load("main_settings_head_pose.xml");
        let settings = json!({
            "headPoseMaps": [{
                "id": "yaw1",
                "source": "yaw",
                "dest": "command",
                "command": "quitApp",
                "commandAt": 15.0,
                "enabled": true,
                "points": [[-25.0, -600.0], [-5.0, 0.0], [5.0, 0.0], [25.0, 600.0]]
            }]
        });
        stamp_settings(
            &mut doc,
            &SettingsLive {
                doc: &settings,
                head_edit_id: "yaw1",
                head_column: "edit",
                ..SettingsLive::default()
            },
        );
        let maps = doc.find_grid("sec_maps").unwrap();
        assert!(maps.sub_grids.iter().any(|row| row.id == "act_row"));
        assert!(maps.sub_grids.iter().any(|row| row.id == "out_row"));
        let out = maps
            .sub_grids
            .iter()
            .find(|row| row.id == "out_row")
            .unwrap();
        assert_eq!(out.column_tracks.len(), 6);
        let at_val = out
            .cells
            .iter()
            .find(|cell| cell.leaf.id == "at_val")
            .unwrap();
        assert!(
            at_val.leaf.label.contains('\u{00b0}'),
            "{}",
            at_val.leaf.label
        );
        assert_eq!(at_val.leaf.caption, "Trigger");
        let cluster = maps
            .sub_grids
            .iter()
            .find_map(|row| row.sub_grids.iter().find(|grid| grid.id == "p0_in"))
            .unwrap();
        let dec = cluster
            .cells
            .iter()
            .find(|cell| cell.leaf.id == "p0_in_dec")
            .unwrap();
        assert_eq!(dec.leaf.style_id, "joinLeft");
        let curve = doc.find_cell("pose_curve").unwrap();
        assert!(curve
            .leaf
            .actions
            .iter()
            .any(|action| action.command == "headPose.map.curve.scrub"));
        assert_eq!(
            curve.leaf.caption,
            "-25.00,-600.00;-5.00,0.00;5.00,0.00;25.00,600.00"
        );
    }

    #[test]
    fn setup_and_update_boards_stamp_updater_captions() {
        let mut setup = load("main_settings_setup.xml");
        let settings = json!({});
        stamp_settings(
            &mut setup,
            &SettingsLive {
                doc: &settings,
                update_status: "Gazer 0.7.16",
                update_note: "Gazer checks for updates in the background.",
                update_title: "Update available",
                update_now: "Close",
                ..SettingsLive::default()
            },
        );
        assert_eq!(
            setup.find_cell("update_status").unwrap().leaf.caption,
            "Gazer 0.7.16"
        );
        assert_eq!(
            setup.find_cell("update_note").unwrap().leaf.caption,
            "Gazer checks for updates in the background."
        );
        let mut prompt = load("main_update.xml");
        stamp_settings(
            &mut prompt,
            &SettingsLive {
                doc: &settings,
                update_status: "Update 0.7.17 is available",
                update_note: "Gazer checks for updates in the background.",
                update_title: "Restart Gazer to update",
                update_now: "Restart Gazer",
                ..SettingsLive::default()
            },
        );
        assert_eq!(
            prompt.find_cell("update_title").unwrap().leaf.label,
            "Restart Gazer to update"
        );
        assert_eq!(
            prompt.find_cell("update_now").unwrap().leaf.label,
            "Restart Gazer"
        );
    }

    #[test]
    fn host_src_face_stamps_the_head_column() {
        let mut doc = load("main_settings_head_pose.xml");
        doc.id = "main_settings_host".to_string();
        if let Some(board) = doc.grids.first_mut() {
            board.src = "main_settings_head_pose".to_string();
        }
        let settings = json!({
            "headPoseMaps": [{
                "id": "yaw1",
                "source": "yaw",
                "dest": "mouseX",
                "enabled": true,
                "points": [[-30.0, -600.0], [30.0, 600.0]]
            }]
        });
        stamp_settings(
            &mut doc,
            &SettingsLive {
                doc: &settings,
                ..SettingsLive::default()
            },
        );
        let maps = doc.find_grid("sec_maps").unwrap();
        assert!(maps.sub_grids.iter().any(|row| row.id == "ax_yaw1"));
        assert!(maps
            .sub_grids
            .iter()
            .any(|row| row.cells.iter().any(|cell| cell.leaf.label == "Edit")));
    }

    #[test]
    fn harper_lists_stamp_remove_buttons() {
        let mut doc = load("main_settings_language.xml");
        let settings = json!({
            "harperReplacements": [{"from": "brb", "to": "be right back"}],
            "harperDictionary": ["gazer"]
        });
        stamp_settings(
            &mut doc,
            &SettingsLive {
                doc: &settings,
                ..SettingsLive::default()
            },
        );
        let repl = doc.find_grid("harper_repl").unwrap();
        assert_eq!(repl.sub_grids.len(), 1);
        assert!(repl.sub_grids[0].cells.iter().any(|cell| cell
            .leaf
            .actions
            .iter()
            .any(|action| { action.command == "settings.harper.replace.remove.0" })));
        let dict = doc.find_grid("harper_dict").unwrap();
        assert!(dict.sub_grids[0]
            .cells
            .iter()
            .any(|cell| cell.leaf.label == "gazer"));
    }

    #[test]
    fn defaults_rows_stamp_setting_default_current_edit_select() {
        let mut doc = load("main_settings_defaults.xml");
        let settings = json!({ "scanGraceMs": 180, "defaultsFilter": "Dwell" });
        stamp_settings(
            &mut doc,
            &SettingsLive {
                doc: &settings,
                defaults_picked: &["scanGraceMs".to_string()],
                ..SettingsLive::default()
            },
        );
        let list = doc.find_grid("scroller").unwrap();
        let card = list
            .sub_grids
            .iter()
            .find(|grid| grid.id == "def_sec_Dwell")
            .unwrap();
        let row = card
            .sub_grids
            .iter()
            .find(|grid| grid.id == "def_row_scanGraceMs")
            .unwrap();
        assert!(row.cells.iter().any(|cell| cell.leaf.label == "Scan grace"));
        assert!(row.cells.iter().any(|cell| cell.leaf.label == "180 ms"));
        assert!(row.cells.iter().any(|cell| cell.leaf.label == "Edit"));
        assert!(row.cells.iter().any(|cell| cell.leaf.label == "Select"));
    }
}
