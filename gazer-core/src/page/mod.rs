//! Page XML documents (`resources/layouts/*.xml` and user copies).
//!
//! This is the shared reader and writer. The shipped app still loads and saves
//! boards with the Qt `PageLoader` / `PageWriter` until this document matches
//! that loader on the shipped files. Do not point Qt at a partial reader.

mod action;
mod action_fields;
mod dim;
pub mod dwell;
mod edit;
mod geom;
mod load;
pub mod sequence;
mod types;
mod write;

pub use dim::{
    anchor_delta, anchor_name, dim_token, pair_token, parse_anchor, parse_dim, parse_pair,
    parse_track_list, resolve_move_coords, track_list_token, MoveSpace,
};
pub use dwell::{
    activation_flash_envelope, auto_close_envelope, character_symbol, choose_rapid_steps,
    default_progress_style, drawer_finished, drawer_scale, hides_until_progress,
    hides_until_progress_opacity, hover_shown, key_gravity_pick, map_drawer_rect,
    progress_fill_slice, radial_ring_geom, radial_stroke_px, rapid_dwell_scale, uses_rapid_dwell,
    AutoClosePhase, DrawerPhase, DwellSnapshot, DwellStateMachine, GazeDwellTracker, GraceResult,
    InvalidGazeGrace, KeyGravityCell, KeyGravityQuery, RadialRing, StartHold,
    DEFAULT_INVALID_GRACE_MS, DEFAULT_SCAN_GRACE_MS, DRAWER_APPEAR_MS, DRAWER_DISMISS_MS,
    DRAWER_MIN_SCALE, HOVER_DELAY_MS, MIN_FLASH_MS, PAGE_FADE_OPACITY,
};
pub use edit::assign_missing_ids;
pub use geom::{
    effects_of, gaze_covers_board, hit_board, hit_board_scene, hit_gaze, hit_gaze_scene,
    hit_gaze_scene_engaged, layout_page, layout_scene, layout_with, scrollbar_visual, BoardEffect,
    BoardLayout, BoardRect, BoardScreen, BoardSurface, BoardTarget, GazeCover, ScrollBarSpec,
    ScrollBarVisual, TypedText,
};
pub use load::{load_page_file, load_page_xml};
pub use sequence::{
    action_wait_kind, dispatch_decision, ActionLoopBank, ActionSequence, ActionWait, ArmKind,
    ArmedPointer, DispatchDecision, DragPhase, DwellPhaseBank, ModEdge, ModHold, ModifierState,
    NavHistory, NavMark, PointerEvent, SequenceItem, LOOP_FIRST_DELAY_MS, LOOP_MAX_MS,
    LOOP_NEXT_DELAY_MS, NAV_HISTORY_CAP,
};
pub use types::*;
pub use write::write_page_xml;
