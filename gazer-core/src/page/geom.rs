//! Place a page on a screen and pick the front target under a point.
//!
//! Top-level grids use `placeRect`. Cells and nested grids use the track mesh.
//! Shell targets are painted after the rest, so a zone covers a cell it overlaps.
//! A scrolling grid keeps fixed row sizes and shifts up by `scroll_offset`.
//! `desktopMode` grids and zones sit in the work area, not under the taskbar.

use super::types::{
    normalized_layers, ActionType, ClickKind, MoveMode, NavScope, PageAction, PageAnchor, PageBox,
    PageChrome, PageDim, PageDimPair, PageDocument, PageGrid, PagePhase, PageTrackSize, TrackKind,
    Verb,
};

/// Screen the page is placed on. `work_area` is the desktop rect `desktopMode` uses.
/// Unset or empty work area falls back to the full screen so callers stay small.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardScreen {
    pub width: f64,
    pub height: f64,
    pub work_area: Option<BoardRect>,
}

impl BoardScreen {
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            work_area: None,
        }
    }

    pub fn with_work_area(mut self, work_area: BoardRect) -> Self {
        self.work_area = Some(work_area);
        self
    }

    pub fn screen_rect(self) -> BoardRect {
        BoardRect {
            x: 0.0,
            y: 0.0,
            w: self.width,
            h: self.height,
        }
    }

    /// Work area in screen-local pixels. Empty or missing uses the full screen.
    pub fn desktop_rect(self) -> BoardRect {
        match self.work_area {
            Some(work) if work.w > 0.0 && work.h > 0.0 => work,
            _ => self.screen_rect(),
        }
    }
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

    pub fn intersect(self, other: BoardRect) -> BoardRect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = (self.x + self.w).min(other.x + other.w);
        let bottom = (self.y + self.h).min(other.y + other.h);
        BoardRect {
            x,
            y,
            w: (right - x).max(0.0),
            h: (bottom - y).max(0.0),
        }
    }

    pub fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
}

/// Caption `offset,visible,total` for a `role="scrollbar"` cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScrollBarSpec {
    pub offset: i32,
    pub visible: i32,
    pub total: i32,
}

impl ScrollBarSpec {
    #[must_use]
    pub fn parse(caption: &str) -> Self {
        let mut parts = caption.split(',');
        let offset = parts
            .next()
            .and_then(|part| part.trim().parse().ok())
            .unwrap_or(0);
        let visible = parts
            .next()
            .and_then(|part| part.trim().parse().ok())
            .unwrap_or(1);
        let total = parts
            .next()
            .and_then(|part| part.trim().parse().ok())
            .unwrap_or(1);
        Self {
            offset,
            visible,
            total,
        }
    }

    #[must_use]
    pub fn max_offset(self) -> i32 {
        (self.total - self.visible).max(0)
    }

    #[must_use]
    pub fn t(self) -> f64 {
        let max = self.max_offset();
        if max <= 0 {
            0.0
        } else {
            (f64::from(self.offset) / f64::from(max)).clamp(0.0, 1.0)
        }
    }
}

/// Track and thumb geometry matching Qt `ScrollBar::visual`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollBarVisual {
    pub track: BoardRect,
    pub thumb: BoardRect,
}

/// Paint / gaze geometry for a vertical settings scrollbar.
#[must_use]
pub fn scrollbar_visual(cell: BoardRect, spec: ScrollBarSpec, t: Option<f64>) -> ScrollBarVisual {
    let u = t.unwrap_or_else(|| spec.t()).clamp(0.0, 1.0);
    let w = (cell.w * 0.42).clamp(10.0, 28.0);
    let inset_y = (cell.h * 0.04).clamp(6.0, 12.0);
    let track = BoardRect {
        x: cell.x + cell.w * 0.5 - w * 0.5,
        y: cell.y + inset_y,
        w,
        h: (cell.h - inset_y * 2.0).max(w),
    };
    let frac = if spec.total <= 0 || spec.visible <= 0 {
        1.0
    } else {
        (f64::from(spec.visible) / f64::from(spec.total)).clamp(0.0, 1.0)
    };
    let min_h = track.h.min((w * 1.8).max(28.0));
    let thumb_h = (track.h * frac).clamp(min_h, track.h);
    let usable = track.h - thumb_h;
    let thumb = BoardRect {
        x: track.x,
        y: track.y + usable * u,
        w: track.w,
        h: thumb_h,
    };
    ScrollBarVisual { track, thumb }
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
    /// Scroll slot when this target is a sliced cell. Paint clips to this rect.
    pub clip: Option<BoardRect>,
    /// Stays interactive while dwell is suspended (`suspendExempt`).
    pub suspend_exempt: bool,
    /// Shell chrome paints and hits in front of the rest of the page.
    pub shell: bool,
    pub border_color: String,
    pub radius: Option<PageBox>,
    pub thickness: Option<PageBox>,
    pub blur: Option<f64>,
    pub caption: String,
    pub role: String,
    pub text_style: String,
    /// Authored foreground token used to tint the icon. Empty uses readable ink.
    pub icon_tint: String,
    /// `center`, `left`, or `above`. Empty when the cell has no icon.
    pub icon_placement: String,
    pub progress_color: String,
    /// Grid that owns this cell. Empty for a zone.
    pub grid_id: String,
    /// Authored progress shape. Absent uses the default ring.
    pub progress_style: Option<super::types::ProgressStyle>,
    /// Authored blink grace. Absent means the app default.
    pub dwell_grace: Option<i32>,
    /// Drawer grids scale from the bottom edge while opening or closing.
    pub drawer_motion: bool,
    /// Idle auto-close hides this grid or closes this page.
    pub auto_close: bool,
    /// Authored actions, including types `effects` drops (`LeftDrag`, `Ahk`).
    pub actions: Vec<PageAction>,
    /// Dwell phases. Empty when the cell uses `actions`.
    pub phases: Vec<PagePhase>,
    /// Sticky loop until the cell is activated again.
    pub action_loop: bool,
}

