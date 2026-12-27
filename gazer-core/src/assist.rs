//! Assist overlay geometry and state machines.
//!
//! Hit-testing, scroll ramps, mag-pick mapping, gaze-follow stickiness, and
//! status-overlay rules match the Qt `assist/` and `ui/` overlays. Injection
//! and painting stay with the caller.

use crate::page::{DwellStateMachine, GraceResult, InvalidGazeGrace, ZoomMode};

/// ComboMouse command slices. Look-to pies store a slot index instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ComboSlice {
    Right = 0,
    Move = 1,
    Cancel = 2,
    Drag = 3,
    Left = 4,
}

impl ComboSlice {
    pub fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::Right),
            1 => Some(Self::Move),
            2 => Some(Self::Cancel),
            3 => Some(Self::Drag),
            4 => Some(Self::Left),
            _ => None,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Right => "mouseRightClick",
            Self::Move => "mouseMove",
            Self::Cancel => "close",
            Self::Drag => "mouseLeftDrag",
            Self::Left => "mouseLeftClick",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "Right",
            Self::Move => "Move",
            Self::Cancel => "Cancel",
            Self::Drag => "Drag",
            Self::Left => "Left",
        }
    }
}

/// Which annulus a gaze sample landed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PieBand {
    #[default]
    None,
    Deadzone,
    Drift,
    Slice,
}

/// Result of one pie hit-test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PieHit {
    pub band: PieBand,
    /// `ComboSlice` id, or a look-to slot index, when `band` is `Slice`.
    pub wedge: i32,
}

/// One command button: polar annulus sector, clockwise from 12 o'clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PieWedge {
    pub id: i32,
    pub inner: f64,
    pub outer: f64,
    pub start_cw: f64,
    pub span_deg: f64,
}

/// Packed pie used by ComboMouse and look-to hub menus.
#[derive(Debug, Clone, PartialEq)]
pub struct PieLayout {
    pub deadzone: f64,
    pub ring_outer: f64,
    pub pie_outer: f64,
    pub arc_start_deg: f64,
    pub arc_span_deg: f64,
    pub wedges: Vec<PieWedge>,
}

impl Default for PieLayout {
    fn default() -> Self {
        Self {
            deadzone: HOLE_RADIUS_PX,
            ring_outer: RING_OUTER_PX,
            pie_outer: PIE_OUTER_PX,
            arc_start_deg: 0.0,
            arc_span_deg: 360.0,
            wedges: Vec::new(),
        }
    }
}

pub const SLICE_COUNT: usize = 5;
pub const MAX_WEDGE_COUNT: usize = 7;
pub const CORNER_OUTER_SCALE: f64 = 2.0;
pub const MIN_INNER_RADIUS_PX: f64 = 20.0;
pub const MAX_INNER_RADIUS_PX: f64 = 200.0;
pub const MIN_SHARED_RADIUS_PX: f64 = 60.0;
pub const MAX_SHARED_RADIUS_PX: f64 = 400.0;
pub const MIN_OUTER_RADIUS_PX: f64 = 120.0;
pub const MAX_OUTER_RADIUS_PX: f64 = 600.0;
pub const HOLE_RADIUS_PX: f64 = 40.0;
pub const RING_OUTER_PX: f64 = 100.0;
pub const PIE_OUTER_PX: f64 = 200.0;
const MIN_INNER_THICKNESS_PX: f64 = 20.0;
const MIN_OUTER_THICKNESS_PX: f64 = 40.0;

/// Screen region that packs a pie against an edge or corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum PieRegion {
    Full = 0,
    Left = 1,
    Right = 2,
    Top = 3,
    Bottom = 4,
    Tl = 5,
    Tr = 6,
    Br = 7,
    Bl = 8,
}

const REGION_ARC: [(f64, f64); 9] = [
    (0.0, 360.0),
    (0.0, 180.0),
    (180.0, 180.0),
    (90.0, 180.0),
    (270.0, 180.0),
    (90.0, 90.0),
    (180.0, 90.0),
    (270.0, 90.0),
    (0.0, 90.0),
];

struct ComboPack {
    fill_start_deg: f64,
    clockwise: bool,
    outer_scale: f64,
    order: [ComboSlice; SLICE_COUNT],
}

const COMBO_PACK: [ComboPack; 9] = [
    ComboPack {
        fill_start_deg: 0.0,
        clockwise: true,
        outer_scale: 1.0,
        order: [
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
            ComboSlice::Left,
            ComboSlice::Right,
        ],
    },
    ComboPack {
        fill_start_deg: 0.0,
        clockwise: true,
        outer_scale: 1.0,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
    ComboPack {
        fill_start_deg: 0.0,
        clockwise: false,
        outer_scale: 1.0,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
    ComboPack {
        fill_start_deg: 270.0,
        clockwise: false,
        outer_scale: 1.0,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
    ComboPack {
        fill_start_deg: 270.0,
        clockwise: true,
        outer_scale: 1.0,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
    ComboPack {
        fill_start_deg: 180.0,
        clockwise: false,
        outer_scale: CORNER_OUTER_SCALE,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
    ComboPack {
        fill_start_deg: 270.0,
        clockwise: false,
        outer_scale: CORNER_OUTER_SCALE,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
    ComboPack {
        fill_start_deg: 270.0,
        clockwise: true,
        outer_scale: CORNER_OUTER_SCALE,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
    ComboPack {
        fill_start_deg: 0.0,
        clockwise: true,
        outer_scale: CORNER_OUTER_SCALE,
        order: [
            ComboSlice::Left,
            ComboSlice::Right,
            ComboSlice::Drag,
            ComboSlice::Move,
            ComboSlice::Cancel,
        ],
    },
];

/// Axis-aligned screen rect in the same space as gaze samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AssistRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl AssistRect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn left(self) -> f64 {
        self.x
    }

    pub fn top(self) -> f64 {
        self.y
    }

    pub fn right(self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(self) -> f64 {
        self.y + self.h
    }

    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

/// Inclusive pixel rect, matching `QRect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl PixelRect {
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    pub fn right(self) -> i32 {
        self.left + self.width - 1
    }

    pub fn bottom(self) -> i32 {
        self.top + self.height - 1
    }

    pub fn is_empty(self) -> bool {
        self.width < 1 || self.height < 1
    }

    pub fn contains_point(self, x: i32, y: i32) -> bool {
        x >= self.left && y >= self.top && x <= self.right() && y <= self.bottom()
    }
}

/// Wrap degrees into `[0, 360)`.
pub fn wrap360(mut deg: f64) -> f64 {
    while deg < 0.0 {
        deg += 360.0;
    }
    while deg >= 360.0 {
        deg -= 360.0;
    }
    deg
}

/// 0° at 12 o'clock, increasing clockwise, in `[0, 360)`.
pub fn clockwise_from_top_deg(gaze_x: f64, gaze_y: f64, origin_x: f64, origin_y: f64) -> f64 {
    wrap360((gaze_y - origin_y).atan2(gaze_x - origin_x).to_degrees() + 90.0)
}

/// Snap a gaze offset to one of eight unit steps (E/SE/S/SW/W/NW/N/NE).
pub fn snap8(dx: f64, dy: f64) -> (i32, i32) {
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.01 {
        return (0, 0);
    }
    let ang = dy.atan2(dx);
    let mut oct = (ang / 45.0_f64.to_radians()).round() as i32;
    oct = ((oct % 8) + 8) % 8;
    const STEP_X: [i32; 8] = [1, 1, 0, -1, -1, -1, 0, 1];
    const STEP_Y: [i32; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
    (STEP_X[oct as usize], STEP_Y[oct as usize])
}

/// Point on a ray from `origin`, clockwise from 12 o'clock.
pub fn point_on_ray(
    origin_x: f64,
    origin_y: f64,
    clockwise_from_top: f64,
    radius: f64,
) -> (f64, f64) {
    let rad = (clockwise_from_top - 90.0).to_radians();
    (origin_x + rad.cos() * radius, origin_y + rad.sin() * radius)
}

/// Clamp ComboMouse / look-to pie radii the same way Qt does.
pub fn clamp_pie_radii(inner: &mut f64, shared: &mut f64, outer: &mut f64) {
    *inner = inner.clamp(MIN_INNER_RADIUS_PX, MAX_INNER_RADIUS_PX);
    *shared = shared.clamp(MIN_SHARED_RADIUS_PX, MAX_SHARED_RADIUS_PX);
    *outer = outer.clamp(MIN_OUTER_RADIUS_PX, MAX_OUTER_RADIUS_PX);
    if *shared < *inner + MIN_INNER_THICKNESS_PX {
        *shared = MAX_SHARED_RADIUS_PX.min(*inner + MIN_INNER_THICKNESS_PX);
    }
    if *outer < *shared + MIN_OUTER_THICKNESS_PX {
        *outer = MAX_OUTER_RADIUS_PX.min(*shared + MIN_OUTER_THICKNESS_PX);
    }
    if *shared > *outer - MIN_OUTER_THICKNESS_PX {
        *shared = MIN_SHARED_RADIUS_PX.max(*outer - MIN_OUTER_THICKNESS_PX);
    }
    if *inner > *shared - MIN_INNER_THICKNESS_PX {
        *inner = MIN_INNER_RADIUS_PX.max(*shared - MIN_INNER_THICKNESS_PX);
    }
}

fn region_of(near_l: bool, near_r: bool, near_t: bool, near_b: bool) -> PieRegion {
    if (near_l && near_r) || (near_t && near_b) {
        return PieRegion::Full;
    }
    if near_t && near_l {
        return PieRegion::Tl;
    }
    if near_t && near_r {
        return PieRegion::Tr;
    }
    if near_b && near_r {
        return PieRegion::Br;
    }
    if near_b && near_l {
        return PieRegion::Bl;
    }
    if near_t {
        return PieRegion::Top;
    }
    if near_r {
        return PieRegion::Right;
    }
    if near_b {
        return PieRegion::Bottom;
    }
    if near_l {
        return PieRegion::Left;
    }
    PieRegion::Full
}

impl PieRegion {
    /// Settings pie-place chips (`c` / `full`, `t` / `top`, …).
    #[must_use]
    pub fn from_place_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "tl" => Self::Tl,
            "tr" => Self::Tr,
            "bl" => Self::Bl,
            "br" => Self::Br,
            "left" | "l" => Self::Left,
            "right" | "r" => Self::Right,
            "top" | "t" => Self::Top,
            "bottom" | "b" => Self::Bottom,
            _ => Self::Full,
        }
    }

    /// Qt `kLookToPiePlaces` id for this region (`full`, `top`, `left`, …).
    #[must_use]
    pub fn place_id(self) -> &'static str {
        match self {
            Self::Tl => "tl",
            Self::Top => "top",
            Self::Tr => "tr",
            Self::Left => "left",
            Self::Full => "full",
            Self::Right => "right",
            Self::Bl => "bl",
            Self::Bottom => "bottom",
            Self::Br => "br",
        }
    }
}

/// Screen-position chips for the dial editor, row-major 3×3.
///
/// Matches Qt `kLookToPiePlaces` ids and labels.
pub const LOOK_TO_PIE_PLACES: &[(&str, &str)] = &[
    ("tl", "TL"),
    ("top", "Top"),
    ("tr", "TR"),
    ("left", "Left"),
    ("full", "Center"),
    ("right", "Right"),
    ("bl", "BL"),
    ("bottom", "Bottom"),
    ("br", "BR"),
];

/// `place|selected|icon,icon,…` for the dial-editor preview cell.
#[must_use]
pub fn look_to_pie_preview_caption(
    place: &str,
    selected: i32,
    pie: &LookToPie,
    mode: LtsScrollMode,
) -> String {
    let n = pie.count.min(LOOK_TO_PIE_MAX);
    let icons = pie.buttons[..n]
        .iter()
        .map(|action| action.icon(mode))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{}|{selected}|{icons}",
        PieRegion::from_place_id(place).place_id()
    )
}

/// Parsed dial-editor preview caption. Empty icon lists fail, matching Qt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookToPiePreviewCaption {
    pub place: PieRegion,
    pub selected: i32,
    pub icons: Vec<String>,
}

#[must_use]
pub fn look_to_pie_preview_from_caption(caption: &str) -> Option<LookToPiePreviewCaption> {
    let mut parts = caption.splitn(3, '|');
    let place = parts.next()?;
    let selected = parts.next()?;
    let icons = parts.next()?;
    let icons: Vec<String> = if icons.is_empty() {
        Vec::new()
    } else {
        icons
            .split(',')
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect()
    };
    if icons.is_empty() {
        return None;
    }
    Some(LookToPiePreviewCaption {
        place: PieRegion::from_place_id(place),
        selected: selected.parse().unwrap_or(-1),
        icons,
    })
}

fn init_sector(
    layout: &mut PieLayout,
    origin_x: f64,
    origin_y: f64,
    screen: AssistRect,
    deadzone: &mut f64,
    ring_outer: &mut f64,
    full_pie_outer: &mut f64,
) -> PieRegion {
    clamp_pie_radii(deadzone, ring_outer, full_pie_outer);
    layout.deadzone = *deadzone;
    layout.ring_outer = *ring_outer;
    layout.pie_outer = *full_pie_outer;
    let near_l = origin_x - screen.left() < *full_pie_outer;
    let near_r = screen.right() - origin_x < *full_pie_outer;
    let near_t = origin_y - screen.top() < *full_pie_outer;
    let near_b = screen.bottom() - origin_y < *full_pie_outer;
    let region = region_of(near_l, near_r, near_t, near_b);
    let (start, span) = REGION_ARC[region as usize];
    layout.arc_start_deg = start;
    layout.arc_span_deg = span;
    region
}

fn fill_band(
    layout: &mut PieLayout,
    inner: f64,
    outer: f64,
    start_cw: f64,
    span_deg: f64,
    clockwise: bool,
    order: &[i32],
) {
    let count = order.len().clamp(1, MAX_WEDGE_COUNT);
    let slice = span_deg / count as f64;
    for (index, id) in order.iter().take(count).enumerate() {
        let mut start = if clockwise {
            start_cw + index as f64 * slice
        } else {
            start_cw - (index as f64 + 1.0) * slice
        };
        if !clockwise {
            start += 1e-6;
        }
        if layout.wedges.len() >= MAX_WEDGE_COUNT {
            return;
        }
        layout.wedges.push(PieWedge {
            id: *id,
            inner,
            outer,
            start_cw: wrap360(start),
            span_deg: slice,
        });
    }
}

/// ComboMouse pie packed against the screen edges.
pub fn make_combo_layout(
    origin_x: f64,
    origin_y: f64,
    screen: AssistRect,
    mut deadzone: f64,
    mut ring_outer: f64,
    mut full_pie_outer: f64,
) -> PieLayout {
    let mut layout = PieLayout::default();
    let region = init_sector(
        &mut layout,
        origin_x,
        origin_y,
        screen,
        &mut deadzone,
        &mut ring_outer,
        &mut full_pie_outer,
    );
    let pack = &COMBO_PACK[region as usize];
    layout.pie_outer = full_pie_outer * pack.outer_scale;
    let ids: Vec<i32> = pack.order.iter().map(|slice| *slice as i32).collect();
    let pie_outer = layout.pie_outer;
    let arc_span = layout.arc_span_deg;
    fill_band(
        &mut layout,
        ring_outer,
        pie_outer,
        pack.fill_start_deg,
        arc_span,
        pack.clockwise,
        &ids,
    );
    layout
}

fn in_wedge(dist: f64, deg: f64, wedge: &PieWedge, pie_outer: f64) -> bool {
    if dist < wedge.inner || dist > wedge.outer {
        return false;
    }
    if dist == wedge.outer && wedge.outer < pie_outer {
        return false;
    }
    let rel = wrap360(deg - wedge.start_cw);
    rel + 1e-9 < wedge.span_deg
}

/// Hit-test a packed pie. Deadzone is the center hole; drift is the inner ring.
pub fn hit_pie(
    gaze_x: f64,
    gaze_y: f64,
    origin_x: f64,
    origin_y: f64,
    layout: &PieLayout,
) -> PieHit {
    let dx = gaze_x - origin_x;
    let dy = gaze_y - origin_y;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < layout.deadzone {
        return PieHit {
            band: PieBand::Deadzone,
            wedge: 0,
        };
    }
    if dist < layout.ring_outer {
        return PieHit {
            band: PieBand::Drift,
            wedge: 0,
        };
    }
    if layout.pie_outer <= 0.0 || dist > layout.pie_outer {
        return PieHit::default();
    }
    let deg = clockwise_from_top_deg(gaze_x, gaze_y, origin_x, origin_y);
    for wedge in &layout.wedges {
        if in_wedge(dist, deg, wedge, layout.pie_outer) {
            return PieHit {
                band: PieBand::Slice,
                wedge: wedge.id,
            };
        }
    }
    PieHit::default()
}

/// Look-to hub pie actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LtsMenuAction {
    None,
    Resume,
    Faster,
    Slower,
    Reset,
    Quit,
    CycleMode,
    Edit,
}

impl LtsMenuAction {
    pub fn id(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::Faster => "faster",
            Self::Slower => "slower",
            Self::Reset => "reset",
            Self::Quit => "quit",
            Self::CycleMode => "cycle",
            Self::Edit => "edit",
            Self::None => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::Faster => "Faster",
            Self::Slower => "Slower",
            Self::Reset => "Reset",
            Self::Quit => "Quit",
            Self::CycleMode => "Direction",
            Self::Edit => "Editor",
            Self::None => "",
        }
    }

    pub fn icon(self, mode: LtsScrollMode) -> &'static str {
        match self {
            Self::Resume => "playArrow",
            Self::Faster => "LookToScrollSpeedFast",
            Self::Slower => "LookToScrollSpeedSlow",
            Self::Reset => "cycle",
            Self::Quit => "close",
            Self::CycleMode => mode.icon(),
            Self::Edit => "editSquare",
            Self::None => "",
        }
    }
}

