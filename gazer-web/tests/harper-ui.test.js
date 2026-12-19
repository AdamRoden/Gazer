"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const Harper = require("../js/harper-ui.js");
const root = path.join(__dirname, "..", "..");
const web = path.join(root, "gazer-web");

assert.deepStrictEqual(
  Harper.buildHighlightSegments("abcdef", [
    { start_utf16: 1, end_utf16: 4 },
    { start_utf16: 3, end_utf16: 5 },
    { start_utf16: -4, end_utf16: 1 },
    { start_utf16: 8, end_utf16: 12 }
  ]),
  [
    { text: "a", lintIndex: 2 },
    { text: "bcd", lintIndex: 0 },
    { text: "ef", lintIndex: null }
  ]
);
assert.deepStrictEqual(Harper.buildHighlightSegments("", [{ start_utf16: 0, end_utf16: 1 }]), []);
assert.deepStrictEqual(
  Harper.buildHighlightSegments("ab", [{ start_utf16: 0, end_utf16: 0 }]),
  [{ text: "ab", lintIndex: null }]
);

const ranked = [
  { start_utf16: 0, end_utf16: 3, suggestions: [{ label: "one" }] },
  { start_utf16: 3, end_utf16: 6, suggestions: [{ label: "two" }] },
  { start_utf16: 10, end_utf16: 12, suggestions: [] },
  { start_utf16: 2, end_utf16: 5, suggestions: [{ label: "tie" }] }
];
assert.strictEqual(Harper.activeLintIndex(ranked, 3), 1);
assert.strictEqual(Harper.activeLintIndex(ranked, 2), 3);
assert.strictEqual(Harper.activeLintIndex(ranked, 4), 1);
assert.strictEqual(Harper.activeLintIndex(ranked, 11), 2);
assert.strictEqual(Harper.activeLintIndex(ranked, 100), 1);
assert.strictEqual(Harper.activeLintIndex([
  { start_utf16: 0, end_utf16: 4, suggestions: [{ label: "a" }] },
  { start_utf16: 1, end_utf16: 4, suggestions: [{ label: "b" }] }
], 20), 1);
assert.strictEqual(Harper.activeLintIndex([], 0), -1);

assert.deepStrictEqual(
  Harper.applySuggestionEdit("abcdef", { start_utf16: 2, end_utf16: 4, replacement: "XYZ" }),
  { text: "abXYZef", caret: 5 }
);
assert.deepStrictEqual(
  Harper.applySuggestionEdit("hi", { start_utf16: -1, end_utf16: 99, replacement: "" }),
  { text: "", caret: 0 }
);

assert.strictEqual(Harper.bubbleKey([
  { start_utf16: 2, end_utf16: 5, suggestions: [{ label: "the" }] },
  { start_utf16: 8, end_utf16: 10, suggestions: [] }
]), "|2:5:the|8:10:");
assert.strictEqual(Harper.bubbleKey([]), "");
const dismissed = Harper.bubbleKey(ranked);
assert.strictEqual(dismissed, Harper.bubbleKey(ranked));
assert.notStrictEqual(dismissed, Harper.bubbleKey(ranked.slice(0, 2)));

assert.deepStrictEqual(Harper.toWorkerConfig({
  enabled: false,
  dialect: "British",
  spelling: false,
  grammar: true,
  capitalization: false,
  punctuation: true,
  style: true,
  replacements: [{ from: "btw", to: "by the way" }],
  dictionary: ["One", ""]
}), {
  dialect: "British",
  spelling: false,
  grammar: true,
  capitalization: false,
  punctuation: true,
  style: true,
  ignored_words: ["One", ""]
});
assert.strictEqual(Harper.toWorkerConfig({}).style, false);
assert.strictEqual(Harper.toWorkerConfig({}).spelling, true);

const workerSrc = fs.readFileSync(path.join(web, "js/harper-worker.js"), "utf8");
assert.ok(workerSrc.includes('importScripts("./harper/gazer_harper_wasm.js")'));
assert.ok(workerSrc.includes('bindgen("./harper/gazer_harper_wasm_bg.wasm")')
  || workerSrc.includes('wasm_bindgen("./harper/gazer_harper_wasm_bg.wasm")'));
