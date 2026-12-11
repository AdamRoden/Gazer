"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..", "..");
const glue = path.join(root, "gazer-core-wasm/target/nodejs/gazer_core_wasm.js");
if (!fs.existsSync(glue)) {
  console.error("gazer-core wasm was not built (" + glue + "). Run tools/build-core-wasm.sh");
  process.exit(1);
}
const core = require(glue);

const doc = JSON.parse(fs.readFileSync(path.join(root, "shared-tests/harper-rules.json"), "utf8"));
if (!Array.isArray(doc.cases)) {
  console.error("harper-rules.json has no cases");
  process.exit(1);
}

function str(value) {
  return value == null ? "" : String(value);
}

function generated(input) {
  const prefix = str(input.prefix);
  const count = input.count | 0;
  const words = [];
  for (let i = 0; i < count; i++) words.push(prefix + i);
  return words;
}

function generatedRules(input) {
  const prefix = str(input.prefix);
  const toPrefix = str(input.toPrefix);
  const count = input.count | 0;
  const rules = [];
  for (let i = 0; i < count; i++) {
    rules.push({ from: prefix + i, to: toPrefix + i });
  }
  return rules;
}

function summary(words) {
  return {
    len: words.length,
    first: words.length ? words[0] : "",
    last: words.length ? words[words.length - 1] : ""
  };
}

function replacementSummary(rules) {
  const first = rules.length ? rules[0] : { from: "", to: "" };
  const last = rules.length ? rules[rules.length - 1] : { from: "", to: "" };
  return {
    len: rules.length,
    firstFrom: first.from,
    firstTo: first.to,
    lastFrom: last.from,
    lastTo: last.to
  };
}

function runCase(entry) {
  const input = entry.input || {};
  switch (entry.op) {
    case "canonicalDialect":
      return core.canonicalHarperDialect(str(input.raw));
    case "isWordChar":
      return core.harperIsWordChar(str(input.ch));
    case "isCloser":
      return core.harperIsCloser(str(input.ch));
    case "isWordToken":
      return core.harperIsWordToken(str(input.text));
    case "normalizeDictionary": {
      const words = input.count != null ? generated(input) : input.words || [];
      const out = core.normalizeHarperDictionary(words);
      return input.count != null ? summary(out) : out;
    }
    case "normalizeReplacements": {
      const rules = input.count != null ? generatedRules(input) : input.rules || [];
      const out = core.normalizeHarperReplacements(rules);
      return input.count != null ? replacementSummary(out) : out;
    }
    case "dictionaryLines": {
      const words = input.count != null ? generated(input) : input.words || [];
      const out = core.harperDictionaryLines(words);
      return input.count != null ? summary(out) : out;
    }
    case "openToken":
      return core.harperOpenToken(str(input.phrase), input.caret);
    case "autoReplace":
      return core.matchHarperAutoReplace(str(input.phrase), input.caret, str(input.inserted), input.rules || []);
    case "lintGroup":
      return core.harperLintGroup(str(input.kind));
    case "groupEnabled":
      return core.harperGroupEnabled(str(input.group), input.filter || {});
    default:
      throw new Error("unknown op " + entry.op);
  }
}

const seen = new Set();
const failures = [];
if (doc.cases.length !== 145) {
  failures.push("expected 145 cases, got " + doc.cases.length);
}
for (const entry of doc.cases) {
  if (!entry.id || seen.has(entry.id)) {
    failures.push("duplicate or missing id " + entry.id);
    continue;
  }
  seen.add(entry.id);
  try {
    assert.deepStrictEqual(runCase(entry), entry.expect);
  } catch (err) {
    failures.push(entry.id + "\n" + (err && err.stack || err));
  }
}
if (failures.length) {
  console.error(failures.join("\n\n"));
  console.error(failures.length + " failed, " + seen.size + " cases");
  process.exit(1);
}
console.log("ok  " + seen.size + " harper rule cases");