pub const LOOK_TO_PIE_MIN: usize = 3;
pub const LOOK_TO_PIE_MAX: usize = 7;
pub const LOOK_TO_PIE_DEFAULT: usize = 5;

/// Hub pie buttons, clockwise from 12 o'clock on a full pie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookToPie {
    pub count: usize,
    pub buttons: [LtsMenuAction; LOOK_TO_PIE_MAX],
}

impl Default for LookToPie {
    fn default() -> Self {
        let mut pie = Self {
            count: LOOK_TO_PIE_DEFAULT,
            buttons: [
                LtsMenuAction::Faster,
                LtsMenuAction::Reset,
                LtsMenuAction::Quit,
                LtsMenuAction::CycleMode,
                LtsMenuAction::Slower,
                LtsMenuAction::Resume,
                LtsMenuAction::None,
            ],
        };
        clamp_look_to_pie(&mut pie);
        pie
    }
}

fn look_to_pie_contains(pie: &LookToPie, action: LtsMenuAction, end: usize) -> bool {
    pie.buttons
        .iter()
        .take(end.min(LOOK_TO_PIE_MAX))
        .any(|item| *item == action)
}

pub const LOOK_TO_PIE_CATALOG: [LtsMenuAction; 7] = [
    LtsMenuAction::Faster,
    LtsMenuAction::Slower,
    LtsMenuAction::Reset,
    LtsMenuAction::Quit,
    LtsMenuAction::CycleMode,
    LtsMenuAction::Resume,
    LtsMenuAction::Edit,
];

fn look_to_pie_first_unused(pie: &LookToPie, used: usize) -> LtsMenuAction {
    const CATALOG: [LtsMenuAction; 7] = LOOK_TO_PIE_CATALOG;
    for action in CATALOG {
        if !look_to_pie_contains(pie, action, used) {
            return action;
        }
    }
    LtsMenuAction::Resume
}

/// Clamp pie count and drop duplicate / empty slots.
pub fn clamp_look_to_pie(pie: &mut LookToPie) {
    pie.count = pie.count.clamp(LOOK_TO_PIE_MIN, LOOK_TO_PIE_MAX);
    for index in 0..pie.count {
        if pie.buttons[index] == LtsMenuAction::None
            || look_to_pie_contains(pie, pie.buttons[index], index)
        {
            pie.buttons[index] = look_to_pie_first_unused(pie, index);
        }
    }
}

/// Pie hits: wedge slot → configured action. Hole / ring / miss → None.
pub fn lts_menu_action_from_hit(band: PieBand, wedge: i32, pie: &LookToPie) -> LtsMenuAction {
    if band != PieBand::Slice || wedge < 0 || wedge as usize >= pie.count {
        return LtsMenuAction::None;
    }
    pie.buttons[wedge as usize]
}

const LTS_SECTOR: [(f64, bool, f64); 9] = [
    (0.0, true, 1.0),
    (0.0, true, 1.0),
    (180.0, true, 1.0),
    (90.0, true, 1.0),
    (270.0, true, 1.0),
    (90.0, true, CORNER_OUTER_SCALE),
    (180.0, true, CORNER_OUTER_SCALE),
    (270.0, true, CORNER_OUTER_SCALE),
    (0.0, true, CORNER_OUTER_SCALE),
];

/// Look-to hub pie packed against the screen edges.
pub fn make_lts_layout(
    origin_x: f64,
    origin_y: f64,
    screen: AssistRect,
    mut deadzone: f64,
    mut ring_outer: f64,
    mut full_pie_outer: f64,
    pie: &LookToPie,
) -> PieLayout {
    let mut layout = PieLayout::default();
    let region = init_sector(
        &mut layout,
        origin_x,
        origin_y,
        screen,
        &mut deadzone,
        &mut ring_outer,
        &mut full_pie_outer,
    );
    let (fill_start, clockwise, outer_scale) = LTS_SECTOR[region as usize];
    layout.pie_outer = full_pie_outer * outer_scale;
    let count = pie.count.clamp(LOOK_TO_PIE_MIN, LOOK_TO_PIE_MAX);
    let order: Vec<i32> = (0..count as i32).collect();
    let pie_outer = layout.pie_outer;
    let arc_span = layout.arc_span_deg;
    fill_band(
        &mut layout,
        ring_outer,
        pie_outer,
        fill_start,
        arc_span,
        clockwise,
        &order,
    );
    layout
}

/// Fit the live pie for `place` inside `cell`. Origin is in `cell` coordinates.
///
/// Matches Qt `lookToPiePreviewLayout`.
#[must_use]
pub fn look_to_pie_preview_layout(
    cell: AssistRect,
    place: PieRegion,
    pie: &LookToPie,
) -> (f64, f64, PieLayout) {
    let pad = 8.0;
    let w = cell.w.max(1.0);
    let h = cell.h.max(1.0);
    let corner = matches!(
        place,
        PieRegion::Tl | PieRegion::Tr | PieRegion::Br | PieRegion::Bl
    );
    let vertical_edge = matches!(place, PieRegion::Left | PieRegion::Right);
    let mut outer = if matches!(place, PieRegion::Full) || corner {
        w.min(h) * 0.5 - pad
    } else if vertical_edge {
        (w - pad * 2.0).min(h * 0.5 - pad)
    } else {
        (h - pad * 2.0).min(w * 0.5 - pad)
    };
    outer = outer.max(24.0);
    let inset = 10.0_f64.min(4.0_f64.max(outer * 0.04));
    let (origin_x, origin_y) = match place {
        PieRegion::Left => (cell.left() + inset, cell.y + h * 0.5),
        PieRegion::Right => (cell.right() - inset, cell.y + h * 0.5),
        PieRegion::Top => (cell.x + w * 0.5, cell.top() + inset),
        PieRegion::Bottom => (cell.x + w * 0.5, cell.bottom() - inset),
        PieRegion::Tl => (cell.left() + inset, cell.top() + inset),
        PieRegion::Tr => (cell.right() - inset, cell.top() + inset),
        PieRegion::Br => (cell.right() - inset, cell.bottom() - inset),
        PieRegion::Bl => (cell.left() + inset, cell.bottom() - inset),
        PieRegion::Full => (cell.x + w * 0.5, cell.y + h * 0.5),
    };
    let layout = make_lts_layout(
        origin_x,
        origin_y,
        cell,
        outer * 0.22,
        outer * 0.50,
        outer,
        pie,
    );
    (origin_x, origin_y, layout)
}

/// Scroll axis lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LtsScrollMode {
    Vertical = 0,
    Horizontal = 1,
    #[default]
    Both = 2,
}

impl LtsScrollMode {
    pub fn from_int(value: i32) -> Self {
        if value <= 0 {
            Self::Vertical
        } else if value >= 2 {
            Self::Both
        } else {
            Self::Horizontal
        }
    }

    pub fn cycle(self) -> Self {
        Self::from_int((self as i32 + 1) % 3)
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Horizontal => "lookToScrollHorizontal",
            Self::Both => "lookToScroll",
            Self::Vertical => "lookToScrollVertical",
        }
    }
}

/// Zero the locked axis.
pub fn apply_lts_scroll_mode(mode: LtsScrollMode, vertical: &mut f64, horizontal: &mut f64) {
    match mode {
        LtsScrollMode::Vertical => *horizontal = 0.0,
        LtsScrollMode::Horizontal => *vertical = 0.0,
        LtsScrollMode::Both => {}
    }
}

pub const LTS_SPEED_STOPS: [f64; 5] = [0.5, 1.0, 2.0, 4.0, 8.0];
pub const LTS_SPEED_DEFAULT: f64 = 1.0;
pub const LTS_ACCEL_MIN: f64 = 1.0;
pub const LTS_ACCEL_DEFAULT: f64 = 2.0;
pub const LTS_ACCEL_MAX: f64 = 4.0;
pub const LTS_MIN_ENGAGED_PX_PER_SEC: f64 = 12.0;
pub const LTS_PIXELS_PER_NOTCH: f64 = 80.0;
/// Windows `WHEEL_DELTA` units in one notch.
pub const LTS_WHEEL_UNITS_PER_NOTCH: f64 = 120.0;

/// Drain leftover look-to pixels into high-resolution wheel units.
/// Remainder stays in `rem_px`. Matches Qt `takeWheelUnits`.
#[must_use]
pub fn take_wheel_units(rem_px: &mut f64) -> i32 {
    let k = LTS_WHEEL_UNITS_PER_NOTCH / LTS_PIXELS_PER_NOTCH;
    let units = *rem_px * k;
    if units.abs() < 1.0 {
        return 0;
    }
    let drained = units.trunc() as i32;
    if drained == 0 {
        return 0;
    }
    *rem_px = (units - f64::from(drained)) / k;
    drained
}
pub const LTS_PLUS_DISMISS_GRACE_SEC: f64 = 0.18;
pub const LOOK_TO_HUB_MIN_PX: i32 = 8;
pub const LOOK_TO_HUB_DEFAULT_PX: i32 = 40;
pub const LOOK_TO_MOUSE_SPEED_STOPS: [f64; 8] = [1.0, 5.0, 10.0, 25.0, 50.0, 100.0, 200.0, 500.0];
pub const LOOK_TO_MOUSE_SPEED_DEFAULT: f64 = 50.0;
pub const LOOK_TO_STICK_SPEED_STOPS: [f64; 4] = [0.25, 0.50, 0.75, 1.00];
pub const LOOK_TO_STICK_SPEED_DEFAULT: f64 = 1.0;

/// Analog destination for a look-to map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LookToDest {
    #[default]
    Scroll = 0,
    Mouse = 1,
    LeftStick = 2,
    RightStick = 3,
}

impl LookToDest {
    pub fn from_int(value: i32) -> Self {
        match value {
            1 => Self::Mouse,
            2 => Self::LeftStick,
            3 => Self::RightStick,
            _ => Self::Scroll,
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Self::Mouse => "lookToMouse",
            Self::LeftStick => "lookToLeftStick",
            Self::RightStick => "lookToRightStick",
            Self::Scroll => "lookToScroll",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "mouse" | "Mouse" => Self::Mouse,
            "leftStick" | "left" => Self::LeftStick,
            "rightStick" | "right" => Self::RightStick,
            _ => Self::Scroll,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Look to mouse",
            Self::LeftStick => "Look to left stick",
            Self::RightStick => "Look to right stick",
            Self::Scroll => "Look to scroll",
        }
    }
}

/// Peak-output caption on the look-to map editor, matching Qt `lookToSpeedText`.
#[must_use]
pub fn look_to_speed_text(dest: LookToDest, n: f64) -> String {
    let v = snap_look_to_speed(dest, n);
    match dest {
        LookToDest::Mouse => format!("{} px/s", v.round() as i32),
        LookToDest::LeftStick | LookToDest::RightStick => format!("{v:.2}×"),
        LookToDest::Scroll => format!("{v} n/s"),
    }
}

fn look_to_speed_stops(dest: LookToDest) -> &'static [f64] {
    match dest {
        LookToDest::Mouse => &LOOK_TO_MOUSE_SPEED_STOPS,
        LookToDest::LeftStick | LookToDest::RightStick => &LOOK_TO_STICK_SPEED_STOPS,
        LookToDest::Scroll => &LTS_SPEED_STOPS,
    }
}

fn nearest_speed_index(stops: &[f64], value: f64) -> usize {
    let mut index = 0;
    let mut best = (value - stops[0]).abs();
    for (i, stop) in stops.iter().enumerate().skip(1) {
        let dist = (value - stop).abs();
        if dist <= best {
            best = dist;
            index = i;
        }
    }
    index
}

/// Snap a look-to speed onto the destination ladder.
pub fn snap_look_to_speed(dest: LookToDest, value: f64) -> f64 {
    let stops = look_to_speed_stops(dest);
    stops[nearest_speed_index(stops, value)]
}

/// Step the look-to speed ladder.
pub fn nudge_look_to_speed(dest: LookToDest, value: f64, dir: i32) -> f64 {
    let stops = look_to_speed_stops(dest);
    let index = nearest_speed_index(stops, value);
    if dir > 0 {
        if value < stops[index] - 0.001 {
            return stops[index];
        }
        return stops[(index + 1).min(stops.len() - 1)];
    }
    if dir < 0 {
        if value > stops[index] + 0.001 {
            return stops[index];
        }
        return stops[index.saturating_sub(1)];
    }
    stops[index]
}

/// Distance past the deadzone, as a 0–1 fraction of falloff. Linear, like OptiKey.
pub fn ease_lts_falloff(t: f64) -> f64 {
    t.clamp(0.0, 1.0)
}

/// Inner hysteresis width for the deadzone ring.
pub fn lts_deadzone_hysteresis_px(deadzone_px: i32) -> i32 {
    (deadzone_px.max(1) / 4).clamp(16, 40)
}

/// Deadzone is the start line; deadzone − hysteresis is the stop line.
pub fn lts_keep_scrolling(engaged: bool, dist: f64, deadzone_px: i32) -> bool {
    let zone = f64::from(deadzone_px.max(1));
    if engaged {
        dist > zone - f64::from(lts_deadzone_hysteresis_px(deadzone_px))
    } else {
        dist > zone
    }
}

/// True when this axis is contributing (offset beyond the deadzone hysteresis).
pub fn lts_axis_accel_active(delta_axis: f64, deadzone_px: i32) -> bool {
    delta_axis.abs() > f64::from(lts_deadzone_hysteresis_px(deadzone_px))
}

/// Reset `sec` when the axis is at rest. Add `dt` only while accumulating.
pub fn step_lts_axis_accel_sec(sec: &mut f64, active: bool, accumulate: bool, dt: f64) {
    if !active {
        *sec = 0.0;
        return;
    }
    if accumulate && dt > 0.0 {
        *sec += dt;
    }
}

/// Outline and fill for one look-to overlay part. Drawn when either is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookToPartChrome {
    pub border: bool,
    pub fill: bool,
}

impl Default for LookToPartChrome {
    fn default() -> Self {
        Self {
            border: true,
            fill: true,
        }
    }
}

impl LookToPartChrome {
    pub fn shown(self) -> bool {
        self.border || self.fill
    }
}

/// Outline width shared by the preview rings and the live orb.
#[must_use]
pub fn look_to_ring_stroke_px(radius: f64) -> f64 {
    (radius * 0.06).clamp(2.4, 6.0)
}

/// Radius that covers every enabled analog ring.
#[must_use]
pub fn look_to_overlay_radius_px(settings: &LookToMapSettings) -> i32 {
    let mut radius = 0;
    if settings.chrome_inner.shown() {
        radius = radius.max(settings.deadzone_px);
    }
    if settings.chrome_max.shown() {
        radius = radius.max(settings.max_px);
    }
    if settings.outer_deadzone_enabled && settings.chrome_outer.shown() {
        radius = radius.max(settings.outer_deadzone_px);
    }
    radius.max(40)
}

/// True when Inner, Max, or Outer chrome is on.
#[must_use]
pub fn look_to_shows_any_ring(settings: &LookToMapSettings) -> bool {
    settings.chrome_inner.shown() || settings.chrome_max.shown() || settings.chrome_outer.shown()
}

/// Pixel radii for the analog gaze disk.
#[derive(Debug, Clone, PartialEq)]
pub struct LookToMapSettings {
    pub hub_px: i32,
    pub deadzone_px: i32,
    pub max_px: i32,
    pub outer_deadzone_px: i32,
    pub outer_deadzone_enabled: bool,
    pub hub_enabled: bool,
    pub max_speed: f64,
    pub accel_per_sec: f64,
    pub center_dwell_ms: i32,
    pub axis_mode: LtsScrollMode,
    pub pie: LookToPie,
    pub chrome_pause: LookToPartChrome,
    pub chrome_inner: LookToPartChrome,
    pub chrome_max: LookToPartChrome,
    pub chrome_outer: LookToPartChrome,
}

