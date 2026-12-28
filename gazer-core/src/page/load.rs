//! Read Page XML into a [`PageDocument`]. Unknown child elements fail.
//! Unknown attributes are ignored, matching `PageLoader`.

use std::fs;
use std::path::Path;

use super::action::{is_action_element, parse_action_element, take_action_attributes};
use super::dim::{
    parse_anchor, parse_int_list, parse_one_track, parse_pair, parse_track_list, strict_bool,
};
use super::edit::assign_missing_ids;
use super::types::{
    default_layers, insert_named, is_control_element, is_flow_element, parse_layer_list,
    role_for_control, ActionType, PageAction, PageCell, PageChrome, PageDim, PageDimPair,
    PageDocument, PageDwell, PageFlow, PageGrid, PageLeaf, PagePhase, PageTrackSize, PageZone,
    ProgressStyle,
};

pub fn load_page_xml(xml: &str) -> Result<PageDocument, String> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let document = roxmltree::Document::parse(xml).map_err(|error| error.to_string())?;
    let mut root = None;
    for child in document.root().children() {
        if child.is_element() {
            root = Some(child);
            break;
        }
    }
    let Some(root) = root else {
        return Err("No <Page> root".to_string());
    };
    if root.tag_name().name() != "Page" {
        return Err(at(xml, root, "Root element must be <Page>"));
    }
    let mut page = read_page(xml, root)?;
    assign_missing_ids(&mut page);
    Ok(page)
}

pub fn load_page_file(path: &Path) -> Result<PageDocument, String> {
    let bytes = fs::read(path).map_err(|_| format!("Cannot open {}", path.display()))?;
    let xml = String::from_utf8(bytes)
        .map_err(|_| format!("Page XML is not UTF-8: {}", path.display()))?;
    load_page_xml(&xml)
}

fn line_of(xml: &str, byte: usize) -> usize {
    let end = byte.min(xml.len());
    xml[..end].bytes().filter(|byte| *byte == b'\n').count() + 1
}

fn at(xml: &str, node: roxmltree::Node, message: impl AsRef<str>) -> String {
    format!(
        "{} (line {})",
        message.as_ref(),
        line_of(xml, node.range().start)
    )
}

fn attr<'a>(node: roxmltree::Node<'a, 'a>, name: &str) -> &'a str {
    node.attribute(name).unwrap_or("")
}

fn attributes(node: roxmltree::Node) -> Vec<(String, String)> {
    node.attributes()
        .map(|attribute| (attribute.name().to_string(), attribute.value().to_string()))
        .collect()
}

fn element_text(node: roxmltree::Node) -> String {
    // `Node::text` on an element repeats its first text child. Count text
    // nodes only, so a CDATA script is not stored twice.
    let mut text = String::new();
    for descendant in node.descendants() {
        if descendant.is_text() {
            if let Some(piece) = descendant.text() {
                text.push_str(piece);
            }
        }
    }
    text
}

fn parse_bool(value: &str, default: bool, name: &str) -> Result<bool, String> {
    let text = value.trim();
    if text.is_empty() {
        return Ok(default);
    }
    strict_bool(text).ok_or_else(|| format!("Expected true/false for {name}, got '{text}'"))
}

fn parse_int(value: &str, default: i32, name: &str) -> Result<i32, String> {
    let text = value.trim();
    if text.is_empty() {
        return Ok(default);
    }
    super::dim::qt_to_i32(text).ok_or_else(|| format!("Invalid {name} '{text}'"))
}

fn take_color(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        String::new()
    } else {
        text.to_string()
    }
}

fn apply_chrome(node: roxmltree::Node, style: &mut PageChrome) {
    if node.has_attribute("background") {
        style.background = take_color(attr(node, "background"));
    }
    if node.has_attribute("foreground") {
        style.foreground = take_color(attr(node, "foreground"));
    }
    if node.has_attribute("border") {
        style.border = take_color(attr(node, "border"));
    }
    if node.has_attribute("thickness") {
        let box_ = super::types::PageBox::from_token(attr(node, "thickness"));
        if box_.is_set() {
            style.thickness = Some(box_);
        }
    }
    if node.has_attribute("radius") {
        let box_ = super::types::PageBox::from_token(attr(node, "radius"));
        if box_.is_set() {
            style.radius = Some(box_);
        }
    }
    if node.has_attribute("blur") {
        let text = attr(node, "blur").trim();
        if let Some(blur) = super::dim::qt_to_f64(text) {
            style.blur = Some(blur);
        }
    }
    if node.has_attribute("progressStyle") {
        let text = attr(node, "progressStyle").trim();
        if !text.is_empty() {
            style.progress_style = Some(ProgressStyle::from_csv(text));
        }
    }
    if node.has_attribute("progressColor") {
        style.progress_color = take_color(attr(node, "progressColor"));
    }
}

