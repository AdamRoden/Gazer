//! Write a page document. Defaults are omitted, the same way `PageWriter` does.
//! A byte-for-byte copy of a shipped file is not the goal; loading the result
//! back yields the same document.

use super::action::{attribute_name, can_inline, element_name, value_text};
use super::dim::{anchor_name, pair_token, track_list_token};
use super::types::{
    control_element_for_role, is_default_layers, layer_csv, role_for_control, ActionType,
    PageAction, PageAnchor, PageChrome, PageDimPair, PageDocument, PageDwell, PageFlow, PageGrid,
    PageLeaf, PageZone,
};

pub fn write_page_xml(doc: &PageDocument) -> String {
    let mut xml = Xml::new();
    let mut attrs = Vec::new();
    push_attr(&mut attrs, "id", &doc.id);
    push_attr(&mut attrs, "name", &doc.name);
    push_bool(&mut attrs, "master", doc.master, false);
    push_bool(&mut attrs, "autoClose", doc.auto_close, false);
    push_layers(&mut attrs, "showLayers", &doc.show_layers);
    push_chrome(&mut attrs, &doc.style, true);
    push_dwell(&mut attrs, &doc.dwell);
    xml.open("Page", &attrs, false);
    for (id, style) in &doc.styles {
        let mut style_attrs = vec![("id".to_string(), id.clone())];
        push_chrome(&mut style_attrs, style, true);
        xml.open("Style", &style_attrs, true);
    }
    for (id, dwell) in &doc.dwells {
        let mut dwell_attrs = vec![("id".to_string(), id.clone())];
        push_dwell(&mut dwell_attrs, dwell);
        xml.open("Dwell", &dwell_attrs, true);
    }
    for zone in &doc.zones {
        write_zone(&mut xml, zone);
    }
    for grid in &doc.grids {
        write_grid(&mut xml, grid, false, None);
    }
    xml.close();
    xml.buf
}

fn write_zone(xml: &mut Xml, zone: &PageZone) {
    let mut attrs = Vec::new();
    push_leaf(&mut attrs, &zone.leaf);
    push_bool(&mut attrs, "shell", zone.shell, false);
    push_layers(&mut attrs, "layers", &zone.layers);
    push_placement(
        &mut attrs,
        zone.desktop_mode,
        zone.anchor,
        &zone.offset,
        &zone.size,
    );
    push_attr(&mut attrs, "dwellOffset", &pair_token(&zone.dwell_offset));
    push_attr(&mut attrs, "dwellSize", &pair_token(&zone.dwell_size));
    let inlined = zone.leaf.phases.is_empty() && push_inline(&mut attrs, &zone.leaf.actions);
    xml.open("Zone", &attrs, false);
    write_leaf_body(xml, &zone.leaf, inlined);
    xml.close();
}

