"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..", "..");
const store = new Map();
global.localStorage = {
  getItem(key) { return store.has(key) ? store.get(key) : null; },
  setItem(key, value) { store.set(String(key), String(value)); },
  removeItem(key) { store.delete(key); }
};
global.window = global;
global.document = {
  currentScript: null,
  head: { appendChild() {} },
  documentElement: {},
  body: {},
  createElement() { return { async: false }; }
};

require("../js/compose.js");
const Lang = require("../js/language-settings.js");
const Sync = require("../js/account-sync.js");
const Compose = global.AacCompose;

assert.strictEqual(Lang, global.AacLanguage);

const HARPER_KEYS = [
  "aac_harper_enabled",
  "aac_harper_dialect",
  "aac_harper_spelling",
  "aac_harper_grammar",
  "aac_harper_capitalization",
  "aac_harper_punctuation",
  "aac_harper_style",
  "aac_harper_replacements",
  "aac_harper_dictionary"
];

function defaults() {
  const settings = Lang.getSettings();
  assert.strictEqual(settings.enabled, true);
  assert.strictEqual(settings.dialect, "American");
  assert.strictEqual(settings.spelling, true);
  assert.strictEqual(settings.grammar, true);
  assert.strictEqual(settings.capitalization, true);
  assert.strictEqual(settings.punctuation, true);
  assert.strictEqual(settings.style, false);
  assert.deepStrictEqual(settings.replacements, []);
  assert.deepStrictEqual(settings.dictionary, []);
}

defaults();
HARPER_KEYS.forEach((key) => {
  assert.ok(Sync.SYNC_KEYS.includes(key), key);
});
assert.ok(Sync.SYNC_KEYS.includes("aac_tabs"));
assert.ok(Sync.SYNC_KEYS.includes("voice_predict_personal_text_v1"));
assert.ok(Sync.SYNC_KEYS.indexOf("aac_harper_enabled") > Sync.SYNC_KEYS.indexOf("voice_predict_personal_text_v1"));

Lang.setEnabled(false);
Lang.setDialect("british");
Lang.setFilterFlag("style", true);
Lang.setFilterFlag("spelling", false);
assert.strictEqual(store.get("aac_harper_enabled"), "0");
assert.strictEqual(store.get("aac_harper_dialect"), "British");
assert.strictEqual(store.get("aac_harper_style"), "1");
assert.strictEqual(store.get("aac_harper_spelling"), "0");
let saved = Lang.getSettings();
assert.strictEqual(saved.enabled, false);
assert.strictEqual(saved.dialect, "British");
assert.strictEqual(saved.style, true);
assert.strictEqual(saved.spelling, false);
assert.strictEqual(saved.grammar, true);

Lang.setDialect("  CANADIAN ");
assert.strictEqual(Lang.getSettings().dialect, "Canadian");
Lang.setDialect("klingon");
assert.strictEqual(store.get("aac_harper_dialect"), "American");
assert.strictEqual(Lang.setFilterFlag("nope", true), false);

store.clear();
const added = Lang.addReplacement("  Btw ", " by the way ");
assert.strictEqual(added.ok, true);
assert.deepStrictEqual(added.items, [{ from: "Btw", to: "by the way" }]);
const dup = Lang.addReplacement("btw", "other");
assert.strictEqual(dup.ok, false);
assert.strictEqual(dup.error, "That abbreviation is already in the list");
assert.deepStrictEqual(dup.items, [{ from: "Btw", to: "by the way" }]);
const spaced = Lang.addReplacement("by the", "by the way");
assert.strictEqual(spaced.ok, false);
assert.strictEqual(spaced.error, "Type a short form with no spaces");
const emptyTo = Lang.addReplacement("omw", "   ");
assert.strictEqual(emptyTo.ok, false);
assert.strictEqual(emptyTo.error, "Type the expansion");
assert.strictEqual(Lang.getSettings().replacements.length, 1);

for (let i = 0; i < 63; i++) {
  const res = Lang.addReplacement("a" + i, "b" + i);
  assert.strictEqual(res.ok, true, "a" + i);
}
assert.strictEqual(Lang.getSettings().replacements.length, 64);
const overflow = Lang.addReplacement("zz", "full");
assert.strictEqual(overflow.ok, false);
assert.strictEqual(overflow.error, "The abbreviation list is full");
assert.strictEqual(overflow.items.length, 64);
assert.strictEqual(Lang.removeReplacement("BTW").length, 63);
assert.strictEqual(Lang.getSettings().replacements.some((row) => row.from.toLowerCase() === "btw"), false);

