//! Place a page on a screen and pick the front target under a point.
//!
//! Top-level grids use `placeRect`. Cells and nested grids use the track mesh.
//! Shell targets are painted after the rest, so a zone covers a cell it overlaps.
//! A scrolling grid keeps fixed row sizes and shifts up by `scroll_offset`.

use super::types::{
    normalized_layers, ActionType, ClickKind, MoveMode, NavScope, PageAction, PageAnchor,
    PageChrome, PageDim, PageDimPair, PageDocument, PageGrid, PageTrackSize, TrackKind, Verb,
};

/// Screen the page is placed on. One monitor, so `desktopMode` uses this rect too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardScreen {
    pub width: f64,
    pub height: f64,
}

/// Axis-aligned box in screen pixels. The origin is the top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl BoardRect {
    pub fn contains(self, x: f64, y: f64) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && x >= self.x
            && y >= self.y
            && x <= self.x + self.w
            && y <= self.y + self.h
    }
}

/// One visible zone or cell, in paint order. The last hit wins.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardTarget {
    pub id: String,
    pub label: String,
    pub rect: BoardRect,
    pub interactive: bool,
    pub background: String,
    pub foreground: String,
    /// Gaze hit box. Zone dwell can sit outside the painted rect, including off the screen.
    pub dwell: BoardRect,
    /// Authored scan grace. Absent means the app default, not a number baked in here.
    pub scan_ms: Option<i32>,
    /// Authored activation steps. Absent means the app default sequence.
    pub activation: Option<Vec<i32>>,
    /// Page this target was laid out from.
    pub page_id: String,
    /// Actions in authored order.
    pub effects: Vec<BoardEffect>,
    pub icon: String,
    /// `bind` key. The window lights the chip when that prop is true.
    pub bind: String,
    /// `settingKey`. The window replaces the label with the live value.
    pub setting_key: String,
}

/// One thing a dwell or click does, in authored order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardEffect {
    ShowLayers(Vec<i32>),
    Open(String),
    Toggle(String),
    CloseAll,
    CloseOthers,
    CloseSelf,
    GoBack,
    Host(String),
    ClearPhrase,
    Speak,
    Quit,
    Scroll(i32),
    /// Insert into the compose phrase. `shifted` wins when shift is latched.
    Insert(TypedText),
    /// Type into the focused app. `shifted` wins when shift is latched.
    Type(TypedText),
    /// Hold or release one key. Used by `sendEdge`.
    KeyEdge {
        key: String,
        down: bool,
    },
    /// Speak this canned text. `Speak` speaks the compose phrase.
    Say(String),
    Backspace,
    DeleteWord,
    /// Latch shift for the next `Insert` or `Type`.
    Shift,
    Click {
        button: String,
        kind: ClickKind,
    },
    GazeMove,
    GazeClick {
        button: String,
        kind: ClickKind,
    },
    /// Relative move. `step` multiplies `dx` and `dy` by the current pixel step.
    Nudge {
        dx: i32,
        dy: i32,
        step: bool,
    },
    /// Unit signs. The window multiplies by the current notch count.
    Wheel {
        vertical: i32,
        horizontal: i32,
    },
    CycleMove,
    CycleScroll,
    /// Toggle one modifier key. An empty name releases every held modifier.
    Mod(String),
    /// A `settings.*` command. The window reads and patches `settings.json`.
    Setting(String),
    /// An assist toggle. The name is the `bind` key.
    ToggleAssist(String),
    /// A mapping-profile command. An empty profile step is reported by name.
    Inject(String),
}

/// Characters for one key, with and without shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedText {
    pub plain: String,
    pub shifted: String,
}

/// Visible targets for `shown` layers. Empty `shown` means layer 1.
pub fn layout_page(page: &PageDocument, screen: BoardScreen, shown: &[i32]) -> Vec<BoardTarget> {
    layout_with(page, screen, shown, &|_| false)
}