fn write_grid(xml: &mut Xml, grid: &PageGrid, omit_index: bool, parent_layers: Option<&[i32]>) {
    let mut attrs = Vec::new();
    if grid.authored_id {
        push_attr(&mut attrs, "id", &grid.id);
    }
    push_int(&mut attrs, "rows", grid.rows, 1);
    push_int(&mut attrs, "columns", grid.columns, 1);
    if grid.nested {
        push_child_index(
            &mut attrs,
            grid.row,
            grid.col,
            grid.row_span,
            grid.col_span,
            omit_index,
        );
    } else {
        push_placement(
            &mut attrs,
            grid.desktop_mode,
            grid.anchor,
            &grid.offset,
            &grid.size,
        );
    }
    push_int(&mut attrs, "gap", grid.gap_px, 0);
    push_int(&mut attrs, "padding", grid.margin_px, 0);
    if !omit_equal_stars(&grid.row_tracks, grid.rows) {
        attrs.push(("rowHeights".to_string(), track_list_token(&grid.row_tracks)));
    }
    if !omit_equal_stars(&grid.column_tracks, grid.columns) {
        attrs.push((
            "columnWidths".to_string(),
            track_list_token(&grid.column_tracks),
        ));
    }
    push_bool(&mut attrs, "drawerMotion", grid.drawer_motion, false);
    push_bool(&mut attrs, "autoClose", grid.auto_close, false);
    push_bool(&mut attrs, "scroll", grid.scroll, false);
    if let Some(parent) = parent_layers {
        if parent != grid.layers.as_slice() {
            attrs.push(("layers".to_string(), layer_csv(&grid.layers)));
        }
    } else {
        push_layers(&mut attrs, "layers", &grid.layers);
    }
    push_bool(&mut attrs, "shell", grid.shell, false);
    push_attr(&mut attrs, "style", &grid.style_id);
    push_attr(&mut attrs, "dwell", &grid.dwell_id);
    push_attr(&mut attrs, "src", &grid.src);
    push_attr(&mut attrs, "grid", &grid.src_grid);
    push_chrome(&mut attrs, &grid.style, false);
    push_dwell(&mut attrs, &grid.dwell);
    if !grid.src.is_empty() {
        xml.open(grid.flow.element_name(), &attrs, true);
        return;
    }
    let omit_children = flow_indexes_fit(grid);
    xml.open(grid.flow.element_name(), &attrs, false);
    for cell in &grid.cells {
        let mut cell_attrs = Vec::new();
        push_leaf(&mut cell_attrs, &cell.leaf);
        push_child_index(
            &mut cell_attrs,
            cell.row,
            cell.col,
            cell.row_span,
            cell.col_span,
            omit_children,
        );
        let inlined =
            cell.leaf.phases.is_empty() && push_inline(&mut cell_attrs, &cell.leaf.actions);
        let name = control_element_for_role(&cell.leaf.role);
        let self_close = cell.leaf.phases.is_empty() && (inlined || cell.leaf.actions.is_empty());
        if self_close {
            xml.open(name, &cell_attrs, true);
        } else {
            xml.open(name, &cell_attrs, false);
            write_leaf_body(xml, &cell.leaf, inlined);
            xml.close();
        }
    }
    for sub in &grid.sub_grids {
        write_grid(xml, sub, omit_children, Some(&grid.layers));
    }
    xml.close();
}

fn omit_equal_stars(tracks: &[super::types::PageTrackSize], count: i32) -> bool {
    if tracks.is_empty() {
        return true;
    }
    if tracks.len() != count as usize {
        return false;
    }
    tracks.iter().all(super::types::PageTrackSize::is_unit_star)
}

fn flow_indexes_fit(grid: &PageGrid) -> bool {
    if grid.flow == PageFlow::Mesh {
        return false;
    }
    let mut cursor = 0i32;
    let mut take = |row: i32, col: i32, row_span: i32, col_span: i32| {
        let span = if grid.flow == PageFlow::Row {
            col_span.max(1)
        } else {
            row_span.max(1)
        };
        let ok = if grid.flow == PageFlow::Row {
            row == 0 && row_span == 1 && col == cursor
        } else {
            col == 0 && col_span == 1 && row == cursor
        };
        cursor += span;
        ok
    };
    for cell in &grid.cells {
        if !take(cell.row, cell.col, cell.row_span, cell.col_span) {
            return false;
        }
    }
    for sub in &grid.sub_grids {
        if !take(sub.row, sub.col, sub.row_span, sub.col_span) {
            return false;
        }
    }
    true
}

fn push_child_index(
    attrs: &mut Vec<(String, String)>,
    row: i32,
    col: i32,
    row_span: i32,
    col_span: i32,
    omit_index: bool,
) {
    if !omit_index {
        push_int(attrs, "row", row, 0);
        push_int(attrs, "col", col, 0);
    }
    if omit_index && row_span == 1 && col_span == 1 {
        return;
    }
    push_int(attrs, "rowSpan", row_span, 1);
    if row_span == 1 && col_span != 1 {
        push_int(attrs, "span", col_span, 1);
    } else {
        push_int(attrs, "colSpan", col_span, 1);
    }
}