impl LookToMapSettings {
    pub fn for_dest(dest: LookToDest) -> Self {
        let mut settings = Self {
            hub_px: LOOK_TO_HUB_DEFAULT_PX,
            deadzone_px: 80,
            max_px: 380,
            outer_deadzone_px: 540,
            outer_deadzone_enabled: false,
            hub_enabled: true,
            max_speed: LTS_SPEED_DEFAULT,
            accel_per_sec: LTS_ACCEL_DEFAULT,
            center_dwell_ms: 700,
            axis_mode: LtsScrollMode::Both,
            pie: LookToPie::default(),
            chrome_pause: LookToPartChrome::default(),
            chrome_inner: LookToPartChrome::default(),
            chrome_max: LookToPartChrome::default(),
            chrome_outer: LookToPartChrome::default(),
        };
        settings.max_speed = match dest {
            LookToDest::Mouse => LOOK_TO_MOUSE_SPEED_DEFAULT,
            LookToDest::LeftStick | LookToDest::RightStick => LOOK_TO_STICK_SPEED_DEFAULT,
            LookToDest::Scroll => LTS_SPEED_DEFAULT,
        };
        settings
    }
}

/// Clamp look-to map settings the same way Qt does.
pub fn clamp_look_to_map_settings(dest: LookToDest, settings: &mut LookToMapSettings) {
    settings.deadzone_px = settings.deadzone_px.clamp(20, 400);
    settings.hub_px = settings
        .hub_px
        .clamp(LOOK_TO_HUB_MIN_PX, settings.deadzone_px);
    settings.max_px = settings.max_px.clamp(settings.deadzone_px + 40, 900);
    settings.outer_deadzone_px = settings.outer_deadzone_px.clamp(settings.max_px + 20, 1600);
    settings.accel_per_sec = settings.accel_per_sec.clamp(LTS_ACCEL_MIN, LTS_ACCEL_MAX);
    settings.center_dwell_ms = settings.center_dwell_ms.clamp(200, 2500);
    settings.axis_mode = LtsScrollMode::from_int(settings.axis_mode as i32);
    settings.max_speed = snap_look_to_speed(dest, settings.max_speed);
    clamp_look_to_pie(&mut settings.pie);
}

/// 0 inside the deadzone, 0–1 across the ramp, 1 outside the ramp, then 0 past
/// the outer deadzone when that edge is on.
pub fn look_to_gain(dist: f64, settings: &LookToMapSettings) -> f64 {
    let deadzone = f64::from(settings.deadzone_px.max(1));
    let max_r = f64::from((settings.deadzone_px + 1).max(settings.max_px));
    let outer = f64::from((settings.max_px + 1).max(settings.outer_deadzone_px));
    if dist <= deadzone {
        return 0.0;
    }
    if dist < max_r {
        return ease_lts_falloff((dist - deadzone) / (max_r - deadzone));
    }
    if settings.outer_deadzone_enabled && dist > outer {
        return 0.0;
    }
    1.0
}

/// Inner hysteresis uses the deadzone; the outer deadzone is a hard stop.
pub fn look_to_keep_engaged(engaged: bool, dist: f64, settings: &LookToMapSettings) -> bool {
    if settings.outer_deadzone_enabled && dist > f64::from(settings.outer_deadzone_px) {
        return false;
    }
    lts_keep_scrolling(engaged, dist, settings.deadzone_px)
}

/// One gaze sample fed to an assist machine.
#[derive(Debug, Clone, Copy)]
pub struct AssistSample {
    pub now_ms: i64,
    pub valid: bool,
    pub x: f64,
    pub y: f64,
    pub pause_input: bool,
}

/// One analog sample from a look-to map.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LookToOutput {
    pub scroll_v_px: f64,
    pub scroll_h_px: f64,
    pub mouse_dx: i32,
    pub mouse_dy: i32,
    pub stick_x: f64,
    pub stick_y: f64,
    pub gain: f64,
    pub engaged: bool,
    pub paused: bool,
    pub pie_open: bool,
    pub center_progress: f64,
    pub origin_x: f64,
    pub origin_y: f64,
}

/// Analog gaze disk: look away from an origin to drive scroll, mouse, or a stick.
#[derive(Debug, Clone)]
pub struct LookToScroll {
    dest: LookToDest,
    cfg: LookToMapSettings,
    enabled: bool,
    suspended: bool,
    engaged: bool,
    pie_open: bool,
    replacing: bool,
    has_origin: bool,
    origin_x: f64,
    origin_y: f64,
    last_sample_ms: i64,
    accel_sec_v: f64,
    accel_sec_h: f64,
    center_progress: f64,
    look_away_sec: f64,
    mouse_rem_x: f64,
    mouse_rem_y: f64,
    invalid: InvalidGazeGrace,
    pie_dwell: DwellStateMachine,
    pie_layout: PieLayout,
    pie_band: PieBand,
    pie_wedge: i32,
    inner_px: f64,
    shared_px: f64,
    outer_px: f64,
    last_dx: f64,
    last_dy: f64,
    last_gain: f64,
}

impl LookToScroll {
    pub fn new(dest: LookToDest) -> Self {
        let mut cfg = LookToMapSettings::for_dest(dest);
        clamp_look_to_map_settings(dest, &mut cfg);
        let mut pie_dwell = DwellStateMachine::default();
        pie_dwell.set_dwell_ms(cfg.center_dwell_ms);
        Self {
            dest,
            cfg,
            enabled: false,
            suspended: false,
            engaged: false,
            pie_open: false,
            replacing: false,
            has_origin: false,
            origin_x: 0.0,
            origin_y: 0.0,
            last_sample_ms: -1,
            accel_sec_v: 0.0,
            accel_sec_h: 0.0,
            center_progress: 0.0,
            look_away_sec: 0.0,
            mouse_rem_x: 0.0,
            mouse_rem_y: 0.0,
            invalid: InvalidGazeGrace::default(),
            pie_dwell,
            pie_layout: PieLayout::default(),
            pie_band: PieBand::Deadzone,
            pie_wedge: -1,
            inner_px: HOLE_RADIUS_PX,
            shared_px: RING_OUTER_PX,
            outer_px: PIE_OUTER_PX,
            last_dx: 0.0,
            last_dy: 0.0,
            last_gain: 0.0,
        }
    }

    pub fn dest(&self) -> LookToDest {
        self.dest
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }

    pub fn pie_open(&self) -> bool {
        self.pie_open
    }

    /// True when gaze is on the open plus pie, or on the hub disk while it can open.
    #[must_use]
    pub fn contains_gaze(&self, x: f64, y: f64) -> bool {
        if !self.enabled || !self.has_origin {
            return false;
        }
        if self.pie_open {
            return hit_pie(x, y, self.origin_x, self.origin_y, &self.pie_layout).band
                != PieBand::None;
        }
        if !self.cfg.hub_enabled {
            return false;
        }
        let dx = x - self.origin_x;
        let dy = y - self.origin_y;
        (dx * dx + dy * dy).sqrt() <= self.hub_radius()
    }

    pub fn replacing(&self) -> bool {
        self.replacing
    }

    pub fn config(&self) -> &LookToMapSettings {
        &self.cfg
    }

    pub fn origin(&self) -> (f64, f64) {
        (self.origin_x, self.origin_y)
    }

    pub fn has_origin(&self) -> bool {
        self.has_origin
    }

    pub fn pie_layout(&self) -> &PieLayout {
        &self.pie_layout
    }

    pub fn pie_band(&self) -> PieBand {
        self.pie_band
    }

    pub fn pie_wedge(&self) -> i32 {
        self.pie_wedge
    }

    pub fn pie_progress(&self) -> f64 {
        self.pie_dwell.progress()
    }

    pub fn center_progress(&self) -> f64 {
        self.center_progress
    }

    pub fn last_offset(&self) -> (f64, f64) {
        (self.last_dx, self.last_dy)
    }

    pub fn last_gain(&self) -> f64 {
        self.last_gain
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        self.reset_stream();
        self.replacing = false;
        self.suspended = false;
        self.pie_open = false;
        self.look_away_sec = 0.0;
        self.pie_dwell.leave();
    }

    pub fn set_origin(&mut self, x: f64, y: f64) {
        self.origin_x = x;
        self.origin_y = y;
        self.has_origin = true;
        self.engaged = false;
        self.center_progress = 0.0;
        self.accel_sec_v = 0.0;
        self.accel_sec_h = 0.0;
        self.replacing = false;
    }

    pub fn set_config(&mut self, mut cfg: LookToMapSettings) {
        clamp_look_to_map_settings(self.dest, &mut cfg);
        self.cfg = cfg;
        self.pie_dwell.set_dwell_ms(self.cfg.center_dwell_ms);
        if !self.cfg.hub_enabled && self.suspended {
            self.suspended = false;
            self.pie_open = false;
        }
    }

    pub fn set_pie_radii(&mut self, inner: f64, shared: f64, outer: f64) {
        let mut inner_px = inner;
        let mut shared_px = shared;
        let mut outer_px = outer;
        clamp_pie_radii(&mut inner_px, &mut shared_px, &mut outer_px);
        self.inner_px = inner_px;
        self.shared_px = shared_px;
        self.outer_px = outer_px;
    }

    fn reset_stream(&mut self) {
        self.last_sample_ms = -1;
        self.accel_sec_v = 0.0;
        self.accel_sec_h = 0.0;
        self.center_progress = 0.0;
        self.engaged = false;
        self.mouse_rem_x = 0.0;
        self.mouse_rem_y = 0.0;
        self.invalid.reset();
    }

    fn hub_radius(&self) -> f64 {
        f64::from(self.cfg.hub_px.max(LOOK_TO_HUB_MIN_PX))
    }

    fn sample_dt(&mut self, now_ms: i64) -> f64 {
        let dt = if self.last_sample_ms < 0 {
            0.016
        } else {
            ((now_ms - self.last_sample_ms) as f64 / 1000.0).clamp(0.004, 0.05)
        };
        self.last_sample_ms = now_ms;
        dt
    }

    fn refresh_pie_layout(&mut self, screen: AssistRect) {
        self.pie_layout = make_lts_layout(
            self.origin_x,
            self.origin_y,
            screen,
            self.inner_px,
            self.shared_px,
            self.outer_px,
            &self.cfg.pie,
        );
    }

    fn open_pie(&mut self, screen: AssistRect) {
        if !self.cfg.hub_enabled {
            return;
        }
        self.look_away_sec = 0.0;
        self.pie_open = true;
        self.pie_dwell.leave();
        self.refresh_pie_layout(screen);
        self.pie_band = PieBand::Deadzone;
        self.pie_wedge = -1;
    }

    fn close_pie(&mut self) {
        self.pie_open = false;
        self.look_away_sec = 0.0;
        self.pie_dwell.leave();
        self.pie_band = PieBand::None;
        self.pie_wedge = -1;
    }

    fn pause_at_hub(&mut self, screen: AssistRect) {
        self.replacing = false;
        self.suspended = true;
        self.reset_stream();
        self.open_pie(screen);
    }

    /// Run a hub-pie action from a command or a completed dwell.
    pub fn apply_menu(&mut self, action: LtsMenuAction) -> Option<LtsMenuAction> {
        self.fire_pie(action)
    }

    fn fire_pie(&mut self, action: LtsMenuAction) -> Option<LtsMenuAction> {
        match action {
            LtsMenuAction::Resume => {
                self.suspended = false;
                self.close_pie();
            }
            LtsMenuAction::Faster => {
                self.cfg.max_speed = nudge_look_to_speed(self.dest, self.cfg.max_speed, 1);
            }
            LtsMenuAction::Slower => {
                self.cfg.max_speed = nudge_look_to_speed(self.dest, self.cfg.max_speed, -1);
            }
            LtsMenuAction::Reset => {
                self.replacing = true;
                self.close_pie();
                self.suspended = true;
            }
            LtsMenuAction::Quit => {
                self.set_enabled(false);
            }
            LtsMenuAction::CycleMode => {
                self.cfg.axis_mode = self.cfg.axis_mode.cycle();
            }
            LtsMenuAction::Edit => {
                self.close_pie();
            }
            LtsMenuAction::None => {}
        }
        if action == LtsMenuAction::None {
            None
        } else {
            Some(action)
        }
    }

    fn apply_output(&mut self, dir_x: f64, dir_y: f64, gain: f64, sample_dt: f64) -> LookToOutput {
        let mut vx = dir_x;
        let mut vy = dir_y;
        apply_lts_scroll_mode(self.cfg.axis_mode, &mut vy, &mut vx);
        let accel_v = 1.0 + self.cfg.accel_per_sec * self.accel_sec_v;
        let accel_h = 1.0 + self.cfg.accel_per_sec * self.accel_sec_h;
        let mut out = LookToOutput {
            gain,
            engaged: self.engaged,
            paused: self.suspended,
            pie_open: self.pie_open,
            center_progress: self.center_progress,
            origin_x: self.origin_x,
            origin_y: self.origin_y,
            ..LookToOutput::default()
        };
        match self.dest {
            LookToDest::Scroll => {
                let base = self.cfg.max_speed * LTS_PIXELS_PER_NOTCH * gain;
                let rate_v = LTS_MIN_ENGAGED_PX_PER_SEC.max(base * accel_v);
                let rate_h = LTS_MIN_ENGAGED_PX_PER_SEC.max(base * accel_h);
                let mut dv = (-vy) * rate_v * sample_dt;
                let mut dh = vx * rate_h * sample_dt;
                apply_lts_scroll_mode(self.cfg.axis_mode, &mut dv, &mut dh);
                out.scroll_v_px = dv;
                out.scroll_h_px = dh;
            }
            LookToDest::Mouse => {
                let rate = self.cfg.max_speed * gain;
                self.mouse_rem_x += vx * rate * accel_h * sample_dt;
                self.mouse_rem_y += vy * rate * accel_v * sample_dt;
                let dx = self.mouse_rem_x as i32;
                let dy = self.mouse_rem_y as i32;
                self.mouse_rem_x -= f64::from(dx);
                self.mouse_rem_y -= f64::from(dy);
                out.mouse_dx = dx;
                out.mouse_dy = dy;
            }
            LookToDest::LeftStick | LookToDest::RightStick => {
                let scale = self.cfg.max_speed.clamp(0.0, 1.0) * gain;
                let mut lx = vx * scale * accel_h;
                let mut ly = -vy * scale * accel_v;
                apply_lts_scroll_mode(self.cfg.axis_mode, &mut ly, &mut lx);
                out.stick_x = lx.clamp(-1.0, 1.0);
                out.stick_y = ly.clamp(-1.0, 1.0);
            }
        }
        out
    }

    fn snapshot(&self, gain: f64) -> LookToOutput {
        LookToOutput {
            gain,
            engaged: self.engaged,
            paused: self.suspended,
            pie_open: self.pie_open,
            center_progress: self.center_progress,
            origin_x: self.origin_x,
            origin_y: self.origin_y,
            ..LookToOutput::default()
        }
    }

    /// Feed one gaze sample. `pause_input` is true over Gazer chrome.
    pub fn on_gaze(
        &mut self,
        sample: AssistSample,
        screen: AssistRect,
        pointer: Option<(f64, f64)>,
    ) -> (LookToOutput, Option<LtsMenuAction>) {
        let now_ms = sample.now_ms;
        let valid = sample.valid;
        let gaze_x = sample.x;
        let gaze_y = sample.y;
        let pause_input = sample.pause_input;
        if !self.enabled {
            self.reset_stream();
            return (self.snapshot(0.0), None);
        }
        if self.dest == LookToDest::Mouse {
            if let Some((px, py)) = pointer {
                self.origin_x = px;
                self.origin_y = py;
                self.has_origin = true;
            }
        }
        if self.replacing {
            self.engaged = false;
            return (self.snapshot(0.0), None);
        }
        if self.suspended {
            return self.update_paused_menu(now_ms, valid, gaze_x, gaze_y, screen);
        }
        let sample_dt = self.sample_dt(now_ms);
        if pause_input || !valid {
            if self.invalid.on_invalid(now_ms) == GraceResult::Holding {
                return (self.snapshot(0.0), None);
            }
            self.engaged = false;
            self.center_progress = 0.0;
            return (self.snapshot(0.0), None);
        }
        self.invalid.on_valid();
        let dx = gaze_x - self.origin_x;
        let dy = gaze_y - self.origin_y;
        self.last_dx = dx;
        self.last_dy = dy;
        let dist = (dx * dx + dy * dy).sqrt();
        let dir_x = if dist > 1.0 { dx / dist } else { 0.0 };
        let dir_y = if dist > 1.0 { dy / dist } else { 0.0 };
        let in_hub = self.cfg.hub_enabled && dist <= self.hub_radius();
        let v_active = self.cfg.axis_mode != LtsScrollMode::Horizontal
            && lts_axis_accel_active(dy, self.cfg.deadzone_px);
        let h_active = self.cfg.axis_mode != LtsScrollMode::Vertical
            && lts_axis_accel_active(dx, self.cfg.deadzone_px);
        self.engaged =
            !in_hub && look_to_keep_engaged(self.engaged, dist, &self.cfg) && dist >= 1.0;
        let gain = if self.engaged {
            look_to_gain(dist, &self.cfg)
        } else {
            0.0
        };
        self.last_gain = gain;
        let grow = self.engaged && gain > 0.0;
        if self.dest == LookToDest::Mouse && gain <= 0.0 {
            self.accel_sec_v = 0.0;
            self.accel_sec_h = 0.0;
        } else {
            step_lts_axis_accel_sec(
                &mut self.accel_sec_v,
                v_active,
                grow,
                if grow { sample_dt } else { 0.0 },
            );
            step_lts_axis_accel_sec(
                &mut self.accel_sec_h,
                h_active,
                grow,
                if grow { sample_dt } else { 0.0 },
            );
        }
        if in_hub {
            self.center_progress = (self.center_progress
                + sample_dt * 1000.0 / f64::from(self.cfg.center_dwell_ms.max(1)))
            .clamp(0.0, 1.0);
            if self.center_progress >= 1.0 {
                self.center_progress = 0.0;
                self.pause_at_hub(screen);
            }
            return (self.snapshot(0.0), None);
        }
        self.center_progress = (self.center_progress - sample_dt * 2.5).max(0.0);
        if self.center_progress <= 0.01 {
            self.center_progress = 0.0;
        }
        if !self.engaged {
            return (self.snapshot(0.0), None);
        }
        (self.apply_output(dir_x, dir_y, gain, sample_dt), None)
    }