fn apply_dwell(node: roxmltree::Node, dwell: &mut PageDwell) -> Result<(), String> {
    if node.has_attribute("scanGrace") {
        let value = attr(node, "scanGrace");
        if !value.trim().is_empty() {
            dwell.scan_grace = Some(parse_int(value, 0, "scanGrace")?);
        }
    }
    if node.has_attribute("dwellGrace") {
        let value = attr(node, "dwellGrace");
        if !value.trim().is_empty() {
            dwell.dwell_grace = Some(parse_int(value, 0, "dwellGrace")?);
        }
    }
    if node.has_attribute("activation") {
        let text = attr(node, "activation").trim();
        if !text.is_empty() {
            dwell.activation = Some(parse_int_list(text)?);
        }
    }
    Ok(())
}

fn apply_common(node: roxmltree::Node, leaf: &mut PageLeaf) -> Result<(), String> {
    if node.has_attribute("label") {
        leaf.label = attr(node, "label").to_string();
    }
    if node.has_attribute("icon") {
        leaf.icon = attr(node, "icon").to_string();
    }
    if node.has_attribute("caption") {
        leaf.caption = attr(node, "caption").to_string();
    }
    if node.has_attribute("settingKey") {
        leaf.setting_key = attr(node, "settingKey").to_string();
    }
    if node.has_attribute("bind") {
        leaf.active_state = attr(node, "bind").to_string();
    } else if node.has_attribute("activeState") {
        leaf.active_state = attr(node, "activeState").to_string();
    }
    if node.has_attribute("visibleWhen") {
        leaf.visible_when = attr(node, "visibleWhen").to_string();
    }
    if node.has_attribute("suspendExempt") {
        leaf.suspend_exempt = parse_bool(attr(node, "suspendExempt"), false, "suspendExempt")?;
    } else if node.has_attribute("dwellExempt") {
        leaf.suspend_exempt = parse_bool(attr(node, "dwellExempt"), false, "dwellExempt")?;
    }
    if node.has_attribute("actionLoop") {
        leaf.action_loop = parse_bool(attr(node, "actionLoop"), false, "actionLoop")?;
    }
    Ok(())
}

fn parse_layers(node: roxmltree::Node, name: &str, omitted: &[i32]) -> Result<Vec<i32>, String> {
    if !node.has_attribute(name) {
        return Ok(omitted.to_vec());
    }
    let raw = attr(node, name).trim();
    if raw.is_empty() {
        return Ok(default_layers());
    }
    match parse_layer_list(raw) {
        Some(layers) if !layers.is_empty() => Ok(layers),
        _ => Err(format!("Invalid {name} '{raw}'")),
    }
}

fn is_dwell_suspend(command: &str) -> bool {
    matches!(
        command,
        "toggleDwellSuspend" | "suspendDwell" | "resumeDwell"
    )
}

fn suspends(actions: &[PageAction]) -> bool {
    actions
        .iter()
        .any(|action| action.ty == ActionType::Command && is_dwell_suspend(&action.command))
}

fn mark_suspend_exempt(leaf: &mut PageLeaf) {
    if leaf.suspend_exempt {
        return;
    }
    let exempt =
        suspends(&leaf.actions) || leaf.phases.iter().any(|phase| suspends(&phase.actions));
    if exempt {
        leaf.suspend_exempt = true;
    }
}

fn finish_leaf(xml: &str, node: roxmltree::Node, leaf: &mut PageLeaf) -> Result<(), String> {
    take_action_attributes(&attributes(node), &mut leaf.actions)
        .map_err(|error| at(xml, node, error))?;
    read_leaf_body(xml, node, &mut leaf.actions, &mut leaf.phases)?;
    finish_phases(xml, node, &leaf.actions, &leaf.phases)?;
    mark_suspend_exempt(leaf);
    Ok(())
}

struct FlowHint {
    row_given: bool,
    col_given: bool,
    has_width: bool,
    has_height: bool,
    width: PageTrackSize,
    height: PageTrackSize,
}

fn read_leaf_body(
    xml: &str,
    node: roxmltree::Node,
    actions: &mut Vec<PageAction>,
    phases: &mut Vec<PagePhase>,
) -> Result<(), String> {
    let parent = node.tag_name().name();
    for child in node.children() {
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if name == "Phase" {
            phases.push(read_phase(xml, child)?);
        } else if is_action_element(name) {
            let action = parse_action_element(name, &attributes(child), &element_text(child))
                .map_err(|error| at(xml, child, error))?;
            actions.push(action);
        } else {
            return Err(at(xml, child, format!("Unexpected <{name}> in <{parent}>")));
        }
    }
    Ok(())
}

