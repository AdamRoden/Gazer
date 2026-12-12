# gazer-harper

Harper lint engine for Gazer, in Rust. MIT, same as [`gazer-core`](../gazer-core).

The crate links [`harper-core`](https://github.com/automattic/harper) 3.2.0 (Apache-2.0) with default features off, so the thesaurus and the thread-safe cache stay out of the wasm build. `wasm32-unknown-unknown` also enables `getrandom`'s `wasm_js` backend (Burn's RNG crates refuse that target otherwise). That dependency is target-gated, so native builds do not link `wasm-bindgen`. Dialect names, lint groups, ignored-word lines, and the open token at the caret come from `gazer-core`. The curated dictionary is loaded once. The merged dictionary and the curated `LintGroup` are rebuilt only when the dialect or the normalized ignored-word list changes.

`HarperEngine::lint` returns UTF-16 spans, so a JavaScript string and a Qt `QString` index the same emoji. Disabled categories are dropped after Harper runs. Spelling hits whose first token is already ignored are dropped as well, matching desktop `visibleHarperLints`. `lint_all` is the same run with the open-token filter off, so a caller can hide that token later when the caret moves. The sentence preview applies the first suggestion of each non-overlapping lint from the end and shifts later marks when an earlier edit changes length.

`gazer-harper-wasm` is the wasm-bindgen crate. `gazer-core-wasm` does not depend on Harper.

## License

MIT (see `LICENSE` in this folder). `harper-core` and its curated dictionary remain Apache-2.0. See `gazer-web/THIRD-PARTY-NOTICES.md`.

## Test

From this directory:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --target wasm32-unknown-unknown --release
```

The wasm package:

```bash
./tools/build-harper-wasm.sh
node gazer-web/tests/harper-wasm.test.js
```

`./tools/build-harper-wasm.sh` writes gitignored `gazer-web/js/harper/` (classic script, for a worker) and `gazer-harper-wasm/target/nodejs/` (Node tests). The speak page does not load `js/harper/` at startup, and `sw.js` does not precache it.
