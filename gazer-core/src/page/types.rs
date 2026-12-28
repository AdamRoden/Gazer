//! Page document. Field names follow `PageTypes.h`. Runtime-only state
//! (caret, selection, scroll offset) is not stored; the writer never emitted it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimUnit {
    Unset,
    Pixels,
    Proportion,
    HeightProportion,
    Expression,
}

/// One offset or size component. A token with `.` or `/` is a proportion.
/// A whole proportion is written `1.0`, because `1` is pixels. Suffix `h` is a
/// proportion of the reference height. An expression is `A_ScreenWidth` /
/// `A_ScreenHeight` arithmetic, kept as text.
#[derive(Debug, Clone, PartialEq)]
pub struct PageDim {
    pub unit: DimUnit,
    pub value: f64,
    pub expr: String,
}

impl Default for PageDim {
    fn default() -> Self {
        Self {
            unit: DimUnit::Unset,
            value: 0.0,
            expr: String::new(),
        }
    }
}

impl PageDim {
    pub fn pixels(px: f64) -> Self {
        Self {
            unit: DimUnit::Pixels,
            value: px,
            expr: String::new(),
        }
    }

    pub fn proportion(p: f64) -> Self {
        Self {
            unit: DimUnit::Proportion,
            value: p,
            expr: String::new(),
        }
    }

