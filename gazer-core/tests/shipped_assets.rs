//! Shipped Page XML and mapping profiles.
//!
//! Every layout under `resources/layouts` must load, round-trip through
//! `write_page_xml`, and place on a 1920×1080 screen. Every mapping under
//! `resources/mappings` must parse with at least one command that has steps.
//!
//! The writer omits a track list that is only unit `*` weights, matching
//! `PageWriter`. Layout pads those missing tracks back to `*`, so parity
//! compares the documents after that same pad.

use std::fs;
use std::path::{Path, PathBuf};

use gazer_core::mapping::load_mapping_file;
use gazer_core::page::{
    layout_page, load_page_file, load_page_xml, write_page_xml, BoardScreen, PageDocument,
    PageGrid, PageTrackSize,
};

fn repo_dir(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(rel)
}

fn files_with_ext(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("read {}: {err}", dir.display()))
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some(ext))
        .collect();
    files.sort();
    files
}

fn pad_grid(grid: &mut PageGrid) {
    let rows = grid.rows.max(1) as usize;
    let cols = grid.columns.max(1) as usize;
    if grid.row_tracks.len() < rows {
        grid.row_tracks.resize(rows, PageTrackSize::default());
    }
    if grid.column_tracks.len() < cols {
        grid.column_tracks.resize(cols, PageTrackSize::default());
    }
    for sub in &mut grid.sub_grids {
        pad_grid(sub);
    }
}

fn pad_omitted_stars(doc: &mut PageDocument) {
    for grid in &mut doc.grids {
        pad_grid(grid);
    }
}

#[test]
fn shipped_layouts_round_trip_and_layout() {
    let dir = repo_dir("resources/layouts");
    let files = files_with_ext(&dir, "xml");
    assert!(
        files.len() >= 20,
        "expected the shipped layouts in {}",
        dir.display()
    );
    let screen = BoardScreen {
        width: 1920.0,
        height: 1080.0,
    };
    for path in files {
        let mut loaded =
            load_page_file(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let written = write_page_xml(&loaded);
        let mut again = load_page_xml(&written)
            .unwrap_or_else(|error| panic!("{} rewrite: {error}", path.display()));
        pad_omitted_stars(&mut loaded);
        pad_omitted_stars(&mut again);
        assert_eq!(again, loaded, "{} structural parity", path.display());
        let _ = layout_page(&loaded, screen, &loaded.show_layers);
    }
}

#[test]
fn shipped_mappings_parse_with_commands_and_steps() {
    let dir = repo_dir("resources/mappings");
    let files = files_with_ext(&dir, "json");
    assert!(
        files
            .iter()
            .any(|path| path.file_name().and_then(|name| name.to_str()) == Some("default.json")),
        "default.json missing from {}",
        dir.display()
    );
    for path in files {
        let profile =
            load_mapping_file(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(
            !profile.id.is_empty(),
            "{} is missing an id",
            path.display()
        );
        assert!(
            !profile.commands.is_empty(),
            "{} has no commands",
            path.display()
        );
        assert!(
            profile.commands.values().any(|steps| !steps.is_empty()),
            "{} has no command steps",
            path.display()
        );
    }
}
