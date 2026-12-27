//! View-defaults editors matching Qt `SettingsDefaultsEdit`.

use gazer_core::page::{
    ActionType, PageAction, PageAnchor, PageCell, PageDim, PageDimPair, PageDocument, PageGrid,
};
use gazer_core::settings_board::{mouse_pick_flags, DOUBLE_SPECS, INT_SPECS};
use gazer_core::settings_catalog::find_catalog_entry;
use serde_json::{json, Value};

pub const LIVE_DEFAULTS_CHOICE: &str = "settings_defaults_choice_live";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultsEditorKind {
    Sequence,
    Number,
    Color,
    LookTo,
    Bool,
    Choice,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DefaultsDraftKind {
    #[default]
    None,
    Bool,
    Token,
    Mask,
}

#[derive(Clone, Debug)]
pub struct DefaultsChoice {
    pub token: String,
    pub label: String,
    pub selected: bool,
}

pub fn editor_kind(id: &str) -> DefaultsEditorKind {
    if matches!(
        id,
        "dwellMs" | "rapidDwellMs" | "dwellSequence" | "rapidDwellSequence"
    ) {
        return DefaultsEditorKind::Sequence;
    }
    if is_qt_numeric(id) {
        return DefaultsEditorKind::Number;
    }
    if id.ends_with("Color") || id.ends_with("color") {
        return DefaultsEditorKind::Color;
    }
    if matches!(
        id,
        "lookToScroll" | "lookToMouse" | "lookToLeftStick" | "lookToRightStick"
    ) {
        return DefaultsEditorKind::LookTo;
    }
    if bool_json_key(id).is_some() {
        return DefaultsEditorKind::Bool;
    }
    if matches!(
        id,
        "magFollowProfile"
            | "trackerPref"
            | "screenCapture"
            | "themeAppearance"
            | "themeTintFamily"
            | "themeBrightness"
            | "speechModel"
            | "mousePickStyle"
            | "customTiming"
            | "headPoseOrigin"
            | "speechOutput"
    ) {
        return DefaultsEditorKind::Choice;
    }
    DefaultsEditorKind::Page
}

pub fn page_fragment(id: &str) -> Option<&'static str> {
    let page = find_catalog_entry(id)?.page;
    Some(match page {
        "Dwell" => "main_settings_dwell",
        "Pointer" => "main_settings_pointer",
        "Gaze" => "main_settings_gaze",
        "Head" => "main_settings_head_pose",
        "Speak" => "main_settings_speak",
        "Language" => "main_settings_language",
        "Theme" => "main_settings_theme",
        "Setup" => "main_settings_setup",
        _ => return None,
    })
}

pub fn bool_json_key(id: &str) -> Option<&'static str> {
    Some(match id {
        "autoCollapseMain" => "autoCollapseMain",
        "startDocked" => "startDocked",
        "showSplash" => "showSplash",
        "composePredictions" => "composePredictions",
        "harperEnabled" => "harperEnabled",
        "harperSpelling" => "harperSpelling",
        "harperGrammar" => "harperGrammar",
        "harperCapitalization" => "harperCapitalization",
        "harperPunctuation" => "harperPunctuation",
        "harperStyle" => "harperStyle",
        "layoutAutoClose" => "layoutAutoClose",
        "flashCustom" => "flashCustom",
        "hoverCustom" => "hoverCustom",
        "pickWindowRound" => "pickWindowShape",
        "headPoseEnabled" => "headPoseEnabled",
        "mouseMoveMagPick" => "mouseMoveMagPick",
        "mouseMoveMagPickCenterOnDwell" => "mouseMoveMagPickCenterOnDwell",
        "mouseMoveMagPickFullScreen" => "mouseMoveMagPickFullScreen",
        "progressRadial"
        | "progressPie"
        | "progressFill"
        | "mouseProgressRadial"
        | "mouseProgressPie"
        | "mouseProgressFill" => id_static(id)?,
        _ => return None,
    })
}

