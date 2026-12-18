# gazer-desktop

Scratch desktop UI for the move off Qt. It is an `eframe` / `egui` window that calls `gazer-core`, `gazer-predict`, and `gazer-harper` in-process. The shipped Windows app is still the Qt `Gazer.exe`. `gazer-web` stays the browser board.

This crate is not a Cargo workspace with the other Rust crates. CI and Corrosion run `cargo` inside each of those directories, and each one keeps its own `Cargo.lock`. A root workspace would make those commands share one lockfile.

## Run

```powershell
cargo run --manifest-path gazer-desktop/Cargo.toml
```

The host toolchain is MSVC (`x86_64-pc-windows-msvc`). The Qt build still uses the MinGW target through CMake.

## What the window does

A phrase box. At startup it reads `%AppData%\Gazer\settings.json` and does not write it. Dialect, dictionary, the prediction and grammar switches, the category switches, and abbreviations come from that file. A missing or unreadable file uses the same defaults as the Qt app. Next-word chips come from `gazer_predict::suggest` when predictions are on, with Harper spelling when that list is shorter than five. A chip replaces the predict word under the caret, and the phrase is remembered with `gazer_predict::note_line`. A single character expands an abbreviation before auto-type, including when the grammar checker is off. Otherwise that character or an unmodified Backspace, with no selection, goes through `gazer_core::plan_phrase_insert` and `plan_phrase_backspace` (`I'm`, capitals, punctuation undo). Harper lint and spelling run on a worker thread with the file's dialect and dictionary. A phrase, dialect, or dictionary change waits 400 ms, then the worker lints the whole phrase with every category on. The window hides groups the switches turn off, so those switches do not lint again. The grammar checker off skips the phrase lint. Lints on the unfinished word are hidden without another pass, and a reply for an older phrase or config is dropped. Each lint's first suggestion replaces its UTF-16 span. The window stays above other windows, but only the tools panel and the dock chips are part of it. The rest of the desktop stays visible and clickable. Escape or Close dismisses it. Tobii gaze drives dwell when a tracker is connected. Otherwise the pointer does. The dock from `resources/layouts/main.xml` is placed on that viewport. A click hits the painted chip. Resting the pointer on a dwell box runs the scan grace and the first activation step. The dock chips' dwell boxes sit below the screen, so the pointer cannot reach them. A click on a ShowLayers chip, such as Main, changes the visible layer. Other actions are named in the status line and are not run. Gaze and OS injection stay in the Qt app. The Qt app still paints the shipped boards. Editor loads a shipped layout, changes the page name and a label, and saves with `write_page_xml`. That save refuses `resources/` and `%AppData%\Gazer`. The Qt designer remains the shipped editor. Settings edits the Speak keys already stored in `settings.json` and patches that file on save. It does not create the file. Head-pose maps and the other settings boards stay in the Qt app.
