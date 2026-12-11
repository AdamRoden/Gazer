# gazer-core

Compose text rules for Gazer, in Rust. The crate ports desktop `ComposeBuffer` tokenize, padded insert, and word removal, plus `planPhraseInsert` / `planPhraseBackspace`, with no Qt or web dependencies and no runtime crates.

The Windows app calls these functions through `gazer-core-ffi`. `gazer-web/` loads the wasm build. The edit shape matches the C++ helpers.

## UTF-16 offsets

Every index (`start`, `end`, `caret`, and word positions) is a UTF-16 code-unit offset, the same counting `QString` and JavaScript strings use. An emoji is two units. Classification looks at one code unit at a time, like `QChar`. Character-class differences versus Rust's Unicode helpers and versus the JS port are commented in `src/lib.rs`.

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

`cargo test` runs `tests/shared_golden.rs` against `../shared-tests/text-rules.json` (34 cases) and the unit tests for non-ASCII and astral text.

## Proper names

`data/proper-names.txt` is the proper-name column of `resources/predict/word-ranks.txt`, written by `tools/export-proper-names.py` (one ASCII-lowercase word per line). `is_proper_name` binary-searches that list. Desktop and `gazer-web` both call it so a finished word such as `john` or `london` capitalizes the same way.

The names come from US Social Security baby names and the 2010 Census surnames (US public domain) and from GeoNames countries, states, and cities (CC BY 4.0, https://www.geonames.org/). A name that wordfreq already counted keeps that count; the flag is what this list stores.