/// Painted grid or page background, in the same paint order as [`BoardTarget`].
#[derive(Debug, Clone, PartialEq)]
pub struct BoardSurface {
    pub page_id: String,
    /// Empty for a page-level background.
    pub grid_id: String,
    pub rect: BoardRect,
    pub background: String,
    pub border_color: String,
    pub radius: Option<PageBox>,
    pub thickness: Option<PageBox>,
    pub shell: bool,
    pub clip: Option<BoardRect>,
    /// Front covering grids block hits on pages behind them.
    pub occludes: bool,
    pub blur: Option<f64>,
    /// Drawer grids scale from the bottom edge while opening or closing.
    pub drawer_motion: bool,
    /// Idle auto-close hides this grid.
    pub auto_close: bool,
}

/// Surfaces and targets for one page, already split non-shell then shell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoardLayout {
    pub surfaces: Vec<BoardSurface>,
    pub targets: Vec<BoardTarget>,
    /// Page background tokens used as the contrast canvas. Qt paints no box for
    /// `<Page background>`; the token is style inheritance and fill contrast only.
    pub page_canvases: Vec<(String, String)>,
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
    /// Arm a two-point left drag. `gaze` picks the press from the next gaze point.
    LeftDrag {
        drag_to: bool,
        gaze: bool,
    },
    /// Run an AutoHotkey snippet.
    Ahk(String),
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
    layout_scene(page, screen, shown, props, false).targets
}

/// Surfaces and targets for one page. `dwell_suspended` drops non-exempt hits.
pub fn layout_scene(
    page: &PageDocument,
    screen: BoardScreen,
    shown: &[i32],
    props: &dyn Fn(&str) -> bool,
    dwell_suspended: bool,
) -> BoardLayout {
    let place = Place {
        screen,
        shown,
        props,
        dwell_suspended,
    };
    let mut paint = Paint::default();
    for grid in &page.grids {
        walk_grid(
            page,
            grid,
            grid_bounds(grid, screen),
            &place,
            Walk {
                shell: grid.shell,
                nested: false,
                clip: None,
                scroll_chrome: None,
            },
            &mut paint,
        );
    }
    for zone in &page.zones {
        if !layers_visible(&zone.layers, shown) || !prop_visible(&zone.leaf.visible_when, props) {
            continue;
        }
        let bounds = if zone.desktop_mode {
            screen.desktop_rect()
        } else {
            screen.screen_rect()
        };
        let metrics = (bounds.w, bounds.h);
        let rect = place_rect(bounds, zone.anchor, &zone.offset, &zone.size, metrics);
        let dwell = zone_dwell_rect(zone, rect, metrics);
        paint.push(
            zone.shell,
            target_from_leaf(
                &zone.leaf,
                rect,
                dwell,
                page,
                TargetPlace {
                    shell: zone.shell,
                    clip: None,
                    dwell_suspended,
                    grid_id: "",
                    drawer_motion: false,
                    auto_close: page.auto_close,
                },
            ),
        );
    }
    let mut layout = paint.finish();
    if !page.style.background.is_empty() {
        layout
            .page_canvases
            .push((page.id.clone(), page.style.background.clone()));
    }
    layout
}

#[derive(Default)]
struct Paint {
    rest_surfaces: Vec<BoardSurface>,
    shell_surfaces: Vec<BoardSurface>,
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

    fn push_surface(&mut self, shell: bool, surface: BoardSurface) {
        if shell {
            self.shell_surfaces.push(surface);
        } else {
            self.rest_surfaces.push(surface);
        }
    }

    fn finish(mut self) -> BoardLayout {
        self.rest_surfaces.append(&mut self.shell_surfaces);
        self.rest.append(&mut self.shell);
        BoardLayout {
            surfaces: self.rest_surfaces,
            targets: self.rest,
            page_canvases: Vec::new(),
        }
    }
}

/// Front-most interactive target whose painted rect contains the point.
pub fn hit_board(targets: &[BoardTarget], x: f64, y: f64) -> Option<&BoardTarget> {
    hit_board_scene(&[], targets, x, y)
}

/// Front-most interactive target whose dwell box contains the point.
///
/// The dwell box is not clipped to the screen. A dock chip's gaze target can sit below it.
pub fn hit_gaze(targets: &[BoardTarget], x: f64, y: f64) -> Option<&BoardTarget> {
    hit_gaze_scene(&[], targets, x, y)
}

/// Like [`hit_board`], but a front covering grid hides targets on pages behind it.
pub fn hit_board_scene<'a>(
    surfaces: &[BoardSurface],
    targets: &'a [BoardTarget],
    x: f64,
    y: f64,
) -> Option<&'a BoardTarget> {
    hit_scene(surfaces, targets, x, y, false, None)
}

/// Like [`hit_gaze`], with the same covering-grid occlusion as [`hit_board_scene`].
pub fn hit_gaze_scene<'a>(
    surfaces: &[BoardSurface],
    targets: &'a [BoardTarget],
    x: f64,
    y: f64,
) -> Option<&'a BoardTarget> {
    hit_gaze_scene_engaged(surfaces, targets, x, y, None)
}

/// Gaze over Gazer chrome: a cell, a covering grid, or the master page surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GazeCover {
    pub over_board: bool,
    pub over_master: bool,
}

/// Classify a gaze sample the way `PageSession::classifyGaze` does for pause.
#[must_use]
pub fn gaze_covers_board(
    surfaces: &[BoardSurface],
    targets: &[BoardTarget],
    x: f64,
    y: f64,
    master_id: &str,
) -> GazeCover {
    let hit = hit_gaze_scene(surfaces, targets, x, y);
    let over_master = hit.is_some_and(|target| target.page_id == master_id)
        || surfaces.iter().any(|surface| {
            surface.page_id == master_id && !surface.rect.is_empty() && surface.rect.contains(x, y)
        });
    let over_board = hit.is_some()
        || over_master
        || covering_surface(surfaces, x, y).is_some()
        || surfaces
            .iter()
            .any(|surface| !surface.rect.is_empty() && surface.rect.contains(x, y));
    GazeCover {
        over_board,
        over_master,
    }
}