assert.ok(workerSrc.includes('type: "result"'));
assert.ok(workerSrc.includes('type: "error"'));
assert.ok(workerSrc.includes("lint_phrase"));

const html = fs.readFileSync(path.join(web, "index.html"), "utf8");
assert.ok(html.includes('class="compose-input-wrap"'));
assert.ok(html.includes('class="display-backdrop" id="display-backdrop"'));
assert.ok(html.includes('id="harper-bar"'));
assert.ok(html.indexOf("display-backdrop") < html.indexOf('id="display-input"'));
assert.ok(html.indexOf('id="harper-bar"') < html.indexOf('class="compose-row"'));
assert.ok(html.indexOf('class="compose-box"') < html.indexOf('id="harper-bar"'));
assert.ok(html.indexOf('id="harper-bar"') < html.indexOf('id="display-input"'));

assert.strictEqual(Harper.popupLeft(200, 100, 400), 150);
assert.strictEqual(Harper.popupLeft(20, 100, 400), 8);
assert.strictEqual(Harper.popupLeft(390, 100, 400), 292);
assert.strictEqual(Harper.popupLeft(Number.NaN, 100, 400), 8);
assert.strictEqual(Harper.popupLeft(40, 0, 400), 8);
assert.strictEqual(Harper.popupLeft(200, 390, 400), 8);

const css = fs.readFileSync(path.join(web, "css/app.css"), "utf8");
assert.ok(css.includes(".bottom-dock-wrap { position: relative; flex: 1 1 0; min-height: 64px; width: 100%; display: flex; flex-direction: column; min-width: 0; overflow: visible; }"));
assert.ok(css.includes(".bottom-dock { display: flex; flex-direction: column; gap: var(--gap-md); flex: 1 1 auto; min-height: 0; min-width: 0; overflow: visible; }"));
assert.ok(css.includes(".compose-box { position: relative;"));
assert.ok(css.includes("overflow: visible; }"));
const harperRule = css.slice(css.indexOf(".harper-bar {"), css.indexOf(".harper-bar[hidden]"));
assert.ok(harperRule.includes("position: absolute"));
assert.ok(harperRule.includes("bottom: calc(100% + 8px)"));
assert.ok(harperRule.includes("z-index: 30"));
assert.ok(harperRule.includes("width: min(400px, calc(100% - 16px))"));
assert.ok(harperRule.includes("border-radius: 16px"));
assert.ok(harperRule.includes("background: var(--bg-surface)"));
assert.ok(harperRule.includes("border: 1px solid var(--border)"));
assert.ok(harperRule.includes("box-shadow: 0 8px 28px var(--shadow)"));
assert.ok(harperRule.includes("overflow-y: auto"));
assert.ok(!harperRule.includes("flex: 0 0 auto"));
assert.ok(css.includes(".harper-actions > .harper-action:not(.harper-dismiss) { flex: 1 1 0;"));
assert.ok(css.includes(".harper-dismiss { flex: 0 0 44px; width: 44px;"));

const uiSrc = fs.readFileSync(path.join(web, "js/harper-ui.js"), "utf8");
assert.ok(uiSrc.includes('button("Fix"'));
assert.ok(uiSrc.includes('button("Fix all"'));
assert.ok(uiSrc.includes('button("×"'));
assert.ok(uiSrc.includes('button("Ignore"'));
assert.ok(uiSrc.includes("is-marked"));
assert.ok(uiSrc.includes("is-active"));
assert.ok(uiSrc.includes("focusField"));
assert.ok(uiSrc.includes("closedKey"));
assert.ok(html.includes('<script src="js/harper-ui.js" defer></script>'));
assert.ok(html.indexOf("js/harper-ui.js") < html.indexOf("js/app.js"));
assert.ok(!html.includes("js/harper/"));

const sw = fs.readFileSync(path.join(web, "sw.js"), "utf8");
assert.ok(sw.includes('const CACHE_NAME = "gazer-web-v12"'));
const precache = sw.match(/const PRECACHE = \[([\s\S]*?)\];/);
assert.ok(precache);
assert.ok(precache[1].includes('"./js/harper-ui.js"'));
assert.ok(precache[1].includes('"./js/harper-worker.js"'));
assert.ok(!precache[1].includes("js/harper/"));
assert.ok(sw.includes('url.pathname.indexOf("/js/harper/")'));