fn id_static(id: &str) -> Option<&'static str> {
    Some(match id {
        "progressRadial" => "progressRadial",
        "progressPie" => "progressPie",
        "progressFill" => "progressFill",
        "mouseProgressRadial" => "mouseProgressRadial",
        "mouseProgressPie" => "mouseProgressPie",
        "mouseProgressFill" => "mouseProgressFill",
        _ => return None,
    })
}

pub fn bool_value(doc: &Value, id: &str) -> Option<bool> {
    let key = bool_json_key(id)?;
    if id == "pickWindowRound" {
        return Some(doc.get("pickWindowShape").and_then(Value::as_str) != Some("square"));
    }
    let default = !matches!(
        id,
        "harperStyle" | "hoverCustom" | "flashCustom" | "headPoseEnabled"
    );
    Some(doc.get(key).and_then(Value::as_bool).unwrap_or(default))
}

pub fn assign_bool(doc: &mut Value, id: &str, value: bool) -> bool {
    let Some(key) = bool_json_key(id) else {
        return false;
    };
    if id == "pickWindowRound" {
        doc["pickWindowShape"] = json!(if value { "round" } else { "square" });
        return true;
    }
    doc[key] = json!(value);
    true
}

pub fn choices(doc: &Value, id: &str, devices: &[(String, String)]) -> Vec<DefaultsChoice> {
    match id {
        "magFollowProfile" => token_choices(
            doc,
            "magFollow",
            "smooth",
            &[
                ("slow", "Slow"),
                ("sticky", "Sticky"),
                ("smooth", "Smooth"),
                ("snappy", "Snappy"),
            ],
        ),
        "trackerPref" => {
            let mouse = doc.get("trackerPref").and_then(Value::as_i64) == Some(1);
            vec![
                choice("auto", "Auto Tobii", !mouse),
                choice("mouse", "Mouse only", mouse),
            ]
        }
        "screenCapture" => token_choices(
            doc,
            "screenCapture",
            "all",
            &[("all", "All"), ("pages", "Pages"), ("none", "None")],
        ),
        "themeAppearance" => token_choices(
            doc,
            "themeAppearance",
            "dark",
            &[
                ("light", "Light"),
                ("lightTinted", "Light tinted"),
                ("darkTinted", "Dark tinted"),
                ("dark", "Dark"),
            ],
        ),
        "themeTintFamily" => token_choices(
            doc,
            "themeTintFamily",
            "none",
            &[
                ("none", "None"),
                ("primary", "Primary"),
                ("complementary", "Complementary"),
                ("analogous1", "Analogous 1"),
                ("analogous2", "Analogous 2"),
                ("tertiary1", "Tertiary 1"),
                ("tertiary2", "Tertiary 2"),
            ],
        ),
        "themeBrightness" => {
            let current = doc
                .get("themeBrightness")
                .and_then(Value::as_i64)
                .unwrap_or(2);
            (0..5)
                .map(|index| choice(&index.to_string(), &index.to_string(), current == index))
                .collect()
        }
        "speechModel" => {
            let live = speech_model(doc);
            vec![
                choice("sapi", "SAPI", live == "sapi"),
                choice("eleven_v4", "v4", live == "eleven_v4"),
                choice("eleven_v4_turbo", "v4 Turbo", live == "eleven_v4_turbo"),
            ]
        }
        "mousePickStyle" => {
            let flags = mouse_pick_flags(doc);
            vec![
                choice("cursor", "Cursor", flags & 1 != 0),
                choice("dot", "Dot", flags & 2 != 0),
                choice("crosshair", "Crosshair", flags & 4 != 0),
            ]
        }
        "customTiming" => vec![
            choice("save", "Save current", false),
            choice("restore", "Restore saved", false),
        ],
        "headPoseOrigin" => vec![
            choice("set", "Set from current pose", false),
            choice("clear", "Clear", false),
        ],
        "speechOutput" => {
            let current = doc
                .get("speechOutputId")
                .and_then(Value::as_str)
                .unwrap_or("");
            let mut out = vec![choice("default", "System default", current.is_empty())];
            let mut saw = current.is_empty();
            for (key, name) in devices {
                if key.is_empty() {
                    continue;
                }
                let selected = key == current;
                saw |= selected;
                out.push(choice(key, name, selected));
            }
            if !saw {
                let name = doc
                    .get("speechOutputName")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .unwrap_or("Saved device");
                out.push(choice(current, name, true));
            }
            out
        }
        _ => Vec::new(),
    }
}