pub fn layout_with(
    page: &PageDocument,
    screen: BoardScreen,
    shown: &[i32],
    props: &dyn Fn(&str) -> bool,
) -> Vec<BoardTarget> {
    let place = Place {
        screen,
        shown,
        props,
    };
    let mut paint = Paint::default();
    for grid in &page.grids {
        walk_grid(
            page,
            grid,
            grid_bounds(grid, screen),
            &place,
            grid.shell,
            &mut paint,
        );
    }
    for zone in &page.zones {
        if !layers_visible(&zone.layers, shown) || !prop_visible(&zone.leaf.visible_when, props) {
            continue;
        }
        let rect = place_rect(
            screen_rect(screen),
            zone.anchor,
            &zone.offset,
            &zone.size,
            screen,
        );
        let dwell = zone_dwell_rect(zone, rect, screen);
        paint.push(zone.shell, target_from_leaf(&zone.leaf, rect, dwell, page));
    }
    paint.finish()
}

#[derive(Default)]
struct Paint {
    rest: Vec<BoardTarget>,
    shell: Vec<BoardTarget>,
}

impl Paint {
    fn push(&mut self, shell: bool, target: BoardTarget) {
        if shell {
            self.shell.push(target);
        } else {
            self.rest.push(target);
        }
    }

    fn finish(mut self) -> Vec<BoardTarget> {
        self.rest.append(&mut self.shell);
        self.rest
    }
}

/// Front-most interactive target whose painted rect contains the point.
pub fn hit_board(targets: &[BoardTarget], x: f64, y: f64) -> Option<&BoardTarget> {
    targets
        .iter()
        .rev()
        .find(|target| target.interactive && target.rect.contains(x, y))
}

/// Front-most interactive target whose dwell box contains the point.
///
/// The dwell box is not clipped to the screen. A dock chip's gaze target can sit below it.
pub fn hit_gaze(targets: &[BoardTarget], x: f64, y: f64) -> Option<&BoardTarget> {
    targets
        .iter()
        .rev()
        .find(|target| target.interactive && target.dwell.contains(x, y))
}

struct Place<'a> {
    screen: BoardScreen,
    shown: &'a [i32],
    props: &'a dyn Fn(&str) -> bool,
}

fn prop_visible(expr: &str, props: &dyn Fn(&str) -> bool) -> bool {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return true;
    }
    let (negated, key) = trimmed
        .strip_prefix('!')
        .map(|rest| (true, rest.trim()))
        .unwrap_or((false, trimmed));
    if key.is_empty() || !key.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
        return true;
    }
    let truth = props(key);
    if negated {
        !truth
    } else {
        truth
    }
}

fn walk_grid(
    page: &PageDocument,
    grid: &PageGrid,
    bounds: BoardRect,
    place: &Place<'_>,
    shell: bool,
    paint: &mut Paint,
) {
    if !layers_visible(&grid.layers, place.shown) {
        return;
    }
    let shell = shell || grid.shell;
    let Some(mesh) = grid_mesh(grid, bounds, place.screen) else {
        return;
    };
    for cell in &grid.cells {
        if !prop_visible(&cell.leaf.visible_when, place.props) {
            continue;
        }
        let rect = mesh.slot(cell.row, cell.col, cell.row_span, cell.col_span);
        if rect.w <= 0.0 || rect.h <= 0.0 {
            continue;
        }
        if grid.scroll && !overlaps(rect, bounds) {
            continue;
        }
        paint.push(shell, target_from_leaf(&cell.leaf, rect, rect, page));
    }
    for sub in &grid.sub_grids {
        if !layers_visible(&sub.layers, place.shown) {
            continue;
        }
        let slot = mesh.slot(sub.row, sub.col, sub.row_span, sub.col_span);
        walk_grid(page, sub, slot, place, shell, paint);
    }
}

fn overlaps(cell: BoardRect, bounds: BoardRect) -> bool {
    cell.x < bounds.x + bounds.w
        && cell.x + cell.w > bounds.x
        && cell.y < bounds.y + bounds.h
        && cell.y + cell.h > bounds.y
}

