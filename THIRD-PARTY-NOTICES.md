# Third-party notices

The Gazer desktop app is GPL-3.0 (`LICENSE`). The Rust crates and web app are MIT. Some third-party pieces below use other free licenses.

## harper-core

The Windows desktop app statically links [harper-core](https://github.com/automattic/harper) 3.2.0 through `gazer-harper` and `gazer-core-ffi`. harper-core is Apache-2.0. The curated English dictionary and the lint rules are part of that crate.

`gazer-harper` itself is MIT. The same attribution is in `gazer-web/THIRD-PARTY-NOTICES.md` for the web build.

## cxx and Corrosion

The desktop app links Rust through [cxx](https://github.com/dtolnay/cxx) 1.0.206. CMake fetches [Corrosion](https://github.com/corrosion-rs/corrosion) 0.5.2 to build that bridge (`gazer-core-ffi`). Both are MIT OR Apache-2.0. Corrosion is a build tool and is not linked into the app.
