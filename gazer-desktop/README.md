# gazer-desktop

Windows desktop host for Gazer. It is an `eframe` / `egui` window that calls `gazer-core`, `gazer-predict`, and `gazer-harper` in-process. `gazer-web` stays the browser board.

This crate is not a Cargo workspace with the other Rust crates. CI and Corrosion run `cargo` inside each of those directories, and each one keeps its own `Cargo.lock`. A root workspace would make those commands share one lockfile.

## Run

```powershell
cargo run --manifest-path gazer-desktop/Cargo.toml
```

The host toolchain is MSVC (`x86_64-pc-windows-msvc`). The Qt tree still uses the MinGW target through CMake.

## What this crate owns

The live overlay is a frameless always-on-top window. The tools drawer stays hidden until the tray, `--tools` / `--editor` / `--settings`, a second launch, or a board action opens it. Escape or Close hides that drawer.

Rust now runs the desktop surfaces that used to live only in the Qt app:

- Assist tools: look-to scroll, look-to mouse, look-to sticks, combo mouse, magnifier, mag-pick, gaze reticle, gaze mouse follow, dwell suspend, and click-at-gaze.
- Gaze and head tracking, including Tobii when a tracker is connected and the pointer otherwise.
- OS input injection for mapped keys, mouse buttons, holds, nudges, scrolls, and click-at-gaze. Gamepad steps wait for ViGEm.
- Look-to maps and the pie editor, plus the other settings editors (numpad, array, color, hex, Harper keys, speech key).
- Compose and the soundboard: phrase capture, predictions, Harper lint, voices, styles, tags, history, and the file browser for board and settings import/export.
- Overlays, the tray, single-instance IPC, `--action` inbound payloads, lock/sleep session watch, crash minidumps, the Authenticode updater, ViGEm setup, and the `--guard` watchdog.
- The page designer: toolbox, canvas select/drag, property inspector, XML, validation, `write_page_xml`, and Test Live. Save of a shipped layout writes `%AppData%\Gazer\layouts` and never modifies `resources/`.

At startup the window reads `%AppData%\Gazer\settings.json`. Dialect, dictionary, prediction and grammar switches, category switches, abbreviations, gaze and dwell, head pose, speech extras, and the Speak output device come from that file. A missing or unreadable file uses the same defaults as before. Save settings writes those keys and creates `settings.json` (and `%AppData%\Gazer`) when the file is missing. Unknown keys stay in place.

Next-word chips come from `gazer_predict::suggest` when predictions are on, with Harper spelling when that list is shorter than five. A chip replaces the predict word under the caret, and the phrase is remembered with `gazer_predict::note_line` and appended to `%AppData%\Gazer\spoken-lines.txt`. Prefix chips also fill from `resources/predict/word-ranks.txt`. A single character expands an abbreviation before auto-type. Otherwise that character or an unmodified Backspace, with no selection, goes through `gazer_core::plan_phrase_insert` and `plan_phrase_backspace`. Harper lint and spelling run on a worker thread.

Speech runs on a worker: ElevenLabs HTTP when the model, voice, and DPAPI key are set, otherwise Windows System.Speech synthesized to WAV. Playback uses the selected Speak output device (`speechOutputId`) and falls back to the Windows default when that id is empty or missing. A new speak, `compose.stop`, or Clear cancels the utterance in flight. Cut, copy, and paste use the Windows clipboard.

Compose **Import** / **Export**, and Settings **Import** / **Export**, open the Speak file browser. Documented commands include `compose.openFiles`, `compose.browserPrev`, `compose.browserUp`, `compose.browserSave`, `compose.importMerge`, `compose.importReplace`, `compose.fileYes`, and `compose.fileNo`. Settings **Create key** opens the ElevenLabs API key page and shows Click and Cancel so a copied `sk_` key can be saved.

The dock from `resources/layouts/main.xml` is placed on the viewport. A click hits the painted chip. Resting the pointer on a dwell box runs the scan grace and the first activation step. More, then Keyboard, Mouse, Gamepad, Assist, Edge, or Numpad opens that page in front of the dock. Speak opens the compose page. Settings tabs swap the hosted page. Close All removes open pages. Quit closes the window.