fn target_from_leaf(
    leaf: &super::types::PageLeaf,
    rect: BoardRect,
    dwell: BoardRect,
    page: &PageDocument,
) -> BoardTarget {
    let chrome = resolved_chrome(page, &leaf.style_id, &leaf.style);
    let timing = resolved_dwell(page, leaf);
    let effects = effects_of(&page.id, &leaf.actions);
    let typed = effects.iter().find_map(|effect| match effect {
        BoardEffect::Insert(text) | BoardEffect::Type(text) => Some(text.plain.clone()),
        _ => None,
    });
    let label = if !leaf.label.is_empty() {
        leaf.label.clone()
    } else if let Some(text) = typed {
        text
    } else if leaf.icon.is_empty() {
        leaf.id.clone()
    } else {
        String::new()
    };
    BoardTarget {
        id: leaf.id.clone(),
        label,
        rect,
        dwell,
        scan_ms: timing.scan_grace,
        activation: timing.activation,
        interactive: leaf.is_interactive(),
        background: chrome.background,
        foreground: chrome.foreground,
        page_id: page.id.clone(),
        effects,
        icon: leaf.icon.clone(),
        bind: leaf.active_state.clone(),
        setting_key: leaf.setting_key.clone(),
    }
}

fn effects_of(page_id: &str, actions: &[PageAction]) -> Vec<BoardEffect> {
    let mut effects = Vec::new();
    for action in actions {
        match action.ty {
            ActionType::ShowLayers => {
                effects.push(BoardEffect::ShowLayers(normalized_layers(&action.layers)));
            }
            ActionType::Send if !action.send_key.is_empty() => {
                effects.push(typed_effect(page_id, action));
            }
            ActionType::Click => effects.push(BoardEffect::Click {
                button: action.button.clone(),
                kind: action.click_kind,
            }),
            ActionType::Move => {
                if let Some(effect) = move_effect(action) {
                    effects.push(effect);
                }
            }
            ActionType::MoveAndClick => effects.push(BoardEffect::GazeClick {
                button: action.button.clone(),
                kind: action.click_kind,
            }),
            ActionType::GoBack => effects.push(BoardEffect::GoBack),
            ActionType::HostPage => effects.push(BoardEffect::Host(action.target_id.clone())),
            ActionType::Nav => effects.push(nav_effect(action)),
            ActionType::Speak if !action.speak_text.is_empty() => {
                effects.push(BoardEffect::Say(action.speak_text.clone()));
            }
            ActionType::Command if !action.command.is_empty() => {
                effects.push(command_effect(page_id, &action.command));
            }
            _ => {}
        }
    }
    effects
}

fn typed_effect(page_id: &str, action: &PageAction) -> BoardEffect {
    let edge = action.send_edge.trim();
    if edge.eq_ignore_ascii_case("down") || edge.eq_ignore_ascii_case("up") {
        return BoardEffect::KeyEdge {
            key: action.send_key.clone(),
            down: edge.eq_ignore_ascii_case("down"),
        };
    }
    let text = TypedText {
        plain: action.send_key.clone(),
        shifted: action.shift_send_key.clone(),
    };
    if page_id == "compose" {
        BoardEffect::Insert(text)
    } else {
        BoardEffect::Type(text)
    }
}

fn move_effect(action: &PageAction) -> Option<BoardEffect> {
    match action.move_mode {
        MoveMode::Direction => {
            let (sx, sy) = anchor_sign(action.move_direction);
            let nudge = if action.move_amount >= 0 {
                BoardEffect::Nudge {
                    dx: sx.saturating_mul(action.move_amount),
                    dy: sy.saturating_mul(action.move_amount),
                    step: false,
                }
            } else {
                BoardEffect::Nudge {
                    dx: sx,
                    dy: sy,
                    step: true,
                }
            };
            Some(nudge)
        }
        MoveMode::Gaze => Some(BoardEffect::GazeMove),
        MoveMode::Absolute | MoveMode::Relative => None,
    }
}

