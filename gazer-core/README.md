# gazer-core

Compose text rules, page documents, mapping profiles, board-button actions, and Language Control (Harper) rules for Gazer, in Rust. The crate ports desktop `ComposeBuffer` tokenize, padded insert, and word removal, plus `planPhraseInsert` / `planPhraseBackspace`, the board-button planner in `src/button_action.rs`, the Page XML document (`load_page_xml` / `write_page_xml`), and the pure Harper helpers in `HarperRules.h` / `HarperLint.cpp` (dialect, dictionary, abbreviations, open token, auto-replace, lint groups). No Qt or web dependencies. Runtime crates are `serde_json` (with `preserve_order`, so a button keeps unknown fields when `action` is filled in) and `roxmltree` (Page XML).

The Windows app calls these functions through `gazer-core-ffi`. `gazer-web/` loads the wasm build. The edit shape matches the C++ helpers. Abbreviation expansion in the web UI is not wired up yet.

## UTF-16 offsets

Every index (`start`, `end`, `caret`, and word positions) is a UTF-16 code-unit offset, the same counting `QString` and JavaScript strings use. An emoji is two units. Classification looks at one code unit at a time, like `QChar`. Character-class differences versus Rust's Unicode helpers and versus the JS port are commented in `src/lib.rs`.

## Language Control

`src/harper_rules.rs` is the desktop Harper dictionary, abbreviation, and lint-group logic.

- Dialects are `American`, `British`, `Canadian`, `Australian`, and `Indian`. Anything else is `American`. Trimming uses `QChar::isSpace`.
- A word character is a letter (category L*), a decimal digit (Nd), `'`, or `-`. A closer is ASCII space, `.`, `?`, or `!`.
- `normalize_harper_dictionary` lowercases, dedupes, and keeps at most 2000 tokens. `normalize_harper_replacements` keeps at most 64 abbreviations; the first casing of a short form wins.
- `harper_dictionary_lines` splits on non-word units, simple-lowercases, dedupes, and keeps at most 5000 lines.
- `harper_open_token` and `match_harper_auto_replace` use UTF-16 offsets. Auto-replace compares with Unicode casefold and keeps the longest short form.
- `harper_lint_group` is the desktop `kRuleGroups` table. An unknown name is `Grammar`. Style is off in `HarperLintFilter::default`.
- `speak_settings` reads and patches the Speak keys in `settings.json` (`composePredictions`, `harperEnabled`, dialect, category switches, `harperDictionary`, `harperReplacements`). Missing keys and wrong JSON types keep the current value. A patch leaves every other key in place.
- `desktop_settings` reads and patches gaze, dwell, head-pose, and speech-extra keys with the same defaults and clamps as `AppSettings`. Save creates `settings.json` when the file is missing.

## Page documents

`page::load_page_xml` and `page::load_page_file` read a Page XML file into the tree `PageLoader` builds (page, styles, dwells, grids, cells, zones, phases, and actions). `page::write_page_xml` writes that tree and omits the same defaults `PageWriter` omits. Load the written text again to check it. A byte-identical file is not the goal.

The Qt app still loads and saves boards with `PageLoader` and `PageWriter`. A missing attribute, a legacy name (`margin`, `activeState`, `Cell`, `SubGrid`), or a bad token should fail or default the same way the C++ loader does. Do not point Qt at this reader until a load of every shipped layout still matches those facts.

`page::layout_page` places the visible layer of one page on a screen. `page::layout_scene` also emits grid surfaces. `<Page background>` is a canvas token on `BoardLayout.page_canvases`, not a painted box. `desktopMode` uses `BoardScreen.work_area` when it is set. `page::hit_board` returns the front interactive painted rect. `page::hit_gaze` uses the dwell box, which can sit off the screen. Once a zone is engaged, `hit_gaze_scene_engaged` tests the convex hull of dwell ∪ visual. `hit_board_scene` / `hit_gaze_scene` skip targets buried by a covering grid on a page in front. Shell targets sit in front of the other cells. A scrolling grid still shares its slot and clips sliced cells.

`page::sequence` holds the action runner (`ActionSequence`, timed `Wait`, `actionLoop`, dwell phases), `ModifierState` (`Up` → `Down` → `Locked` → `Up`), `ArmedPointer` (gaze move/click and two-point `LeftDrag`), and `NavHistory` for `GoBack`. These machines are deterministic; the desktop injects keys and pointer events.

## Mapping profiles

`mapping::load_mapping_json` and `mapping::load_mapping_file` read a command profile into the same steps `MappingLoader` builds. A command name maps to an ordered list of outputs (`keyTap`, `keyCombo`, `text`, mouse steps, `gamepadButton`, `gamepadAxis`). A missing `schemaVersion` is 1. A value of the wrong JSON type is ignored, matching `QJsonValue` `toString` / `toInt` / `toDouble`. Non-array commands and non-object steps are skipped.

The Qt app still loads profiles with `MappingLoader` and runs them through `MappingEngine`. Head-pose curves and ViGEm injection stay in Qt.

## License

MIT (see `LICENSE` in this folder), so it can ship in both the MIT web app and the GPL-3.0 desktop app.

## Test

From this directory:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --target wasm32-unknown-unknown --release
```

`cargo test` runs `tests/shared_golden.rs` against `../shared-tests/text-rules.json` (40 cases), `tests/button_actions_golden.rs` against `../shared-tests/button-actions.json` (54 cases), `tests/harper_rules_golden.rs` against `../shared-tests/harper-rules.json` (145 cases), `tests/shipped_assets.rs` against every shipped layout and mapping, and the unit tests for non-ASCII and astral text.

## Proper names

`data/proper-names.txt` is the proper-name column of `resources/predict/word-ranks.txt`, written by `tools/export-proper-names.py` (one ASCII-lowercase word per line). `is_proper_name` binary-searches that list. Desktop and `gazer-web` both call it so a finished word such as `john` or `london` capitalizes the same way.

The names come from US Social Security baby names and the 2010 Census surnames (US public domain) and from GeoNames countries, states, and cities (CC BY 4.0, https://www.geonames.org/). A name that wordfreq already counted keeps that count; the flag is what this list stores.
