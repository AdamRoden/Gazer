# gazer-harper-wasm

WebAssembly bindings for [`gazer-harper`](../gazer-harper). MIT, same as that crate.

`gazer-core-wasm` stays a thin binding over `gazer-core`. This crate is the one that links Harper. `lint_phrase(phrase, caretUtf16, configJson)` returns a JSON string `{ lints, preview }`. `harper_wasm_ready()` is true after the curated dictionary is loaded on this thread. A bad `configJson` returns `{ error, lints: [], preview }` and does not lint.

`configJson` fields, all optional: `dialect` (`American`, `British`, `Canadian`, `Australian`, or `Indian`), `spelling`, `grammar`, `capitalization`, `punctuation` (default true), `style` (default false), `ignored_words` (array of strings).

## Build

From the repo root:

```bash
./tools/build-harper-wasm.sh
```

That installs `wasm-bindgen-cli` at the version pinned in `Cargo.toml` and writes:

- `gazer-web/js/harper/` — `--target no-modules`, for a worker. Not loaded from `index.html` and not listed in `sw.js`.
- `gazer-harper-wasm/target/nodejs/` — `--target nodejs`, for `gazer-web/tests/harper-wasm.test.js`.

Both directories are gitignored.

## Check

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --target wasm32-unknown-unknown --release
```