fn read_phase(xml: &str, node: roxmltree::Node) -> Result<PagePhase, String> {
    let mut phase = PagePhase::default();
    take_action_attributes(&attributes(node), &mut phase.actions)
        .map_err(|error| at(xml, node, error))?;
    for child in node.children() {
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if is_action_element(name) {
            let action = parse_action_element(name, &attributes(child), &element_text(child))
                .map_err(|error| at(xml, child, error))?;
            phase.actions.push(action);
        } else {
            return Err(at(xml, child, format!("Unexpected <{name}> in <Phase>")));
        }
    }
    Ok(phase)
}

fn finish_phases(
    xml: &str,
    node: roxmltree::Node,
    actions: &[PageAction],
    phases: &[PagePhase],
) -> Result<(), String> {
    if phases.is_empty() {
        return Ok(());
    }
    if !actions.is_empty() {
        return Err(at(xml, node, "<Phase> children replace cell/zone actions"));
    }
    if phases.iter().any(|phase| phase.actions.is_empty()) {
        return Err(at(xml, node, "Empty <Phase>"));
    }
    Ok(())
}

fn read_cell(xml: &str, node: roxmltree::Node) -> Result<(PageCell, FlowHint), String> {
    let mut cell = PageCell::default();
    let element = node.tag_name().name();
    cell.leaf.id = attr(node, "id").trim().to_string();
    cell.leaf.authored_id = !cell.leaf.id.is_empty();
    let hint_row = node.has_attribute("row");
    let hint_col = node.has_attribute("col");
    let col_span_given = node.has_attribute("colSpan");
    cell.row = parse_int(attr(node, "row"), 0, "row").map_err(|error| at(xml, node, error))?;
    cell.col = parse_int(attr(node, "col"), 0, "col").map_err(|error| at(xml, node, error))?;
    cell.row_span =
        parse_int(attr(node, "rowSpan"), 1, "rowSpan").map_err(|error| at(xml, node, error))?;
    cell.col_span =
        parse_int(attr(node, "colSpan"), 1, "colSpan").map_err(|error| at(xml, node, error))?;
    if !col_span_given && node.has_attribute("span") {
        cell.col_span =
            parse_int(attr(node, "span"), 1, "span").map_err(|error| at(xml, node, error))?;
    }
    let mut hint = FlowHint {
        row_given: hint_row,
        col_given: hint_col,
        has_width: false,
        has_height: false,
        width: PageTrackSize::default(),
        height: PageTrackSize::default(),
    };
    if node.has_attribute("width") {
        hint.width = parse_one_track(attr(node, "width")).map_err(|error| at(xml, node, error))?;
        hint.has_width = true;
    }
    if node.has_attribute("height") {
        hint.height =
            parse_one_track(attr(node, "height")).map_err(|error| at(xml, node, error))?;
        hint.has_height = true;
    }
    cell.leaf.style_id = attr(node, "style").to_string();
    cell.leaf.dwell_id = attr(node, "dwell").to_string();
    cell.leaf.role = attr(node, "role").to_string();
    if cell.leaf.role.is_empty() {
        cell.leaf.role = role_for_control(element);
    }
    cell.leaf.text_style = attr(node, "textStyle").to_string();
    apply_chrome(node, &mut cell.leaf.style);
    apply_dwell(node, &mut cell.leaf.dwell)?;
    apply_common(node, &mut cell.leaf).map_err(|error| at(xml, node, error))?;
    finish_leaf(xml, node, &mut cell.leaf)?;
    Ok((cell, hint))
}

fn apply_placement(
    node: roxmltree::Node,
    desktop: &mut bool,
    anchor: &mut super::types::PageAnchor,
    offset: &mut PageDimPair,
    size: &mut PageDimPair,
) -> Result<(), String> {
    *desktop = parse_bool(attr(node, "desktopMode"), false, "desktopMode")?;
    if node.has_attribute("anchor") {
        *anchor = parse_anchor(attr(node, "anchor"))
            .map_err(|()| format!("Unknown anchor '{}'", attr(node, "anchor")))?;
    }
    if node.has_attribute("offset") {
        *offset = parse_pair(attr(node, "offset"))?;
    }
    if node.has_attribute("size") {
        *size = parse_pair(attr(node, "size"))?;
    }
    Ok(())
}