    fn update_paused_menu(
        &mut self,
        now_ms: i64,
        valid: bool,
        gaze_x: f64,
        gaze_y: f64,
        screen: AssistRect,
    ) -> (LookToOutput, Option<LtsMenuAction>) {
        let sample_dt = self.sample_dt(now_ms);
        self.engaged = false;
        if self.pie_open {
            self.refresh_pie_layout(screen);
            let hit = if valid {
                hit_pie(
                    gaze_x,
                    gaze_y,
                    self.origin_x,
                    self.origin_y,
                    &self.pie_layout,
                )
            } else {
                PieHit::default()
            };
            if hit.band != PieBand::None {
                self.look_away_sec = 0.0;
                self.pie_band = hit.band;
                self.pie_wedge = hit.wedge;
                let action = lts_menu_action_from_hit(hit.band, hit.wedge, &self.cfg.pie);
                let snap = self.pie_dwell.on_gaze_sample(now_ms, valid, action.id());
                if snap.activated {
                    let fired = self.fire_pie(action);
                    self.pie_dwell.leave();
                    return (self.snapshot(0.0), fired);
                }
                return (self.snapshot(0.0), None);
            }
            self.pie_dwell.leave();
            self.pie_band = PieBand::None;
            self.pie_wedge = -1;
            self.look_away_sec += sample_dt;
            if self.look_away_sec >= LTS_PLUS_DISMISS_GRACE_SEC {
                self.close_pie();
            }
            return (self.snapshot(0.0), None);
        }
        self.look_away_sec = 0.0;
        if valid && self.cfg.hub_enabled {
            let dx = gaze_x - self.origin_x;
            let dy = gaze_y - self.origin_y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= self.hub_radius() {
                self.open_pie(screen);
            }
        }
        (self.snapshot(0.0), None)
    }

    /// Place a new origin after Reset.
    pub fn place_origin(&mut self, x: f64, y: f64) {
        self.set_origin(x, y);
        self.suspended = false;
        self.replacing = false;
        self.close_pie();
    }
}

/// Four independent analog gaze maps.
#[derive(Debug, Clone)]
pub struct LookToMaps {
    pub maps: [LookToScroll; 4],
}

impl Default for LookToMaps {
    fn default() -> Self {
        Self {
            maps: [
                LookToScroll::new(LookToDest::Scroll),
                LookToScroll::new(LookToDest::Mouse),
                LookToScroll::new(LookToDest::LeftStick),
                LookToScroll::new(LookToDest::RightStick),
            ],
        }
    }
}

impl LookToMaps {
    pub fn map(&self, dest: LookToDest) -> &LookToScroll {
        &self.maps[dest as usize]
    }

    pub fn map_mut(&mut self, dest: LookToDest) -> &mut LookToScroll {
        &mut self.maps[dest as usize]
    }

    pub fn any_enabled(&self) -> bool {
        self.maps.iter().any(LookToScroll::enabled)
    }

    pub fn any_pie_open(&self) -> bool {
        self.maps.iter().any(LookToScroll::pie_open)
    }

    /// True when gaze is on any open look-to plus pie.
    #[must_use]
    pub fn contains_gaze(&self, valid: bool, x: f64, y: f64) -> bool {
        valid && self.maps.iter().any(|map| map.contains_gaze(x, y))
    }

    pub fn disable_all(&mut self) {
        for map in &mut self.maps {
            map.set_enabled(false);
        }
    }
}

/// ComboMouse pie HUD: dwell to place, then deadzone / drift / command annulus.
#[derive(Debug, Clone)]
pub struct ComboMouse {
    enabled: bool,
    wheel_visible: bool,
    drag_held: bool,
    paused: bool,
    origin_x: f64,
    origin_y: f64,
    layout: PieLayout,
    band: PieBand,
    slice: ComboSlice,
    inner_px: f64,
    shared_px: f64,
    outer_px: f64,
    nudge_dx: f64,
    nudge_dy: f64,
    dwell: DwellStateMachine,
}

impl Default for ComboMouse {
    fn default() -> Self {
        Self {
            enabled: false,
            wheel_visible: false,
            drag_held: false,
            paused: false,
            origin_x: 0.0,
            origin_y: 0.0,
            layout: PieLayout::default(),
            band: PieBand::Deadzone,
            slice: ComboSlice::Right,
            inner_px: HOLE_RADIUS_PX,
            shared_px: RING_OUTER_PX,
            outer_px: PIE_OUTER_PX,
            nudge_dx: 0.0,
            nudge_dy: 0.0,
            dwell: DwellStateMachine::default(),
        }
    }
}

/// Side effect requested by ComboMouse after a dwell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComboEvent {
    None,
    Place,
    LeftClick,
    RightClick,
    Drag(bool),
    Nudge { dx: i32, dy: i32 },
    Cancel,
}

impl ComboMouse {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn wheel_visible(&self) -> bool {
        self.wheel_visible
    }

    /// True when the wheel is showing and gaze is on a band of it.
    #[must_use]
    pub fn contains_gaze(&self, valid: bool, x: f64, y: f64) -> bool {
        if !valid || !self.wheel_visible {
            return false;
        }
        hit_pie(x, y, self.origin_x, self.origin_y, &self.layout).band != PieBand::None
    }

    pub fn drag_held(&self) -> bool {
        self.enabled && self.drag_held
    }

    pub fn origin(&self) -> (f64, f64) {
        (self.origin_x, self.origin_y)
    }

    pub fn layout(&self) -> &PieLayout {
        &self.layout
    }

    pub fn band(&self) -> PieBand {
        self.band
    }

    pub fn slice(&self) -> ComboSlice {
        self.slice
    }

    pub fn progress(&self) -> f64 {
        self.dwell.progress()
    }

    pub fn nudge_dir(&self) -> (f64, f64) {
        (self.nudge_dx, self.nudge_dy)
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        self.dwell.leave();
        if !enabled {
            self.wheel_visible = false;
            self.drag_held = false;
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        self.dwell.leave();
        if paused {
            self.drag_held = false;
        }
    }

    pub fn set_radii(&mut self, inner: f64, shared: f64, outer: f64) {
        let mut inner_px = inner;
        let mut shared_px = shared;
        let mut outer_px = outer;
        clamp_pie_radii(&mut inner_px, &mut shared_px, &mut outer_px);
        self.inner_px = inner_px;
        self.shared_px = shared_px;
        self.outer_px = outer_px;
    }

    pub fn show_at(&mut self, x: f64, y: f64, screen: AssistRect) {
        if !self.enabled {
            return;
        }
        self.origin_x = x.clamp(screen.left(), (screen.right() - 1.0).max(screen.left()));
        self.origin_y = y.clamp(screen.top(), (screen.bottom() - 1.0).max(screen.top()));
        self.wheel_visible = true;
        self.dwell.leave();
        self.refresh_layout(screen);
        self.band = PieBand::Deadzone;
        self.slice = ComboSlice::Right;
    }

    fn refresh_layout(&mut self, screen: AssistRect) {
        self.layout = make_combo_layout(
            self.origin_x,
            self.origin_y,
            screen,
            self.inner_px,
            self.shared_px,
            self.outer_px,
        );
    }

    fn hit_id(hit: PieHit) -> &'static str {
        match hit.band {
            PieBand::Drift => "ring",
            PieBand::Slice => match ComboSlice::from_id(hit.wedge) {
                Some(ComboSlice::Right) => "slice.0",
                Some(ComboSlice::Move) => "slice.1",
                Some(ComboSlice::Cancel) => "slice.2",
                Some(ComboSlice::Drag) => "slice.3",
                Some(ComboSlice::Left) => "slice.4",
                None => "",
            },
            _ => "",
        }
    }

    fn fire_slice(&mut self, slice: ComboSlice) -> ComboEvent {
        match slice {
            ComboSlice::Cancel => {
                self.set_enabled(false);
                ComboEvent::Cancel
            }
            ComboSlice::Drag => {
                self.drag_held = !self.drag_held;
                ComboEvent::Drag(self.drag_held)
            }
            ComboSlice::Left => {
                self.drag_held = false;
                ComboEvent::LeftClick
            }
            ComboSlice::Right => {
                self.drag_held = false;
                ComboEvent::RightClick
            }
            ComboSlice::Move => {
                self.wheel_visible = false;
                self.dwell.leave();
                ComboEvent::Place
            }
        }
    }

    /// Feed one gaze sample while the wheel is visible.
    pub fn on_gaze(
        &mut self,
        now_ms: i64,
        valid: bool,
        gaze_x: f64,
        gaze_y: f64,
        pause_input: bool,
        screen: AssistRect,
    ) -> ComboEvent {
        if !self.enabled || !self.wheel_visible {
            return ComboEvent::None;
        }
        self.refresh_layout(screen);
        if !valid || pause_input || self.paused {
            self.dwell.leave();
            self.band = PieBand::Deadzone;
            self.slice = ComboSlice::Right;
            return ComboEvent::None;
        }
        let hit = hit_pie(gaze_x, gaze_y, self.origin_x, self.origin_y, &self.layout);
        if hit.band == PieBand::Drift {
            self.nudge_dx = gaze_x - self.origin_x;
            self.nudge_dy = gaze_y - self.origin_y;
        }
        self.band = hit.band;
        if let Some(slice) = ComboSlice::from_id(hit.wedge) {
            self.slice = slice;
        }
        let snap = self.dwell.on_gaze_sample(now_ms, true, Self::hit_id(hit));
        if !snap.activated {
            return ComboEvent::None;
        }
        self.dwell.leave();
        if hit.band == PieBand::Drift {
            let (dx, dy) = snap8(self.nudge_dx, self.nudge_dy);
            if dx != 0 || dy != 0 {
                self.origin_x = (self.origin_x + f64::from(dx))
                    .clamp(screen.left(), (screen.right() - 1.0).max(screen.left()));
                self.origin_y = (self.origin_y + f64::from(dy))
                    .clamp(screen.top(), (screen.bottom() - 1.0).max(screen.top()));
                self.refresh_layout(screen);
                return ComboEvent::Nudge { dx, dy };
            }
            return ComboEvent::None;
        }
        if hit.band == PieBand::Slice {
            if let Some(slice) = ComboSlice::from_id(hit.wedge) {
                return self.fire_slice(slice);
            }
        }
        ComboEvent::None
    }
}

/// Where to capture and where to put the static zoom window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagPresentation {
    pub src_center_x: i32,
    pub src_center_y: i32,
    pub dest_center_x: i32,
    pub dest_center_y: i32,
    pub dest_side: i32,
    pub zoom: f64,
}

fn clamp_i32(value: i32, lo: i32, hi: i32) -> i32 {
    value.max(lo).min(hi)
}

fn slide_onto(mut rect: PixelRect, bounds: PixelRect) -> PixelRect {
    if rect.width > bounds.width {
        rect.width = bounds.width;
    }
    if rect.height > bounds.height {
        rect.height = bounds.height;
    }
    rect.left = clamp_i32(rect.left, bounds.left, bounds.right() - rect.width + 1);
    rect.top = clamp_i32(rect.top, bounds.top, bounds.bottom() - rect.height + 1);
    rect
}

/// Fixed dest size; capture is dest/zoom, slid fully on-screen.
pub fn layout_mag_window(
    screen: PixelRect,
    spec: MagPresentation,
) -> Option<(PixelRect, PixelRect)> {
    if screen.width < 40 || screen.height < 40 || spec.dest_side < 40 {
        return None;
    }
    let dest_side = spec.dest_side.clamp(40, screen.width.min(screen.height));
    let zoom = spec.zoom.max(1.25);
    let dest_cx = clamp_i32(spec.dest_center_x, screen.left, screen.right());
    let dest_cy = clamp_i32(spec.dest_center_y, screen.top, screen.bottom());
    let src_cx = clamp_i32(spec.src_center_x, screen.left, screen.right());
    let src_cy = clamp_i32(spec.src_center_y, screen.top, screen.bottom());
    let dest = slide_onto(
        PixelRect::new(
            dest_cx - dest_side / 2,
            dest_cy - dest_side / 2,
            dest_side,
            dest_side,
        ),
        screen,
    );
    let src_side = 40.max((f64::from(dest_side) / zoom).round() as i32);
    let src = slide_onto(
        PixelRect::new(
            src_cx - src_side / 2,
            src_cy - src_side / 2,
            src_side,
            src_side,
        ),
        screen,
    );
    if src.width >= 40 && src.height >= 40 {
        Some((src, dest))
    } else {
        None
    }
}

/// Map a gaze point in the zoom window back to source screen pixels.
pub fn map_display_to_source(
    gaze_x: f64,
    gaze_y: f64,
    source: PixelRect,
    display: PixelRect,
) -> (i32, i32) {
    if source.is_empty() || display.width < 1 || display.height < 1 {
        return (gaze_x.round() as i32, gaze_y.round() as i32);
    }
    let gx = gaze_x.clamp(f64::from(display.left), f64::from(display.right()));
    let gy = gaze_y.clamp(f64::from(display.top), f64::from(display.bottom()));
    let lx = (gx - f64::from(display.left)) * f64::from(source.width) / f64::from(display.width);
    let ly = (gy - f64::from(display.top)) * f64::from(source.height) / f64::from(display.height);
    let sx = clamp_i32(source.left + lx.round() as i32, source.left, source.right());
    let sy = clamp_i32(source.top + ly.round() as i32, source.top, source.bottom());
    (sx, sy)
}

/// True when gaze is inside the mag-pick window.
pub fn gaze_in_zoom_window(gaze_x: f64, gaze_y: f64, display: PixelRect, round: bool) -> bool {
    if display.is_empty() {
        return false;
    }
    if !round {
        return display.contains_point(gaze_x.round() as i32, gaze_y.round() as i32);
    }
    let cx = f64::from(display.left) + f64::from(display.width) * 0.5;
    let cy = f64::from(display.top) + f64::from(display.height) * 0.5;
    let rx = f64::from(display.width) * 0.5;
    let ry = f64::from(display.height) * 0.5;
    if rx <= 0.0 || ry <= 0.0 {
        return false;
    }
    let nx = (gaze_x - cx) / rx;
    let ny = (gaze_y - cy) / ry;
    nx * nx + ny * ny <= 1.0
}

/// True when this XML zoom token should open the static pick window.
pub fn zoom_uses_mag_pick(mode: ZoomMode, level: i32, settings_enabled: bool) -> bool {
    match mode {
        ZoomMode::Off => false,
        ZoomMode::Level => level > 0,
        ZoomMode::Settings => settings_enabled,
    }
}

/// Per-cell zoom `N` wins; otherwise the settings pick zoom.
pub fn zoom_resolved_level(mode: ZoomMode, level: i32, fallback: f64) -> f64 {
    if mode == ZoomMode::Level && level > 0 {
        f64::from(level)
    } else {
        fallback
    }
}

/// Two-stage mag-pick: region dwell, then zoomed point dwell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MagPickPhase {
    #[default]
    Idle,
    Direct,
    MagRegion,
    MagPoint,
}

/// Mag-pick / direct dwell-move session.
#[derive(Debug, Clone)]
pub struct MagPick {
    pub phase: MagPickPhase,
    pub mag_enabled: bool,
    pub zoom: f64,
    pub window_px: i32,
    pub round_window: bool,
    pub center_on_dwell: bool,
    pub full_screen: bool,
    pub source: PixelRect,
    pub display: PixelRect,
    pub dwell_ms: i32,
    pub mag_dwell_ms: i32,
    pub select_timeout_ms: i32,
    select_deadline_ms: i64,
    dwell: DwellStateMachine,
}