fn anchor_sign(anchor: PageAnchor) -> (i32, i32) {
    match anchor {
        PageAnchor::TopLeft => (-1, -1),
        PageAnchor::Top => (0, -1),
        PageAnchor::TopRight => (1, -1),
        PageAnchor::Left => (-1, 0),
        PageAnchor::Center => (0, 0),
        PageAnchor::Right => (1, 0),
        PageAnchor::BottomLeft => (-1, 1),
        PageAnchor::Bottom => (0, 1),
        PageAnchor::BottomRight => (1, 1),
    }
}

fn nav_effect(action: &super::types::PageAction) -> BoardEffect {
    match (action.verb, action.target_scope) {
        (Verb::Close | Verb::Toggle, NavScope::All) => BoardEffect::CloseAll,
        (Verb::Close | Verb::Toggle, NavScope::Others) => BoardEffect::CloseOthers,
        (Verb::Close, _) => BoardEffect::CloseSelf,
        (Verb::Toggle, _) => BoardEffect::Toggle(action.target_id.clone()),
        _ => BoardEffect::Open(action.target_id.clone()),
    }
}

fn command_effect(page_id: &str, name: &str) -> BoardEffect {
    if page_id == "compose" {
        match name {
            "backspace" | "compose.backspace" => return BoardEffect::Backspace,
            "space" => {
                return BoardEffect::Insert(TypedText {
                    plain: " ".to_string(),
                    shifted: String::new(),
                });
            }
            "enter" => return BoardEffect::Speak,
            _ => {}
        }
    }
    match name {
        "quitApp" => BoardEffect::Quit,
        "compose.open" => BoardEffect::Open("compose".to_string()),
        "compose.clear" => BoardEffect::ClearPhrase,
        "compose.speak" => BoardEffect::Speak,
        "compose.backspace" => BoardEffect::Backspace,
        "compose.deleteWord" => BoardEffect::DeleteWord,
        "settings.scroll.up" => BoardEffect::Scroll(-96),
        "settings.scroll.down" => BoardEffect::Scroll(96),
        "leftShift" | "rightShift" => BoardEffect::Shift,
        "leftCtrl" => BoardEffect::Mod("Control".to_string()),
        "rightCtrl" => BoardEffect::Mod("RControl".to_string()),
        "leftAlt" => BoardEffect::Mod("Alt".to_string()),
        "rightAlt" => BoardEffect::Mod("RAlt".to_string()),
        "leftWin" => BoardEffect::Mod("LWin".to_string()),
        "rightWin" => BoardEffect::Mod("RWin".to_string()),
        "releaseModifiers" => BoardEffect::Mod(String::new()),
        "toggleLookToScroll" => BoardEffect::ToggleAssist("lookToScroll".to_string()),
        "toggleMagnifier" => BoardEffect::ToggleAssist("magnifier".to_string()),
        "toggleGazeReticle" => BoardEffect::ToggleAssist("gazeReticle".to_string()),
        "toggleComboMouse" => BoardEffect::ToggleAssist("comboMouse".to_string()),
        "toggleGazeMouseFollow" => BoardEffect::ToggleAssist("gazeMouseFollow".to_string()),
        "toggleMouseMoveMagPick" => BoardEffect::ToggleAssist("mouseMoveMagPick".to_string()),
        "toggleDwellSuspend" => BoardEffect::ToggleAssist("dwellSuspend".to_string()),
        name if name.starts_with("settings.") => BoardEffect::Setting(name.to_string()),
        "cycleMouseMoveAmount" => BoardEffect::CycleMove,
        "cycleMouseScrollAmount" => BoardEffect::CycleScroll,
        "mouseScrollUp" => BoardEffect::Wheel {
            vertical: 1,
            horizontal: 0,
        },
        "mouseScrollDown" => BoardEffect::Wheel {
            vertical: -1,
            horizontal: 0,
        },
        "mouseScrollLeft" => BoardEffect::Wheel {
            vertical: 0,
            horizontal: -1,
        },
        "mouseScrollRight" => BoardEffect::Wheel {
            vertical: 0,
            horizontal: 1,
        },
        "mouseMoveToGaze" => BoardEffect::GazeMove,
        other => BoardEffect::Inject(other.to_string()),
    }
}

