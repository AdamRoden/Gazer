# gazer-predict

Next-word suggestions and prefix completion for the desktop Speak page and `gazer-web`, in one Rust crate. MIT, no Qt, no `wasm-bindgen`.

Desktop chips call `suggest` through `gazer-core-ffi`. The web keyboard calls `predictWords` when the wasm module is loaded, and otherwise keeps its JavaScript ranker. `note_line` / `noteSpoken` remember a line the person just said. The desktop also appends that line to `%AppData%\Gazer\spoken-lines.txt` and loads it at startup. The web page does the same with `voice_predict_personal_text_v1`. Likely keys stay on the C++ character prior.

`suggest` reads the phrase bank only. A matching line's next word comes first. When a prefix is open, leftover slots are other words from the bank that match it. An empty prefix does not fill the row with the most common bank words. Hosts add lexicon completions and spelling through `merge_fills`: completions fill to the limit, and corrections are added only while the row has fewer than five chips. The 4-gram `Model` is not on this path. Sentence-initial capitals are stored lowercase unless the word is a proper name, `I`, or has another capital in it.

The shipped lines are `resources/predict/starter-sentences.txt` plus `data/spoken.txt`.

## Ranker

4-gram stupid backoff, `α = 0.4`. The penalty is added in log space (`ln 0.4` once per missed longer context). A context that is shorter than the order is skipped and is not a miss.

Scores are stored as 12-bit integers so a candidate packs into one `u32` with a 20-bit word id:

```text
q = round((ln p − (−20)) / 20 × 4095)
```

Context rows are sorted. Lookup uses two `partition_point` walks, so a repeated key returns the whole run. Each context keeps the top 8 candidates. The frequency uses the unpruned context total, and the cut happens after that.

Case A (nothing typed): candidates from the 4-, 3-, and 2-gram rows, then top unigrams if that pool has fewer than the requested suggestions. Case B (a prefix): those candidates filtered by prefix, then a frequency scan capped at 2048 words. A prefix matches with or without apostrophes, so `don` completes `don't`.

`<UNK>`, `<BOS>`, and `<EOS>` are never suggested.

## Tokenizer

Carets are UTF-16 code units. A word is letters, numbers, apostrophes (`'` `‘` `’`), or hyphens (`-` `‐` `‑`). A dot between ASCII digits stays in the token (`3.14`). Any other `.` `?` `!` ends the sentence. Emoji splits tokens and does not end the sentence. The lookup key is lowercased, with curly apostrophes and alternate hyphens folded to ASCII.

The first word of a sentence is capitalized on the way out when the stored form is lowercase. A capital that exists only because the word started a sentence is stored lowercase. A proper name, `I`, and any other capital are kept. The word `i` is always `I`.

## Phrase bank

`PhraseBank` is the list of lines this person wants to say. A line can be an ordinary request, a name, or a quotation they already know. When the words so far start one of those lines, the next word of that line is offered first, ahead of the statistical model, including past the 4-gram window. `add_line` remembers a new utterance the same way. The bank is speech vocabulary.

## Learning

`Personal::observe` counts a committed word. The shipped tables do not change. On a context where this user has `n` observations, the personal distribution has weight `n / (n + 40)`. A sentence shape the user has never used keeps the shipped ranking. Counts are keyed by the normalized words, not by word id, so they survive a model rebuild.

## Corpus

`build_from_sentences` counts lines the caller already has a right to use. It keeps every count in memory, which is the right shape for tests and for a small legal corpus. A full subtitle dump needs a sharded counter and a higher 4-gram minimum (start at 3) before it will fit.

OpenSubtitles is copyrighted, and the IMDb datasets are non-commercial. Neither is fetched or shipped here. A model derived from them cannot go into the MIT web app or the GPL desktop app until that choice is explicit. The file header (`GZNP`, version, endian mark, 8-byte-aligned sections) is in place so a later builder can write a blob both apps load.

## Test

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
