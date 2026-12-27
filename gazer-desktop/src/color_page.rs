//! Live color editor page.

use gazer_core::page::{
    ActionType, PageAction, PageAnchor, PageCell, PageChrome, PageDim, PageDimPair, PageDocument,
    PageGrid,
};
use gazer_core::LIVE_COLOR;

pub fn color_page(key: &str, hex: &str) -> PageDocument {
    let draft = crate::theme::parse_css_color(hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
    let alpha = draft.a;
    let hex_shown = format!("#{:02X}{:02X}{:02X}", draft.r, draft.g, draft.b);
    let opacity = ((f32::from(alpha) * 100.0) / 255.0).round() as i32;
    let mut doc = PageDocument {
        id: LIVE_COLOR.to_string(),
        name: format!("Color {key}"),
        show_layers: vec![1],
        ..PageDocument::default()
    };
    let mut grid = PageGrid {
        id: "board".to_string(),
        rows: 2,
        columns: 2,
        desktop_mode: true,
        anchor: PageAnchor::Center,
        size: PageDimPair {
            x: PageDim::pixels(1080.0),
            y: PageDim::pixels(1080.0),
        },
        column_tracks: vec![star(1.0), star(2.0)],
        gap_px: 12,
        margin_px: 12,
        style: PageChrome {
            background: "bgMain".to_string(),
            ..PageChrome::default()
        },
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

    let mut eyedrop = command_cell("eyedrop", "", "settings.color.eyedropper", 1, 0);
    eyedrop.leaf.icon = "colorize".to_string();
    eyedrop.col_span = 5;
    left.cells.push(eyedrop);
    let mut click_at = command_cell("click_gaze", "", "settings.color.pickAtGaze", 1, 5);
    click_at.leaf.icon = "adsClick".to_string();
    click_at.col_span = 5;
    left.cells.push(click_at);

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

    let mut actions = nested("actions", 1, 0, 1, 3, 6);
    actions.cells.push(command_cell(
        "color_none",
        "None",
        "settings.color.none",
        0,
        0,
    ));
    actions
        .cells
        .push(command_cell("save", "Save", "settings.color.save", 0, 1));
    actions.cells.push(command_cell(
        "cancel",
        "Cancel",
        "settings.color.cancel",
        0,
        2,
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