impl Default for MagPick {
    fn default() -> Self {
        let mut dwell = DwellStateMachine::default();
        dwell.set_dwell_ms(700);
        Self {
            phase: MagPickPhase::Idle,
            mag_enabled: false,
            zoom: 4.0,
            window_px: 880,
            round_window: false,
            center_on_dwell: true,
            full_screen: false,
            source: PixelRect::default(),
            display: PixelRect::default(),
            dwell_ms: 700,
            mag_dwell_ms: 700,
            select_timeout_ms: 1500,
            select_deadline_ms: -1,
            dwell,
        }
    }
}

/// Result of one mag-pick sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MagPickEvent {
    None,
    RegionReady { x: i32, y: i32 },
    Placed { x: i32, y: i32 },
}

impl MagPick {
    pub fn armed(&self) -> bool {
        self.phase != MagPickPhase::Idle
    }

    pub fn progress(&self) -> f64 {
        self.dwell.progress()
    }

    pub fn arm(&mut self, mag: bool) {
        self.arm_with_zoom(mag, self.zoom);
    }

    /// Arm mag-pick or a direct dwell. `zoom` is the static pick magnification.
    pub fn arm_with_zoom(&mut self, mag: bool, zoom: f64) {
        self.mag_enabled = mag;
        if zoom > 0.0 {
            self.zoom = zoom.clamp(1.25, 8.0);
        }
        self.phase = if mag {
            MagPickPhase::MagRegion
        } else {
            MagPickPhase::Direct
        };
        self.dwell.leave();
        self.dwell.set_dwell_ms(self.dwell_ms);
        self.source = PixelRect::default();
        self.display = PixelRect::default();
        self.select_deadline_ms = -1;
    }

    pub fn cancel(&mut self) {
        self.phase = MagPickPhase::Idle;
        self.dwell.leave();
        self.source = PixelRect::default();
        self.display = PixelRect::default();
        self.select_deadline_ms = -1;
    }

    /// Timeout plus the current phase dwell. 0 when timeout is off.
    #[must_use]
    pub fn select_deadline_budget_ms(timeout_ms: i32, phase_dwell_ms: i32) -> i32 {
        if timeout_ms <= 0 {
            return 0;
        }
        timeout_ms.saturating_add(phase_dwell_ms.max(0))
    }

    pub fn set_select_timeout_ms(&mut self, ms: i32) {
        self.select_timeout_ms = ms.max(0);
    }

    pub fn mark_select_deadline(&mut self, now_ms: i64) {
        if !self.armed() || self.select_timeout_ms <= 0 {
            self.select_deadline_ms = -1;
            return;
        }
        let phase_dwell = if self.phase == MagPickPhase::MagRegion {
            self.mag_dwell_ms
        } else {
            self.dwell_ms
        };
        let budget = Self::select_deadline_budget_ms(self.select_timeout_ms, phase_dwell);
        self.select_deadline_ms = if budget > 0 {
            now_ms.saturating_add(i64::from(budget))
        } else {
            -1
        };
    }

    #[must_use]
    pub fn select_timed_out(&self, now_ms: i64) -> bool {
        self.armed() && self.select_deadline_ms >= 0 && now_ms >= self.select_deadline_ms
    }

    fn dest_side(&self, screen: PixelRect) -> i32 {
        let max_side = 80.max(screen.width.min(screen.height));
        if self.full_screen {
            max_side
        } else {
            self.window_px.clamp(80, max_side)
        }
    }

    /// Open the zoom window after the region dwell.
    pub fn begin_zoom(&mut self, center_x: i32, center_y: i32, screen: PixelRect) -> bool {
        let spec = MagPresentation {
            src_center_x: center_x,
            src_center_y: center_y,
            dest_center_x: if self.center_on_dwell {
                center_x
            } else {
                screen.left + screen.width / 2
            },
            dest_center_y: if self.center_on_dwell {
                center_y
            } else {
                screen.top + screen.height / 2
            },
            dest_side: self.dest_side(screen),
            zoom: self.zoom,
        };
        let Some((source, display)) = layout_mag_window(screen, spec) else {
            return false;
        };
        self.source = source;
        self.display = display;
        self.phase = MagPickPhase::MagPoint;
        self.dwell.leave();
        self.dwell.set_dwell_ms(self.mag_dwell_ms);
        true
    }

    pub fn clear_select_deadline(&mut self) {
        self.select_deadline_ms = -1;
    }

    pub fn on_gaze(
        &mut self,
        now_ms: i64,
        valid: bool,
        gaze_x: f64,
        gaze_y: f64,
        screen: PixelRect,
    ) -> MagPickEvent {
        if self.phase == MagPickPhase::Idle {
            return MagPickEvent::None;
        }
        if !valid {
            self.dwell.leave();
            return MagPickEvent::None;
        }
        match self.phase {
            MagPickPhase::Direct | MagPickPhase::MagRegion => {
                let snap = self.dwell.on_gaze_sample(now_ms, true, "aim");
                if !snap.activated {
                    return MagPickEvent::None;
                }
                self.dwell.leave();
                if self.phase == MagPickPhase::Direct {
                    self.phase = MagPickPhase::Idle;
                    return MagPickEvent::Placed {
                        x: gaze_x.round() as i32,
                        y: gaze_y.round() as i32,
                    };
                }
                MagPickEvent::RegionReady {
                    x: gaze_x.round() as i32,
                    y: gaze_y.round() as i32,
                }
            }
            MagPickPhase::MagPoint => {
                if !gaze_in_zoom_window(gaze_x, gaze_y, self.display, self.round_window) {
                    self.dwell.leave();
                    return MagPickEvent::None;
                }
                let snap = self.dwell.on_gaze_sample(now_ms, true, "pick");
                if !snap.activated {
                    return MagPickEvent::None;
                }
                let (sx, sy) = map_display_to_source(gaze_x, gaze_y, self.source, self.display);
                self.phase = MagPickPhase::Idle;
                self.dwell.leave();
                let _ = screen;
                MagPickEvent::Placed { x: sx, y: sy }
            }
            MagPickPhase::Idle => MagPickEvent::None,
        }
    }
}

/// Choice shown after the drag end is fixated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragChoice {
    Move,
    Release,
    Cancel,
}

/// Three round buttons on a semicircle facing screen center.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragFan {
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub facing_x: f64,
    pub facing_y: f64,
    pub buttons: [(DragChoice, f64, f64); 3],
    pub button_radius: f64,
    pub hit_radius: f64,
}

pub const DRAG_BUTTON_RADIUS: f64 = 52.0;
pub const DRAG_ORBIT_RADIUS: f64 = 150.0;
pub const DRAG_FAN_SPREAD_DEG: f64 = 70.0;
pub const DRAG_HIT_EXTRA: f64 = 12.0;
pub const DRAG_SCREEN_MARGIN: f64 = 8.0;
pub const DRAG_FINISH_DWELL_SCALE: i32 = 2;
pub const DRAG_TO_GLIDE_MS: i32 = 200;

fn unit_or(dx: f64, dy: f64, fx: f64, fy: f64) -> (f64, f64) {
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        (fx, fy)
    } else {
        (dx / len, dy / len)
    }
}

fn fan_fits(fan: &DragFan, screen: AssistRect) -> bool {
    let margin = DRAG_SCREEN_MARGIN;
    for (_, cx, cy) in fan.buttons {
        let radius = fan.button_radius;
        if cx - radius < screen.left() + margin
            || cy - radius < screen.top() + margin
            || cx + radius > screen.right() - margin
            || cy + radius > screen.bottom() - margin
        {
            return false;
        }
    }
    true
}

/// Semicircle of Release / Move / Cancel. Move sits on the axis toward screen center.
pub fn layout_drag_fan(anchor_x: f64, anchor_y: f64, screen: AssistRect) -> DragFan {
    let center_x = screen.x + screen.w * 0.5;
    let center_y = screen.y + screen.h * 0.5;
    let mut dir_x = center_x - anchor_x;
    let mut dir_y = center_y - anchor_y;
    if (dir_x * dir_x + dir_y * dir_y).sqrt() < 48.0 {
        dir_x = 0.0;
        dir_y = -1.0;
    } else {
        let unit = unit_or(dir_x, dir_y, 0.0, -1.0);
        dir_x = unit.0;
        dir_y = unit.1;
    }
    let left_x = dir_y;
    let left_y = -dir_x;
    let choices = [DragChoice::Release, DragChoice::Move, DragChoice::Cancel];
    let angles = [DRAG_FAN_SPREAD_DEG, 0.0, -DRAG_FAN_SPREAD_DEG];
    let button_radius = DRAG_BUTTON_RADIUS;
    let min_anchor = button_radius + 36.0;
    let place = |orbit: f64| {
        let mut buttons = [(DragChoice::Release, 0.0, 0.0); 3];
        for index in 0..3 {
            let angle = angles[index].to_radians();
            buttons[index] = (
                choices[index],
                anchor_x + (angle.cos() * dir_x + angle.sin() * left_x) * orbit,
                anchor_y + (angle.cos() * dir_y + angle.sin() * left_y) * orbit,
            );
        }
        DragFan {
            anchor_x,
            anchor_y,
            facing_x: dir_x,
            facing_y: dir_y,
            buttons,
            button_radius,
            hit_radius: button_radius + DRAG_HIT_EXTRA,
        }
    };
    let mut orbit = DRAG_ORBIT_RADIUS;
    let mut fan = place(orbit);
    for _ in 0..8 {
        if fan_fits(&fan, screen) {
            return fan;
        }
        let next = orbit * 0.82;
        if next < min_anchor {
            break;
        }
        orbit = next;
        fan = place(orbit);
    }
    if fan_fits(&fan, screen) {
        return fan;
    }
    let inset_l = screen.left() + DRAG_SCREEN_MARGIN + button_radius;
    let inset_t = screen.top() + DRAG_SCREEN_MARGIN + button_radius;
    let inset_r = screen.right() - DRAG_SCREEN_MARGIN - button_radius;
    let inset_b = screen.bottom() - DRAG_SCREEN_MARGIN - button_radius;
    let clamp_center = |x: f64, y: f64| {
        if inset_r - inset_l < 1.0 || inset_b - inset_t < 1.0 {
            (x, y)
        } else {
            (x.clamp(inset_l, inset_r), y.clamp(inset_t, inset_b))
        }
    };
    for button in &mut fan.buttons {
        let clamped = clamp_center(button.1, button.2);
        button.1 = clamped.0;
        button.2 = clamped.1;
        let away_x = button.1 - anchor_x;
        let away_y = button.2 - anchor_y;
        let dist = (away_x * away_x + away_y * away_y).sqrt();
        if dist < min_anchor {
            let (ux, uy) = if dist < 1e-3 {
                (dir_x, dir_y)
            } else {
                (away_x / dist, away_y / dist)
            };
            let pushed = clamp_center(anchor_x + ux * min_anchor, anchor_y + uy * min_anchor);
            button.1 = pushed.0;
            button.2 = pushed.1;
        }
    }
    fan
}

/// Index of the button under gaze, or `None`. The nearer center wins an overlap.
pub fn hit_drag_fan(fan: &DragFan, gaze_x: f64, gaze_y: f64) -> Option<usize> {
    let mut best = None;
    let mut best_d = 0.0;
    for (index, (_, cx, cy)) in fan.buttons.iter().enumerate() {
        let dist = ((gaze_x - cx).powi(2) + (gaze_y - cy).powi(2)).sqrt();
        if dist <= fan.hit_radius && (best.is_none() || dist < best_d) {
            best = Some(index);
            best_d = dist;
        }
    }
    best
}

/// Left-drag assist phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LeftDragPhase {
    #[default]
    Idle,
    Aim,
    Choose,
    Glide,
}

/// Dwell-move, left button down, then a choice fan.
#[derive(Debug, Clone)]
pub struct LeftDrag {
    pub phase: LeftDragPhase,
    pub start_x: i32,
    pub start_y: i32,
    pub end_x: i32,
    pub end_y: i32,
    pub tip_x: f64,
    pub tip_y: f64,
    pub fan: Option<DragFan>,
    pub hot: Option<usize>,
    dwell: DwellStateMachine,
    dwell_ms: i32,
    glide_from_x: f64,
    glide_from_y: f64,
    glide_to_x: f64,
    glide_to_y: f64,
    glide_t: f64,
    last_sample_ms: i64,
}

impl Default for LeftDrag {
    fn default() -> Self {
        let mut dwell = DwellStateMachine::default();
        dwell.set_dwell_ms(1600);
        Self {
            phase: LeftDragPhase::Idle,
            start_x: 0,
            start_y: 0,
            end_x: 0,
            end_y: 0,
            tip_x: 0.0,
            tip_y: 0.0,
            fan: None,
            hot: None,
            dwell,
            dwell_ms: 800,
            glide_from_x: 0.0,
            glide_from_y: 0.0,
            glide_to_x: 0.0,
            glide_to_y: 0.0,
            glide_t: 0.0,
            last_sample_ms: -1,
        }
    }
}

/// Side effect from the left-drag machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftDragEvent {
    None,
    Pressed,
    /// Cursor warp with the left button held. Qt emits this once at Aim dwell
    /// complete (`moveTo` into Choose) and during Glide, not on every Aim sample.
    DragTo {
        x: i32,
        y: i32,
    },
    Released {
        x: i32,
        y: i32,
    },
    Cancelled {
        x: i32,
        y: i32,
    },
    Reaim,
    Glide {
        x: i32,
        y: i32,
    },
}

impl LeftDrag {
    pub fn active(&self) -> bool {
        self.phase != LeftDragPhase::Idle
    }

    pub fn is_aiming(&self) -> bool {
        self.phase == LeftDragPhase::Aim
    }

    pub fn is_gliding(&self) -> bool {
        self.phase == LeftDragPhase::Glide
    }

    pub fn progress(&self) -> f64 {
        self.dwell.progress()
    }

    pub fn set_dwell_ms(&mut self, ms: i32) {
        self.dwell_ms = ms.max(1);
    }

    pub fn begin(&mut self, x: i32, y: i32) {
        self.phase = LeftDragPhase::Aim;
        self.start_x = x;
        self.start_y = y;
        self.end_x = x;
        self.end_y = y;
        self.tip_x = f64::from(x);
        self.tip_y = f64::from(y);
        self.fan = None;
        self.hot = None;
        self.glide_t = 0.0;
        self.last_sample_ms = -1;
        self.dwell.leave();
        self.dwell
            .set_dwell_ms(self.dwell_ms.saturating_mul(DRAG_FINISH_DWELL_SCALE));
    }

    /// `leftDragTo` 200 ms smoothstep from the press to a fixed end.
    pub fn begin_glide(&mut self, to_x: i32, to_y: i32) {
        self.glide_from_x = f64::from(self.start_x);
        self.glide_from_y = f64::from(self.start_y);
        self.glide_to_x = f64::from(to_x);
        self.glide_to_y = f64::from(to_y);
        self.glide_t = 0.0;
        self.tip_x = self.glide_from_x;
        self.tip_y = self.glide_from_y;
        self.end_x = to_x;
        self.end_y = to_y;
        self.fan = None;
        self.hot = None;
        self.last_sample_ms = -1;
        self.phase = LeftDragPhase::Glide;
        self.dwell.leave();
    }

    /// Advance the glide lerp. Ignored unless the phase is `Glide`.
    pub fn tick(&mut self, now_ms: i64, paused: bool) -> LeftDragEvent {
        if self.phase != LeftDragPhase::Glide {
            return LeftDragEvent::None;
        }
        if paused {
            self.last_sample_ms = -1;
            return LeftDragEvent::None;
        }
        let dt_sec = if self.last_sample_ms < 0 {
            0.016
        } else {
            ((now_ms - self.last_sample_ms) as f64 / 1000.0).clamp(0.004, 0.08)
        };
        self.last_sample_ms = now_ms;
        self.glide_t = (self.glide_t + dt_sec * 1000.0 / f64::from(DRAG_TO_GLIDE_MS)).min(1.0);
        let ease = self.glide_t * self.glide_t * (3.0 - 2.0 * self.glide_t);
        self.tip_x = self.glide_from_x + (self.glide_to_x - self.glide_from_x) * ease;
        self.tip_y = self.glide_from_y + (self.glide_to_y - self.glide_from_y) * ease;
        let x = self.tip_x.round() as i32;
        let y = self.tip_y.round() as i32;
        if self.glide_t < 1.0 {
            return LeftDragEvent::Glide { x, y };
        }
        self.end_x = x;
        self.end_y = y;
        self.phase = LeftDragPhase::Idle;
        self.fan = None;
        LeftDragEvent::Released { x, y }
    }

    pub fn cancel(&mut self) -> LeftDragEvent {
        if self.phase == LeftDragPhase::Idle {
            return LeftDragEvent::None;
        }
        let event = LeftDragEvent::Cancelled {
            x: self.start_x,
            y: self.start_y,
        };
        self.phase = LeftDragPhase::Idle;
        self.fan = None;
        self.dwell.leave();
        event
    }

