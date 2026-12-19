# Shared golden fixtures

Language-neutral input/output cases for behavior both Gazer apps implement the same way. A future `gazer-core` (Rust, reached from C++ with cxx and from the web with WebAssembly) should satisfy the shared expectations. A case whose `expect` object has `web` and `desktop` keys differs only in the local fallback voice: the web uses `browser_tts` (route `browser`) and the desktop uses `sapi` (route `sapi`). Unknown, empty, `piper_tts`, `browser_tts`, and `sapi` model ids normalize to that fallback. The fallback strips bracket tags and ignores pitch.

## Files

| File | Area |
| --- | --- |
| `text-rules.json` | Word tokens, caret inserts (spacing), word delete, and phrase auto-type |
| `harper-rules.json` | Harper dialect, dictionary, abbreviations, open token, auto-replace, and lint groups |
| `eleven-request.json` | Model ids, what a speak sends, `prepareSpeakRequest`, default voice tags |
| `workspace-aac.json` | `aac-workspace` v1 import, legacy fields, round-trip |
| `button-actions.json` | Board button `action` normalize and press plan |

`cases[]` entries:

| Field | Meaning |
| --- | --- |
| `id` | Stable name, unique inside the file |
| `op` | Operation name below |
| `input` | Arguments |
| `expect` | One result object, or `{ "web", "desktop" }` when the only difference is the fallback voice |
| `note`, `intended` | Optional, next to `expect`. Documentation only; runners do not assert them |
| `roundTrip` | Workspace only. When true, import → export → import must reproduce the same stored board |

`intended` is `web`, `desktop`, `both`, or `unclear`. It records which side looks right. It is not an assertion.

Numbers compare with a small tolerance. `null` and `""` are different.

## Operations

**Text.** `tokenize` → `{ tokens: [{ text, start, end }] }`. NBSP (U+00A0) stays inside the token; other spaces still split words. `padInsert` is a caret insert (`start == end`) and returns the padded chunk `{ text }`. `removeWord` / `deleteWordBefore` / `phraseInsert` / `phraseBackspace` return `{ text, caret }`. `phraseInsert` / `phraseBackspace` also take `ch` or `punctUndo`, and `proper` (lowercase lexicon names). Both apps run the same auto-type plan: capitalize the first word and a lone `i`, expand `im`/`Im` to `I'm`, capitalize `i` before `'`, capitalize lexicon names of 3+ letters, capitalize after `.` `?` `!`, pull `. , ; : ? !` onto the previous word when a space sits between them, capitalize a sentence-start word, a lone `i`, or a lexicon name when `. , ; : ? !` is typed directly against that word, and undo those with backspace. Anything else is a plain insert or a one-character delete. The web app has no proper-name lexicon, so live typing capitalizes a name only when a checker says it is one; the fixtures pass the list in `proper`.

**Harper.** `canonicalDialect` → a dialect name. `isWordChar` / `isCloser` take `ch` (one scalar) and return a boolean. `isWordToken` takes `text`. `normalizeDictionary` / `dictionaryLines` take `words` and return a string array. `normalizeReplacements` takes `rules` (`{from,to}`) and returns the same shape. `openToken` → `{open,start,end}`. `autoReplace` → `{matched,start,end,text}`. `lintGroup` → `Spelling`, `Grammar`, `Capitalization`, `Punctuation`, or `Style`. `groupEnabled` takes `group` and an optional `filter`; missing flags use the desktop defaults (style off). A case with `count` (and `prefix`, plus `toPrefix` for replacements) builds `prefix0` … and the expect object is `{len,first,last}` or `{len,firstFrom,firstTo,lastFrom,lastTo}`. Offsets are UTF-16 code units. Runners: `gazer-core/tests/harper_rules_golden.rs` and `gazer-web/tests/harper-rules.test.js` (wasm). Desktop `HarperLintTest` calls the same Rust functions through `gazer-core-ffi`.

**ElevenLabs.** `normalizeModel` → `{ modelId }`. `eleven_v4` and `eleven_v4_turbo` stay themselves. Legacy Eleven ids, including `eleven_v3`, `eleven_turbo_v2`, and `eleven_turbo_v2_5`, become `eleven_v4_turbo` on both. `speakPlan` is the routed send: `{ route, modelId, voiceId, speed, spokenText, requests }`. `route` is `eleven`, `browser`, or `sapi`. `requests` are the HTTP bodies (`text`, `modelId`, `voiceId`). A line splits only on `.` `!` `?`. A standing style is on every sentence. An inline tag stays in its sentence. When there is another sentence, `previousText` and `nextText` are the sentences before and after, sent as `previous_text` and `next_text`. Speed is local and is not in the body. Speed 0 clamps to 0.25. A phrase that is only a tag speaks nothing on the fallback voice. `prepareSpeak` returns `{ modelId, text, speed, pitch, body }`. On Eleven v4 and v4 Turbo, pitch is clamped to 0.5–2 (0 means unset and becomes 1) and `body` is `{ text, modelId }`. On the fallback voice, pitch and body are null and tags are stripped. `defaultTagNames` lists the nine built-in tags. `defaultTagFavorites` is those nine on a first run; a catalog the user already saved is left alone. `normalizeTag` keeps the typed name, including `none` / `NONE`, with no length cap. Style names still reject `none` and still cap at 40.

**Buttons.** `normalizeButton` and `planButton` take the button object. An input that is only `{ "raw": "..." }` is that exact string. `normalizeButton` returns the same object with `action` filled and `hasAudio` removed. Invalid JSON is `{ ok: false, error: "Invalid button" }`. A clip with an empty utterance becomes `playSound`. Anything else with no explicit type becomes `speak`. An explicit type wins. Assign keeps only the non-empty `voiceId`, `style`, and `tag`. An unknown command stays `command` and drops the id. `planButton` returns `{ ok, type, text, insert, insertText, voiceId, style, tag, command }` and `error` when `ok` is false. `insert` is true only for speak. Speak text is the utterance, then the source, then the label. Hosts speak, play the clip, assign the voice, style, and tag, and run the command. The workspace projection still omits `action`, so `workspace-aac.json` stays the board round-trip.

**Workspace.** `importReplace` reads `input` as the JSON document. Success is `{ ok: true, activeTopicId, topics, settings }`. `settings` lists only fields the file set. Failure is `{ ok: false, error }`. An unknown format, including `gazer-soundboard`, is `Not a Gazer board file`. `{}` is `Invalid file`. Topics omit thread and border color. Button `symbol` is the icon name. A missing label becomes `Button`. A topic that omits its fields becomes `Topic N`, icon `folder`, color `#a0a0a0`, and a 4×2 grid. Grids may be up to 12 columns and 8 rows. A `colSpan` wider than the space left in the row shrinks to fit. Model ids are not trimmed: a padded or whitespace-only id is invalid and becomes the platform fallback; a missing or empty model is left unset. Speed is kept exactly, clamped only to 0.25–4, the same range a speak request uses. Theme, accent, and font size are kept. Font size clamps to 16–48. The desktop `boards.json` save is still `gazer-soundboard`; that path is not this import.

## Runners

- Web: `gazer-web/tests/shared-golden.test.js` (the `gazer-web/tests/*.test.js` loop, `.github/workflows/web.yml`).
- Desktop: `SharedGoldenTest` inside `GazerSpeechTests` (`.github/workflows/windows.yml`).

`web.yml` lists `shared-tests/**`, so a fixture-only change runs the web job. `windows.yml` ignores `gazer-web/**` and does not ignore `shared-tests/**`, so the same change runs the Windows job too.