/// Gaze hit. While scanning, a zone uses `dwell`. Once `engaged_id` matches that
/// zone (`id` or `page_id:id`), the hit is the convex hull of `dwell ∪ visual`,
/// covering the chip, the dwell box, and the gap between them. Cells keep `dwell`.
pub fn hit_gaze_scene_engaged<'a>(
    surfaces: &[BoardSurface],
    targets: &'a [BoardTarget],
    x: f64,
    y: f64,
    engaged_id: Option<&str>,
) -> Option<&'a BoardTarget> {
    hit_scene(surfaces, targets, x, y, true, engaged_id)
}

fn hit_scene<'a>(
    surfaces: &[BoardSurface],
    targets: &'a [BoardTarget],
    x: f64,
    y: f64,
    gaze: bool,
    engaged_id: Option<&str>,
) -> Option<&'a BoardTarget> {
    let cover = covering_surface(surfaces, x, y);
    let stack = page_stack_order(targets, surfaces);
    targets.iter().rev().find(|target| {
        if !target.interactive || buried_by_cover(target, cover, &stack) {
            return false;
        }
        let hit = if gaze {
            gaze_hits(target, x, y, engaged_id)
        } else {
            target.rect.contains(x, y)
        };
        if !hit {
            return false;
        }
        match target.clip {
            Some(clip) if !gaze => clip.contains(x, y),
            _ => true,
        }
    })
}

fn gaze_hits(target: &BoardTarget, x: f64, y: f64, engaged_id: Option<&str>) -> bool {
    if zone_engaged(target, engaged_id) {
        return point_in_poly(x, y, &accumulate_polygon(target));
    }
    target.dwell.contains(x, y)
}

fn zone_engaged(target: &BoardTarget, engaged_id: Option<&str>) -> bool {
    if !target.grid_id.is_empty() {
        return false;
    }
    let Some(engaged) = engaged_id.filter(|id| !id.is_empty()) else {
        return false;
    };
    engaged == target.id || engaged == format!("{}:{}", target.page_id, target.id)
}

/// Convex hull of a zone's dwell box and visual rect. Cells stay on `dwell`.
fn accumulate_polygon(target: &BoardTarget) -> Vec<(f64, f64)> {
    if !target.grid_id.is_empty() {
        return rect_poly(target.dwell);
    }
    let visual = target.rect;
    if visual.is_empty() || rects_equal(visual, target.dwell) {
        return rect_poly(if target.dwell.is_empty() {
            visual
        } else {
            target.dwell
        });
    }
    let mut pts = Vec::with_capacity(8);
    push_rect_corners(&mut pts, target.dwell);
    push_rect_corners(&mut pts, visual);
    let hull = convex_hull(pts);
    if hull.is_empty() {
        rect_poly(union_rect(target.dwell, visual))
    } else {
        hull
    }
}

fn rects_equal(a: BoardRect, b: BoardRect) -> bool {
    (a.x - b.x).abs() < 1e-9
        && (a.y - b.y).abs() < 1e-9
        && (a.w - b.w).abs() < 1e-9
        && (a.h - b.h).abs() < 1e-9
}

fn union_rect(a: BoardRect, b: BoardRect) -> BoardRect {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    BoardRect {
        x,
        y,
        w: (a.x + a.w).max(b.x + b.w) - x,
        h: (a.y + a.h).max(b.y + b.h) - y,
    }
}

fn rect_poly(rect: BoardRect) -> Vec<(f64, f64)> {
    if rect.is_empty() {
        return Vec::new();
    }
    vec![
        (rect.x, rect.y),
        (rect.x + rect.w, rect.y),
        (rect.x + rect.w, rect.y + rect.h),
        (rect.x, rect.y + rect.h),
    ]
}

fn push_rect_corners(pts: &mut Vec<(f64, f64)>, rect: BoardRect) {
    if rect.is_empty() {
        return;
    }
    pts.extend(rect_poly(rect));
}