    pub fn on_gaze(
        &mut self,
        now_ms: i64,
        valid: bool,
        gaze_x: f64,
        gaze_y: f64,
        screen: AssistRect,
    ) -> LeftDragEvent {
        if self.phase == LeftDragPhase::Idle {
            return LeftDragEvent::None;
        }
        if self.phase == LeftDragPhase::Glide {
            return LeftDragEvent::None;
        }
        if !valid {
            self.dwell.leave();
            self.hot = None;
            return LeftDragEvent::None;
        }
        match self.phase {
            LeftDragPhase::Aim => {
                self.end_x = gaze_x.round() as i32;
                self.end_y = gaze_y.round() as i32;
                self.tip_x = gaze_x;
                self.tip_y = gaze_y;
                let snap = self.dwell.on_gaze_sample(now_ms, true, "end");
                if !snap.activated {
                    return LeftDragEvent::None;
                }
                self.phase = LeftDragPhase::Choose;
                self.fan = Some(layout_drag_fan(gaze_x, gaze_y, screen));
                self.dwell.leave();
                self.dwell.set_dwell_ms(self.dwell_ms);
                LeftDragEvent::DragTo {
                    x: self.end_x,
                    y: self.end_y,
                }
            }
            LeftDragPhase::Choose => {
                let Some(fan) = self.fan else {
                    return LeftDragEvent::None;
                };
                self.hot = hit_drag_fan(&fan, gaze_x, gaze_y);
                let id = self
                    .hot
                    .map(|index| match fan.buttons[index].0 {
                        DragChoice::Release => "release",
                        DragChoice::Move => "move",
                        DragChoice::Cancel => "cancel",
                    })
                    .unwrap_or("");
                let snap = self.dwell.on_gaze_sample(now_ms, true, id);
                if !snap.activated {
                    return LeftDragEvent::None;
                }
                self.dwell.leave();
                match self
                    .hot
                    .and_then(|index| fan.buttons.get(index).map(|b| b.0))
                {
                    Some(DragChoice::Release) => {
                        self.phase = LeftDragPhase::Idle;
                        self.fan = None;
                        LeftDragEvent::Released {
                            x: self.end_x,
                            y: self.end_y,
                        }
                    }
                    Some(DragChoice::Cancel) => self.cancel(),
                    Some(DragChoice::Move) => {
                        self.phase = LeftDragPhase::Aim;
                        self.fan = None;
                        self.dwell
                            .set_dwell_ms(self.dwell_ms.saturating_mul(DRAG_FINISH_DWELL_SCALE));
                        LeftDragEvent::Reaim
                    }
                    None => LeftDragEvent::None,
                }
            }
            LeftDragPhase::Idle | LeftDragPhase::Glide => LeftDragEvent::None,
        }
    }
}

/// Repeating gaze click: place, click, re-arm until toggled off.
#[derive(Debug, Clone, Default)]
pub struct ClickLoop {
    armed: bool,
}

impl ClickLoop {
    pub fn armed(&self) -> bool {
        self.armed
    }

    pub fn set_armed(&mut self, armed: bool) {
        self.armed = armed;
    }

    pub fn toggle(&mut self) {
        self.armed = !self.armed;
    }

    /// After a successful place, stay armed so the next dwell can fire again.
    pub fn after_click(&self) -> bool {
        self.armed
    }
}

/// Gaze-follow smoothing profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GazeFollowProfile {
    Slow = 0,
    Sticky = 1,
    #[default]
    Smooth = 2,
    Snappy = 3,
}

impl GazeFollowProfile {
    pub fn from_int(value: i32) -> Self {
        match value.clamp(0, 3) {
            0 => Self::Slow,
            1 => Self::Sticky,
            3 => Self::Snappy,
            _ => Self::Smooth,
        }
    }

    pub fn from_token(token: &str) -> Self {
        match token.trim().to_ascii_lowercase().as_str() {
            "slow" => Self::Slow,
            "sticky" => Self::Sticky,
            "snappy" => Self::Snappy,
            _ => Self::Smooth,
        }
    }
}

/// Shared error→EMA follow for the live lens, gaze indicator, and gaze→mouse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GazeFollowStickiness {
    pub jitter_px: f64,
    pub full_track_px: f64,
    pub alpha_min: f64,
    pub alpha_max: f64,
}

impl GazeFollowStickiness {
    pub fn from_profile(profile: GazeFollowProfile) -> Self {
        match profile {
            GazeFollowProfile::Slow => Self {
                jitter_px: 12.0,
                full_track_px: 200.0,
                alpha_min: 0.03,
                alpha_max: 0.72,
            },
            GazeFollowProfile::Sticky => Self {
                jitter_px: 6.0,
                full_track_px: 140.0,
                alpha_min: 0.05,
                alpha_max: 0.88,
            },
            GazeFollowProfile::Smooth => Self {
                jitter_px: 4.5,
                full_track_px: 115.0,
                alpha_min: 0.08,
                alpha_max: 0.92,
            },
            GazeFollowProfile::Snappy => Self {
                jitter_px: 3.0,
                full_track_px: 90.0,
                alpha_min: 0.12,
                alpha_max: 0.95,
            },
        }
    }

    pub fn alpha_for_error(self, error_px: f64) -> f64 {
        let span = (self.full_track_px - self.jitter_px).max(1.0);
        let t = ((error_px - self.jitter_px) / span).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        let shaped = smooth * smooth;
        self.alpha_min + (self.alpha_max - self.alpha_min) * shaped
    }

    /// EMA-smooth `smooth` toward `raw` using stickiness for this error.
    pub fn smooth_point(self, smooth: &mut (f64, f64), valid: &mut bool, raw: (f64, f64)) {
        if !*valid {
            *smooth = raw;
            *valid = true;
            return;
        }
        let err = ((smooth.0 - raw.0).powi(2) + (smooth.1 - raw.1).powi(2)).sqrt();
        let alpha = self.alpha_for_error(err);
        smooth.0 = smooth.0 * (1.0 - alpha) + raw.0 * alpha;
        smooth.1 = smooth.1 * (1.0 - alpha) + raw.1 * alpha;
    }
}

/// Gaze-follow cursor state.
#[derive(Debug, Clone)]
pub struct GazeFollow {
    enabled: bool,
    valid: bool,
    smooth: (f64, f64),
    stickiness: GazeFollowStickiness,
}

impl Default for GazeFollow {
    fn default() -> Self {
        Self {
            enabled: false,
            valid: false,
            smooth: (0.0, 0.0),
            stickiness: GazeFollowStickiness::from_profile(GazeFollowProfile::Smooth),
        }
    }
}

impl GazeFollow {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.valid = false;
        }
    }

    pub fn set_profile(&mut self, profile: GazeFollowProfile) {
        self.stickiness = GazeFollowStickiness::from_profile(profile);
    }

    pub fn on_gaze(
        &mut self,
        valid: bool,
        x: f64,
        y: f64,
        pause_input: bool,
    ) -> Option<(f64, f64)> {
        if !self.enabled || !valid || pause_input {
            return None;
        }
        self.stickiness
            .smooth_point(&mut self.smooth, &mut self.valid, (x, y));
        Some(self.smooth)
    }
}

/// Reticle follow + speed-based opacity, matching `GazeReticle`.
#[derive(Debug, Clone)]
pub struct GazeReticle {
    enabled: bool,
    smooth_valid: bool,
    smooth: (f64, f64),
    stickiness: GazeFollowStickiness,
    last_ms: i64,
    last_pos: (f64, f64),
    have_pos: bool,
    opacity: f64,
}

impl Default for GazeReticle {
    fn default() -> Self {
        Self {
            enabled: false,
            smooth_valid: false,
            smooth: (0.0, 0.0),
            stickiness: GazeFollowStickiness::from_profile(GazeFollowProfile::Smooth),
            last_ms: -1,
            last_pos: (0.0, 0.0),
            have_pos: false,
            opacity: 0.25,
        }
    }
}

impl GazeReticle {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn opacity(&self) -> f64 {
        self.opacity
    }

    pub fn position(&self) -> Option<(f64, f64)> {
        self.have_pos.then_some(self.smooth)
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.smooth_valid = false;
            self.have_pos = false;
            self.last_ms = -1;
            self.opacity = 0.25;
        }
    }

    pub fn set_profile(&mut self, profile: GazeFollowProfile) {
        self.stickiness = GazeFollowStickiness::from_profile(profile);
    }

    pub fn on_gaze(&mut self, now_ms: i64, valid: bool, x: f64, y: f64) -> Option<(f64, f64, f64)> {
        if !self.enabled || !valid {
            self.have_pos = false;
            self.smooth_valid = false;
            self.last_ms = -1;
            return None;
        }
        self.stickiness
            .smooth_point(&mut self.smooth, &mut self.smooth_valid, (x, y));
        const MIN_OPACITY: f64 = 0.05;
        const MAX_OPACITY: f64 = 0.50;
        const FAST_PX_PER_SEC: f64 = 900.0;
        let mut target = MIN_OPACITY;
        if self.have_pos && self.last_ms >= 0 {
            let dt = ((now_ms - self.last_ms) as f64 / 1000.0).clamp(0.004, 0.08);
            let dx = self.smooth.0 - self.last_pos.0;
            let dy = self.smooth.1 - self.last_pos.1;
            let speed = (dx * dx + dy * dy).sqrt() / dt;
            let t = (speed / FAST_PX_PER_SEC).clamp(0.0, 1.0);
            let shaped = t * t * (3.0 - 2.0 * t);
            target = MIN_OPACITY + (MAX_OPACITY - MIN_OPACITY) * shaped;
        }
        const ALPHA: f64 = 0.08;
        self.opacity = self.opacity * (1.0 - ALPHA) + target * ALPHA;
        self.last_pos = self.smooth;
        self.last_ms = now_ms;
        self.have_pos = true;
        Some((self.smooth.0, self.smooth.1, self.opacity))
    }
}

/// Splash tour phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplashPhase {
    Welcome,
    Menu,
    OpenMenu,
    Sleep,
    Suspend,
    Callouts,
    Fade,
    #[default]
    Done,
}

/// Splash nav chips. Next / Previous / Skip are dwell targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplashNav {
    #[default]
    None,
    Prev,
    Next,
    Skip,
}

pub const SPLASH_NAV_DWELL_MS: i32 = 650;
pub const SPLASH_NAV_STABLE_PX: f64 = 48.0;
pub const SPLASH_BLUR_RADIUS: f64 = 28.0;
pub const SPLASH_GAZE_RADIUS: f64 = 32.0;
pub const SPLASH_WANTED_SCALE: f64 = 0.85;
pub const SPLASH_MINI_TOP_PAD: f64 = 16.0;
pub const SPLASH_CHIP_W: f64 = 200.0;
pub const SPLASH_CHIP_H: f64 = 100.0;
pub const SPLASH_CHIP_GAP: f64 = 14.0;
pub const SPLASH_CHIP_RADIUS: f64 = 16.0;
pub const SPLASH_STEP_COUNT: i32 = 6;

/// One splash tour row. Matches Qt `splash::Spec`.
#[derive(Debug, Clone, Copy)]
pub struct SplashSpec {
    pub intro_ms: i32,
    pub auto_ms: i32,
    pub recapture_ms: i32,
    pub step: i32,
    pub title: &'static str,
    pub mini: bool,
    pub scale_from_one: bool,
    pub scale_to_one: bool,
    pub open_menu: bool,
    pub close_menu: bool,
    pub open_more: bool,
    pub suspend: i32,
    pub welcome: bool,
    pub callouts: bool,
    pub gaze_cue: bool,
}

impl SplashPhase {
    pub fn spec(self) -> SplashSpec {
        match self {
            SplashPhase::Welcome => SplashSpec {
                intro_ms: 0,
                auto_ms: 0,
                recapture_ms: 480,
                step: 1,
                title: "Welcome",
                mini: false,
                scale_from_one: true,
                scale_to_one: true,
                open_menu: false,
                close_menu: true,
                open_more: false,
                suspend: 0,
                welcome: true,
                callouts: false,
                gaze_cue: false,
            },
            SplashPhase::Menu => SplashSpec {
                intro_ms: 900,
                auto_ms: 0,
                recapture_ms: 480,
                step: 2,
                title: "Menu",
                mini: true,
                scale_from_one: true,
                scale_to_one: false,
                open_menu: false,
                close_menu: true,
                open_more: false,
                suspend: 0,
                welcome: true,
                callouts: false,
                gaze_cue: true,
            },
            SplashPhase::OpenMenu => SplashSpec {
                intro_ms: 0,
                auto_ms: 0,
                recapture_ms: 420,
                step: 3,
                title: "Drawer",
                mini: true,
                scale_from_one: false,
                scale_to_one: false,
                open_menu: true,
                close_menu: false,
                open_more: false,
                suspend: 0,
                welcome: false,
                callouts: false,
                gaze_cue: true,
            },
            SplashPhase::Sleep => SplashSpec {
                intro_ms: 850,
                auto_ms: 0,
                recapture_ms: 420,
                step: 4,
                title: "Sleep",
                mini: true,
                scale_from_one: false,
                scale_to_one: false,
                open_menu: false,
                close_menu: false,
                open_more: false,
                suspend: 0,
                welcome: false,
                callouts: false,
                gaze_cue: true,
            },
            SplashPhase::Suspend => SplashSpec {
                intro_ms: 0,
                auto_ms: 0,
                recapture_ms: -1,
                step: 5,
                title: "Pause",
                mini: true,
                scale_from_one: false,
                scale_to_one: false,
                open_menu: false,
                close_menu: false,
                open_more: false,
                suspend: 1,
                welcome: false,
                callouts: false,
                gaze_cue: false,
            },
            SplashPhase::Callouts => SplashSpec {
                intro_ms: 0,
                auto_ms: 0,
                recapture_ms: -1,
                step: 6,
                title: "Tools",
                mini: true,
                scale_from_one: false,
                scale_to_one: false,
                open_menu: false,
                close_menu: false,
                open_more: true,
                suspend: 0,
                welcome: false,
                callouts: true,
                gaze_cue: false,
            },
            SplashPhase::Fade => SplashSpec {
                intro_ms: 0,
                auto_ms: 480,
                recapture_ms: -1,
                step: 6,
                title: "",
                mini: false,
                scale_from_one: false,
                scale_to_one: true,
                open_menu: false,
                close_menu: false,
                open_more: false,
                suspend: 0,
                welcome: false,
                callouts: false,
                gaze_cue: false,
            },
            SplashPhase::Done => SplashSpec {
                intro_ms: 0,
                auto_ms: 0,
                recapture_ms: -1,
                step: 6,
                title: "",
                mini: false,
                scale_from_one: true,
                scale_to_one: true,
                open_menu: false,
                close_menu: false,
                open_more: false,
                suspend: 0,
                welcome: false,
                callouts: false,
                gaze_cue: false,
            },
        }
    }
}

/// Centered Previous / Next / Skip cluster in screen-local pixels.
pub fn splash_nav_cluster(screen: AssistRect) -> AssistRect {
    let total_w = 3.0 * SPLASH_CHIP_W + 2.0 * SPLASH_CHIP_GAP;
    AssistRect::new(
        screen.x + screen.w * 0.5 - total_w * 0.5,
        screen.y + screen.h * 0.5 - SPLASH_CHIP_H * 0.5,
        total_w,
        SPLASH_CHIP_H,
    )
}

pub fn splash_nav_rect(screen: AssistRect, nav: SplashNav) -> AssistRect {
    let cluster = splash_nav_cluster(screen);
    let index = match nav {
        SplashNav::Prev => 0.0,
        SplashNav::Next => 1.0,
        SplashNav::Skip => 2.0,
        SplashNav::None => return AssistRect::new(0.0, 0.0, 0.0, 0.0),
    };
    AssistRect::new(
        cluster.x + index * (SPLASH_CHIP_W + SPLASH_CHIP_GAP),
        cluster.y,
        SPLASH_CHIP_W,
        SPLASH_CHIP_H,
    )
}

pub fn splash_hit_nav(screen: AssistRect, x: f64, y: f64) -> SplashNav {
    if splash_nav_rect(screen, SplashNav::Skip).contains(x, y) {
        SplashNav::Skip
    } else if splash_nav_rect(screen, SplashNav::Next).contains(x, y) {
        SplashNav::Next
    } else if splash_nav_rect(screen, SplashNav::Prev).contains(x, y) {
        SplashNav::Prev
    } else {
        SplashNav::None
    }
}

/// Startup splash / dock tour.
#[derive(Debug, Clone)]
pub struct SplashState {
    active: bool,
    phase: SplashPhase,
    elapsed_ms: i32,
    nav_hit: SplashNav,
    nav_progress: f64,
    nav_tracking: bool,
    nav_commit_x: f64,
    nav_commit_y: f64,
    nav_last_ms: i64,
}

impl Default for SplashState {
    fn default() -> Self {
        Self {
            active: false,
            phase: SplashPhase::Done,
            elapsed_ms: 0,
            nav_hit: SplashNav::None,
            nav_progress: 0.0,
            nav_tracking: false,
            nav_commit_x: 0.0,
            nav_commit_y: 0.0,
            nav_last_ms: -1,
        }
    }
}

