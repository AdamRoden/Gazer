"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.join(__dirname, "..", "js");

function load(wasm) {
  const sandbox = {
    console,
    localStorage: { getItem() { return null; }, setItem() {} },
    VoicePredictData: {
      WORD_CLASS: {},
      CONVERSATION_SEED: "",
      SEED_PHRASES: [],
      LS_PERSONAL_KEY: "voice_predict_personal_v1",
      LS_PERSONAL_TEXT_KEY: "voice_predict_personal_text_v1"
    },
    VoicePredictType: {
      orthographyFor() { return {}; },
      formatSuggestion(word) { return word; }
    },
    wasm_bindgen: wasm || null
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(root, "predict.js"), "utf8"), sandbox);
  return sandbox.VoicePredict;
}

const wasm = load({
  predictWords() { return []; },
  openPrefix(text) { return "wasm:" + text; },
  mergeSpelling(_words, _spelling, limit) { return ["from-wasm", String(limit)]; }
});
function hostList(values) {
  return Array.from(values || []).map((word) => String(word));
}

assert.strictEqual(String(wasm.openPrefix("hello", 5)), "wasm:hello");
assert.deepStrictEqual(hostList(wasm.mergeSpelling(["to"], ["the"], 9)), ["from-wasm", "9"]);

const local = load({
  predictWords() { return []; }
});
assert.strictEqual(String(local.openPrefix("I wa", 4)), "wa");
assert.deepStrictEqual(hostList(local.mergeSpelling(["to", "water"], ["the", "to"], 8)), ["to", "water", "the"]);
assert.deepStrictEqual(
  hostList(local.mergeSpelling(["a", "b", "c", "d", "e"], ["zzz"], 8)),
  ["a", "b", "c", "d", "e"]
);
assert.deepStrictEqual(
  hostList(local.mergeFills(["to", "water"], ["keyboard", "to"], ["teh", "the", "too"], 8)),
  ["to", "water", "keyboard", "teh", "the"]
);
assert.deepStrictEqual(
  hostList(local.mergeFills(["a", "b", "c", "d", "e"], ["keyboard"], ["zzz"], 8)),
  ["a", "b", "c", "d", "e", "keyboard"]
);

console.log("ok  spelling uses wasm when it is loaded");
console.log("all ok");