fn convex_hull(mut pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    pts.retain(|p| p.0.is_finite() && p.1.is_finite());
    if pts.len() <= 1 {
        return pts;
    }
    pts.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    if pts.len() <= 2 {
        return pts;
    }
    let mut lower = Vec::new();
    for p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper = Vec::new();
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn cross(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn point_in_poly(x: f64, y: f64, poly: &[(f64, f64)]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut winding = 0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        if on_segment(a, b, x, y) {
            return true;
        }
        if a.1 <= y {
            if b.1 > y && cross(a, b, (x, y)) > 0.0 {
                winding += 1;
            }
        } else if b.1 <= y && cross(a, b, (x, y)) < 0.0 {
            winding -= 1;
        }
    }
    winding != 0
}

fn on_segment(a: (f64, f64), b: (f64, f64), x: f64, y: f64) -> bool {
    let cross_z = (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    if cross_z.abs() > 1e-7 {
        return false;
    }
    let dot = (x - a.0) * (b.0 - a.0) + (y - a.1) * (b.1 - a.1);
    if dot < -1e-7 {
        return false;
    }
    let len2 = (b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1);
    dot <= len2 + 1e-7
}

fn covering_surface(surfaces: &[BoardSurface], x: f64, y: f64) -> Option<&BoardSurface> {
    surfaces
        .iter()
        .rev()
        .find(|surface| surface.occludes && !surface.rect.is_empty() && surface.rect.contains(x, y))
}

fn page_stack_order(targets: &[BoardTarget], surfaces: &[BoardSurface]) -> Vec<String> {
    let mut order = Vec::new();
    let mut note = |id: &str| {
        if !id.is_empty() && !order.iter().any(|seen| seen == id) {
            order.push(id.to_string());
        }
    };
    for target in targets {
        note(&target.page_id);
    }
    for surface in surfaces {
        note(&surface.page_id);
    }
    order
}

fn buried_by_cover(target: &BoardTarget, cover: Option<&BoardSurface>, stack: &[String]) -> bool {
    let Some(cover) = cover else {
        return false;
    };
    if cover.page_id == target.page_id {
        return false;
    }
    let cover_z = stack.iter().position(|id| id == &cover.page_id);
    let target_z = stack.iter().position(|id| id == &target.page_id);
    match (cover_z, target_z) {
        (Some(cover_z), Some(target_z)) => cover_z > target_z,
        _ => false,
    }
}

struct Place<'a> {
    screen: BoardScreen,
    shown: &'a [i32],
    props: &'a dyn Fn(&str) -> bool,
    dwell_suspended: bool,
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

#[derive(Clone, Copy)]
struct Walk {
    shell: bool,
    nested: bool,
    clip: Option<BoardRect>,
    scroll_chrome: Option<ScrollMetrics>,
}

#[derive(Clone, Copy)]
struct ScrollMetrics {
    offset: i32,
    visible: i32,
    total: i32,
}

impl ScrollMetrics {
    fn max_offset(self) -> i32 {
        (self.total - self.visible.max(0)).max(0)
    }
}

fn walk_grid(
    page: &PageDocument,
    grid: &PageGrid,
    bounds: BoardRect,
    place: &Place<'_>,
    walk: Walk,
    paint: &mut Paint,
) {
    if !layers_visible(&grid.layers, place.shown) {
        return;
    }
    let shell = walk.shell || grid.shell;
    let nested = walk.nested;
    let clip = walk.clip;
    let visible = match clip {
        Some(clip) => bounds.intersect(clip),
        None => bounds,
    };
    if clip.is_some() && visible.is_empty() {
        return;
    }
    let styled = grid.style.has_any() || !grid.style_id.is_empty();
    if !nested || styled {
        let chrome = resolved_grid_chrome(page, &grid.style_id, &grid.style);
        paint.push_surface(
            shell,
            BoardSurface {
                page_id: page.id.clone(),
                grid_id: grid.id.clone(),
                rect: visible,
                background: chrome.background,
                border_color: chrome.border,
                radius: chrome.radius,
                thickness: chrome.thickness,
                shell,
                clip,
                occludes: true,
                blur: chrome.blur,
                drawer_motion: grid.drawer_motion,
                auto_close: grid.auto_close || page.auto_close,
            },
        );
    }
    let fit = if grid.scroll {
        None
    } else {
        scroll_fit(grid, bounds, place.screen)
    };
    let placed = if let Some(columns) = fit.as_ref().and_then(|fit| fit.columns.as_ref()) {
        let mut fitted = grid.clone();
        fitted.column_tracks = columns.clone();
        fitted
    } else {
        grid.clone()
    };
    let Some(mesh) = grid_mesh(&placed, bounds, place.screen) else {
        return;
    };
    let child_clip = if grid.scroll { Some(visible) } else { clip };
    let chrome = walk.scroll_chrome.or(fit.as_ref().map(|fit| fit.metrics));
    for cell in &placed.cells {
        if !prop_visible(&cell.leaf.visible_when, place.props) {
            continue;
        }
        let full = mesh.slot(cell.row, cell.col, cell.row_span, cell.col_span);
        if full.w <= 0.0 || full.h <= 0.0 {
            continue;
        }
        let rect = match child_clip {
            Some(clip) => full.intersect(clip),
            None => full,
        };
        if rect.is_empty() {
            continue;
        }
        let slice = child_clip.filter(|_| sliced_by_clip(full, rect));
        let mut target = target_from_leaf(
            &cell.leaf,
            rect,
            rect,
            page,
            TargetPlace {
                shell,
                clip: slice,
                dwell_suspended: place.dwell_suspended,
                grid_id: &placed.id,
                drawer_motion: grid.drawer_motion,
                auto_close: grid.auto_close || page.auto_close,
            },
        );
        if let Some(metrics) = chrome {
            stamp_scroll_chrome(&mut target, metrics);
        }
        paint.push(shell, target);
    }
    for (index, sub) in placed.sub_grids.iter().enumerate() {
        if !layers_visible(&sub.layers, place.shown) {
            continue;
        }
        let slot = mesh.slot(sub.row, sub.col, sub.row_span, sub.col_span);
        if let Some(clip) = child_clip {
            if slot.intersect(clip).is_empty() {
                continue;
            }
        }
        let child_chrome = if fit.as_ref().is_some_and(|fit| fit.chrome.contains(&index)) {
            fit.as_ref().map(|fit| fit.metrics)
        } else {
            walk.scroll_chrome
        };
        walk_grid(
            page,
            sub,
            slot,
            place,
            Walk {
                shell,
                nested: true,
                clip: child_clip,
                scroll_chrome: child_chrome,
            },
            paint,
        );
    }
}

fn sliced_by_clip(full: BoardRect, shown: BoardRect) -> bool {
    if shown.is_empty() {
        return false;
    }
    (shown.y - full.y).abs() > 0.5
        || (shown.h - full.h).abs() > 0.5
        || (shown.x - full.x).abs() > 0.5
        || (shown.w - full.w).abs() > 0.5
}

struct TargetPlace<'a> {
    shell: bool,
    clip: Option<BoardRect>,
    dwell_suspended: bool,
    grid_id: &'a str,
    drawer_motion: bool,
    auto_close: bool,
}

fn target_from_leaf(
    leaf: &super::types::PageLeaf,
    rect: BoardRect,
    dwell: BoardRect,
    page: &PageDocument,
    place: TargetPlace<'_>,
) -> BoardTarget {
    let shell = place.shell;
    let clip = place.clip;
    let dwell_suspended = place.dwell_suspended;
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
    } else if leaf.icon.is_empty() && leaf.is_interactive() {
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
        interactive: leaf.is_interactive() && !(dwell_suspended && !leaf.suspend_exempt),
        background: chrome.background,
        foreground: chrome.foreground.clone(),
        page_id: page.id.clone(),
        effects,
        icon: leaf.icon.clone(),
        bind: leaf.active_state.clone(),
        setting_key: leaf.setting_key.clone(),
        clip,
        suspend_exempt: leaf.suspend_exempt,
        shell,
        border_color: chrome.border,
        radius: chrome.radius,
        thickness: chrome.thickness,
        blur: chrome.blur,
        caption: leaf.caption.clone(),
        role: leaf.role.clone(),
        text_style: leaf.text_style.clone(),
        icon_tint: chrome.foreground.clone(),
        icon_placement: icon_placement(leaf),
        progress_color: chrome.progress_color,
        grid_id: place.grid_id.to_string(),
        progress_style: chrome.progress_style,
        dwell_grace: timing.dwell_grace,
        drawer_motion: place.drawer_motion,
        auto_close: place.auto_close,
        actions: leaf.actions.clone(),
        phases: leaf.phases.clone(),
        action_loop: leaf.action_loop,
    }
}