fn resolved_dwell(page: &PageDocument, leaf: &super::types::PageLeaf) -> super::types::PageDwell {
    let mut named = super::types::PageDwell::default();
    if !leaf.dwell_id.is_empty() {
        if let Some((_, found)) = page.dwells.iter().find(|(id, _)| id == &leaf.dwell_id) {
            named = found.clone();
        }
    }
    page.dwell
        .with_overrides(&named.with_overrides(&leaf.dwell))
}

/// Dwell box anchored on the visual rect. An empty result keeps the visual rect.
fn zone_dwell_rect(
    zone: &super::types::PageZone,
    visual: BoardRect,
    screen: BoardScreen,
) -> BoardRect {
    let size = if zone.dwell_size.is_set() {
        &zone.dwell_size
    } else {
        &zone.size
    };
    let mut offset = zone.dwell_offset.clone();
    if !offset.is_set() {
        offset.x = PageDim::pixels(0.0);
        offset.y = PageDim::pixels(0.0);
    }
    let dwell = place_rect(visual, zone.anchor, &offset, size, screen);
    if dwell.w <= 0.0 || dwell.h <= 0.0 {
        visual
    } else {
        dwell
    }
}

fn resolved_chrome(page: &PageDocument, style_id: &str, inline: &PageChrome) -> PageChrome {
    match page.styles.iter().find(|(id, _)| id == style_id) {
        Some((_, named)) => named.with_overrides(inline),
        None => inline.clone(),
    }
}

fn layers_visible(item: &[i32], shown: &[i32]) -> bool {
    let item = normalized_layers(item);
    let shown = normalized_layers(shown);
    item.iter().any(|layer| shown.contains(layer))
}

fn screen_rect(screen: BoardScreen) -> BoardRect {
    BoardRect {
        x: 0.0,
        y: 0.0,
        w: screen.width,
        h: screen.height,
    }
}

fn grid_bounds(grid: &PageGrid, screen: BoardScreen) -> BoardRect {
    let mut size = grid.size.clone();
    if !size.is_set() {
        size.x = PageDim::pixels(600.0);
        size.y = PageDim::pixels(400.0);
    }
    place_rect(
        screen_rect(screen),
        grid.anchor,
        &grid.offset,
        &size,
        screen,
    )
}

fn place_rect(
    bounds: BoardRect,
    anchor: PageAnchor,
    offset: &PageDimPair,
    size: &PageDimPair,
    screen: BoardScreen,
) -> BoardRect {
    let (sw, sh) = screen_metrics(screen, bounds);
    let w = if size.x.is_set() {
        size.x.resolve(bounds.w, bounds.h, sw, sh)
    } else {
        0.0
    };
    let h = if size.y.is_set() {
        size.y.resolve(bounds.h, bounds.h, sw, sh)
    } else {
        0.0
    };
    let ox = if offset.x.is_set() {
        offset.x.resolve(bounds.w, bounds.h, sw, sh)
    } else {
        0.0
    };
    let oy = if offset.y.is_set() {
        offset.y.resolve(bounds.h, bounds.h, sw, sh)
    } else {
        0.0
    };
    let (x, y) = match anchor {
        PageAnchor::TopLeft => (bounds.x, bounds.y),
        PageAnchor::Top => (bounds.x + bounds.w / 2.0 - w / 2.0, bounds.y),
        PageAnchor::TopRight => (bounds.x + bounds.w - w, bounds.y),
        PageAnchor::Left => (bounds.x, bounds.y + bounds.h / 2.0 - h / 2.0),
        PageAnchor::Center => (
            bounds.x + bounds.w / 2.0 - w / 2.0,
            bounds.y + bounds.h / 2.0 - h / 2.0,
        ),
        PageAnchor::Right => (bounds.x + bounds.w - w, bounds.y + bounds.h / 2.0 - h / 2.0),
        PageAnchor::BottomLeft => (bounds.x, bounds.y + bounds.h - h),
        PageAnchor::Bottom => (bounds.x + bounds.w / 2.0 - w / 2.0, bounds.y + bounds.h - h),
        PageAnchor::BottomRight => (bounds.x + bounds.w - w, bounds.y + bounds.h - h),
    };
    BoardRect {
        x: x + ox,
        y: y + oy,
        w,
        h,
    }
}