store.delete("aac_harper_replacements");
const word = Lang.addDictionaryWord("  Hello ");
assert.strictEqual(word.ok, true);
assert.deepStrictEqual(word.items, ["hello"]);
const wordDup = Lang.addDictionaryWord("HELLO");
assert.strictEqual(wordDup.ok, false);
assert.strictEqual(wordDup.error, "That word is already ignored");
const phrase = Lang.addDictionaryWord("two words");
assert.strictEqual(phrase.ok, false);
assert.strictEqual(phrase.error, "Type one word");
for (let i = 0; i < 1999; i++) {
  const res = Lang.addDictionaryWord("w" + i);
  assert.strictEqual(res.ok, true, "w" + i);
}
assert.strictEqual(Lang.getSettings().dictionary.length, 2000);
const dictFull = Lang.addDictionaryWord("extra");
assert.strictEqual(dictFull.ok, false);
assert.strictEqual(dictFull.error, "The ignore list is full");
assert.strictEqual(dictFull.items.length, 2000);
assert.deepStrictEqual(Lang.removeDictionaryWord("HELLO"), Lang.getSettings().dictionary);
assert.strictEqual(Lang.getSettings().dictionary.includes("hello"), false);
assert.strictEqual(Lang.getSettings().dictionary.length, 1999);

store.clear();
const jsHit = Compose.matchHarperAutoReplace("see btw", 7, " ", [{ from: "btw", to: "by the way" }]);
assert.deepStrictEqual(jsHit, { matched: true, start: 4, end: 7, text: "by the way " });
assert.strictEqual(Compose.canonicalHarperDialect("uk"), "American");
assert.strictEqual(Compose.canonicalHarperDialect("Australian"), "Australian");
assert.strictEqual(Compose.harperLintGroup("SpellCheck"), "Spelling");
assert.strictEqual(Compose.harperLintGroup("unknown-rule"), "Grammar");
assert.strictEqual(Compose.harperGroupEnabled("Style", {}), false);
assert.strictEqual(Compose.harperGroupEnabled("Punctuation", {}), true);

const glue = path.join(root, "gazer-core-wasm/target/nodejs/gazer_core_wasm.js");
if (!fs.existsSync(glue)) {
  throw new Error("gazer-core wasm was not built (" + glue + "). Run tools/build-core-wasm.sh");
}
Compose.attachCore(require(glue));
if (!Compose.coreReady()) throw new Error("WASM core did not load");

Lang.addReplacement("btw", "by the way");
Lang.addReplacement("bt", "but");
const hit = Lang.matchAutoReplace("see btw", 7, " ");
assert.deepStrictEqual(hit, { matched: true, start: 4, end: 7, text: "by the way " });
const inside = Lang.matchAutoReplace("see btws", 8, " ");
assert.deepStrictEqual(inside, { matched: false, start: 0, end: 0, text: "" });
const dot = Lang.matchAutoReplace("btw", 3, ".");
assert.strictEqual(dot.matched, true);
assert.strictEqual(dot.text, "by the way.");
const pasted = Lang.matchAutoReplace("btw", 3, "ab");
assert.strictEqual(pasted.matched, false);

const appSrc = fs.readFileSync(path.join(root, "gazer-web/js/app.js"), "utf8");
const insertAt = appSrc.indexOf("function composeInsert");
assert.ok(insertAt >= 0);
const insertFn = appSrc.slice(insertAt, appSrc.indexOf("function composeBackspace", insertAt));
const matchAt = insertFn.indexOf("AacLanguage.matchAutoReplace");
const planAt = insertFn.indexOf("AacCompose.planPhraseInsert");
assert.ok(matchAt >= 0 && planAt > matchAt, "abbreviation expansion runs before phrase auto-type");
assert.ok(insertFn.includes("phrasePunctUndo = false"));

const html = fs.readFileSync(path.join(root, "gazer-web/index.html"), "utf8");
assert.ok(html.includes("Language checks (Harper)"));
assert.ok(html.includes("js/language-settings.js"));
assert.ok(html.indexOf("js/language-settings.js") < html.indexOf("js/app.js"));
const sw = fs.readFileSync(path.join(root, "gazer-web/sw.js"), "utf8");
assert.ok(sw.includes('const CACHE_NAME = "gazer-web-v12"'));
assert.ok(sw.includes("./js/language-settings.js"));

console.log("ok  language settings");