fn icon_placement(leaf: &super::types::PageLeaf) -> String {
    if leaf.icon.is_empty() {
        return String::new();
    }
    let style = leaf.text_style.trim().to_ascii_lowercase();
    if style == "row" || style == "title" {
        return "left".to_string();
    }
    if leaf.label.is_empty() {
        "center".to_string()
    } else {
        "above".to_string()
    }
}

/// Effects the live board can run for these actions, in authored order.
pub fn effects_of(page_id: &str, actions: &[PageAction]) -> Vec<BoardEffect> {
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
            ActionType::LeftDrag => effects.push(BoardEffect::LeftDrag {
                drag_to: action.drag_to,
                gaze: action.move_mode == MoveMode::Gaze,
            }),
            ActionType::Ahk => effects.push(BoardEffect::Ahk(action.ahk_source.clone())),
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
        "leftShift" => BoardEffect::Mod("Shift".to_string()),
        "rightShift" => BoardEffect::Mod("RShift".to_string()),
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
    metrics: (f64, f64),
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
    let dwell = place_rect(visual, zone.anchor, &offset, size, metrics);
    if dwell.w <= 0.0 || dwell.h <= 0.0 {
        visual
    } else {
        dwell
    }
}

fn named_chrome(page: &PageDocument, style_id: &str, inline: &PageChrome) -> PageChrome {
    match page.styles.iter().find(|(id, _)| id == style_id) {
        Some((_, named)) => named.with_overrides(inline),
        None => inline.clone(),
    }
}

fn resolved_chrome(page: &PageDocument, style_id: &str, inline: &PageChrome) -> PageChrome {
    page.style
        .with_overrides(&named_chrome(page, style_id, inline))
}

fn resolved_grid_chrome(page: &PageDocument, style_id: &str, inline: &PageChrome) -> PageChrome {
    resolved_chrome(page, style_id, inline).without_item_paint()
}

fn layers_visible(item: &[i32], shown: &[i32]) -> bool {
    let item = normalized_layers(item);
    let shown = normalized_layers(shown);
    item.iter().any(|layer| shown.contains(layer))
}

fn grid_bounds(grid: &PageGrid, screen: BoardScreen) -> BoardRect {
    let mut size = grid.size.clone();
    if !size.is_set() {
        size.x = PageDim::pixels(600.0);
        size.y = PageDim::pixels(400.0);
    }
    let bounds = if grid.desktop_mode {
        screen.desktop_rect()
    } else {
        screen.screen_rect()
    };
    place_rect(
        bounds,
        grid.anchor,
        &grid.offset,
        &size,
        (bounds.w, bounds.h),
    )
}

fn place_rect(
    bounds: BoardRect,
    anchor: PageAnchor,
    offset: &PageDimPair,
    size: &PageDimPair,
    metrics: (f64, f64),
) -> BoardRect {
    let sw = if metrics.0 > 0.0 { metrics.0 } else { bounds.w };
    let sh = if metrics.1 > 0.0 { metrics.1 } else { bounds.h };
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

fn is_scroll_chrome_role(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "scrollbar" | "scrollup" | "scrolldown"
    )
}

fn contains_scroll_chrome(grid: &PageGrid) -> bool {
    grid.cells
        .iter()
        .any(|cell| is_scroll_chrome_role(&cell.leaf.role))
        || grid.sub_grids.iter().any(contains_scroll_chrome)
}

fn scroll_content_height(grid: &PageGrid, slot: BoardRect, screen: BoardScreen) -> f64 {
    let rows = grid.rows.max(1) as usize;
    let gap = grid.gap_px.max(0) as f64;
    let margin = grid.margin_px.max(0) as f64;
    if slot.h <= 0.0 {
        return 0.0;
    }
    let inner = slot.h - 2.0 * margin - gap * (rows as f64 - 1.0);
    if inner <= 0.0 {
        return slot.h;
    }
    let (sw, sh) = screen_metrics(screen, slot);
    let sizes = resolve_tracks(
        &pad_tracks(&grid.row_tracks, rows),
        inner,
        inner,
        inner,
        sw,
        sh,
        true,
    );
    2.0 * margin + gap * (rows as f64 - 1.0) + sizes.iter().sum::<f64>()
}

fn scroll_metrics(grid: &PageGrid, slot: BoardRect, screen: BoardScreen) -> ScrollMetrics {
    let visible = slot.h.round().max(0.0) as i32;
    let total = scroll_content_height(grid, slot, screen).round().max(0.0) as i32;
    let max_off = (total - visible).max(0);
    ScrollMetrics {
        offset: grid.scroll_offset.clamp(0, max_off),
        visible,
        total,
    }
}

struct ScrollFit {
    metrics: ScrollMetrics,
    chrome: Vec<usize>,
    columns: Option<Vec<PageTrackSize>>,
}

fn scroll_fit(grid: &PageGrid, slot: BoardRect, screen: BoardScreen) -> Option<ScrollFit> {
    if grid.scroll {
        return None;
    }
    let scrolling = grid.sub_grids.iter().find(|sub| sub.scroll)?;
    let mut columns = grid.column_tracks.clone();
    while columns.len() < grid.columns.max(1) as usize {
        columns.push(PageTrackSize::star(1.0));
    }
    let mut chrome = Vec::new();
    for (index, sub) in grid.sub_grids.iter().enumerate() {
        if sub.scroll || !contains_scroll_chrome(sub) {
            continue;
        }
        chrome.push(index);
        let end = (sub.col + sub.col_span.max(1)).min(columns.len() as i32);
        for col in sub.col.max(0)..end {
            columns[col as usize] = PageTrackSize::from_dim(PageDim::pixels(0.0));
        }
    }
    if chrome.is_empty() {
        return None;
    }
    let mesh = grid_mesh(grid, slot, screen)?;
    let child_slot = mesh.slot(
        scrolling.row,
        scrolling.col,
        scrolling.row_span,
        scrolling.col_span,
    );
    let metrics = scroll_metrics(scrolling, child_slot, screen);
    Some(ScrollFit {
        metrics,
        chrome,
        columns: (metrics.total <= metrics.visible).then_some(columns),
    })
}