fn put_track(tracks: &mut Vec<PageTrackSize>, index: i32, size: PageTrackSize) {
    if index < 0 {
        return;
    }
    let index = index as usize;
    if tracks.len() <= index {
        tracks.resize(index + 1, PageTrackSize::star(1.0));
    }
    tracks[index] = size;
}

fn read_grid(
    xml: &str,
    node: roxmltree::Node,
    nested: bool,
    parent_layers: &[i32],
) -> Result<(PageGrid, FlowHint), String> {
    let end_name = node.tag_name().name();
    let mut grid = PageGrid::default();
    grid.flow = PageFlow::from_element(end_name);
    grid.nested = nested || end_name == "SubGrid";
    grid.id = attr(node, "id").trim().to_string();
    grid.authored_id = !grid.id.is_empty();
    let rows_given = node.has_attribute("rows");
    let columns_given = node.has_attribute("columns");
    let take_int = |name: &str, fallback: i32| -> Result<i32, String> {
        parse_int(attr(node, name), fallback, name).map_err(|error| at(xml, node, error))
    };
    grid.rows = take_int("rows", 1)?;
    grid.columns = take_int("columns", 1)?;
    grid.row = take_int("row", 0)?;
    grid.col = take_int("col", 0)?;
    grid.row_span = take_int("rowSpan", 1)?;
    grid.col_span = take_int("colSpan", 1)?;
    grid.gap_px = take_int("gap", 0)?;
    grid.margin_px = take_int("margin", 0)?;
    if !node.has_attribute("colSpan") && node.has_attribute("span") {
        grid.col_span = take_int("span", 1)?;
    }
    if node.has_attribute("padding") {
        grid.margin_px = take_int("padding", 0)?;
    }
    if grid.rows < 1 {
        grid.rows = 1;
    }
    if grid.columns < 1 {
        grid.columns = 1;
    }
    if node.has_attribute("rowHeights") {
        grid.row_tracks =
            parse_track_list(attr(node, "rowHeights")).map_err(|error| at(xml, node, error))?;
    }
    if node.has_attribute("columnWidths") {
        grid.column_tracks =
            parse_track_list(attr(node, "columnWidths")).map_err(|error| at(xml, node, error))?;
    }
    let take_bool = |name: &str| -> Result<bool, String> {
        parse_bool(attr(node, name), false, name).map_err(|error| at(xml, node, error))
    };
    grid.drawer_motion = take_bool("drawerMotion")?;
    grid.auto_close = take_bool("autoClose")?;
    grid.scroll = take_bool("scroll")?;
    let top_layers = default_layers();
    let omitted = if grid.nested {
        parent_layers
    } else {
        top_layers.as_slice()
    };
    grid.layers = parse_layers(node, "layers", omitted).map_err(|error| at(xml, node, error))?;
    grid.shell = take_bool("shell")?;
    let mut place = FlowHint {
        row_given: node.has_attribute("row"),
        col_given: node.has_attribute("col"),
        has_width: false,
        has_height: false,
        width: PageTrackSize::default(),
        height: PageTrackSize::default(),
    };
    if node.has_attribute("width") {
        place.width = parse_one_track(attr(node, "width")).map_err(|error| at(xml, node, error))?;
        place.has_width = true;
    }
    if node.has_attribute("height") {
        place.height =
            parse_one_track(attr(node, "height")).map_err(|error| at(xml, node, error))?;
        place.has_height = true;
    }
    grid.style_id = attr(node, "style").to_string();
    grid.dwell_id = attr(node, "dwell").to_string();
    grid.src = attr(node, "src").trim().to_string();
    grid.src_grid = attr(node, "grid").trim().to_string();
    apply_chrome(node, &mut grid.style);
    apply_dwell(node, &mut grid.dwell)?;
    apply_placement(
        node,
        &mut grid.desktop_mode,
        &mut grid.anchor,
        &mut grid.offset,
        &mut grid.size,
    )?;
    if !grid.nested && !grid.size.is_set() {
        grid.size.x = PageDim::pixels(600.0);
        grid.size.y = PageDim::pixels(400.0);
    }
    if !grid.nested && !grid.offset.is_set() {
        grid.offset.x = PageDim::pixels(0.0);
        grid.offset.y = PageDim::pixels(0.0);
    }

    let flow_place = matches!(grid.flow, PageFlow::Row | PageFlow::Column | PageFlow::Card);
    let mut cursor = FlowCursor { col: 0, row: 0 };
    for child in node.children() {
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if (is_control_element(name) || is_flow_element(name)) && !grid.src.is_empty() {
            return Err(at(xml, child, "src grid cannot have children"));
        }
        if is_control_element(name) {
            let (mut cell, hint) = read_cell(xml, child)?;
            place_child(
                &mut grid,
                flow_place,
                &mut cursor,
                &mut cell.row,
                &mut cell.col,
                cell.row_span,
                cell.col_span,
                &hint,
            );
            grid.cells.push(cell);
        } else if is_flow_element(name) {
            let (mut sub, hint) = read_grid(xml, child, true, &grid.layers)?;
            place_child(
                &mut grid,
                flow_place,
                &mut cursor,
                &mut sub.row,
                &mut sub.col,
                sub.row_span,
                sub.col_span,
                &hint,
            );
            grid.sub_grids.push(sub);
        } else {
            return Err(at(
                xml,
                child,
                format!("Unexpected <{name}> in <{end_name}>"),
            ));
        }
    }
    if grid.flow != PageFlow::Mesh && (!rows_given || !columns_given) {
        let mut rows = grid.row_tracks.len() as i32;
        let mut columns = grid.column_tracks.len() as i32;
        for cell in &grid.cells {
            rows = rows.max(cell.row + cell.row_span.max(1));
            columns = columns.max(cell.col + cell.col_span.max(1));
        }
        for sub in &grid.sub_grids {
            rows = rows.max(sub.row + sub.row_span.max(1));
            columns = columns.max(sub.col + sub.col_span.max(1));
        }
        if !rows_given && rows > 0 {
            grid.rows = rows;
        }
        if !columns_given && columns > 0 {
            grid.columns = columns;
        }
    }
    Ok((grid, place))
}

