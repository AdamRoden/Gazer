# Gazer — agent notes

Gaze-driven system input for Windows. C++20 / Qt 6. Live UI is one frameless `QQuickWindow`; boards are XML in `resources/layouts/`.

Do **not** start with `README.md` or `website/docs/` (user manual). Use this file, then the folder map for the task.

## Live z-order (front → back)

This is load-bearing. Wrong HWND stacking or paint order looks like “missing” chrome, mag covering the drawer, or flashing.

**HWND band** (always `WS_EX_TOPMOST`, above the taskbar and other apps, including fullscreen). Never `HWND_NOTOPMOST` — that hop flashes the desktop. Restack only when a foreign window occludes Gazer or Gazer-internal order is wrong (`WinOverlay::restackGazerBand`). `OverlayStackWatch` hooks other-process foreground/move/minimize and polls so other apps cannot sit in front of Gazer. Exclusive-mode fullscreen can still win until it yields; we reassert TOPMOST then.

Task Manager (and other system-tools windows) sit in an OS band above ordinary TOPMOST. The installed MSI restamps `Gazer.exe` with `uiAccess="true"` and Authenticode-signs it so `HWND_TOPMOST` lands in the UIAccess band. `.\build\Gazer.exe` stays `uiAccess="false"` so it still starts from the build dir. `WinOverlay::processHasUiAccess` is the runtime check. Signing: `scripts/GazerSign.ps1`, called from `scripts/build-msi.ps1`. `Gazer.exe --guard` is a same-image watchdog (heartbeat, hung-peer kill, crash-loop board). Other `Gazer.exe` HWNDs are skipped as occluders.

| Front | HWND |
|-------|------|
| 1 | `GazeReticle` |
| 2 | `MagnifierOverlay` (live lens) |
| 3 | `MouseDwellMove` mag-pick |
| 4 | Other assist overlays (ComboMouse, LTS ring, dwell-move cursor, dwell-suspend) |
| 5 | Single `PageHostWindow` (all boards) |

Do **not** split master chrome into a second HWND. Mag overlays stay in front of the master page.

**Inside `PageHostWindow`**, front → back (paint/hit back-to-front; hit-test walks reverse). Each page is one layer (its grids and cells stay together). A cell on a buried grid does not come forward when dwelled; only the unoccluded part hit-tests.

1. Zones on the main master page
2. Grids / cells on the main master page
3. Each open page, newest in front: that page’s zones, then its grids / cells

Do not `raise()` / `HWND_TOP` an overlay on every gaze sample. `showOverlay()` is a no-op when already visible.

## Start here