fn push_leaf(attrs: &mut Vec<(String, String)>, leaf: &PageLeaf) {
    if leaf.authored_id {
        push_attr(attrs, "id", &leaf.id);
    }
    push_attr(attrs, "style", &leaf.style_id);
    push_attr(attrs, "dwell", &leaf.dwell_id);
    push_attr(attrs, "label", &leaf.label);
    push_attr(attrs, "icon", &leaf.icon);
    push_attr(attrs, "caption", &leaf.caption);
    push_attr(attrs, "settingKey", &leaf.setting_key);
    push_attr(attrs, "bind", &leaf.active_state);
    let element = control_element_for_role(&leaf.role);
    if leaf.role.trim().to_ascii_lowercase() != role_for_control(element) {
        push_attr(attrs, "role", &leaf.role);
    }
    push_attr(attrs, "textStyle", &leaf.text_style);
    push_attr(attrs, "visibleWhen", &leaf.visible_when);
    push_bool(attrs, "suspendExempt", leaf.suspend_exempt, false);
    push_bool(attrs, "actionLoop", leaf.action_loop, false);
    push_chrome(attrs, &leaf.style, true);
    push_dwell(attrs, &leaf.dwell);
}

fn push_placement(
    attrs: &mut Vec<(String, String)>,
    desktop: bool,
    anchor: PageAnchor,
    offset: &PageDimPair,
    size: &PageDimPair,
) {
    push_bool(attrs, "desktopMode", desktop, false);
    attrs.push(("anchor".to_string(), anchor_name(anchor).to_string()));
    push_attr(attrs, "offset", &pair_token(offset));
    push_attr(attrs, "size", &pair_token(size));
}

fn push_chrome(attrs: &mut Vec<(String, String)>, style: &PageChrome, item_paint: bool) {
    push_attr(attrs, "background", &style.background);
    if item_paint {
        push_attr(attrs, "foreground", &style.foreground);
    }
    push_attr(attrs, "border", &style.border);
    if let Some(thickness) = &style.thickness {
        if thickness.is_set() {
            attrs.push(("thickness".to_string(), thickness.to_token()));
        }
    }
    if let Some(radius) = &style.radius {
        if radius.is_set() {
            attrs.push(("radius".to_string(), radius.to_token()));
        }
    }
    if let Some(blur) = style.blur {
        attrs.push(("blur".to_string(), super::dim::format_g8(blur)));
    }
    if !item_paint {
        return;
    }
    if let Some(progress) = style.progress_style {
        let csv = progress.to_csv();
        if !csv.is_empty() {
            attrs.push(("progressStyle".to_string(), csv));
        }
    }
    push_attr(attrs, "progressColor", &style.progress_color);
}

fn push_dwell(attrs: &mut Vec<(String, String)>, dwell: &PageDwell) {
    if let Some(scan) = dwell.scan_grace {
        attrs.push(("scanGrace".to_string(), scan.to_string()));
    }
    if let Some(grace) = dwell.dwell_grace {
        attrs.push(("dwellGrace".to_string(), grace.to_string()));
    }
    if let Some(activation) = &dwell.activation {
        let text = activation
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        attrs.push(("activation".to_string(), text));
    }
}

fn push_inline(attrs: &mut Vec<(String, String)>, actions: &[PageAction]) -> bool {
    if actions.len() != 1 || !can_inline(&actions[0]) {
        return false;
    }
    let action = &actions[0];
    let name = attribute_name(action);
    let mut value = value_text(action);
    if (action.ty == ActionType::GoBack
        || (action.ty == ActionType::Nav
            && action.verb == super::types::Verb::Close
            && action.target_scope != super::types::NavScope::Id))
        && value.is_empty()
    {
        value = "true".to_string();
    }
    attrs.push((name, value));
    if action.ty == ActionType::Send && !action.shift_send_key.is_empty() {
        attrs.push(("shiftSend".to_string(), action.shift_send_key.clone()));
    }
    true
}

fn write_leaf_body(xml: &mut Xml, leaf: &PageLeaf, inlined: bool) {
    if !leaf.phases.is_empty() {
        for phase in &leaf.phases {
            let mut attrs = Vec::new();
            let phase_inlined = push_inline(&mut attrs, &phase.actions);
            xml.open("Phase", &attrs, false);
            if !phase_inlined {
                for action in &phase.actions {
                    write_action(xml, action);
                }
            }
            xml.close();
        }
        return;
    }
    if inlined {
        return;
    }
    for action in &leaf.actions {
        write_action(xml, action);
    }
}