struct FlowCursor {
    col: i32,
    row: i32,
}

#[allow(clippy::too_many_arguments)]
fn place_child(
    grid: &mut PageGrid,
    flow_place: bool,
    cursor: &mut FlowCursor,
    row: &mut i32,
    col: &mut i32,
    row_span: i32,
    col_span: i32,
    hint: &FlowHint,
) {
    if flow_place && !hint.row_given && !hint.col_given {
        if grid.flow == PageFlow::Row {
            *row = 0;
            *col = cursor.col;
            cursor.col += col_span.max(1);
        } else {
            *col = 0;
            *row = cursor.row;
            cursor.row += row_span.max(1);
        }
    }
    if hint.has_width {
        put_track(&mut grid.column_tracks, *col, hint.width.clone());
    }
    if hint.has_height {
        put_track(&mut grid.row_tracks, *row, hint.height.clone());
    }
}

fn read_zone(xml: &str, node: roxmltree::Node) -> Result<PageZone, String> {
    let mut zone = PageZone::default();
    zone.leaf.id = attr(node, "id").trim().to_string();
    zone.leaf.authored_id = !zone.leaf.id.is_empty();
    zone.leaf.style_id = attr(node, "style").to_string();
    zone.leaf.dwell_id = attr(node, "dwell").to_string();
    apply_chrome(node, &mut zone.leaf.style);
    apply_dwell(node, &mut zone.leaf.dwell)?;
    apply_placement(
        node,
        &mut zone.desktop_mode,
        &mut zone.anchor,
        &mut zone.offset,
        &mut zone.size,
    )?;
    if node.has_attribute("dwellOffset") {
        zone.dwell_offset = parse_pair(attr(node, "dwellOffset"))?;
    }
    if node.has_attribute("dwellSize") {
        zone.dwell_size = parse_pair(attr(node, "dwellSize"))?;
    }
    apply_common(node, &mut zone.leaf).map_err(|error| at(xml, node, error))?;
    zone.layers =
        parse_layers(node, "layers", &default_layers()).map_err(|error| at(xml, node, error))?;
    zone.shell =
        parse_bool(attr(node, "shell"), false, "shell").map_err(|error| at(xml, node, error))?;
    if !zone.size.is_set() {
        zone.size.x = PageDim::pixels(200.0);
        zone.size.y = PageDim::pixels(200.0);
    }
    if !zone.offset.is_set() {
        zone.offset.x = PageDim::pixels(0.0);
        zone.offset.y = PageDim::pixels(0.0);
    }
    if !zone.dwell_offset.is_set() {
        zone.dwell_offset.x = PageDim::pixels(0.0);
        zone.dwell_offset.y = PageDim::pixels(0.0);
    }
    if !zone.dwell_size.is_set() {
        zone.dwell_size = zone.size.clone();
    }
    finish_leaf(xml, node, &mut zone.leaf)?;
    Ok(zone)
}

