# gazer-core-wasm

WebAssembly bindings for [`gazer-core`](../gazer-core). MIT, same as that crate.

`gazer-core` has no dependencies. This crate is the one that links `wasm-bindgen` (pinned to an exact version) and the matching `js-sys`. The exports are thin: `planPhraseInsert`, `planPhraseBackspace`, `tokenizeDisplayWords`, `padInsert`, `removeWord`, `removeToken`, `deleteWordBefore`, and `isProperName`, plus the Language Control helpers `canonicalHarperDialect`, `harperIsWordToken`, `harperIsWordChar`, `harperIsCloser`, `normalizeHarperDictionary`, `normalizeHarperReplacements`, `harperDictionaryLines`, `harperOpenToken`, `matchHarperAutoReplace`, `harperLintGroup`, and `harperGroupEnabled`. The web speak strip uses `removeToken` (a plain token index). `removeWord` keeps the desktop 12-slot window. They return plain values: objects (`{apply,start,end,text,caret,punctUndo}`, `{text,caret}`, `{text,start,end}` tokens, `{open,start,end}`, `{matched,start,end,text}`, `{from,to}`), strings, booleans, or arrays of those. `planPhraseInsert` / `planPhraseBackspace` take the proper-name check as a JS function. The speak page does not call the Harper exports yet.

`gazer-web` loads the `no-modules` build from `gazer-web/js/core/` (generated, not committed). Until that module loads, or if it fails (`file://`, an old browser, a missing build), `js/compose.js` keeps using its own copies of the rules. `AacCompose.coreReady()` is true only after a successful load. `AacCompose.setCoreEnabled(false)` forces the JS copies while the module stays loaded.

## Build

From the repo root:

```bash
./tools/build-core-wasm.sh
```

That installs `wasm-bindgen-cli` at the version pinned in `Cargo.toml` (`cargo install --locked` when it is not already on `PATH`) and writes:

- `gazer-web/js/core/` — `--target no-modules` for the classic `<script>` app
- `gazer-core-wasm/target/nodejs/` — `--target nodejs` for `gazer-web/tests/shared-golden.test.js` and `gazer-web/tests/harper-rules.test.js`

Both directories are gitignored.

## Check

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo clippy --lib --target wasm32-unknown-unknown -- -D warnings
cargo build --target wasm32-unknown-unknown --release
```