    pub fn is_set(&self) -> bool {
        self.unit != DimUnit::Unset
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageDimPair {
    pub x: PageDim,
    pub y: PageDim,
}

impl PageDimPair {
    pub fn is_set(&self) -> bool {
        self.x.is_set() || self.y.is_set()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Star,
    Dim,
}

/// One grid track. `*` / `2*` share leftover space. `80px` is pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct PageTrackSize {
    pub kind: TrackKind,
    pub star: f64,
    pub dim: PageDim,
}

impl Default for PageTrackSize {
    fn default() -> Self {
        Self::star(1.0)
    }
}

impl PageTrackSize {
    pub fn star(weight: f64) -> Self {
        Self {
            kind: TrackKind::Star,
            star: if weight > 0.0 { weight } else { 1.0 },
            dim: PageDim::default(),
        }
    }

    pub fn from_dim(dim: PageDim) -> Self {
        Self {
            kind: TrackKind::Dim,
            star: 1.0,
            dim,
        }
    }

    pub(crate) fn is_unit_star(&self) -> bool {
        self.kind == TrackKind::Star && (self.star - 1.0).abs() < 1e-9
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageAnchor {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

/// 1, 2, or 4 box edges. CSS expansion: all; vertical/horizontal; four edges.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageBox {
    pub values: Vec<f64>,
}

impl PageBox {
    pub fn is_set(&self) -> bool {
        !self.values.is_empty()
    }

    /// First authored value, or 0 when unset.
    pub fn first(&self) -> f64 {
        self.values.first().copied().unwrap_or(0.0)
    }

    pub fn uniform(&self) -> bool {
        if self.values.len() <= 1 {
            return true;
        }
        let first = self.values[0];
        self.values
            .iter()
            .all(|value| (*value - first).abs() < 1e-9)
    }

    /// `i` = 0 top / TL, 1 right / TR, 2 bottom / BR, 3 left / BL.
    /// CSS expansion: one value is all; two are vert/horiz; three are T, H, B.
    pub fn at(&self, i: usize) -> f64 {
        if self.values.is_empty() {
            return 0.0;
        }
        let i = i & 3;
        match self.values.len() {
            1 => self.values[0],
            2 => {
                if i == 0 || i == 2 {
                    self.values[0]
                } else {
                    self.values[1]
                }
            }
            3 => {
                if i == 0 {
                    self.values[0]
                } else if i == 2 {
                    self.values[2]
                } else {
                    self.values[1]
                }
            }
            _ => self.values[i],
        }
    }

    pub fn corners(&self) -> [f64; 4] {
        [self.at(0), self.at(1), self.at(2), self.at(3)]
    }
}

/// Authored corners, or `fallback` on every corner when unset.
pub fn resolved_corners(radius: Option<&PageBox>, fallback: f64) -> [f64; 4] {
    match radius {
        Some(box_) if box_.is_set() => box_.corners(),
        _ => [fallback, fallback, fallback, fallback],
    }
}

/// Authored edges (top, right, bottom, left), or `fallback` when unset.
pub fn resolved_edges(thickness: Option<&PageBox>, fallback: f64) -> [f64; 4] {
    match thickness {
        Some(box_) if box_.is_set() => box_.corners(),
        _ => [fallback, fallback, fallback, fallback],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillDir {
    #[default]
    Center,
    Up,
    Down,
    Right,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressStyle {
    pub radial: bool,
    pub pie: bool,
    pub fill: bool,
    pub fill_dir: FillDir,
}

impl Default for ProgressStyle {
    fn default() -> Self {
        Self {
            radial: true,
            pie: false,
            fill: false,
            fill_dir: FillDir::Center,
        }
    }
}

impl ProgressStyle {
    fn any(self) -> bool {
        self.radial || self.pie || self.fill
    }

    pub(crate) fn ensure_default(&mut self) {
        if !self.any() {
            self.radial = true;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageChrome {
    pub background: String,
    pub foreground: String,
    pub border: String,
    pub thickness: Option<PageBox>,
    pub radius: Option<PageBox>,
    pub blur: Option<f64>,
    pub progress_style: Option<ProgressStyle>,
    pub progress_color: String,
}

impl PageChrome {
    pub(crate) fn has_any(&self) -> bool {
        !self.background.is_empty()
            || !self.foreground.is_empty()
            || !self.border.is_empty()
            || self.thickness.is_some()
            || self.radius.is_some()
            || self.blur.is_some()
            || self.progress_style.is_some()
            || !self.progress_color.is_empty()
    }

    /// Grids paint a surface only. Labels, dwell rings, and progress never use these.
    pub(crate) fn without_item_paint(&self) -> PageChrome {
        let mut out = self.clone();
        out.foreground.clear();
        out.progress_style = None;
        out.progress_color.clear();
        out
    }

    pub(crate) fn with_overrides(&self, over: &PageChrome) -> PageChrome {
        let mut out = self.clone();
        if !over.background.is_empty() {
            out.background.clone_from(&over.background);
        }
        if !over.foreground.is_empty() {
            out.foreground.clone_from(&over.foreground);
        }
        if !over.border.is_empty() {
            out.border.clone_from(&over.border);
        }
        if !over.progress_color.is_empty() {
            out.progress_color.clone_from(&over.progress_color);
        }
        if over.thickness.is_some() {
            out.thickness.clone_from(&over.thickness);
        }
        if over.radius.is_some() {
            out.radius.clone_from(&over.radius);
        }
        if over.blur.is_some() {
            out.blur = over.blur;
        }
        if over.progress_style.is_some() {
            out.progress_style = over.progress_style;
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageDwell {
    pub scan_grace: Option<i32>,
    pub dwell_grace: Option<i32>,
    /// Present even when the sequence contains 0 (fire after scan grace).
    pub activation: Option<Vec<i32>>,
}

impl PageDwell {
    pub(crate) fn with_overrides(&self, over: &PageDwell) -> PageDwell {
        let mut out = self.clone();
        if over.scan_grace.is_some() {
            out.scan_grace = over.scan_grace;
        }
        if over.dwell_grace.is_some() {
            out.dwell_grace = over.dwell_grace;
        }
        if over.activation.is_some() {
            out.activation.clone_from(&over.activation);
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionType {
    Send,
    Click,
    Move,
    MoveAndClick,
    LeftDrag,
    Command,
    Nav,
    HostPage,
    ShowLayers,
    GoBack,
    Speak,
    Ahk,
    Run,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Verb {
    #[default]
    Open,
    Close,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavScope {
    #[default]
    Id,
    All,
    /// `PageNavScope::Self`. `Self` is not a legal variant name.
    SelfScope,
    Others,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZoomMode {
    #[default]
    Off,
    Settings,
    Level,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoveMode {
    #[default]
    Gaze,
    Absolute,
    Relative,
    Direction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClickKind {
    #[default]
    Default,
    Double,
    Down,
    Up,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunKind {
    #[default]
    Python,
    Ahk,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageAction {
    pub ty: ActionType,
    pub value: String,
    pub args: String,
    pub ahk_source: String,
    pub run_kind: RunKind,
    pub run_file: String,
    pub run_key: String,
    pub run_persist: bool,
    pub send_key: String,
    pub send_edge: String,
    pub send_duration_ms: i32,
    pub shift_send_key: String,
    pub verb: Verb,
    pub target_scope: NavScope,
    pub target_id: String,
    pub host_id: String,
    pub breadcrumb: bool,
    pub button: String,
    pub click_kind: ClickKind,
    pub move_mode: MoveMode,
    pub move_x: PageDim,
    pub move_y: PageDim,
    pub drag_to: bool,
    pub move_direction: PageAnchor,
    pub move_amount: i32,
    pub zoom_mode: ZoomMode,
    pub zoom_level: i32,
    pub command: String,
    pub speak_text: String,
    pub layers: Vec<i32>,
}

impl Default for PageAction {
    fn default() -> Self {
        Self {
            ty: ActionType::Unknown,
            value: String::new(),
            args: String::new(),
            ahk_source: String::new(),
            run_kind: RunKind::Python,
            run_file: String::new(),
            run_key: String::new(),
            run_persist: false,
            send_key: String::new(),
            send_edge: String::new(),
            send_duration_ms: 0,
            shift_send_key: String::new(),
            verb: Verb::Open,
            target_scope: NavScope::Id,
            target_id: String::new(),
            host_id: String::new(),
            breadcrumb: false,
            button: String::new(),
            click_kind: ClickKind::Default,
            move_mode: MoveMode::Gaze,
            move_x: PageDim::default(),
            move_y: PageDim::default(),
            drag_to: false,
            move_direction: PageAnchor::Top,
            move_amount: -1,
            zoom_mode: ZoomMode::Off,
            zoom_level: 0,
            command: String::new(),
            speak_text: String::new(),
            layers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PagePhase {
    pub actions: Vec<PageAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageLeaf {
    pub id: String,
    /// False when the loader filled `id`. The writer leaves that id out.
    pub authored_id: bool,
    pub style_id: String,
    pub dwell_id: String,
    pub style: PageChrome,
    pub dwell: PageDwell,
    pub label: String,
    pub icon: String,
    pub caption: String,
    pub setting_key: String,
    pub active_state: String,
    pub role: String,
    pub text_style: String,
    pub visible_when: String,
    pub suspend_exempt: bool,
    pub action_loop: bool,
    pub actions: Vec<PageAction>,
    pub phases: Vec<PagePhase>,
}

impl Default for PageLeaf {
    fn default() -> Self {
        Self {
            id: String::new(),
            authored_id: true,
            style_id: String::new(),
            dwell_id: String::new(),
            style: PageChrome::default(),
            dwell: PageDwell::default(),
            label: String::new(),
            icon: String::new(),
            caption: String::new(),
            setting_key: String::new(),
            active_state: String::new(),
            role: String::new(),
            text_style: String::new(),
            visible_when: String::new(),
            suspend_exempt: false,
            action_loop: false,
            actions: Vec::new(),
            phases: Vec::new(),
        }
    }
}

impl PageLeaf {
    /// Dwell target. Passive roles are not. A tab or swatch with no action is not.
    pub fn is_interactive(&self) -> bool {
        let slider = self.role.eq_ignore_ascii_case("slider");
        let curve = self.role.eq_ignore_ascii_case("curvefield");
        if (slider || curve) && !self.actions.is_empty() {
            return true;
        }
        if role_is_passive(&self.role) {
            return false;
        }
        let role = self.role.trim().to_ascii_lowercase();
        if role == "tab" && self.actions.is_empty() && self.phases.is_empty() {
            return false;
        }
        if (role == "swatch" || role == "swatchrect")
            && self.actions.is_empty()
            && self.phases.is_empty()
        {
            return false;
        }
        true
    }
}

fn role_is_passive(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "label"
            | "value"
            | "display"
            | "face"
            | "slider"
            | "preview"
            | "scrollbar"
            | "colorfield"
            | "headpreview"
            | "curvefield"
            | "piepreview"
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageCell {
    pub leaf: PageLeaf,
    pub row: i32,
    pub col: i32,
    pub row_span: i32,
    pub col_span: i32,
}

impl Default for PageCell {
    fn default() -> Self {
        Self {
            leaf: PageLeaf::default(),
            row: 0,
            col: 0,
            row_span: 1,
            col_span: 1,
        }
    }
}

/// How a grid lays its children out. `Card` lays out as a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageFlow {
    #[default]
    Mesh,
    Row,
    Column,
    Card,
}

impl PageFlow {
    pub(crate) fn from_element(name: &str) -> Self {
        match name {
            "Row" => Self::Row,
            "Column" => Self::Column,
            "Card" => Self::Card,
            _ => Self::Mesh,
        }
    }

    pub(crate) fn element_name(self) -> &'static str {
        match self {
            Self::Row => "Row",
            Self::Column => "Column",
            Self::Card => "Card",
            Self::Mesh => "Grid",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageGrid {
    pub id: String,
    pub authored_id: bool,
    pub flow: PageFlow,
    pub nested: bool,
    pub desktop_mode: bool,
    pub anchor: PageAnchor,
    pub offset: PageDimPair,
    pub size: PageDimPair,
    pub rows: i32,
    pub columns: i32,
    pub row: i32,
    pub col: i32,
    pub row_span: i32,
    pub col_span: i32,
    pub gap_px: i32,
    pub margin_px: i32,
    pub row_tracks: Vec<PageTrackSize>,
    pub column_tracks: Vec<PageTrackSize>,
    pub drawer_motion: bool,
    pub auto_close: bool,
    pub scroll: bool,
    /// Pixels the scroll content is shifted up. Only used when `scroll` is set.
    pub scroll_offset: i32,
    pub layers: Vec<i32>,
    pub shell: bool,
    pub src: String,
    pub src_grid: String,
    pub style_id: String,
    pub dwell_id: String,
    pub style: PageChrome,
    pub dwell: PageDwell,
    pub sub_grids: Vec<PageGrid>,
    pub cells: Vec<PageCell>,
}

impl Default for PageGrid {
    fn default() -> Self {
        Self {
            id: String::new(),
            authored_id: true,
            flow: PageFlow::Mesh,
            nested: false,
            desktop_mode: false,
            anchor: PageAnchor::TopLeft,
            offset: PageDimPair::default(),
            size: PageDimPair::default(),
            rows: 1,
            columns: 1,
            row: 0,
            col: 0,
            row_span: 1,
            col_span: 1,
            gap_px: 0,
            margin_px: 0,
            row_tracks: Vec::new(),
            column_tracks: Vec::new(),
            drawer_motion: false,
            auto_close: false,
            scroll: false,
            scroll_offset: 0,
            layers: vec![1],
            shell: false,
            src: String::new(),
            src_grid: String::new(),
            style_id: String::new(),
            dwell_id: String::new(),
            style: PageChrome::default(),
            dwell: PageDwell::default(),
            sub_grids: Vec::new(),
            cells: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageZone {
    pub leaf: PageLeaf,
    pub shell: bool,
    pub desktop_mode: bool,
    pub anchor: PageAnchor,
    pub offset: PageDimPair,
    pub size: PageDimPair,
    pub dwell_offset: PageDimPair,
    pub dwell_size: PageDimPair,
    pub layers: Vec<i32>,
}

impl Default for PageZone {
    fn default() -> Self {
        Self {
            leaf: PageLeaf::default(),
            shell: false,
            desktop_mode: false,
            anchor: PageAnchor::TopLeft,
            offset: PageDimPair::default(),
            size: PageDimPair::default(),
            dwell_offset: PageDimPair::default(),
            dwell_size: PageDimPair::default(),
            layers: vec![1],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageDocument {
    pub id: String,
    pub name: String,
    pub master: bool,
    pub auto_close: bool,
    pub show_layers: Vec<i32>,
    pub style: PageChrome,
    pub dwell: PageDwell,
    /// Named styles in document order. An unnamed `<Style>` is merged into [`Self::style`].
    pub styles: Vec<(String, PageChrome)>,
    /// Named dwells in document order. An unnamed `<Dwell>` is merged into [`Self::dwell`].
    pub dwells: Vec<(String, PageDwell)>,
    pub grids: Vec<PageGrid>,
    pub zones: Vec<PageZone>,
}

impl Default for PageDocument {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            master: false,
            auto_close: false,
            show_layers: vec![1],
            style: PageChrome::default(),
            dwell: PageDwell::default(),
            styles: Vec::new(),
            dwells: Vec::new(),
            grids: Vec::new(),
            zones: Vec::new(),
        }
    }
}

impl PageDocument {
    pub fn find_grid(&self, id: &str) -> Option<&PageGrid> {
        find_grid(&self.grids, id)
    }

    pub fn find_grid_mut(&mut self, id: &str) -> Option<&mut PageGrid> {
        find_grid_mut(&mut self.grids, id)
    }

    pub fn find_cell(&self, id: &str) -> Option<&PageCell> {
        find_cell(&self.grids, id)
    }

    pub fn find_cell_mut(&mut self, id: &str) -> Option<&mut PageCell> {
        find_cell_mut(&mut self.grids, id)
    }

    pub fn find_zone(&self, id: &str) -> Option<&PageZone> {
        if id.is_empty() {
            return None;
        }
        self.zones.iter().find(|zone| zone.leaf.id == id)
    }

    pub fn find_zone_mut(&mut self, id: &str) -> Option<&mut PageZone> {
        if id.is_empty() {
            return None;
        }
        self.zones.iter_mut().find(|zone| zone.leaf.id == id)
    }

    pub fn find_leaf(&self, id: &str) -> Option<&PageLeaf> {
        self.find_cell(id)
            .map(|cell| &cell.leaf)
            .or_else(|| self.find_zone(id).map(|zone| &zone.leaf))
    }

    pub fn find_leaf_mut(&mut self, id: &str) -> Option<&mut PageLeaf> {
        if self.find_cell(id).is_some() {
            self.find_cell_mut(id).map(|cell| &mut cell.leaf)
        } else {
            self.find_zone_mut(id).map(|zone| &mut zone.leaf)
        }
    }
}

fn find_grid<'a>(nodes: &'a [PageGrid], id: &str) -> Option<&'a PageGrid> {
    if id.is_empty() {
        return None;
    }
    for grid in nodes {
        if grid.id == id {
            return Some(grid);
        }
        if let Some(found) = find_grid(&grid.sub_grids, id) {
            return Some(found);
        }
    }
    None
}

fn find_grid_mut<'a>(nodes: &'a mut [PageGrid], id: &str) -> Option<&'a mut PageGrid> {
    if id.is_empty() {
        return None;
    }
    for grid in nodes {
        if grid.id == id {
            return Some(grid);
        }
        if let Some(found) = find_grid_mut(&mut grid.sub_grids, id) {
            return Some(found);
        }
    }
    None
}

fn find_cell<'a>(nodes: &'a [PageGrid], id: &str) -> Option<&'a PageCell> {
    if id.is_empty() {
        return None;
    }
    for grid in nodes {
        if let Some(cell) = grid.cells.iter().find(|cell| cell.leaf.id == id) {
            return Some(cell);
        }
        if let Some(found) = find_cell(&grid.sub_grids, id) {
            return Some(found);
        }
    }
    None
}

fn find_cell_mut<'a>(nodes: &'a mut [PageGrid], id: &str) -> Option<&'a mut PageCell> {
    if id.is_empty() {
        return None;
    }
    for grid in nodes {
        if let Some(index) = grid.cells.iter().position(|cell| cell.leaf.id == id) {
            return Some(&mut grid.cells[index]);
        }
        if let Some(found) = find_cell_mut(&mut grid.sub_grids, id) {
            return Some(found);
        }
    }
    None
}

const CONTROLS: &[(&str, &str)] = &[
    ("Button", ""),
    ("Cell", ""),
    ("Label", "label"),
    ("Display", "display"),
    ("Slider", "slider"),
    ("Switch", "toggle"),
    ("Choice", "choice"),
    ("Tab", "tab"),
    ("Swatch", "swatch"),
];

const SHARED_ROLES: &[(&str, &str)] = &[
    ("value", "Label"),
    ("preview", "Display"),
    ("swatchrect", "Swatch"),
];

pub(crate) fn is_control_element(name: &str) -> bool {
    CONTROLS.iter().any(|(element, _)| *element == name)
}

pub(crate) fn is_flow_element(name: &str) -> bool {
    matches!(name, "Grid" | "SubGrid" | "Row" | "Column" | "Card")
}

pub(crate) fn role_for_control(name: &str) -> String {
    CONTROLS
        .iter()
        .find(|(element, _)| *element == name)
        .map(|(_, role)| (*role).to_string())
        .unwrap_or_default()
}

pub(crate) fn control_element_for_role(role: &str) -> &'static str {
    let key = role.trim().to_ascii_lowercase();
    for (shared, element) in SHARED_ROLES {
        if key == *shared {
            return element;
        }
    }
    for (element, control_role) in CONTROLS {
        if !control_role.is_empty() && key == *control_role {
            return element;
        }
    }
    "Button"
}

pub(crate) fn default_layers() -> Vec<i32> {
    vec![1]
}

pub(crate) fn is_default_layers(layers: &[i32]) -> bool {
    layers.is_empty() || layers == [1]
}

pub(crate) fn normalized_layers(layers: &[i32]) -> Vec<i32> {
    if layers.is_empty() {
        default_layers()
    } else {
        layers.to_vec()
    }
}

/// Integers `>= 1`, de-duplicated, in order. Empty parts are skipped.
pub(crate) fn parse_layer_list(csv: &str) -> Option<Vec<i32>> {
    let mut out = Vec::new();
    for part in csv.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Ok(n) = part.parse::<i32>() else {
            return None;
        };
        if n < 1 || out.contains(&n) {
            if n < 1 {
                return None;
            }
            continue;
        }
        out.push(n);
    }
    Some(out)
}

pub(crate) fn layer_csv(layers: &[i32]) -> String {
    layers
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) fn insert_named<T>(list: &mut Vec<(String, T)>, id: String, value: T) {
    if let Some(slot) = list.iter_mut().find(|(key, _)| *key == id) {
        slot.1 = value;
    } else {
        list.push((id, value));
    }
}