fn read_page(xml: &str, node: roxmltree::Node) -> Result<PageDocument, String> {
    let mut page = PageDocument {
        id: attr(node, "id").trim().to_string(),
        name: attr(node, "name").to_string(),
        ..PageDocument::default()
    };
    if page.name.is_empty() {
        page.name.clone_from(&page.id);
    }
    page.master =
        parse_bool(attr(node, "master"), false, "master").map_err(|error| at(xml, node, error))?;
    page.auto_close = parse_bool(attr(node, "autoClose"), false, "autoClose")
        .map_err(|error| at(xml, node, error))?;
    if node.has_attribute("showLayers") {
        page.show_layers = parse_layers(node, "showLayers", &default_layers())
            .map_err(|error| at(xml, node, error))?;
    }
    apply_chrome(node, &mut page.style);
    apply_dwell(node, &mut page.dwell)?;
    if page.id.is_empty() {
        return Err(at(xml, node, "Page requires id"));
    }
    for child in node.children() {
        if !child.is_element() {
            continue;
        }
        let name = child.tag_name().name();
        if name == "Style" {
            let mut style = PageChrome::default();
            apply_chrome(child, &mut style);
            let id = attr(child, "id").trim();
            if id.is_empty() {
                page.style = page.style.with_overrides(&style);
            } else {
                insert_named(&mut page.styles, id.to_string(), style);
            }
        } else if name == "Dwell" {
            let mut dwell = PageDwell::default();
            apply_dwell(child, &mut dwell)?;
            let id = attr(child, "id").trim();
            if id.is_empty() {
                page.dwell = page.dwell.with_overrides(&dwell);
            } else {
                insert_named(&mut page.dwells, id.to_string(), dwell);
            }
        } else if is_flow_element(name) {
            let (grid, _) = read_grid(xml, child, false, &default_layers())?;
            page.grids.push(grid);
        } else if name == "Zone" {
            page.zones.push(read_zone(xml, child)?);
        } else {
            return Err(at(xml, child, format!("Unexpected <{name}> in <Page>")));
        }
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::write_page_xml;
    use crate::page::{ActionType, DimUnit, PageAnchor, PageFlow};

    fn load_layout(name: &str) -> PageDocument {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("resources")
            .join("layouts")
            .join(name);
        load_page_file(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    #[test]
    fn every_shipped_layout_loads() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("resources")
            .join("layouts");
        let mut files: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("xml"))
            .collect();
        files.sort();
        assert!(files.len() >= 20, "expected the shipped layouts");
        for path in files {
            let xml = fs::read_to_string(&path).unwrap();
            load_page_xml(&xml).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        }
    }

    #[test]
    fn load_main_page() {
        let doc = load_layout("main.xml");
        assert_eq!(doc.id, "main");
        assert!(doc.master);
        assert_eq!(doc.name, "Dock");
        assert_eq!(doc.zones.len(), 4);
        assert_eq!(doc.grids.len(), 3);
        assert!(doc.find_zone("show").is_some());
        assert_eq!(doc.find_zone("hide").unwrap().layers, vec![2, 4]);
        assert_eq!(doc.find_zone("sleep").unwrap().layers, vec![1, 2, 4]);
        let rescue = doc.find_zone("rescue").unwrap();
        assert_eq!(rescue.anchor, PageAnchor::BottomLeft);
        assert_eq!(rescue.leaf.actions[0].command, "rescue.reset");
        assert_eq!(rescue.leaf.dwell.activation.as_deref(), Some(&[600][..]));
        let drawer = doc.find_grid("drawer").unwrap();
        assert_eq!(drawer.layers, vec![2]);
        assert_eq!(drawer.cells.len(), 5);
        assert_eq!(drawer.columns, 5);
        assert!(drawer.shell);
        assert_eq!(doc.find_grid("more").unwrap().layers, vec![4]);
        assert_eq!(doc.find_grid("more").unwrap().cells.len(), 8);
        assert_eq!(doc.find_grid("quit").unwrap().layers, vec![3]);
        assert!(doc.find_grid("quit").unwrap().shell);
        assert_eq!(doc.show_layers, vec![1]);
        let open_more = doc.find_cell("open_more").unwrap();
        assert_eq!(open_more.leaf.actions[0].ty, ActionType::ShowLayers);
        assert_eq!(open_more.leaf.actions[0].layers, vec![4]);
        assert_eq!(
            doc.find_cell("more_back").unwrap().leaf.actions[0].layers,
            vec![2]
        );
        assert_eq!(
            doc.find_cell("open_right").unwrap().leaf.actions[0].target_id,
            "uw_qwerty"
        );
        assert_eq!(
            doc.find_cell("open_pad").unwrap().leaf.actions[0].target_id,
            "uw_qwerty_pad"
        );
        assert_eq!(
            doc.find_cell("open_gamepad").unwrap().leaf.actions[0].target_id,
            "example_gamepad"
        );
        assert_eq!(
            doc.find_cell("open_compose").unwrap().leaf.actions[0].command,
            "compose.open"
        );
        assert_eq!(doc.zones[0].leaf.actions[1].ty, ActionType::ShowLayers);
        assert_eq!(doc.zones[0].leaf.actions[1].layers, vec![2]);
        assert!(doc.zones[0].leaf.suspend_exempt);
        assert!(doc.zones[1].leaf.suspend_exempt);
        assert!(doc.zones[2].leaf.suspend_exempt);
        assert!(doc.zones[0].shell);
        let pause = drawer
            .cells
            .iter()
            .find(|cell| cell.leaf.id == "dwell_suspend")
            .unwrap();
        assert!(pause.leaf.suspend_exempt);
        assert_eq!(pause.leaf.actions[0].command, "toggleDwellSuspend");
        assert!(!doc.find_grid("quit").unwrap().cells[0]
            .leaf
            .is_interactive());
    }

    #[test]
    fn main_writer_round_trip_keeps_the_dock() {
        let src = load_layout("main.xml");
        let xml = write_page_xml(&src);
        assert!(!xml.contains("chrome="));
        let dst = load_page_xml(&xml).unwrap();
        assert_eq!(dst.id, src.id);
        assert_eq!(dst.master, src.master);
        assert_eq!(dst.grids.len(), src.grids.len());
        assert_eq!(dst.zones.len(), src.zones.len());
        assert!(dst.find_zone("show").is_some());
        assert_eq!(dst.find_grid("drawer").unwrap().layers, vec![2]);
        assert_eq!(dst.find_grid("quit").unwrap().layers, vec![3]);
        assert_eq!(
            dst.find_cell("open_pad").unwrap().leaf.actions[0].target_id,
            "uw_qwerty_pad"
        );
    }

    #[test]
    fn find_mut_updates_cell_zone_and_grid() {
        let mut doc = load_layout("main.xml");
        doc.find_cell_mut("open_pad").unwrap().leaf.label = "Pad".to_string();
        assert_eq!(doc.find_cell("open_pad").unwrap().leaf.label, "Pad");
        doc.find_zone_mut("show").unwrap().leaf.label = "Shown".to_string();
        assert_eq!(doc.find_zone("show").unwrap().leaf.label, "Shown");
        doc.find_grid_mut("drawer").unwrap().gap_px = 12;
        assert_eq!(doc.find_grid("drawer").unwrap().gap_px, 12);
        doc.find_leaf_mut("open_pad").unwrap().caption = "Go".to_string();
        assert_eq!(doc.find_leaf("open_pad").unwrap().caption, "Go");
        assert!(doc.find_grid_mut("").is_none());
        assert!(doc.find_cell_mut("missing").is_none());
    }

    #[test]
    fn flow_boxes_place_children_and_round_trip() {
        let xml = r#"
<Page id="p">
  <Row id="keys" columns="3" gap="4">
    <Button label="q" send="q"/>
    <Button label="w" send="w"/>
    <Button label="e" send="e"/>
  </Row>
  <Column id="stack" rows="2" padding="8">
    <Label label="Title" textStyle="title"/>
    <Button bind="dwellSuspend" command="toggleDwellSuspend"/>
  </Column>
</Page>
"#;
        let doc = load_page_xml(xml).unwrap();
        assert_eq!(doc.grids[0].flow, PageFlow::Row);
        assert_eq!(doc.grids[0].cells[2].col, 2);
        assert!(doc.grids[0].cells[0].leaf.role.is_empty());
        assert!(!doc.grids[0].cells[0].leaf.authored_id);
        assert_eq!(doc.grids[1].flow, PageFlow::Column);
        assert_eq!(doc.grids[1].margin_px, 8);
        assert_eq!(doc.grids[1].cells[0].leaf.role, "label");
        assert_eq!(doc.grids[1].cells[0].row, 0);
        assert_eq!(doc.grids[1].cells[1].row, 1);
        assert_eq!(doc.grids[1].cells[1].leaf.active_state, "dwellSuspend");
        assert!(doc.grids[1].cells[1].leaf.suspend_exempt);
        let written = write_page_xml(&doc);
        assert!(written.contains("<Row"));
        assert!(written.contains("<Button"));
        assert!(written.contains("<Label"));
        assert!(written.contains("padding=\"8\""));
        assert!(written.contains("bind=\"dwellSuspend\""));
        assert!(!written.contains("id=\"q\""));
        let again = load_page_xml(&written).unwrap();
        assert_eq!(again.grids[0].cells[2].col, 2);
        assert_eq!(again.grids[1].cells[1].row, 1);
    }

    #[test]
    fn span_is_the_column_span() {
        let xml = r#"
<Page id="p">
  <Grid id="board" rows="4" columns="6">
    <Row id="title" span="6" columns="2">
      <Label label="Title"/>
      <Button label="Close"/>
    </Row>
    <Card id="body" row="1" span="5" rows="2">
      <Label label="A"/>
    </Card>
  </Grid>
</Page>
"#;
        let doc = load_page_xml(xml).unwrap();
        assert_eq!(doc.find_grid("title").unwrap().col_span, 6);
        assert_eq!(doc.find_grid("title").unwrap().row, 0);
        assert_eq!(doc.find_grid("body").unwrap().col_span, 5);
        assert_eq!(doc.find_grid("body").unwrap().row, 1);
        let defaults = load_layout("main_settings_defaults.xml");
        assert_eq!(defaults.find_grid("titlebar").unwrap().col_span, 6);
        assert_eq!(defaults.find_grid("scroller").unwrap().col_span, 5);
    }

    #[test]
    fn track_sizes_round_trip() {
        let xml = r#"
<Page id="p">
  <Grid id="g" rows="3" columns="3"
        rowHeights="80px,*,120" columnWidths="200,2*,*">
    <Cell id="c" label="X"/>
  </Grid>
</Page>
"#;
        let doc = load_page_xml(xml).unwrap();
        assert_eq!(doc.grids[0].row_tracks.len(), 3);
        assert_eq!(doc.grids[0].row_tracks[0].dim.unit, DimUnit::Pixels);
        assert_eq!(doc.grids[0].row_tracks[0].dim.value, 80.0);
        assert_eq!(
            doc.grids[0].row_tracks[1].kind,
            crate::page::TrackKind::Star
        );
        assert_eq!(doc.grids[0].column_tracks[1].star, 2.0);
        let written = write_page_xml(&doc);
        let again = load_page_xml(&written).unwrap();
        assert_eq!(
            super::super::dim::track_list_token(&again.grids[0].row_tracks),
            "80,*,120"
        );
        assert_eq!(
            super::super::dim::track_list_token(&again.grids[0].column_tracks),
            "200,2*,*"
        );
        assert!(written.contains("rowHeights="));
        assert!(written.contains("columnWidths="));
        assert!(!written.contains("columnWeights"));
    }

    #[test]
    fn ahk_source_round_trips() {
        let doc = load_layout("qwerty_main.xml");
        let source = first_ahk(&doc.grids).expect("qwerty AHK");
        assert!(source.contains("WinMove"));
        let again = load_page_xml(&write_page_xml(&doc)).unwrap();
        assert_eq!(first_ahk(&again.grids).as_deref(), Some(source.as_str()));
    }

    fn first_ahk(grids: &[PageGrid]) -> Option<String> {
        for grid in grids {
            for cell in &grid.cells {
                if let Some(action) = cell
                    .leaf
                    .actions
                    .iter()
                    .find(|action| action.ty == ActionType::Ahk)
                {
                    return Some(action.ahk_source.clone());
                }
            }
            if let Some(source) = first_ahk(&grid.sub_grids) {
                return Some(source);
            }
        }
        None
    }

    #[test]
    fn rejected_documents() {
        let missing = load_page_xml("<Page name=\"x\"/>").unwrap_err();
        assert!(missing.contains("Page requires id"));
        let root = load_page_xml("<Grid id=\"p\"/>").unwrap_err();
        assert!(root.contains("Root element must be <Page>"));
        let unexpected = load_page_xml("<Page id=\"p\"><Nope/></Page>").unwrap_err();
        assert!(unexpected.contains("Unexpected <Nope> in <Page>"));
        let child =
            load_page_xml("<Page id=\"p\"><Grid src=\"other\"><Button label=\"a\"/></Grid></Page>")
                .unwrap_err();
        assert!(child.contains("src grid cannot have children"));
        let phase = load_page_xml("<Page id=\"p\"><Grid><Button><Phase/></Button></Grid></Page>")
            .unwrap_err();
        assert!(phase.contains("Empty <Phase>"));
        let both = load_page_xml(
            "<Page id=\"p\"><Grid><Button command=\"x\"><Phase><Command value=\"y\"/></Phase></Button></Grid></Page>",
        )
        .unwrap_err();
        assert!(both.contains("<Phase> children replace cell/zone actions"));
        let flag = load_page_xml("<Page id=\"p\" master=\"maybe\"/>").unwrap_err();
        assert!(flag.contains("Expected true/false for master"));
    }
}