fn write_action(xml: &mut Xml, action: &PageAction) {
    if action.ty == ActionType::Ahk {
        xml.ahk(&action.ahk_source);
        return;
    }
    let mut attrs = Vec::new();
    let value = value_text(action);
    if action.ty != ActionType::GoBack || !value.is_empty() {
        push_attr(&mut attrs, "value", &value);
    }
    if action.ty == ActionType::Send {
        push_attr(&mut attrs, "shiftSend", &action.shift_send_key);
    }
    push_attr(&mut attrs, "args", &action.args);
    xml.open(&element_name(action), &attrs, true);
}

fn push_attr(attrs: &mut Vec<(String, String)>, name: &str, value: &str) {
    if !value.is_empty() {
        attrs.push((name.to_string(), value.to_string()));
    }
}

fn push_bool(attrs: &mut Vec<(String, String)>, name: &str, value: bool, default: bool) {
    if value != default {
        attrs.push((
            name.to_string(),
            if value { "true" } else { "false" }.to_string(),
        ));
    }
}

fn push_int(attrs: &mut Vec<(String, String)>, name: &str, value: i32, default: i32) {
    if value != default {
        attrs.push((name.to_string(), value.to_string()));
    }
}

fn push_layers(attrs: &mut Vec<(String, String)>, name: &str, layers: &[i32]) {
    if !is_default_layers(layers) {
        attrs.push((name.to_string(), layer_csv(layers)));
    }
}

struct Xml {
    buf: String,
    stack: Vec<String>,
}

impl Xml {
    fn new() -> Self {
        Self {
            buf: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n".to_string(),
            stack: Vec::new(),
        }
    }

    fn indent(&mut self) {
        for _ in 0..self.stack.len() {
            self.buf.push_str("  ");
        }
    }

    fn open(&mut self, name: &str, attrs: &[(String, String)], empty: bool) {
        self.indent();
        self.buf.push('<');
        self.buf.push_str(name);
        for (key, value) in attrs {
            self.buf.push(' ');
            self.buf.push_str(key);
            self.buf.push_str("=\"");
            push_escaped(&mut self.buf, value, true);
            self.buf.push('"');
        }
        if empty {
            self.buf.push_str("/>\n");
        } else {
            self.buf.push_str(">\n");
            self.stack.push(name.to_string());
        }
    }

    fn close(&mut self) {
        let name = self.stack.pop().expect("xml end tag");
        self.indent();
        self.buf.push_str("</");
        self.buf.push_str(&name);
        self.buf.push_str(">\n");
    }

    /// One text node, so a reload keeps the script. Indentation around the
    /// element would become part of the AHK source.
    fn ahk(&mut self, text: &str) {
        self.indent();
        if text.contains("]]>") {
            self.buf.push_str("<AHK>");
            push_escaped(&mut self.buf, text, false);
            self.buf.push_str("</AHK>\n");
            return;
        }
        self.buf.push_str("<AHK><![CDATA[");
        self.buf.push_str(text);
        self.buf.push_str("]]></AHK>\n");
    }
}

fn push_escaped(out: &mut String, text: &str, attribute: bool) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' if attribute => out.push_str("&quot;"),
            '>' if !attribute => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{PageGrid, PageTrackSize};

    #[test]
    fn star_weights_are_written_as_star_tracks() {
        let mut doc = PageDocument {
            id: "p".to_string(),
            name: "p".to_string(),
            ..PageDocument::default()
        };
        let grid = PageGrid {
            id: "g".to_string(),
            rows: 3,
            columns: 1,
            row_tracks: vec![
                PageTrackSize::star(1.0),
                PageTrackSize::star(2.0),
                PageTrackSize::star(2.0),
            ],
            ..PageGrid::default()
        };
        doc.grids.push(grid);
        let xml = write_page_xml(&doc);
        assert!(xml.contains("rowHeights=\"*,2*,2*\""));
    }
}
