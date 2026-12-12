# Third-party notices

The web app in this folder is MIT (`LICENSE.txt`). Some pieces below are not.

## lamejs

`js/vendor/lame.min.js` is [lamejs](https://github.com/zhuker/lamejs) 1.2.1, a JavaScript port of the LAME MP3 encoder. lamejs is LGPL-3.0. LAME itself is LGPL; see [lame.sourceforge.net](https://lame.sourceforge.net/).

The file is shipped unmodified as its own script (`js/vendor/lame.min.js`), which is how lamejs asks to be linked. Gazer Web does not modify it.

## Proper names

The proper-name list compiled into `gazer-core` (and the wasm module `js/compose.js` loads) is exported from `resources/predict/word-ranks.txt`.

- US Social Security baby names and 2010 Census surnames: US public domain.
- GeoNames countries, states, and cities: CC BY 4.0, https://www.geonames.org/.

## Word-class lexicon

`data/word-class-10k.json.gz` is built from the lists credited in `data/NOTICE-word-class-10k.txt`:

- Frequency order from [google-10000-english](https://github.com/first20hours/google-10000-english) (`google-10000-english-usa-no-swears.txt`).
- Part-of-speech tags primarily from Moby Part-of-Speech II (Grady Ward / Moby Project), public domain.

Closed-class labels in that lexicon are curated for this app and take precedence over Moby's multi-tags.

## cxx and Corrosion

The Windows desktop app links compose text rules from `gazer-core` through [cxx](https://github.com/dtolnay/cxx) 1.0.206. CMake fetches [Corrosion](https://github.com/corrosion-rs/corrosion) 0.5.2 to build that bridge (`gazer-core-ffi`). Both are MIT OR Apache-2.0. Corrosion is a build tool and is not linked into the app. Neither library is part of the web bundle.

## wasm-bindgen

Compose text rules are `gazer-core` (MIT, no dependencies) compiled with [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen) 0.2.130 and [js-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/js-sys) 0.3.107. Both are MIT OR Apache-2.0. `tools/build-core-wasm.sh` writes the glue and the `.wasm` module to `js/core/`. Those files are build output, not vendored source. If they fail to load, `js/compose.js` keeps using its own copies of the rules.

## harper-core

`gazer-harper` (MIT) links [harper-core](https://github.com/automattic/harper) 3.2.0, which is Apache-2.0. The curated English dictionary and the lint rules are part of that crate. `tools/build-harper-wasm.sh` compiles `gazer-harper-wasm` (MIT, wasm-bindgen 0.2.130) into `js/harper/`. Those files are build output. The speak page does not load them at startup, and `sw.js` does not precache them.

## Loaded at runtime, not vendored

- [Material Symbols Outlined](https://fonts.google.com/icons) from `fonts.googleapis.com`. The symbols are Apache-2.0.
- Icon Studio reads the public icon catalog at `fonts.google.com/metadata/icons`.
- Firebase Auth and Firestore for project `voice-1d8a8` (Google). The web config is in `js/firebase-config.js`.
- ElevenLabs speech API. The app calls it with the user's key. No ElevenLabs SDK is bundled.