pub fn apply_token(doc: &mut Value, id: &str, token: &str) -> Result<String, String> {
    match id {
        "magFollowProfile" => {
            doc["magFollow"] = json!(token);
            Ok(format!("Gaze follow: {token}"))
        }
        "trackerPref" => {
            doc["trackerPref"] = json!(if token == "mouse" { 1 } else { 0 });
            Ok(if token == "mouse" {
                "Tracker: Mouse only (restart to apply)".to_string()
            } else {
                "Tracker: Auto Tobii (restart to apply)".to_string()
            })
        }
        "screenCapture" => {
            doc["screenCapture"] = json!(token);
            Ok(format!("Screen capture: {token}"))
        }
        "themeAppearance" => {
            doc["themeAppearance"] = json!(token);
            Ok(format!("Theme: {token}"))
        }
        "themeTintFamily" => {
            doc["themeTintFamily"] = json!(token);
            Ok(format!("Tint: {token}"))
        }
        "themeBrightness" => {
            let value = token.parse::<i64>().unwrap_or(2).clamp(0, 4);
            doc["themeBrightness"] = json!(value);
            Ok(format!("Background shade {}", value + 1))
        }
        "speechModel" => {
            let model = match token {
                "eleven_v4" => "eleven_v4",
                "eleven_v4_turbo" | "eleven_flash_v2_5" | "eleven_v3" => "eleven_v4_turbo",
                _ => "sapi",
            };
            doc["speechModel"] = json!(model);
            Ok(format!("Speech model: {model}"))
        }
        "customTiming" if token == "save" => {
            copy_key(doc, "dwellSequence", "dwellSequenceCustom");
            copy_key(doc, "rapidDwellSequence", "rapidDwellSequenceCustom");
            copy_key(doc, "dwellGraceMs", "customDwellGraceMs");
            copy_key(doc, "mouseMoveDwellMs", "customMouseMoveDwellMs");
            copy_key(doc, "magPickDwellMs", "customMagPickDwellMs");
            Ok("Custom timing saved".to_string())
        }
        "customTiming" if token == "restore" => {
            copy_key(doc, "dwellSequenceCustom", "dwellSequence");
            copy_key(doc, "rapidDwellSequenceCustom", "rapidDwellSequence");
            copy_key(doc, "customDwellGraceMs", "dwellGraceMs");
            copy_key(doc, "customMouseMoveDwellMs", "mouseMoveDwellMs");
            copy_key(doc, "customMagPickDwellMs", "magPickDwellMs");
            Ok("Custom timing restored".to_string())
        }
        "headPoseOrigin" if token == "clear" => {
            doc["headPoseOriginSet"] = json!(false);
            Ok("Head pose origin cleared".to_string())
        }
        "speechOutput" => {
            if token == "default" || token.is_empty() {
                doc["speechOutputId"] = json!("");
                doc["speechOutputName"] = json!("");
            } else {
                doc["speechOutputId"] = json!(token);
            }
            Ok("Speech output".to_string())
        }
        _ => Err("Pick a value".to_string()),
    }
}

pub fn apply_mask(doc: &mut Value, mask: i32) -> String {
    let mask = mask & 0b111;
    doc["mousePickStyle"] = json!(mask);
    let mut on = Vec::new();
    if mask & 1 != 0 {
        on.push("cursor");
    }
    if mask & 2 != 0 {
        on.push("dot");
    }
    if mask & 4 != 0 {
        on.push("crosshair");
    }
    if on.is_empty() {
        "Mouse pick: none".to_string()
    } else {
        format!("Mouse pick: {}", on.join("/"))
    }
}

pub fn mouse_pick_flag(token: &str) -> i32 {
    match token {
        "cursor" => 1,
        "dot" => 2,
        "crosshair" => 4,
        _ => 0,
    }
}