impl SplashState {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn phase(&self) -> SplashPhase {
        self.phase
    }

    pub fn elapsed_ms(&self) -> i32 {
        self.elapsed_ms
    }

    pub fn spec(&self) -> SplashSpec {
        self.phase.spec()
    }

    pub fn nav_hit(&self) -> SplashNav {
        self.nav_hit
    }

    pub fn nav_progress(&self) -> f64 {
        self.nav_progress
    }

    pub fn start(&mut self) {
        self.active = true;
        self.phase = SplashPhase::Welcome;
        self.elapsed_ms = 0;
        self.reset_nav();
    }

    pub fn skip(&mut self) {
        if self.active && self.phase != SplashPhase::Fade && self.phase != SplashPhase::Done {
            self.enter(SplashPhase::Fade);
        }
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.phase = SplashPhase::Done;
        self.elapsed_ms = 0;
        self.reset_nav();
    }

    fn next_phase(phase: SplashPhase) -> SplashPhase {
        match phase {
            SplashPhase::Welcome => SplashPhase::Menu,
            SplashPhase::Menu => SplashPhase::OpenMenu,
            SplashPhase::OpenMenu => SplashPhase::Sleep,
            SplashPhase::Sleep => SplashPhase::Suspend,
            SplashPhase::Suspend => SplashPhase::Callouts,
            SplashPhase::Callouts => SplashPhase::Fade,
            SplashPhase::Fade | SplashPhase::Done => SplashPhase::Done,
        }
    }

    fn enter(&mut self, phase: SplashPhase) {
        if phase == SplashPhase::Done {
            self.cancel();
            return;
        }
        self.phase = phase;
        self.elapsed_ms = 0;
        self.reset_nav();
    }

    pub fn prev_enabled(&self) -> bool {
        self.phase != SplashPhase::Welcome && self.phase != SplashPhase::Done
    }

    pub fn next_enabled(&self) -> bool {
        self.phase != SplashPhase::Fade && self.phase != SplashPhase::Done
    }

    pub fn go_next(&mut self) {
        if !self.active {
            return;
        }
        let intro = self.phase.spec().intro_ms;
        if intro > 0 && self.elapsed_ms < intro {
            self.elapsed_ms = intro;
            return;
        }
        if self.phase < SplashPhase::Fade {
            self.enter(Self::next_phase(self.phase));
        }
    }

    pub fn go_prev(&mut self) {
        if !self.active || self.phase == SplashPhase::Welcome || self.phase == SplashPhase::Done {
            return;
        }
        let mut phase = self.phase as u8;
        while phase > 0 {
            phase -= 1;
            let prev = match phase {
                0 => SplashPhase::Welcome,
                1 => SplashPhase::Menu,
                2 => SplashPhase::OpenMenu,
                3 => SplashPhase::Sleep,
                4 => SplashPhase::Suspend,
                5 => SplashPhase::Callouts,
                6 => SplashPhase::Fade,
                _ => SplashPhase::Done,
            };
            if prev.spec().auto_ms == 0 {
                self.enter(prev);
                return;
            }
        }
    }

    pub fn tick(&mut self, dt_ms: i32) {
        if !self.active {
            return;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms.max(0));
        let auto = self.phase.spec().auto_ms;
        if auto > 0 && self.elapsed_ms >= auto {
            if self.phase == SplashPhase::Fade {
                self.cancel();
            } else {
                self.enter(Self::next_phase(self.phase));
            }
        }
    }

    /// Overlay opacity. Fade runs 1 → 0 over 480 ms.
    pub fn fade_alpha(&self) -> f64 {
        if !self.active {
            return 0.0;
        }
        if self.phase == SplashPhase::Fade {
            let t = (f64::from(self.elapsed_ms) / 480.0).clamp(0.0, 1.0);
            return 1.0 - t;
        }
        if self.phase == SplashPhase::Done {
            0.0
        } else {
            1.0
        }
    }

    pub fn enter_fade(&self) -> f64 {
        (f64::from(self.elapsed_ms) / 320.0).clamp(0.0, 1.0)
    }

    pub fn phase_t(&self) -> f64 {
        let spec = self.phase.spec();
        let dur = if spec.intro_ms > 0 {
            spec.intro_ms
        } else {
            spec.auto_ms
        };
        if dur <= 0 {
            1.0
        } else {
            (f64::from(self.elapsed_ms) / f64::from(dur)).clamp(0.0, 1.0)
        }
    }

    /// Drive Previous / Next / Skip dwell. Coordinates are screen-local.
    pub fn on_gaze(&mut self, now_ms: i64, valid: bool, x: f64, y: f64, screen: AssistRect) {
        if !self.active {
            return;
        }
        let mut dt_sec = 0.016;
        if self.nav_last_ms >= 0 {
            dt_sec = ((now_ms - self.nav_last_ms) as f64 / 1000.0).clamp(0.004, 0.08);
        }
        self.nav_last_ms = now_ms;
        if !valid {
            self.reset_nav();
            return;
        }
        let mut hit = splash_hit_nav(screen, x, y);
        if (hit == SplashNav::Prev && !self.prev_enabled())
            || (hit == SplashNav::Next && !self.next_enabled())
        {
            hit = SplashNav::None;
        }
        if hit != self.nav_hit {
            self.nav_hit = hit;
            self.reset_dwell();
        }
        if hit == SplashNav::None {
            return;
        }
        if !self.sample_nav(x, y, dt_sec) {
            return;
        }
        self.reset_nav();
        self.activate_nav(hit);
    }

    /// Mouse click on a nav chip activates it immediately.
    pub fn click_nav(&mut self, x: f64, y: f64, screen: AssistRect) -> bool {
        if !self.active {
            return false;
        }
        let hit = splash_hit_nav(screen, x, y);
        if hit == SplashNav::None {
            return false;
        }
        if (hit == SplashNav::Prev && !self.prev_enabled())
            || (hit == SplashNav::Next && !self.next_enabled())
        {
            return true;
        }
        self.activate_nav(hit);
        true
    }

    fn activate_nav(&mut self, hit: SplashNav) {
        match hit {
            SplashNav::Skip => self.skip(),
            SplashNav::Next => self.go_next(),
            SplashNav::Prev => self.go_prev(),
            SplashNav::None => {}
        }
    }

    fn reset_nav(&mut self) {
        self.nav_hit = SplashNav::None;
        self.reset_dwell();
        self.nav_last_ms = -1;
    }

    fn reset_dwell(&mut self) {
        self.nav_tracking = false;
        self.nav_progress = 0.0;
        self.nav_commit_x = 0.0;
        self.nav_commit_y = 0.0;
    }

    fn sample_nav(&mut self, x: f64, y: f64, dt_sec: f64) -> bool {
        if !self.nav_tracking {
            self.nav_tracking = true;
            self.nav_commit_x = x;
            self.nav_commit_y = y;
            self.nav_progress = 0.0;
            return false;
        }
        let dx = x - self.nav_commit_x;
        let dy = y - self.nav_commit_y;
        let dist = (dx * dx + dy * dy).sqrt();
        let dwell = f64::from(SPLASH_NAV_DWELL_MS);
        if dist <= SPLASH_NAV_STABLE_PX {
            self.nav_commit_x = self.nav_commit_x * 0.84 + x * 0.16;
            self.nav_commit_y = self.nav_commit_y * 0.84 + y * 0.16;
            self.nav_progress = (self.nav_progress + dt_sec * 1000.0 / dwell).clamp(0.0, 1.0);
        } else {
            let freeze = 80.0;
            let cancel = 120.0;
            let reverse = 1.6;
            let bleed = if dist <= freeze {
                reverse
            } else if dist <= cancel {
                reverse * 1.8
            } else {
                reverse * 2.6
            };
            self.nav_progress =
                (self.nav_progress - dt_sec * 1000.0 / dwell * bleed).clamp(0.0, 1.0);
            let pull = if dist <= freeze { 0.28 } else { 0.42 };
            self.nav_commit_x = self.nav_commit_x * (1.0 - pull) + x * pull;
            self.nav_commit_y = self.nav_commit_y * (1.0 - pull) + y * pull;
            if self.nav_progress <= 0.001 {
                self.nav_commit_x = x;
                self.nav_commit_y = y;
                self.nav_progress = 0.0;
            }
        }
        self.nav_progress >= 1.0
    }
}

impl PartialOrd for SplashPhase {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SplashPhase {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (*self as u8).cmp(&(*other as u8))
    }
}

pub const GAZE_ABSENT_MS: i64 = 60_000;
pub const GAZE_LOSS_NOTICE_MS: i64 = 10_000;

/// Tracking-loss grace and banner.
#[derive(Debug, Clone, Default)]
pub struct TrackingLossState {
    running: bool,
    had_live: bool,
    invalid_open: bool,
    invalid_since_ms: i64,
    last_gaze_ms: i64,
    stream_start_ms: i64,
    gaze_seen: bool,
    hold: bool,
    disconnected: bool,
    notice_until_ms: i64,
}

impl TrackingLossState {
    pub fn note_running(&mut self, now_ms: i64) {
        if !self.running {
            self.running = true;
            self.stream_start_ms = now_ms;
        }
    }

    pub fn note_stopped(&mut self) {
        self.running = false;
        self.disconnected = true;
        self.hold = true;
        self.notice_until_ms = 0;
    }

    pub fn on_gaze(&mut self, now_ms: i64, valid: bool) {
        self.gaze_seen = true;
        self.last_gaze_ms = now_ms;
        if valid {
            self.had_live = true;
            self.invalid_open = false;
            self.hold = false;
            self.disconnected = false;
            self.notice_until_ms = 0;
            return;
        }
        if !self.had_live || self.hold {
            return;
        }
        if !self.invalid_open {
            self.invalid_open = true;
            self.invalid_since_ms = now_ms;
            return;
        }
        if now_ms - self.invalid_since_ms >= GAZE_ABSENT_MS {
            self.enter_loss(now_ms, false);
        }
    }

    pub fn poll(&mut self, now_ms: i64) {
        if !self.running || self.hold {
            return;
        }
        let reference = if self.gaze_seen {
            self.last_gaze_ms
        } else {
            self.stream_start_ms
        };
        if now_ms - reference >= GAZE_ABSENT_MS {
            self.enter_loss(now_ms, false);
        }
    }

    fn enter_loss(&mut self, now_ms: i64, disconnected: bool) {
        self.hold = true;
        self.disconnected = disconnected;
        if !disconnected {
            self.notice_until_ms = now_ms + GAZE_LOSS_NOTICE_MS;
        } else {
            self.notice_until_ms = 0;
        }
    }

    pub fn hold(&self) -> bool {
        self.hold
    }

    /// Banner is shown while the tracker is up, gaze is missing, and the 10 s notice is live.
    pub fn banner_visible(&self, now_ms: i64) -> bool {
        self.hold && !self.disconnected && self.running && now_ms < self.notice_until_ms
    }

    pub fn status_text(&self) -> &'static str {
        if self.hold {
            "No gaze detected"
        } else {
            ""
        }
    }

    /// Open pages close when the 10 s notice ends and gaze is still missing.
    /// A disconnect releases outputs and does not close pages.
    #[must_use]
    pub fn pages_should_close(&self, now_ms: i64) -> bool {
        self.hold
            && self.running
            && !self.disconnected
            && self.notice_until_ms > 0
            && now_ms >= self.notice_until_ms
    }
}

/// Dwell-suspend amber frame.
#[derive(Debug, Clone, Default)]
pub struct DwellSuspendState {
    suspended: bool,
}

impl DwellSuspendState {
    pub fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }

    pub fn border_px(&self) -> i32 {
        6
    }
}

/// Rescue overlay mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RescueMode {
    #[default]
    Hidden,
    Yield,
    CrashLoop,
}

/// Rescue countdown / overlay.
#[derive(Debug, Clone)]
pub struct RescueState {
    mode: RescueMode,
    hover: Option<usize>,
    dwell_started_ms: i64,
}

impl Default for RescueState {
    fn default() -> Self {
        Self {
            mode: RescueMode::Hidden,
            hover: None,
            dwell_started_ms: -1,
        }
    }
}

pub const RESCUE_DWELL_MS: i64 = 900;
pub const RESCUE_CELL_W: f64 = 240.0;
pub const RESCUE_CELL_H: f64 = 120.0;
pub const RESCUE_GAP: f64 = 16.0;