fn screen_metrics(screen: BoardScreen, bounds: BoardRect) -> (f64, f64) {
    let sw = if screen.width > 0.0 {
        screen.width
    } else {
        bounds.w
    };
    let sh = if screen.height > 0.0 {
        screen.height
    } else {
        bounds.h
    };
    (sw, sh)
}

struct Mesh {
    origin_x: f64,
    origin_y: f64,
    gap: f64,
    cols: Vec<f64>,
    rows: Vec<f64>,
}

impl Mesh {
    fn slot(&self, row: i32, col: i32, row_span: i32, col_span: i32) -> BoardRect {
        BoardRect {
            x: self.origin_x + span_start(&self.cols, self.gap, col),
            y: self.origin_y + span_start(&self.rows, self.gap, row),
            w: span_length(&self.cols, self.gap, col, col_span),
            h: span_length(&self.rows, self.gap, row, row_span),
        }
    }
}

fn grid_mesh(grid: &PageGrid, bounds: BoardRect, screen: BoardScreen) -> Option<Mesh> {
    let cols = grid.columns.max(1) as usize;
    let rows = grid.rows.max(1) as usize;
    let gap = grid.gap_px.max(0) as f64;
    let margin = grid.margin_px.max(0) as f64;
    let inner_w = bounds.w - 2.0 * margin - gap * (cols as f64 - 1.0);
    let inner_h = bounds.h - 2.0 * margin - gap * (rows as f64 - 1.0);
    if inner_w <= 0.0 || inner_h <= 0.0 {
        return None;
    }
    let (sw, sh) = screen_metrics(screen, bounds);
    let row_sizes = resolve_tracks(
        &pad_tracks(&grid.row_tracks, rows),
        inner_h,
        inner_h,
        inner_h,
        sw,
        sh,
        grid.scroll,
    );
    let mut origin_y = bounds.y + margin;
    if grid.scroll {
        let content = span_length(&row_sizes, gap, 0, rows as i32);
        let max_off = (content - bounds.h).max(0.0);
        origin_y -= (grid.scroll_offset as f64).clamp(0.0, max_off);
    }
    Some(Mesh {
        origin_x: bounds.x + margin,
        origin_y,
        gap,
        cols: resolve_tracks(
            &pad_tracks(&grid.column_tracks, cols),
            inner_w,
            inner_w,
            inner_h,
            sw,
            sh,
            false,
        ),
        rows: row_sizes,
    })
}

fn pad_tracks(authored: &[PageTrackSize], count: usize) -> Vec<PageTrackSize> {
    (0..count)
        .map(|index| {
            authored
                .get(index)
                .cloned()
                .unwrap_or_else(|| PageTrackSize::star(1.0))
        })
        .collect()
}

fn resolve_tracks(
    tracks: &[PageTrackSize],
    inner: f64,
    axis: f64,
    height: f64,
    screen_w: f64,
    screen_h: f64,
    keep_fixed: bool,
) -> Vec<f64> {
    let mut sizes = vec![0.0; tracks.len()];
    let mut fixed = 0.0;
    let mut star_total = 0.0;
    for (index, track) in tracks.iter().enumerate() {
        if track.kind == TrackKind::Star {
            star_total += if track.star > 0.0 { track.star } else { 1.0 };
            continue;
        }
        let px = track.dim.resolve(axis, height, screen_w, screen_h).max(0.0);
        sizes[index] = px;
        fixed += px;
    }
    let mut leftover = inner - fixed;
    if leftover < 0.0 && fixed > 0.0 && !keep_fixed {
        let scale = inner / fixed;
        for (index, track) in tracks.iter().enumerate() {
            if track.kind != TrackKind::Star {
                sizes[index] *= scale;
            }
        }
        leftover = 0.0;
        star_total = 0.0;
    }
    if star_total > 0.0 && leftover > 0.0 {
        for (index, track) in tracks.iter().enumerate() {
            if track.kind == TrackKind::Star {
                let weight = if track.star > 0.0 { track.star } else { 1.0 };
                sizes[index] = leftover * (weight / star_total);
            }
        }
    }
    sizes
}

