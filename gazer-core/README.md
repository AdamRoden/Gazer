# gazer-core

Compose text rules for Gazer, in Rust. The crate ports desktop `ComposeBuffer` tokenize, padded insert, and word removal, plus `planPhraseInsert` / `planPhraseBackspace`, with no Qt or web dependencies and no runtime crates.

The Windows app and `gazer-web/` stay the user interfaces. These functions keep the same edit shape as the C++ helpers so a later `cxx` bridge can wrap them directly.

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
