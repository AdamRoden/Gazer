"use strict";

/**
 * Every sw.js PRECACHE entry must exist, and every local file index.html
 * references must be in that list. External URLs are not precached.
 */
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..");
const sw = fs.readFileSync(path.join(root, "sw.js"), "utf8");
const block = sw.match(/const PRECACHE = \[([\s\S]*?)\];/);
if (!block) {
  console.error("PRECACHE array not found in sw.js");
  process.exit(1);
}

const quoted = [...block[1].matchAll(/"([^"]*)"/g)].map((m) => m[1]);
if (!quoted.length) {
  console.error("PRECACHE is empty");
  process.exit(1);
}
const bad = quoted.filter((entry) => !entry.startsWith("./"));
if (bad.length) {
  bad.forEach((entry) => console.error("PRECACHE entry must start with ./: " + entry));
  process.exit(1);
}
const entries = quoted;

let failed = 0;
function fail(msg) {
  failed += 1;
  console.error(msg);
}

const precached = new Set();
entries.forEach((entry) => {
  const rel = entry.replace(/^\.\//, "");
  if (rel === "") {
    precached.add("index.html");
    return;
  }
  const abs = path.join(root, rel);
  if (!fs.existsSync(abs) || !fs.statSync(abs).isFile()) {
    fail("PRECACHE entry is not a file: " + entry);
  }
  precached.add(rel);
});

const html = fs.readFileSync(path.join(root, "index.html"), "utf8");
const refs = [...html.matchAll(/\b(?:src|href)\s*=\s*"([^"]+)"/g)].map((m) => m[1]);
refs.forEach((ref) => {
  if (/^[a-z][a-z0-9+.-]*:/i.test(ref) || ref.startsWith("//") || ref.startsWith("#") || ref.startsWith("data:")) {
    return;
  }
  const rel = ref.split("#")[0].split("?")[0].replace(/^\.\//, "");
  if (!rel) return;
  if (!precached.has(rel)) fail("index.html references " + ref + " but it is not precached");
  const abs = path.join(root, rel);
  if (!fs.existsSync(abs) || !fs.statSync(abs).isFile()) {
    fail("index.html references a missing file: " + ref);
  }
});

if (failed) {
  console.error(failed + " precache check(s) failed");
  process.exit(1);
}
console.log("precache ok (" + entries.length + " entries)");
