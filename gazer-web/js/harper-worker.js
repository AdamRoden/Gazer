/* Classic dedicated worker. The page starts it only while Harper is on and the message is non-empty. */
"use strict";

let boot = null;

function loadWasm() {
  if (boot) return boot;
  boot = new Promise((resolve, reject) => {
    try {
      importScripts("./harper/gazer_harper_wasm.js");
    } catch (err) {
      reject(err);
      return;
    }
    const bindgen = globalThis.wasm_bindgen;
    if (typeof bindgen !== "function") {
      reject(new Error("harper wasm did not load"));
      return;
    }
    Promise.resolve(bindgen("./harper/gazer_harper_wasm_bg.wasm")).then(() => resolve(bindgen), reject);
  });
  return boot;
}

self.onmessage = (event) => {
  const msg = event.data || {};
  if (msg.type !== "lint" && msg.type !== "spell") return;
  const id = msg.id;
  loadWasm().then((bindgen) => {
    if (msg.type === "spell") {
      const word = msg.word == null ? "" : String(msg.word);
      let words = [];
      try {
        const parsed = JSON.parse(bindgen.spell_word(word));
        if (Array.isArray(parsed)) words = parsed;
      } catch (_) {
        words = [];
      }
      self.postMessage({ type: "spell", id: id, words: words });
      return;
    }
    const phrase = msg.phrase == null ? "" : String(msg.phrase);
    const caret = msg.caret == null ? phrase.length : (Number(msg.caret) >>> 0);
    const raw = bindgen.lint_phrase(phrase, caret, JSON.stringify(msg.config || {}));
    let parsed;
    try {
      parsed = JSON.parse(raw);
    } catch (_) {
      self.postMessage({ type: "error", id: id, error: "bad lint JSON" });
      return;
    }
    if (parsed && parsed.error) {
      self.postMessage({ type: "error", id: id, error: String(parsed.error) });
      return;
    }
    const preview = parsed && parsed.preview ? parsed.preview : {
      available: false,
      phrase: "",
      pieces: [],
      applied_count: 0
    };
    self.postMessage({
      type: "result",
      id: id,
      result: {
        lints: parsed && Array.isArray(parsed.lints) ? parsed.lints : [],
        preview: preview
      }
    });
  }).catch((err) => {
    boot = null;
    self.postMessage({
      type: "error",
      id: id,
      error: err && err.message ? String(err.message) : String(err)
    });
  });
};