/// Ids in `defaultsPicked`.
pub fn picked_ids(doc: &Value) -> Vec<String> {
    doc.get("defaultsPicked")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Draft state the defaults board lights while a choice editor is open.
pub struct DraftView<'a> {
    pub choice_id: &'a str,
    pub kind: DefaultsDraftKind,
    pub on: bool,
    pub token: &'a str,
    pub mask: i32,
}

/// Active-state lighting for defaults filters, picks, and the open draft.
pub fn lit(doc: &Value, draft: DraftView<'_>, key: &str) -> Option<bool> {
    if let Some(rest) = key.strip_prefix("settings.defaults.draft.") {
        return Some(draft_active(
            rest,
            draft.choice_id,
            draft.kind,
            draft.on,
            draft.token,
            draft.mask,
        ));
    }
    if let Some(want) = key.strip_prefix("settings.defaults.filter.") {
        let filter = doc
            .get("defaultsFilter")
            .and_then(Value::as_str)
            .unwrap_or("");
        return Some(if filter.is_empty() {
            want == "All"
        } else {
            filter == want
        });
    }
    if key == "settings.defaults.filterMenu" {
        return Some(
            doc.get("defaultsFilterMenu")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        );
    }
    if let Some(id) = key.strip_prefix("settings.defaults.pick.") {
        return Some(picked_ids(doc).iter().any(|item| item == id));
    }
    None
}

pub fn draft_active(
    rest: &str,
    choice_id: &str,
    kind: DefaultsDraftKind,
    draft_on: bool,
    draft_token: &str,
    draft_mask: i32,
) -> bool {
    let (id, token) = rest.split_once('.').unwrap_or((rest, ""));
    if id != choice_id {
        return false;
    }
    match kind {
        DefaultsDraftKind::Bool => token.is_empty() && draft_on,
        DefaultsDraftKind::Mask => {
            let flag = mouse_pick_flag(token);
            flag != 0 && (draft_mask & flag) != 0
        }
        DefaultsDraftKind::Token => !token.is_empty() && token == draft_token,
        DefaultsDraftKind::None => false,
    }
}

pub fn choice_page(id: &str, choices: &[DefaultsChoice], kind: DefaultsDraftKind) -> PageDocument {
    let title = find_catalog_entry(id)
        .map(|entry| entry.title)
        .unwrap_or(id);
    let mut doc = PageDocument {
        id: LIVE_DEFAULTS_CHOICE.to_string(),
        name: title.to_string(),
        show_layers: vec![1],
        ..PageDocument::default()
    };
    let mut grid = PageGrid {
        id: "board".to_string(),
        desktop_mode: true,
        anchor: PageAnchor::Center,
        size: PageDimPair {
            x: PageDim::pixels(560.0),
            y: PageDim::pixels(700.0),
        },
        rows: 3,
        columns: 4,
        gap_px: 10,
        margin_px: 20,
        ..PageGrid::default()
    };
    grid.cells.push(label_cell("title", title, "", 0, 0, 4));
    let count = choices.len().max(1);
    let columns = if count > 18 {
        4
    } else if count > 12 {
        3
    } else if count > 6 {
        2
    } else {
        1
    };
    let rows = count.div_ceil(columns);
    let mut keys = PageGrid {
        id: "choices".to_string(),
        nested: true,
        row: 1,
        col: 0,
        col_span: 4,
        rows: rows as i32,
        columns: columns as i32,
        gap_px: 10,
        ..PageGrid::default()
    };
    for (index, item) in choices.iter().enumerate() {
        let mut cell = command_cell(
            &format!("def_ch_{id}_{index}"),
            &item.label,
            &format!("settings.defaults.value.{id}.{}", item.token),
            (index % columns) as i32,
            (index / columns) as i32,
        );
        if kind == DefaultsDraftKind::Mask {
            cell.leaf.role = "toggle".to_string();
            cell.leaf.active_state = format!("settings.defaults.draft.{id}.{}", item.token);
        } else {
            cell.leaf.role = "choice".to_string();
            if item.selected {
                cell.leaf.active_state = format!("settings.defaults.draft.{id}.{}", item.token);
            }
        }
        keys.cells.push(cell);
    }
    grid.sub_grids.push(keys);
    let mut save = command_cell(
        "save",
        "Save",
        &format!("settings.defaults.value.{id}.commit"),
        0,
        2,
    );
    save.col_span = 2;
    grid.cells.push(save);
    let mut cancel = command_cell(
        "cancel",
        "Cancel",
        &format!("settings.defaults.value.{id}.cancel"),
        2,
        2,
    );
    cancel.col_span = 2;
    grid.cells.push(cancel);
    doc.grids.push(grid);
    doc
}