| Task | Open |
|------|------|
| User docs (GitHub Pages) | `website/docs/` (`mkdocs.yml`, workflow `.github/workflows/pages.yml`) |
| Gazer Web (browser speech board) | `gazer-web/`. Tests: `for f in gazer-web/tests/*.test.js; do node "$f" || exit 1; done`, then `node gazer-web/tools/check-precache.js` (same loop as `.github/workflows/web.yml`; one `node` with a glob only runs the first file). Service worker `gazer-web/sw.js` caches `gazer-web-v12` and must not delete the old app's `aac-workspace-*` caches. Storage keys stay `aac_*`, `voice_predict_personal_v1`, `voice_predict_personal_text_v1`, `elevenlabs_key`, `elevenlabs_model`. Harper lint wasm: `tools/build-harper-wasm.sh` writes gitignored `gazer-web/js/harper/` (not precached, not loaded from `index.html`). `js/harper-ui.js` and `js/harper-worker.js` are precached; the worker fetches `js/harper/` on first lint and the service worker keeps those files cache-first until `CACHE_NAME` changes. |
| Page XML schema / actions | `docs/page-xml.md`, then `src/layout/README.md` |
| Parser / hit / session | `src/layout/` — `PageLoader`, `PageHit`, `PageSession*` |
| Settings keys, JSON, editors | `src/app/README.md`, `AppSettings.h`, spec tables in `AppSettings.cpp`. Speed: standard `dwellSequence` vs rapid `rapidDwellSequence`; shared `scanGraceMs`. Head-pose maps: `headPoseMaps` + `SettingsHeadPose.cpp` |
| Builtins / mapping fallthrough | `src/app/Commands.md`, then the file listed in that table |
| Assist (look-to maps, mag, dwell-move) | `src/assist/README.md` |
| Composer / speech | `src/app/ComposeUi.h`, `src/assist/SpeechEngine.h`, `src/app/Commands.md`. `docs/composer-elevenlabs.md` is a frozen 2026-09-03 spec — live behavior is Commands.md / shipped XML. |
| Word prediction | Suggestion chips: `gazer-predict` (`suggest` / `note_line`), called from desktop `ComposeUi::appendWordPredictions` through `gazer-core-ffi` and from `gazer-web/js/predict.js` when `predictWords` is on the loaded wasm module. Phrase lines: `resources/predict/starter-sentences.txt` and `gazer-predict/data/spoken.txt`. Likely keys still use `src/predict/` (`nextCharMass`). |
| Page designer | `src/editor/README.md` |
| Paint / host window / theme | `src/ui/README.md`. Startup dock tour: `ui/SplashOverlay` (`showSplash` setting, Assist overlay) |
| Material palettes (theme) | `src/ui/MaterialPalette.h`, `resources/layouts/main_settings_theme.xml` |
| OS injectors | `src/input/README.md` |
| Mapping profiles | `src/mapping/README.md` (command JSON). Analog head maps: `HeadPoseCurve` / `assist/HeadPoseMapper` |

## Tree

| Path | Role |
|------|------|
| `src/app/` | Shell wiring, settings, command registry, gaze router |
| `src/layout/` | Page AST, XML load/write, dwell, live session |
| `src/assist/` | Magnifier, LTS, combo mouse, TTS, head-pose analog maps |
| `src/predict/` | Sentence spelling and next-word model for the Speak page |
| `src/editor/` | Qt Widgets page designer |
| `src/ui/` | Host window, board paint, overlays, theme |
| `src/input/` | Keyboard / mouse / scroll / gamepad inject |
| `src/core/` | `ITracker`, Tobii + mouse backends |
| `src/mapping/` | JSON command → input profiles; `HeadPoseCurve` analog eval |
| `resources/layouts/` | Shipped Page XML (filename stem = catalog id) |
| `packaging/` | MSI (`Gazer.wxs`), `Gazer.exe.manifest.in` (uiAccess), cert-trust cmd |
| `tests/` | Qt Test binaries (`GazerPageTests`, `GazerDwellTests`, `GazerSpeechTests`, `GazerPredictTests`) |
| `gazer-web/` | Browser speech board (MIT). Pages copies an allowlist to `website/site/app/` |
| `gazer-core/` | Compose and Language Control text rules in Rust (no Qt, MIT). `shared-tests/` must pass in Rust, C++ and JS. |
| `gazer-predict/` | Shared next-word and phrase ranker in Rust (MIT, no Qt). Desktop and web chips call it. |
| `gazer-core-ffi/` | cxx staticlib over `gazer-core` and `gazer-harper` (MIT). Desktop `ComposeBuffer`, `planPhraseInsert`, Harper rules, and `HarperClient` call this. `HarperEngine::lint` with a caret below zero skips the open-token filter. |
| `gazer-core-wasm/` | wasm-bindgen bindings over `gazer-core` (MIT). `tools/build-core-wasm.sh` writes gitignored `gazer-web/js/core/`. |
| `gazer-harper/` | Harper lint engine in Rust (MIT, wraps `harper-core` Apache-2.0). Caches the curated dictionary and rebuilds the merged dictionary only when dialect or ignored words change. Desktop calls it in-process through `gazer-core-ffi` on a worker thread. `lint_all` keeps the open token. |
| `gazer-harper-wasm/` | wasm-bindgen bindings over `gazer-harper` (MIT). `tools/build-harper-wasm.sh` writes gitignored `gazer-web/js/harper/`. Not loaded at startup. |

## Naming traps

