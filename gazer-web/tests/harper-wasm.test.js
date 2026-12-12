"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const glue = path.join(
  __dirname,
  "..",
  "..",
  "gazer-harper-wasm/target/nodejs/gazer_harper_wasm.js"
);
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

function covers(result, phrase, word) {
  return result.lints.some((row) => slice(phrase, row.start_utf16, row.end_utf16) === word);
}

function groups(result) {
  return new Set(result.lints.map((row) => row.group));
}

assert.strictEqual(harper.harper_wasm_ready(), true);

const colour = "Do you like the colour?";
const americanColour = lint(colour, colour.length, { dialect: "American" });
const britishColour = lint(colour, colour.length, { dialect: "british" });
assert.ok(covers(americanColour, colour, "colour"), JSON.stringify(americanColour.lints));
assert.ok(!covers(britishColour, colour, "colour"), JSON.stringify(britishColour.lints));

const color = "Do you like the color?";
assert.ok(!covers(lint(color, color.length, { dialect: "Klingon" }), color, "color"));
assert.ok(covers(lint(color, color.length, { dialect: "British" }), color, "color"));

const allOn = {
  spelling: true,
  grammar: true,
  capitalization: true,
  punctuation: true,
  style: true
};

function assertToggle(phrase, group, key) {
  const on = Object.assign({}, allOn, { [key]: true });
  const off = Object.assign({}, allOn, { [key]: false });
  assert.ok(groups(lint(phrase, phrase.length, on)).has(group), phrase + " " + group + " on");
  assert.ok(!groups(lint(phrase, phrase.length, off)).has(group), phrase + " " + group + " off");
}

assertToggle("teh.", "Spelling", "spelling");
assertToggle("Did they forked the repo?", "Grammar", "grammar");
assertToggle("First of all, i am not happy with this.", "Capitalization", "capitalization");
assertToggle("cats,dogs run today.", "Punctuation", "punctuation");
assertToggle("This is is a test.", "Style", "style");

const stylePhrase = "This is is a test.";
assert.ok(!groups(lint(stylePhrase, stylePhrase.length, {})).has("Style"));
assert.ok(groups(lint("teh.", 4, {})).has("Spelling"));

const ignoredPhrase = "zzqxj.";
assert.ok(covers(lint(ignoredPhrase, ignoredPhrase.length, {}), ignoredPhrase, "zzqxj"));
assert.ok(
  !covers(
    lint(ignoredPhrase, ignoredPhrase.length, { ignored_words: ["ZZQXJ!"] }),
    ignoredPhrase,
    "zzqxj"
  )
);

const open = "zzqxj";
assert.strictEqual(lint(open, open.length, {}).lints.length, 0);
assert.strictEqual(lint(open, 2, {}).lints.length, 0);
assert.ok(groups(lint(open, 0, {})).has("Spelling"));
assert.ok(covers(lint("zzqxj.", "zzqxj.".length, {}), "zzqxj.", "zzqxj"));

const emoji = "😀 colour.";
const emojiLint = lint(emoji, emoji.length, {}).lints.find(
  (row) => slice(emoji, row.start_utf16, row.end_utf16) === "colour"
);
assert.ok(emojiLint, "colour lint");
assert.strictEqual(emojiLint.start_utf16, 3);
assert.strictEqual(emojiLint.end_utf16, 9);
const suggestion = emojiLint.suggestions[0];
assert.strictEqual(suggestion.replacement, "color");
assert.strictEqual(suggestion.label, "color");
assert.strictEqual(suggestion.start_utf16, emojiLint.start_utf16);
assert.strictEqual(suggestion.end_utf16, emojiLint.end_utf16);

const sentence = "I like the colour and my favourite hat.";
const preview = lint(sentence, sentence.length, {}).preview;
assert.strictEqual(preview.available, true);
assert.strictEqual(preview.phrase, "I like the color and my favorite hat.");
assert.ok(preview.applied_count >= 2);
const marked = preview.pieces.filter((piece) => piece.marked).map((piece) => piece.text);
const active = preview.pieces.filter((piece) => piece.active).map((piece) => piece.text);
assert.deepStrictEqual(marked, ["color", "favorite"]);
assert.deepStrictEqual(active, ["favorite"]);
assert.strictEqual(preview.pieces.map((piece) => piece.text).join(""), preview.phrase);

const bad = JSON.parse(harper.lint_phrase("teh.", 4, "nope"));
assert.ok(bad.error);
assert.deepStrictEqual(bad.lints, []);
assert.strictEqual(bad.preview.available, false);

console.log("harper wasm ok");
