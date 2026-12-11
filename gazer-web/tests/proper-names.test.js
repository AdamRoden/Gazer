"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..", "..");

global.window = global;
global.document = {
  currentScript: null,
  head: { appendChild() {} },
  documentElement: {},
  body: {},
  createElement() {
    return { async: false };
  }
};

require("../js/compose.js");

const Compose = global.AacCompose;

function applyInsert(text, ch) {
  const edit = Compose.planPhraseInsert(text, text.length, ch, Compose.isProperName);
  assert.strictEqual(edit.apply, true, text + " + " + ch);
  return text.slice(0, edit.start) + edit.text + text.slice(edit.end);
}

assert.strictEqual(typeof Compose.isProperName, "function");
assert.strictEqual(Compose.isProperName("john"), false);

const glue = path.join(root, "gazer-core-wasm/target/nodejs/gazer_core_wasm.js");
if (!fs.existsSync(glue)) {
  throw new Error("gazer-core wasm was not built (" + glue + "). Run tools/build-core-wasm.sh");
}
Compose.attachCore(require(glue));
if (!Compose.coreReady()) throw new Error("WASM core did not load");

assert.strictEqual(Compose.isProperName("john"), true);
assert.strictEqual(Compose.isProperName("John"), true);
assert.strictEqual(Compose.isProperName("london"), true);
assert.strictEqual(Compose.isProperName("monday"), true);
assert.strictEqual(Compose.isProperName("january"), true);
assert.strictEqual(Compose.isProperName("the"), false);
assert.strictEqual(Compose.isProperName("hello"), false);
assert.strictEqual(Compose.isProperName(""), false);
assert.strictEqual(Compose.isProperName("123"), false);

assert.strictEqual(applyInsert("see john", " "), "see John ");
assert.strictEqual(applyInsert("visit london ", "."), "visit London. ");

const capped = "see John ";
const back = Compose.planPhraseBackspace(capped, capped.length, false, Compose.isProperName);
assert.strictEqual(back.apply, true);
assert.strictEqual(capped.slice(0, back.start) + back.text + capped.slice(back.end), "see john");

const appSrc = fs.readFileSync(path.join(root, "gazer-web/js/app.js"), "utf8");
const properAt = appSrc.indexOf("function isProperName(word)");
assert.ok(properAt >= 0, "app.js isProperName");
const properFn = appSrc.slice(properAt, appSrc.indexOf("function composeInsert", properAt));
assert.ok(properFn.includes("AacCompose.isProperName"), "compose path checks AacCompose first");
assert.ok(properFn.indexOf("AacCompose.isProperName") < properFn.indexOf("VoicePredict.isProperName"));

console.log("ok  proper-name compose");
