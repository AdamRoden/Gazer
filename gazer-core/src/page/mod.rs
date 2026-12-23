//! Page XML documents (`resources/layouts/*.xml` and user copies).
//!
//! This is the shared reader and writer. The shipped app still loads and saves
//! boards with the Qt `PageLoader` / `PageWriter` until this document matches
//! that loader on the shipped files. Do not point Qt at a partial reader.

mod action;
mod action_fields;
mod dim;
mod edit;
mod geom;
mod load;
mod types;
mod write;

pub use geom::{
    hit_board, hit_board_scene, hit_gaze, hit_gaze_scene, layout_page, layout_scene, layout_with,
    BoardEffect, BoardLayout, BoardRect, BoardScreen, BoardSurface, BoardTarget, TypedText,
};
pub use load::{load_page_file, load_page_xml};
pub use types::*;
pub use write::write_page_xml;