impl RescueState {
    pub fn mode(&self) -> RescueMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: RescueMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.hover = None;
        self.dwell_started_ms = -1;
    }

    pub fn labels(&self) -> &'static [&'static str] {
        match self.mode {
            RescueMode::Yield => &["Show desktop"],
            RescueMode::CrashLoop => &["Restart", "Mouse pointer", "Quit"],
            RescueMode::Hidden => &[],
        }
    }

    pub fn hover(&self) -> Option<usize> {
        self.hover
    }

    pub fn progress(&self, now_ms: i64) -> f64 {
        if self.hover.is_none() || self.dwell_started_ms < 0 {
            return 0.0;
        }
        ((now_ms - self.dwell_started_ms) as f64 / RESCUE_DWELL_MS as f64).clamp(0.0, 1.0)
    }

    /// Layout rescue cells along the bottom of `screen`.
    pub fn cell_rects(&self, screen: AssistRect) -> Vec<AssistRect> {
        let labels = self.labels();
        let count = labels.len();
        if count == 0 {
            return Vec::new();
        }
        let total = count as f64 * RESCUE_CELL_W + (count.saturating_sub(1) as f64) * RESCUE_GAP;
        let x0 = screen.x + screen.w * 0.5 - total * 0.5;
        let y0 = screen.bottom() - RESCUE_CELL_H - 48.0;
        (0..count)
            .map(|index| {
                AssistRect::new(
                    x0 + index as f64 * (RESCUE_CELL_W + RESCUE_GAP),
                    y0,
                    RESCUE_CELL_W,
                    RESCUE_CELL_H,
                )
            })
            .collect()
    }

    /// Feed aim. Returns the fired cell index when dwell completes.
    pub fn on_aim(
        &mut self,
        now_ms: i64,
        valid: bool,
        x: f64,
        y: f64,
        screen: AssistRect,
    ) -> Option<usize> {
        if self.mode == RescueMode::Hidden {
            return None;
        }
        let cells = self.cell_rects(screen);
        let hit = if valid {
            cells.iter().position(|cell| cell.contains(x, y))
        } else {
            None
        };
        if hit != self.hover {
            self.hover = hit;
            self.dwell_started_ms = if hit.is_some() { now_ms } else { -1 };
            return None;
        }
        if let Some(index) = hit {
            if self.dwell_started_ms >= 0 && now_ms - self.dwell_started_ms >= RESCUE_DWELL_MS {
                self.dwell_started_ms = -1;
                self.hover = None;
                return Some(index);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> AssistRect {
        AssistRect::new(0.0, 0.0, 1920.0, 1080.0)
    }

    #[test]
    fn combo_mouse_center_is_deadzone() {
        let layout = make_combo_layout(960.0, 540.0, screen(), 40.0, 100.0, 200.0);
        let hit = hit_pie(960.0, 540.0, 960.0, 540.0, &layout);
        assert_eq!(hit.band, PieBand::Deadzone);
        let near = hit_pie(960.0, 510.0, 960.0, 540.0, &layout);
        assert_eq!(near.band, PieBand::Deadzone);
    }

    #[test]
    fn combo_mouse_drift_ring_and_wedges() {
        let layout = make_combo_layout(960.0, 540.0, screen(), 40.0, 100.0, 200.0);
        let drift = hit_pie(960.0, 540.0 - 70.0, 960.0, 540.0, &layout);
        assert_eq!(drift.band, PieBand::Drift);
        let up = hit_pie(960.0, 540.0 - 150.0, 960.0, 540.0, &layout);
        assert_eq!(up.band, PieBand::Slice);
        assert_eq!(ComboSlice::from_id(up.wedge), Some(ComboSlice::Drag));
        let outside = hit_pie(960.0, 540.0 - 240.0, 960.0, 540.0, &layout);
        assert_eq!(outside.band, PieBand::None);
    }

    #[test]
    fn combo_mouse_full_pack_walks_clockwise() {
        let layout = make_combo_layout(960.0, 540.0, screen(), 40.0, 100.0, 200.0);
        assert_eq!(layout.wedges.len(), 5);
        let ids: Vec<i32> = layout.wedges.iter().map(|wedge| wedge.id).collect();
        assert_eq!(
            ids,
            vec![
                ComboSlice::Drag as i32,
                ComboSlice::Move as i32,
                ComboSlice::Cancel as i32,
                ComboSlice::Left as i32,
                ComboSlice::Right as i32
            ]
        );
    }

    #[test]
    fn look_to_scroll_gain_ramps_and_locks_axes() {
        let mut settings = LookToMapSettings::for_dest(LookToDest::Scroll);
        clamp_look_to_map_settings(LookToDest::Scroll, &mut settings);
        assert_eq!(look_to_gain(40.0, &settings), 0.0);
        let mid = (f64::from(settings.deadzone_px) + f64::from(settings.max_px)) * 0.5;
        let gain = look_to_gain(mid, &settings);
        assert!((gain - 0.5).abs() < 0.02, "gain {gain}");
        assert_eq!(
            look_to_gain(f64::from(settings.max_px) + 10.0, &settings),
            1.0
        );

        let mut vertical = 1.0;
        let mut horizontal = 1.0;
        apply_lts_scroll_mode(LtsScrollMode::Vertical, &mut vertical, &mut horizontal);
        assert_eq!(horizontal, 0.0);
        assert_eq!(vertical, 1.0);
        apply_lts_scroll_mode(LtsScrollMode::Horizontal, &mut vertical, &mut horizontal);
        assert_eq!(vertical, 0.0);
    }

    #[test]
    fn look_to_scroll_engages_past_deadzone() {
        let mut map = LookToScroll::new(LookToDest::Scroll);
        map.set_enabled(true);
        map.set_origin(960.0, 540.0);
        let sample = |now_ms, x, y| AssistSample {
            now_ms,
            valid: true,
            x,
            y,
            pause_input: false,
        };
        let (idle, _) = map.on_gaze(sample(0, 960.0, 540.0), screen(), None);
        assert!(!idle.engaged);
        let (live, _) = map.on_gaze(sample(16, 960.0, 540.0 + 200.0), screen(), None);
        assert!(live.engaged);
        assert!(live.gain > 0.3);
        assert!(live.scroll_v_px.abs() > 0.0);
        let mut vertical_only = LookToMapSettings::for_dest(LookToDest::Scroll);
        vertical_only.axis_mode = LtsScrollMode::Vertical;
        map.set_config(vertical_only);
        let (locked, _) = map.on_gaze(sample(32, 960.0 + 200.0, 540.0), screen(), None);
        assert_eq!(locked.scroll_h_px, 0.0);
    }

    #[test]
    fn look_to_hub_owns_gaze_and_rings_size_the_overlay() {
        let mut map = LookToScroll::new(LookToDest::Scroll);
        map.set_enabled(true);
        map.set_origin(960.0, 540.0);
        assert!(map.contains_gaze(960.0, 540.0));
        assert!(map.contains_gaze(960.0, 540.0 + 20.0));
        assert!(!map.contains_gaze(960.0, 540.0 + 200.0));
        map.set_enabled(false);
        assert!(!map.contains_gaze(960.0, 540.0));

        let mut settings = LookToMapSettings::for_dest(LookToDest::Scroll);
        settings.chrome_inner = LookToPartChrome {
            border: true,
            fill: false,
        };
        settings.chrome_max = LookToPartChrome {
            border: true,
            fill: true,
        };
        settings.chrome_outer = LookToPartChrome::default();
        settings.outer_deadzone_enabled = false;
        clamp_look_to_map_settings(LookToDest::Scroll, &mut settings);
        assert!(look_to_shows_any_ring(&settings));
        assert_eq!(look_to_overlay_radius_px(&settings), settings.max_px);
        settings.outer_deadzone_enabled = true;
        assert_eq!(
            look_to_overlay_radius_px(&settings),
            settings.outer_deadzone_px
        );
        assert!((look_to_ring_stroke_px(80.0) - 4.8).abs() < 0.01);
    }

    #[test]
    fn mag_pick_maps_zoom_window_back_to_screen() {
        let screen = PixelRect::new(0, 0, 1920, 1080);
        let spec = MagPresentation {
            src_center_x: 400,
            src_center_y: 300,
            dest_center_x: 400,
            dest_center_y: 300,
            dest_side: 400,
            zoom: 4.0,
        };
        let (source, display) = layout_mag_window(screen, spec).expect("layout");
        assert_eq!(display.width, 400);
        assert_eq!(source.width, 100);
        let (sx, sy) = map_display_to_source(
            f64::from(display.left),
            f64::from(display.top),
            source,
            display,
        );
        assert_eq!((sx, sy), (source.left, source.top));
        let (cx, cy) = map_display_to_source(
            f64::from(display.left) + f64::from(display.width) * 0.5,
            f64::from(display.top) + f64::from(display.height) * 0.5,
            source,
            display,
        );
        assert!((cx - (source.left + source.width / 2)).abs() <= 1);
        assert!((cy - (source.top + source.height / 2)).abs() <= 1);
    }

    #[test]
    fn gaze_follow_stickiness_holds_small_jitter() {
        let sticky = GazeFollowStickiness::from_profile(GazeFollowProfile::Sticky);
        assert!((sticky.alpha_for_error(0.0) - sticky.alpha_min).abs() < 1e-9);
        assert!((sticky.alpha_for_error(sticky.jitter_px) - sticky.alpha_min).abs() < 1e-9);
        assert!(sticky.alpha_for_error(sticky.full_track_px) > sticky.alpha_min + 0.5);
        let mut smooth = (0.0, 0.0);
        let mut valid = false;
        sticky.smooth_point(&mut smooth, &mut valid, (10.0, 0.0));
        assert!(valid);
        assert_eq!(smooth, (10.0, 0.0));
        sticky.smooth_point(&mut smooth, &mut valid, (12.0, 0.0));
        assert!(smooth.0 > 10.0 && smooth.0 < 12.0);
        let slow = GazeFollowStickiness::from_profile(GazeFollowProfile::Slow);
        let snappy = GazeFollowStickiness::from_profile(GazeFollowProfile::Snappy);
        assert!(slow.alpha_for_error(40.0) < snappy.alpha_for_error(40.0));
    }

    #[test]
    fn tracking_loss_waits_sixty_seconds_then_shows_banner() {
        let mut watch = TrackingLossState::default();
        watch.note_running(0);
        watch.on_gaze(0, true);
        watch.on_gaze(100, false);
        watch.on_gaze(100 + GAZE_ABSENT_MS - 1, false);
        assert!(!watch.hold());
        watch.on_gaze(100 + GAZE_ABSENT_MS, false);
        assert!(watch.hold());
        assert!(watch.banner_visible(100 + GAZE_ABSENT_MS));
        assert!(!watch.banner_visible(100 + GAZE_ABSENT_MS + GAZE_LOSS_NOTICE_MS));
        watch.on_gaze(100 + GAZE_ABSENT_MS + 50, true);
        assert!(!watch.hold());
        assert!(!watch.banner_visible(100 + GAZE_ABSENT_MS + 50));
    }

    #[test]
    fn tracking_loss_disconnect_skips_the_banner() {
        let mut watch = TrackingLossState::default();
        watch.note_running(0);
        watch.on_gaze(0, true);
        watch.note_stopped();
        assert!(watch.hold());
        assert!(!watch.banner_visible(10));
    }

    #[test]
    fn dwell_suspend_and_rescue_countdown() {
        let mut suspend = DwellSuspendState::default();
        assert!(!suspend.suspended());
        suspend.set_suspended(true);
        assert!(suspend.suspended());
        assert_eq!(suspend.border_px(), 6);

        let mut rescue = RescueState::default();
        rescue.set_mode(RescueMode::CrashLoop);
        let cells = rescue.cell_rects(screen());
        assert_eq!(cells.len(), 3);
        let first = cells[0];
        let cx = first.x + first.w * 0.5;
        let cy = first.y + first.h * 0.5;
        assert!(rescue.on_aim(0, true, cx, cy, screen()).is_none());
        assert_eq!(rescue.hover(), Some(0));
        assert!(rescue.progress(450) > 0.4);
        assert_eq!(
            rescue.on_aim(RESCUE_DWELL_MS, true, cx, cy, screen()),
            Some(0)
        );
        rescue.set_mode(RescueMode::Hidden);
        assert!(rescue.labels().is_empty());
    }

    #[test]
    fn splash_skip_fades_out() {
        let mut splash = SplashState::default();
        splash.start();
        assert!(splash.active());
        assert_eq!(splash.fade_alpha(), 1.0);
        splash.skip();
        assert_eq!(splash.phase(), SplashPhase::Fade);
        splash.tick(240);
        let mid = splash.fade_alpha();
        assert!(mid > 0.4 && mid < 0.6, "fade {mid}");
        splash.tick(240);
        assert!(!splash.active());
        assert_eq!(splash.fade_alpha(), 0.0);
    }

    #[test]
    fn splash_dwell_advances_and_skips() {
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        let mut splash = SplashState::default();
        splash.start();
        assert_eq!(splash.phase(), SplashPhase::Welcome);
        assert!(!splash.prev_enabled());
        let next = splash_nav_rect(screen, SplashNav::Next);
        let (nx, ny) = (next.x + next.w * 0.5, next.y + next.h * 0.5);
        splash.on_gaze(0, true, nx, ny, screen);
        assert_eq!(splash.nav_hit(), SplashNav::Next);
        let mut now = 0;
        while now < 240 {
            now += 16;
            splash.on_gaze(now, true, nx, ny, screen);
        }
        assert!(splash.nav_progress() > 0.2 && splash.nav_progress() < 0.5);
        while splash.phase() == SplashPhase::Welcome && now < 900 {
            now += 16;
            splash.on_gaze(now, true, nx, ny, screen);
        }
        assert_eq!(splash.phase(), SplashPhase::Menu);
        splash.go_next();
        assert_eq!(splash.phase(), SplashPhase::Menu);
        splash.tick(900);
        splash.go_next();
        assert_eq!(splash.phase(), SplashPhase::OpenMenu);
        splash.go_prev();
        assert_eq!(splash.phase(), SplashPhase::Menu);
        let skip = splash_nav_rect(screen, SplashNav::Skip);
        assert!(splash.click_nav(skip.x + 10.0, skip.y + 10.0, screen));
        assert_eq!(splash.phase(), SplashPhase::Fade);
        splash.tick(480);
        assert!(!splash.active());
    }

    #[test]
    fn look_to_pie_hits_configured_slots() {
        let pie = LookToPie::default();
        let layout = make_lts_layout(960.0, 540.0, screen(), 40.0, 100.0, 200.0, &pie);
        let hit = hit_pie(960.0, 540.0 - 150.0, 960.0, 540.0, &layout);
        assert_eq!(hit.band, PieBand::Slice);
        assert_eq!(
            lts_menu_action_from_hit(hit.band, hit.wedge, &pie),
            LtsMenuAction::Faster
        );
        assert_eq!(
            lts_menu_action_from_hit(PieBand::Deadzone, 0, &pie),
            LtsMenuAction::None
        );
    }

    #[test]
    fn look_to_pie_preview_layout_centers_a_full_pie() {
        let pie = LookToPie::default();
        let cell = AssistRect::new(0.0, 0.0, 400.0, 400.0);
        let (ox, oy, layout) =
            look_to_pie_preview_layout(cell, PieRegion::from_place_id("c"), &pie);
        assert!((ox - 200.0).abs() < 1e-9);
        assert!((oy - 200.0).abs() < 1e-9);
        assert_eq!(layout.wedges.len(), pie.count);
        let hit = hit_pie(200.0, 40.0, ox, oy, &layout);
        assert_eq!(hit.band, PieBand::Slice);
        let left = look_to_pie_preview_layout(cell, PieRegion::from_place_id("l"), &pie);
        assert!(left.0 < 40.0);
        assert_eq!(PieRegion::from_place_id("full"), PieRegion::Full);
        assert_eq!(PieRegion::from_place_id("top"), PieRegion::Top);
        let caption = look_to_pie_preview_caption("c", 1, &pie, LtsScrollMode::Both);
        assert!(caption.starts_with("full|1|"), "{caption}");
        let parsed = look_to_pie_preview_from_caption(&caption).unwrap();
        assert_eq!(parsed.place, PieRegion::Full);
        assert_eq!(parsed.selected, 1);
        assert_eq!(parsed.icons.len(), pie.count);
        assert!(look_to_pie_preview_from_caption("full|1|").is_none());
    }

    #[test]
    fn zoom_tokens_choose_direct_or_level() {
        assert!(!zoom_uses_mag_pick(ZoomMode::Off, 0, true));
        assert!(zoom_uses_mag_pick(ZoomMode::Level, 4, false));
        assert!(zoom_uses_mag_pick(ZoomMode::Settings, 0, true));
        assert!(!zoom_uses_mag_pick(ZoomMode::Settings, 0, false));
        assert_eq!(zoom_resolved_level(ZoomMode::Level, 3, 4.0), 3.0);
        assert_eq!(zoom_resolved_level(ZoomMode::Settings, 0, 4.0), 4.0);
        assert_eq!(zoom_resolved_level(ZoomMode::Off, 0, 4.0), 4.0);
    }

    #[test]
    fn mag_pick_waits_for_dwell_before_placing() {
        let mut mag = MagPick {
            dwell_ms: 200,
            ..MagPick::default()
        };
        mag.arm(false);
        let screen = PixelRect::new(0, 0, 1920, 1080);
        assert_eq!(
            mag.on_gaze(0, true, 100.0, 80.0, screen),
            MagPickEvent::None
        );
        assert_eq!(
            mag.on_gaze(80, true, 100.0, 80.0, screen),
            MagPickEvent::None
        );
        assert!(mag.armed());
        assert_eq!(
            mag.on_gaze(120, true, 100.0, 80.0, screen),
            MagPickEvent::None
        );
        let placed = mag.on_gaze(400, true, 100.0, 80.0, screen);
        assert_eq!(placed, MagPickEvent::Placed { x: 100, y: 80 });
        assert!(!mag.armed());
    }

    #[test]
    fn left_drag_glide_smoothsteps_to_the_fixed_end() {
        let mut drag = LeftDrag::default();
        drag.begin(10, 20);
        drag.begin_glide(110, 20);
        assert!(drag.is_gliding());
        let first = drag.tick(0, false);
        match first {
            LeftDragEvent::Glide { x, y } => {
                assert!(x >= 10 && x < 110);
                assert_eq!(y, 20);
            }
            other => panic!("expected glide, got {other:?}"),
        }
        let mut now = 16;
        let mut last = first;
        while now <= 400 {
            last = drag.tick(now, false);
            if matches!(last, LeftDragEvent::Released { .. }) {
                break;
            }
            now += 16;
        }
        assert_eq!(last, LeftDragEvent::Released { x: 110, y: 20 });
        assert!(!drag.active());
        drag.begin(0, 0);
        drag.begin_glide(80, 0);
        assert_eq!(drag.tick(0, true), LeftDragEvent::None);
        assert!(drag.is_gliding());
    }

    #[test]
    fn left_drag_aim_warps_once_at_dwell_complete() {
        let mut drag = LeftDrag::default();
        drag.begin(10, 20);
        let screen = AssistRect::new(0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(
            drag.on_gaze(0, true, 80.0, 40.0, screen),
            LeftDragEvent::None
        );
        assert!(drag.is_aiming());
        assert_eq!(drag.end_x, 80);
        assert_eq!(drag.end_y, 40);
        assert_eq!(
            drag.on_gaze(100, true, 80.0, 40.0, screen),
            LeftDragEvent::None
        );
        assert_eq!(
            drag.on_gaze(1700, true, 80.0, 40.0, screen),
            LeftDragEvent::DragTo { x: 80, y: 40 }
        );
        assert_eq!(drag.phase, LeftDragPhase::Choose);
    }

    #[test]
    fn look_to_scroll_drains_fractional_wheel_units() {
        let mut rem = 10.0;
        let first = take_wheel_units(&mut rem);
        assert_eq!(first, 15);
        assert!(rem.abs() < 1e-9);
        rem = 0.4;
        assert_eq!(take_wheel_units(&mut rem), 0);
        rem += 0.4;
        assert_eq!(take_wheel_units(&mut rem), 1);
    }

    #[test]
    fn mag_pick_select_timeout_expires_after_budget() {
        let mut mag = MagPick::default();
        mag.set_select_timeout_ms(100);
        mag.dwell_ms = 50;
        mag.arm(false);
        mag.mark_select_deadline(0);
        assert!(!mag.select_timed_out(149));
        assert!(mag.select_timed_out(150));
        mag.set_select_timeout_ms(0);
        mag.mark_select_deadline(0);
        assert!(!mag.select_timed_out(10_000));
    }

    #[test]
    fn tracking_loss_closes_pages_after_the_notice() {
        let mut watch = TrackingLossState::default();
        watch.note_running(0);
        watch.on_gaze(0, true);
        watch.on_gaze(100, false);
        watch.on_gaze(100 + GAZE_ABSENT_MS, false);
        assert!(watch.hold());
        assert!(!watch.pages_should_close(100 + GAZE_ABSENT_MS));
        assert!(watch.pages_should_close(100 + GAZE_ABSENT_MS + GAZE_LOSS_NOTICE_MS));
        watch.on_gaze(100 + GAZE_ABSENT_MS + 50, true);
        assert!(!watch.pages_should_close(100 + GAZE_ABSENT_MS + 50));
        watch.note_running(200_000);
        watch.on_gaze(200_000, true);
        watch.note_stopped();
        assert!(watch.hold());
        assert!(!watch.pages_should_close(200_000));
    }
}
