# Shared golden fixtures

Language-neutral input/output cases for behavior that both Gazer apps already implement. A future `gazer-core` (Rust, reached from C++ with cxx and from the web with WebAssembly) should satisfy the shared expectations. A case whose `expect` object has `web` and `desktop` keys is a known difference: each runner checks only its own side, and neither app is changed to match the other.

## Files

| File | Area |
| --- | --- |
| `text-rules.json` | Word tokens, caret inserts (spacing), word delete, and phrase auto-type |
| `eleven-request.json` | Model ids, what a speak sends, `prepareSpeakRequest`, default voice tags |
| `workspace-aac.json` | `aac-workspace` v1 import, legacy fields, round-trip |

`cases[]` entries:

| Field | Meaning |
| --- | --- |
| `id` | Stable name, unique inside the file |
| `op` | Operation name below |
| `input` | Arguments |
| `expect` | One result object, or `{ "web", "desktop" }` when the apps differ |
| `note`, `intended` | Optional, next to `expect`. Documentation only; runners do not assert them |
| `roundTrip` | Workspace only. When true, import → export → import must reproduce the same stored board |

`intended` is `web`, `desktop`, `both`, or `unclear`. It records which side looks right. It is not an assertion.

Numbers compare with a small tolerance. `null` and `""` are different.

## Operations

**Text.** `tokenize` → `{ tokens: [{ text, start, end }] }`. `padInsert` is a caret insert (`start == end`) and returns the padded chunk `{ text }`. `removeWord` / `deleteWordBefore` / `phraseInsert` / `phraseBackspace` return `{ text, caret }`. `phraseInsert` / `phraseBackspace` also take `ch` or `punctUndo`, and `proper` (lowercase lexicon names). Web applies the character or deletes one character. Desktop runs `planPhraseInsert` / `planPhraseBackspace` and otherwise does the same plain edit.

**ElevenLabs.** `normalizeModel` → `{ modelId }`. `speakPlan` is the routed send: `{ route, modelId, voiceId, speed, spokenText, requests }`. `route` is `eleven`, `browser`, or `sapi`. `requests` are the HTTP bodies (`text`, `modelId`, `voiceId`); speed is local and is not in the body. `prepareSpeak` is the raw `prepareSpeakRequest` result, including web `pitch` and `body`, which desktop does not return (`pitch` and `body` are null). `defaultTagNames` / `defaultTagFavorites` / `normalizeTag` cover the built-in tag list.

**Workspace.** `importReplace` reads `input` as the JSON document. Success is `{ ok: true, activeTopicId, topics, settings }`. `settings` lists only fields the file set and that platform kept. Failure is `{ ok: false, error }`. Topics omit thread and border color. Button `symbol` is the icon name.

## Runners

- Web: `gazer-web/tests/shared-golden.test.js` (the `gazer-web/tests/*.test.js` loop, `.github/workflows/web.yml`).
- Desktop: `SharedGoldenTest` inside `GazerSpeechTests` (`.github/workflows/windows.yml`).

`web.yml` lists `shared-tests/**`, so a fixture-only change runs the web job. `windows.yml` ignores `gazer-web/**` and does not ignore `shared-tests/**`, so the same change runs the Windows job too.