const appSrc = fs.readFileSync(path.join(web, "js/app.js"), "utf8");
assert.ok(appSrc.includes("AacLanguage.subscribe") || appSrc.includes("Lang.subscribe"));
assert.ok(appSrc.includes("Harper.onSettings"));
assert.ok(appSrc.includes("bootHarper"));

const glue = path.join(root, "gazer-harper-wasm/target/nodejs/gazer_harper_wasm.js");
if (!fs.existsSync(glue)) {
  console.error("harper wasm was not built (" + glue + "). Run tools/build-harper-wasm.sh");
  process.exit(1);
}
const harper = require(glue);

function lint(phrase, caret, config) {
  const raw = harper.lint_phrase(phrase, caret == null ? phrase.length : caret, JSON.stringify(config || {}));
  const value = JSON.parse(raw);
  assert.ok(!value.error, raw);
  return value;
}

function slice(phrase, start, end) {
  return phrase.slice(start, end);
}

const emoji = "😀 colour.";
const emojiResult = lint(emoji, emoji.length, {});
const colour = emojiResult.lints.find((row) => slice(emoji, row.start_utf16, row.end_utf16) === "colour");
assert.ok(colour, JSON.stringify(emojiResult.lints));
assert.strictEqual(colour.start_utf16, 3);
assert.strictEqual(colour.end_utf16, 9);
const emojiSegs = Harper.buildHighlightSegments(emoji, emojiResult.lints);
assert.strictEqual(emojiSegs.map((seg) => seg.text).join(""), emoji);
const colourSeg = emojiSegs.find((seg) => seg.text === "colour");
assert.ok(colourSeg && colourSeg.lintIndex != null);
const fixedEmoji = Harper.applySuggestionEdit(emoji, colour.suggestions[0]);
assert.strictEqual(fixedEmoji.text, "😀 color.");
assert.strictEqual(fixedEmoji.caret, 3 + "color".length);

const ignoredPhrase = "zzqxj.";
const ignored = Harper.toWorkerConfig({
  dialect: "American",
  spelling: true,
  grammar: true,
  capitalization: true,
  punctuation: true,
  style: false,
  dictionary: ["ZZQXJ"]
});
assert.ok(lint(ignoredPhrase, ignoredPhrase.length, {}).lints.some(
  (row) => slice(ignoredPhrase, row.start_utf16, row.end_utf16) === "zzqxj"
));
assert.ok(!lint(ignoredPhrase, ignoredPhrase.length, ignored).lints.some(
  (row) => slice(ignoredPhrase, row.start_utf16, row.end_utf16) === "zzqxj"
));

const sentence = "I like the colour and my favourite hat.";
const sentenceResult = lint(sentence, sentence.length, {});
assert.strictEqual(sentenceResult.preview.available, true);
assert.ok(sentenceResult.preview.applied_count > 1);
assert.strictEqual(sentenceResult.preview.phrase, "I like the color and my favorite hat.");
const activeAtEnd = Harper.activeLintIndex(sentenceResult.lints, sentence.length);
assert.ok(activeAtEnd >= 0);
const active = sentenceResult.lints[activeAtEnd];
assert.ok(active.suggestions.length > 0);
const oneFix = Harper.applySuggestionEdit(sentence, active.suggestions[0]);
assert.ok(oneFix.text.indexOf("favorite") >= 0);
assert.strictEqual(oneFix.caret, active.suggestions[0].start_utf16 + active.suggestions[0].replacement.length);
assert.notStrictEqual(oneFix.text, sentenceResult.preview.phrase);
const beforeKey = Harper.bubbleKey(sentenceResult.lints);
const after = lint(oneFix.text, oneFix.caret, {});
assert.notStrictEqual(Harper.bubbleKey(after.lints), beforeKey);
assert.strictEqual(beforeKey, Harper.bubbleKey(sentenceResult.lints));

const caretInside = sentenceResult.lints.find((row) => slice(sentence, row.start_utf16, row.end_utf16) === "colour");
assert.ok(caretInside);
assert.strictEqual(
  Harper.activeLintIndex(sentenceResult.lints, caretInside.start_utf16 + 1),
  sentenceResult.lints.indexOf(caretInside)
);

console.log("harper ui ok");