- `PageDim` **struct** is in `layout/PageTypes.h`. `layout/PageDim.h` is parse / `placeRect` only.
- `GazerServices.h` and `PageSession.h` are façades. Include `assist/LookToScroll.h`, `ui/PageHostWindow.h`, `ui/Theme.h`, etc. at the call site — do not expect those types from the façade.
- `SettingsUi` methods are split by board: `SettingsUi.cpp` (shared), `SettingsNumpad.cpp`, `SettingsArrayEditor.cpp`, `SettingsColorPicker.cpp`, `SettingsHexEditor.cpp`, `SettingsSpeechKey.cpp`, `SettingsSliderGaze.cpp`, `SettingsCommands.cpp`, `SettingsHeadPose.cpp`, `SettingsLookTo.cpp`, `SettingsLookToPie.cpp`, `SettingsDefaults.cpp`, `SettingsDefaultsEdit.cpp`. Helpers: `SettingsLookToBuild.h`, `SettingsPageBuild.h`, `SettingsUiInternal.h`.
- `ComposeUi` methods are split by board: `ComposeUi.cpp` (capture + chrome stamp/decorate), `ComposeBorrow.cpp` (Settings search keyboard and the import/export strip), `ComposeStyles.cpp`, `ComposeTags.cpp`, `ComposeSoundboard.cpp`, `ComposeItemEdit.cpp`, `ComposeVoices.cpp`, `ComposeHistory.cpp`, `ComposeFiles.cpp` (import/export/confirm), `ComposeFilesWindow.cpp` (the files window), `ComposeListScroll.cpp` (scrollbar drag). Helpers: `ComposeUiInternal.h`, `ComposeNameSheet.h`. File-browser height is `compose_detail::filesOverlayHeight`.
- `AppSettings` JSON is `AppSettingsIo.cpp`; theme palette is `AppSettingsTheme.cpp`.
- Drawer motion: `PageSessionChrome.cpp`. Quit is master XML `ShowLayers`. Gaze/dwell/auto-close: `PageSessionGaze.cpp`.
- Head-preview math/shaders: `ui/PreviewGeometry.*`. GL draw is `ui/HeadPreviewRenderer` (tray `PreviewWindow` and the Head settings cell). Page XML action tests: `tests/PageLoaderActionTest.cpp`. Live hit tests: `tests/PageHitLiveTest.cpp`.
- Editor inspector forms: `LayoutEditorPropertiesFill.cpp`, `LayoutEditorFieldsGroups.cpp`. File dialogs: `LayoutEditorWindowFile.cpp`.
- Keyboard XML cell ids like `ch_113_0_1` are codepoints, not key names.

## Do not read

These dump context and almost never help a code change:

- `resources/icons/svg/*.svg` (icon catalog; `ui/KeySymbols.cpp` loads stems at runtime)
- `resources/icons/*.png`, `resources/models/head.obj`
- `third_party/tobii.h`, `third_party/tobii_streams.h` (vendor ABI mirrors)
- `dist/`, `build/`, `gazer.log`
- `.gitignore` (stock Visual Studio template)

## Build

Desktop configure links `gazer-core` through `gazer-core-ffi` (cxx + Corrosion). Install Rust stable and the MinGW target before the first configure. The host toolchain can stay the default; CMake selects `x86_64-pc-windows-gnu` when the compiler is MinGW gcc.

```powershell
rustup toolchain install stable
rustup target add x86_64-pc-windows-gnu
cmake -S . -B build -G Ninja -DCMAKE_PREFIX_PATH="C:/Qt/6.11.1/mingw_64" -DCMAKE_BUILD_TYPE=Release
cmake --build build --target Gazer
cmake --build build --target GazerPageTests
cmake --build build --target GazerDwellTests
cmake --build build --target GazerSpeechTests
cmake --build build --target GazerPredictTests
```

MinGW `bin` on `PATH`. One Ninja version per tree. Includes are `"layout/PageLoader.h"` from `src/`.

User-facing install / MSI / tray: `website/docs/`. Contributor build / architecture: `README.md`.