fn span_start(sizes: &[f64], gap: f64, index: i32) -> f64 {
    let end = index.clamp(0, sizes.len() as i32) as usize;
    sizes.iter().take(end).map(|size| size + gap).sum()
}

fn span_length(sizes: &[f64], gap: f64, index: i32, span: i32) -> f64 {
    let begin = index.clamp(0, sizes.len() as i32) as usize;
    let end = (begin + span.max(1) as usize).min(sizes.len());
    let mut length = 0.0;
    for (offset, size) in sizes.iter().enumerate().take(end).skip(begin) {
        if offset > begin {
            length += gap;
        }
        length += size;
    }
    length
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::load_page_file;
    use std::path::PathBuf;

    fn screen() -> BoardScreen {
        BoardScreen {
            width: 1920.0,
            height: 1080.0,
        }
    }

    fn main_page() -> PageDocument {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts/main.xml");
        load_page_file(&path).unwrap()
    }

    fn by_id<'a>(targets: &'a [BoardTarget], id: &str) -> &'a BoardTarget {
        targets.iter().find(|target| target.id == id).unwrap()
    }

    fn typed(plain: &str, shifted: &str) -> TypedText {
        TypedText {
            plain: plain.to_string(),
            shifted: shifted.to_string(),
        }
    }

    fn near(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
    }

    #[test]
    fn dock_layer_one_places_the_bottom_zones() {
        let page = main_page();
        let targets = layout_page(&page, screen(), &page.show_layers);
        let ids: Vec<_> = targets.iter().map(|target| target.id.as_str()).collect();
        assert!(ids.contains(&"show"));
        assert!(ids.contains(&"sleep"));
        assert!(ids.contains(&"rescue"));
        assert!(!ids.contains(&"hide"));
        assert!(!ids.contains(&"open_more"));

        let show = by_id(&targets, "show");
        near(show.rect.x, 860.0);
        near(show.rect.y, 980.0);
        near(show.rect.w, 200.0);
        near(show.rect.h, 100.0);
        near(by_id(&targets, "rescue").rect.x, 0.0);
        near(by_id(&targets, "sleep").rect.x, 1260.0);

        let hit = hit_board(&targets, 900.0, 1000.0).unwrap();
        assert_eq!(hit.id, "show");
        assert_eq!(
            hit.effects,
            vec![
                BoardEffect::Inject("resumeDwell".to_string()),
                BoardEffect::ShowLayers(vec![2]),
            ]
        );
        let show = by_id(&targets, "show");
        near(show.dwell.x, 810.0);
        near(show.dwell.y, 1180.0);
        near(show.dwell.w, 300.0);
        near(show.dwell.h, 200.0);
        assert_eq!(show.scan_ms, None);
        assert_eq!(show.activation, None);
        assert_eq!(
            by_id(&targets, "rescue").activation.as_deref(),
            Some(&[600][..])
        );
        assert_eq!(
            hit_gaze(&targets, 960.0, 1280.0).map(|hit| hit.id.as_str()),
            Some("show")
        );
        assert!(hit_gaze(&targets, 960.0, 1030.0).is_none());
    }

    #[test]
    fn drawer_cells_share_the_row_and_zones_cover_them() {
        let page = main_page();
        let targets = layout_page(&page, screen(), &[2]);
        let more = by_id(&targets, "open_more");
        near(more.rect.x, 607.5);
        near(more.rect.y, 940.0);
        near(more.rect.w, 133.0);
        near(more.rect.h, 130.0);
        let settings = targets
            .iter()
            .find(|target| target.label == "Settings")
            .unwrap();
        assert_eq!(
            settings.effects,
            vec![BoardEffect::Open("main_settings_host".into())]
        );
        let close_all = targets
            .iter()
            .find(|target| target.label == "Close All")
            .unwrap();
        assert_eq!(close_all.effects, vec![BoardEffect::CloseAll]);
        assert_eq!(more.effects, vec![BoardEffect::ShowLayers(vec![4])]);
        assert_eq!(
            hit_board(&targets, 670.0, 1000.0).map(|hit| hit.id.as_str()),
            Some("open_more")
        );
        let hide = hit_board(&targets, 960.0, 1030.0).unwrap();
        assert_eq!(hide.id, "hide");
        assert_eq!(hide.effects, vec![BoardEffect::ShowLayers(vec![1])]);
    }

    #[test]
    fn quit_label_spans_both_columns_and_is_not_a_hit() {
        let page = main_page();
        let targets = layout_page(&page, screen(), &[3]);
        let title = targets
            .iter()
            .find(|target| target.label == "Quit Gazer?")
            .unwrap();
        near(title.rect.w, 448.0);
        assert!(!title.interactive);
        assert!(title.effects.is_empty());
        assert!(hit_board(&targets, title.rect.x + 10.0, title.rect.y + 10.0).is_none());
    }

    fn layout_id(file: &str) -> (PageDocument, Vec<BoardTarget>) {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../resources/layouts/{file}"));
        let page = load_page_file(&path).unwrap();
        let targets = layout_page(&page, screen(), &page.show_layers);
        (page, targets)
    }

    #[test]
    fn speak_keys_edit_the_phrase_and_mouse_buttons_are_pointer_effects() {
        let (_, speak) = layout_id("compose.xml");
        assert_eq!(by_id(&speak, "bksp").effects, vec![BoardEffect::Backspace]);
        assert_eq!(
            by_id(&speak, "bksp_word").effects,
            vec![BoardEffect::DeleteWord]
        );
        assert_eq!(by_id(&speak, "shift").effects, vec![BoardEffect::Shift]);
        assert_eq!(by_id(&speak, "enter").effects, vec![BoardEffect::Speak]);
        assert_eq!(
            by_id(&speak, "space").effects,
            vec![BoardEffect::Insert(typed(" ", ""))]
        );
        assert_eq!(
            by_id(&speak, "comma").effects,
            vec![BoardEffect::Insert(typed(",", "!"))]
        );
        let (_, mouse) = layout_id("example_mouse.xml");
        let up = mouse.iter().find(|target| target.label == "Up").unwrap();
        assert_eq!(
            up.effects,
            vec![BoardEffect::Nudge {
                dx: 0,
                dy: -1,
                step: true
            }]
        );
        let double = mouse.iter().find(|target| target.label == "L×2").unwrap();
        assert_eq!(
            double.effects,
            vec![BoardEffect::Click {
                button: "left".into(),
                kind: ClickKind::Double
            }]
        );
        let hold = mouse
            .iter()
            .find(|target| target.label == "L Hold")
            .unwrap();
        assert_eq!(
            hold.effects,
            vec![BoardEffect::Click {
                button: "left".into(),
                kind: ClickKind::Toggle
            }]
        );
        let gaze = mouse
            .iter()
            .find(|target| target.label == "Move+L")
            .unwrap();
        assert_eq!(
            gaze.effects,
            vec![BoardEffect::GazeClick {
                button: "left".into(),
                kind: ClickKind::Default
            }]
        );
        assert_eq!(
            by_id(&mouse, "lts").effects,
            vec![BoardEffect::ToggleAssist("lookToScroll".into())]
        );
        assert!(mouse.iter().any(|target| {
            target.effects.iter().any(|effect| {
                matches!(
                    effect,
                    BoardEffect::Wheel {
                        vertical: 1,
                        horizontal: 0
                    }
                )
            })
        }));
        assert!(mouse
            .iter()
            .any(|target| target.effects == vec![BoardEffect::CycleMove]));
    }
}