pub fn stamp_bool_row(doc: &mut PageDocument, id: &str, draft_on: bool) {
    stamp_grid(&mut doc.grids, id, draft_on);
}

fn stamp_grid(grids: &mut [PageGrid], id: &str, draft_on: bool) {
    for grid in grids {
        for cell in &mut grid.cells {
            if cell.leaf.id == format!("def_c_{id}") {
                cell.leaf.label = if draft_on { "On" } else { "Off" }.to_string();
                cell.leaf.role = "toggle".to_string();
                cell.leaf.active_state = format!("settings.defaults.draft.{id}");
                cell.leaf.actions = vec![command_action(&format!(
                    "settings.defaults.value.{id}.flip"
                ))];
            } else if cell.leaf.id == format!("def_e_{id}") {
                cell.leaf.label = "Save".to_string();
                cell.leaf.icon.clear();
                cell.leaf.actions = vec![command_action(&format!(
                    "settings.defaults.value.{id}.commit"
                ))];
            } else if cell.leaf.id == format!("def_p_{id}") {
                cell.leaf.label = "Cancel".to_string();
                cell.leaf.role = "button".to_string();
                cell.leaf.active_state.clear();
                cell.leaf.actions = vec![command_action(&format!(
                    "settings.defaults.value.{id}.cancel"
                ))];
            }
        }
        stamp_grid(&mut grid.sub_grids, id, draft_on);
    }
}

fn is_qt_numeric(id: &str) -> bool {
    matches!(id, "dwellMs" | "rapidDwellMs")
        || INT_SPECS
            .iter()
            .any(|spec| spec.key == id && spec.key != "themeBrightness")
        || DOUBLE_SPECS.iter().any(|spec| spec.key == id)
}

fn token_choices(
    doc: &Value,
    key: &str,
    default: &str,
    rows: &[(&str, &str)],
) -> Vec<DefaultsChoice> {
    let current = doc.get(key).and_then(Value::as_str).unwrap_or(default);
    rows.iter()
        .map(|(token, label)| choice(token, label, current.eq_ignore_ascii_case(token)))
        .collect()
}

fn choice(token: &str, label: &str, selected: bool) -> DefaultsChoice {
    DefaultsChoice {
        token: token.to_string(),
        label: label.to_string(),
        selected,
    }
}

fn speech_model(doc: &Value) -> String {
    match doc
        .get("speechModel")
        .and_then(Value::as_str)
        .unwrap_or("sapi")
    {
        "eleven_v4" => "eleven_v4".to_string(),
        "eleven_v4_turbo" | "eleven_flash_v2_5" | "eleven_v3" => "eleven_v4_turbo".to_string(),
        _ => "sapi".to_string(),
    }
}

fn copy_key(doc: &mut Value, from: &str, to: &str) {
    if let Some(value) = doc.get(from).cloned() {
        doc[to] = value;
    }
}

fn command_cell(id: &str, label: &str, command: &str, col: i32, row: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    cell.leaf.actions.push(command_action(command));
    cell.row = row;
    cell.col = col;
    cell
}

fn label_cell(id: &str, label: &str, caption: &str, col: i32, row: i32, span: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    cell.leaf.caption = caption.to_string();
    cell.leaf.role = "label".to_string();
    cell.col_span = span;
    cell.row = row;
    cell.col = col;
    cell
}

fn command_action(command: &str) -> PageAction {
    PageAction {
        ty: ActionType::Command,
        command: command.to_string(),
        ..PageAction::default()
    }
}
