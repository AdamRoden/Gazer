# gazer-core-ffi

cxx static library over [`gazer-core`](../gazer-core) for the Windows desktop app. MIT, same as that crate.

CMake fetches Corrosion v0.5.2 and generates the C++ side with `corrosion_import_crate` and `corrosion_add_cxxbridge`. On Windows the Rust target is `x86_64-pc-windows-gnu`, matching Qt's MinGW gcc. The host rustup toolchain can stay the default; the gnu target has to be installed (`rustup target add x86_64-pc-windows-gnu`).

`IsKnownWord::is_known_word` is the proper-name callback. The C++ `planPhraseInsert` / `planPhraseBackspace` templates wrap the caller's callable in a subclass of that type. The callback is not stored in a global.

Indexes are UTF-16 code units, the same as `QString`. The desktop side converts with `QString::toUtf8()` / `QString::fromUtf8()`.

## Check

From this directory:

```bash
cargo fmt --check
cargo clippy -- -D warnings
cargo check
```

The C++ bridge is compiled by Corrosion, not by this crate's build. `cargo test` covers the wrappers that do not need a C++ callback object.