fn stamp_scroll_chrome(target: &mut BoardTarget, metrics: ScrollMetrics) {
    let role = target.role.trim().to_ascii_lowercase();
    if role == "scrollbar" {
        target.caption = format!("{},{},{}", metrics.offset, metrics.visible, metrics.total);
        return;
    }
    let idle = (role == "scrollup" && metrics.offset <= 0)
        || (role == "scrolldown" && metrics.offset >= metrics.max_offset());
    if !idle {
        return;
    }
    target.interactive = false;
    target.actions.clear();
    target.phases.clear();
    target.effects.clear();
    target.role = "label".to_string();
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
    use crate::page::{load_page_file, load_page_xml};
    use std::path::PathBuf;

    fn screen() -> BoardScreen {
        BoardScreen::new(1920.0, 1080.0)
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
        assert_eq!(
            by_id(&speak, "shift").effects,
            vec![BoardEffect::Mod("Shift".to_string())]
        );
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

    fn load_layout(file: &str) -> PageDocument {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../resources/layouts/{file}"));
        load_page_file(&path).unwrap()
    }

    fn work_screen() -> BoardScreen {
        BoardScreen::new(1920.0, 1080.0).with_work_area(BoardRect {
            x: 0.0,
            y: 0.0,
            w: 1920.0,
            h: 1040.0,
        })
    }

    #[test]
    fn desktop_mode_places_inside_the_work_area() {
        let compose = load_layout("compose.xml");
        let full = layout_scene(&compose, screen(), &compose.show_layers, &|_| false, false);
        let inset = layout_scene(
            &compose,
            work_screen(),
            &compose.show_layers,
            &|_| false,
            false,
        );
        let full_board = full
            .surfaces
            .iter()
            .find(|surface| surface.grid_id == "board")
            .unwrap();
        let inset_board = inset
            .surfaces
            .iter()
            .find(|surface| surface.grid_id == "board")
            .unwrap();
        near(full_board.rect.h, 1080.0);
        near(inset_board.rect.h, 1040.0);
        near(inset_board.rect.y + inset_board.rect.h, 1040.0);
        assert!(inset_board.rect.y + inset_board.rect.h <= 1040.0 + 1e-6);

        let settings = load_layout("main_settings_host.xml");
        let host = layout_scene(
            &settings,
            work_screen(),
            &settings.show_layers,
            &|_| false,
            false,
        );
        let board = host
            .surfaces
            .iter()
            .find(|surface| surface.grid_id == "board")
            .unwrap();
        near(board.rect.h, 1040.0);
        near(board.rect.y, 0.0);
    }

    #[test]
    fn page_style_inherits_then_yields_to_named_and_inline() {
        let xml = r##"
            <Page id="inherit" background="#112233" foreground="#abcdef" radius="12" thickness="3">
              <Style id="chip" background="#445566" radius="4"/>
              <Grid id="board" rows="1" columns="3" size="300,100">
                <Button id="plain" label="Plain"/>
                <Button id="named" style="chip" label="Named"/>
                <Button id="inline" style="chip" label="Inline" background="#778899" radius="1"/>
              </Grid>
            </Page>
        "##;
        let page = crate::page::load_page_xml(xml).unwrap();
        let targets = layout_page(&page, screen(), &page.show_layers);
        let plain = by_id(&targets, "plain");
        assert_eq!(plain.background, "#112233");
        assert_eq!(plain.foreground, "#abcdef");
        let named = by_id(&targets, "named");
        assert_eq!(named.background, "#445566");
        assert_eq!(named.foreground, "#abcdef");
        let inline = by_id(&targets, "inline");
        assert_eq!(inline.background, "#778899");
        let layout = layout_scene(&page, screen(), &page.show_layers, &|_| false, false);
        let board = layout
            .surfaces
            .iter()
            .find(|surface| surface.grid_id == "board")
            .unwrap();
        assert_eq!(board.background, "#112233");
        assert_eq!(
            board.radius.as_ref().map(|radius| radius.values.as_slice()),
            Some(&[12.0][..])
        );
    }

    #[test]
    fn shipped_layouts_emit_non_shell_surfaces_before_shell() {
        for file in ["main.xml", "compose.xml", "main_settings_host.xml"] {
            let page = load_layout(file);
            let layout = layout_scene(&page, screen(), &page.show_layers, &|_| false, false);
            if file == "main.xml" {
                assert!(
                    layout.surfaces.is_empty(),
                    "main.xml layer 1 paints chips, not a page box"
                );
            } else {
                assert!(
                    layout
                        .surfaces
                        .iter()
                        .any(|surface| surface.grid_id == "board"),
                    "{file} emitted no grid surface"
                );
            }
            let mut seen_shell = false;
            for surface in &layout.surfaces {
                if surface.shell {
                    seen_shell = true;
                } else {
                    assert!(!seen_shell, "{file} painted a rest surface after shell");
                }
            }
            let mut seen_shell_target = false;
            for target in &layout.targets {
                if target.shell {
                    seen_shell_target = true;
                } else {
                    assert!(
                        !seen_shell_target,
                        "{file} painted a rest target after shell"
                    );
                }
            }
        }
        let main = load_layout("main.xml");
        let dock = layout_scene(&main, screen(), &[2], &|_| false, false);
        assert!(dock
            .surfaces
            .iter()
            .any(|surface| surface.grid_id == "drawer" && surface.shell));
        assert!(dock
            .targets
            .iter()
            .any(|target| target.id == "hide" && target.shell));
        let compose = load_layout("compose.xml");
        let speak = layout_scene(&compose, screen(), &compose.show_layers, &|_| false, false);
        assert!(speak
            .surfaces
            .iter()
            .any(|surface| surface.grid_id == "board" && !surface.shell));
        assert!(
            speak
                .surfaces
                .iter()
                .filter(|s| !s.grid_id.is_empty())
                .count()
                >= 1
        );
    }

    #[test]
    fn covering_grid_blocks_hits_on_the_page_behind() {
        let back = BoardTarget {
            id: "under".into(),
            label: "under".into(),
            rect: BoardRect {
                x: 100.0,
                y: 100.0,
                w: 200.0,
                h: 200.0,
            },
            interactive: true,
            background: String::new(),
            foreground: String::new(),
            dwell: BoardRect {
                x: 100.0,
                y: 100.0,
                w: 200.0,
                h: 200.0,
            },
            scan_ms: None,
            activation: None,
            page_id: "back".into(),
            effects: Vec::new(),
            icon: String::new(),
            bind: String::new(),
            setting_key: String::new(),
            clip: None,
            suspend_exempt: false,
            shell: false,
            border_color: String::new(),
            radius: None,
            thickness: None,
            blur: None,
            caption: String::new(),
            role: String::new(),
            text_style: String::new(),
            icon_tint: String::new(),
            icon_placement: String::new(),
            progress_color: String::new(),
            grid_id: String::new(),
            progress_style: None,
            dwell_grace: None,
            drawer_motion: false,
            auto_close: false,
            actions: Vec::new(),
            phases: Vec::new(),
            action_loop: false,
        };
        let front = BoardSurface {
            page_id: "front".into(),
            grid_id: "board".into(),
            rect: BoardRect {
                x: 50.0,
                y: 50.0,
                w: 400.0,
                h: 400.0,
            },
            background: "#ff000000".into(),
            border_color: String::new(),
            radius: None,
            thickness: None,
            shell: false,
            clip: None,
            occludes: true,
            blur: None,
            drawer_motion: false,
            auto_close: false,
        };
        let targets = [back];
        let surfaces = [front];
        assert!(hit_board(&targets, 150.0, 150.0).is_some());
        assert!(hit_board_scene(&surfaces, &targets, 150.0, 150.0).is_none());
        assert!(hit_gaze_scene(&surfaces, &targets, 150.0, 150.0).is_none());
        assert!(hit_board_scene(&surfaces, &targets, 10.0, 10.0).is_none());
        let cover = gaze_covers_board(&surfaces, &targets, 150.0, 150.0, "front");
        assert!(cover.over_board);
        assert!(cover.over_master);
        let miss = gaze_covers_board(&surfaces, &targets, 10.0, 10.0, "front");
        assert!(!miss.over_board);
        assert!(!miss.over_master);
    }

    #[test]
    fn scrolled_cells_carry_the_slot_clip() {
        let page = load_layout("main_settings_dwell.xml");
        let layout = layout_scene(&page, screen(), &page.show_layers, &|_| false, false);
        let clipped: Vec<_> = layout
            .targets
            .iter()
            .filter(|target| target.clip.is_some())
            .collect();
        assert!(
            !clipped.is_empty(),
            "settings dwell scroller should slice at least one cell"
        );
        for target in clipped {
            let clip = target.clip.unwrap();
            assert!(target.rect.y + 1e-6 >= clip.y);
            assert!(target.rect.y + target.rect.h <= clip.y + clip.h + 1e-6);
        }
        let board = layout
            .surfaces
            .iter()
            .find(|surface| surface.grid_id == "board")
            .unwrap();
        assert!(board.rect.h > 0.0);
    }

    #[test]
    fn page_box_expands_css_corners_and_edges() {
        let one = PageBox { values: vec![12.0] };
        assert_eq!(one.corners(), [12.0, 12.0, 12.0, 12.0]);
        let two = PageBox {
            values: vec![8.0, 2.0],
        };
        assert_eq!(two.corners(), [8.0, 2.0, 8.0, 2.0]);
        let four = PageBox {
            values: vec![900.0, 900.0, 0.0, 0.0],
        };
        assert_eq!(four.corners(), [900.0, 900.0, 0.0, 0.0]);
        assert_eq!(
            crate::page::resolved_corners(None, 8.0),
            [8.0, 8.0, 8.0, 8.0]
        );
        assert_eq!(
            crate::page::resolved_edges(Some(&two), 1.0),
            [8.0, 2.0, 8.0, 2.0]
        );
    }

    #[test]
    fn shipped_layouts_propagate_style_role_and_chrome() {
        let main = load_layout("main.xml");
        let dock = layout_scene(&main, screen(), &[1], &|_| false, false);
        let show = by_id(&dock.targets, "show");
        assert_eq!(show.icon, "menu");
        assert_eq!(show.icon_placement, "above");
        assert_eq!(
            show.radius.as_ref().map(|radius| radius.corners()),
            Some([900.0, 900.0, 0.0, 0.0])
        );
        assert_eq!(show.blur, Some(15.0));
        assert!(
            dock.surfaces
                .iter()
                .all(|surface| !surface.grid_id.is_empty()),
            "main.xml must not emit a painted page background"
        );
        assert_eq!(
            dock.page_canvases
                .iter()
                .find(|(id, _)| id == "main")
                .map(|(_, token)| token.as_str()),
            Some("#aa000000")
        );
        assert_eq!(main.style.blur, Some(15.0));
        assert_eq!(
            main.style
                .radius
                .as_ref()
                .map(|radius| radius.values.as_slice()),
            Some(&[16.0][..])
        );

        let compose = load_layout("compose.xml");
        let speak = layout_scene(&compose, screen(), &compose.show_layers, &|_| false, false);
        let key = speak
            .targets
            .iter()
            .find(|target| target.text_style.eq_ignore_ascii_case("key") && target.label == "q")
            .unwrap();
        assert_eq!(key.text_style, "key");
        let shift = by_id(&speak.targets, "shift");
        assert_eq!(shift.bind, "mod.shift");
        assert_eq!(shift.icon_placement, "center");
        let phrase = by_id(&speak.targets, "phrase");
        assert_eq!(phrase.role, "display");
        assert_eq!(phrase.text_style, "body");
        let group = speak
            .surfaces
            .iter()
            .find(|surface| surface.grid_id == "soundboard")
            .unwrap();
        assert_eq!(group.background, "bg95");
        assert_eq!(
            group.radius.as_ref().map(|radius| radius.first()),
            Some(16.0)
        );

        let theme = load_layout("main_settings_theme.xml");
        let board = layout_scene(&theme, screen(), &theme.show_layers, &|_| false, false);
        let dark = by_id(&board.targets, "dark");
        assert_eq!(dark.role, "choice");
        assert_eq!(dark.bind, "theme.dark");
        assert_eq!(
            dark.radius.as_ref().map(|radius| radius.corners()),
            Some([0.0, 10.0, 10.0, 0.0])
        );
        let swatch = by_id(&board.targets, "tint_primary");
        assert_eq!(swatch.role, "swatch");
        let toggle = by_id(&board.targets, "hv_custom");
        assert_eq!(toggle.role, "toggle");
        let scroll = board
            .targets
            .iter()
            .find(|target| target.role == "scrollbar")
            .unwrap();
        assert_eq!(scroll.caption.split(',').count(), 3);
        let parts: Vec<i32> = scroll
            .caption
            .split(',')
            .filter_map(|part| part.parse().ok())
            .collect();
        assert_eq!(parts.len(), 3);
        assert!(parts[1] > 1);
        assert!(parts[2] >= parts[1]);
        let title = by_id(&board.targets, "page_title");
        assert_eq!(title.role, "label");
        assert_eq!(title.text_style, "title");
        assert_eq!(title.caption, "Background, accent, and progress");
        let spec = ScrollBarSpec::parse(&scroll.caption);
        assert_eq!(spec.offset, parts[0]);
        assert_eq!(spec.visible, parts[1]);
        assert_eq!(spec.total, parts[2]);
        let vis = scrollbar_visual(scroll.rect, spec, None);
        assert!(vis.track.h >= vis.thumb.h);
        assert!(vis.thumb.w > 0.0);

        let dwell = load_layout("main_settings_dwell.xml");
        let settings = layout_scene(&dwell, screen(), &dwell.show_layers, &|_| false, false);
        assert!(settings.targets.iter().any(|target| target.role == "toggle"
            || target.role == "choice"
            || !target.caption.is_empty()));
        for file in [
            "main.xml",
            "compose.xml",
            "main_settings_theme.xml",
            "example_gamepad.xml",
            "qwerty_main.xml",
        ] {
            let page = load_layout(file);
            let layout = layout_scene(&page, screen(), &page.show_layers, &|_| false, false);
            for target in &layout.targets {
                if !target.icon.is_empty() {
                    assert!(
                        matches!(target.icon_placement.as_str(), "center" | "left" | "above"),
                        "{file} {} placement {}",
                        target.id,
                        target.icon_placement
                    );
                }
            }
        }
        let pad = load_layout("example_gamepad.xml");
        let gamepad = layout_scene(&pad, screen(), &pad.show_layers, &|_| false, false);
        assert!(gamepad
            .targets
            .iter()
            .any(|target| target.background == "teal70"));
    }

    #[test]
    fn main_layer_one_emits_no_page_background_surface() {
        let main = load_layout("main.xml");
        let dock = layout_scene(&main, screen(), &[1], &|_| false, false);
        assert!(
            dock.surfaces.is_empty(),
            "layer 1 dock chips sit on the desktop; Page background is canvas only"
        );
        assert_eq!(
            dock.page_canvases,
            vec![("main".to_string(), "#aa000000".to_string())]
        );
    }

    #[test]
    fn empty_label_cells_do_not_paint_their_id() {
        let page = load_page_xml(
            r#"<Page id="p"><Grid><Button id="sb_1_2" role="label"/><Button id="go" label="Go"/></Grid></Page>"#,
        )
        .unwrap();
        let layout = layout_scene(&page, screen(), &page.show_layers, &|_| false, false);
        assert_eq!(by_id(&layout.targets, "sb_1_2").label, "");
        assert_eq!(by_id(&layout.targets, "go").label, "Go");
    }

    #[test]
    fn engaged_dock_chips_hit_the_visual_and_the_gap() {
        let main = load_layout("main.xml");
        let dock = layout_scene(&main, screen(), &[1], &|_| false, false);
        for id in ["show", "sleep", "rescue"] {
            let chip = by_id(&dock.targets, id);
            let dwell_pt = (
                chip.dwell.x + chip.dwell.w * 0.5,
                chip.dwell.y + chip.dwell.h * 0.5,
            );
            let visual_pt = (
                chip.rect.x + chip.rect.w * 0.5,
                chip.rect.y + chip.rect.h * 0.5,
            );
            let gap_pt = (
                chip.rect.x + chip.rect.w * 0.5,
                (chip.rect.y + chip.rect.h + chip.dwell.y) * 0.5,
            );
            assert!(
                chip.dwell.y > chip.rect.y + chip.rect.h,
                "{id} dwell should sit below the visual chip"
            );

            assert_eq!(
                hit_gaze_scene(&dock.surfaces, &dock.targets, dwell_pt.0, dwell_pt.1)
                    .map(|hit| hit.id.as_str()),
                Some(id),
                "{id} dwell must hit while scanning"
            );
            assert!(
                hit_gaze_scene(&dock.surfaces, &dock.targets, visual_pt.0, visual_pt.1).is_none(),
                "{id} visual must miss while scanning"
            );
            assert!(
                hit_gaze_scene(&dock.surfaces, &dock.targets, gap_pt.0, gap_pt.1).is_none(),
                "{id} gap must miss while scanning"
            );

            let engaged = Some(id);
            assert_eq!(
                hit_gaze_scene_engaged(
                    &dock.surfaces,
                    &dock.targets,
                    dwell_pt.0,
                    dwell_pt.1,
                    engaged
                )
                .map(|hit| hit.id.as_str()),
                Some(id),
                "{id} dwell must hit when engaged"
            );
            assert_eq!(
                hit_gaze_scene_engaged(
                    &dock.surfaces,
                    &dock.targets,
                    visual_pt.0,
                    visual_pt.1,
                    engaged
                )
                .map(|hit| hit.id.as_str()),
                Some(id),
                "{id} visual must hit when engaged"
            );
            assert_eq!(
                hit_gaze_scene_engaged(&dock.surfaces, &dock.targets, gap_pt.0, gap_pt.1, engaged)
                    .map(|hit| hit.id.as_str()),
                Some(id),
                "{id} gap must hit when engaged"
            );
        }
    }
}
