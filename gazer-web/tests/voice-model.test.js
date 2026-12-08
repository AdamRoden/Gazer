"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

let failed = 0;

function test(name, fn) {
  try {
    fn();
    console.log("ok  " + name);
  } catch (err) {
    failed += 1;
    console.error("FAIL " + name);
    console.error(err && err.stack || err);
  }
}

function loadApp() {
  const storage = new Map();
  const sandbox = {
    console,
    localStorage: {
      getItem(key) {
        return storage.has(key) ? storage.get(key) : null;
      },
      setItem(key, value) {
        storage.set(key, String(value));
      },
      removeItem(key) {
        storage.delete(key);
      }
    },
    document: {
      getElementById() { return null; },
      querySelector() { return null; },
      querySelectorAll() { return []; },
      activeElement: null,
      addEventListener() {}
    },
    navigator: { language: "en" },
    speechSynthesis: {
      getVoices() { return []; },
      cancel() {}
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  const root = path.join(__dirname, "..", "js");
  vm.runInContext(fs.readFileSync(path.join(root, "speech-engines.js"), "utf8"), sandbox);
  vm.runInContext(fs.readFileSync(path.join(root, "voices.js"), "utf8"), sandbox);
  return { storage, sandbox };
}

function bindWith(stored) {
  const { storage, sandbox } = loadApp();
  Object.keys(stored).forEach((key) => {
    if (stored[key] != null) storage.set(key, String(stored[key]));
  });
  const api = sandbox.AacVoicesController;
  api.create({
    $() { return null; },
    lsGet(key, fallback = null) {
      return storage.has(key) ? storage.get(key) : fallback;
    },
    lsSet(key, value) {
      storage.set(key, String(value));
    },
    escapeHtml(value) { return String(value ?? ""); },
    modelSelect: null,
    SpeechEngines: sandbox.AacSpeechEngines,
    Eleven: { normalizeStandingTag(raw) { return String(raw || "").trim(); } },
    ElevenKey: {
      hasApiKey() { return false; },
      paintApiKeyButton() {}
    },
    VoicesFilters: sandbox.AacVoicesFilters,
    VoicesPanel: sandbox.AacVoicesPanel,
    getSpeechSpeed() { return 1; },
    getSpeechPitch() { return 1; },
    getVolumeGain() { return 1; },
    playElevenPreview() { return Promise.resolve(); }
  }).bind();
  return {
    model: storage.get("aac_voice_model"),
    legacy: storage.get("elevenlabs_model")
  };
}

test("piper on both model keys becomes browser TTS", () => {
  const saved = bindWith({
    aac_voice_model: "piper_tts",
    elevenlabs_model: "piper_tts"
  });
  assert.strictEqual(saved.model, "browser_tts");
  assert.strictEqual(saved.legacy, "browser_tts");
});

test("a stale legacy piper id is rewritten even when the primary key is already browser", () => {
  const saved = bindWith({
    aac_voice_model: "browser_tts",
    elevenlabs_model: "piper_tts"
  });
  assert.strictEqual(saved.model, "browser_tts");
  assert.strictEqual(saved.legacy, "browser_tts");
});

test("piper on only the legacy key becomes browser TTS", () => {
  const saved = bindWith({ elevenlabs_model: "piper_tts" });
  assert.strictEqual(saved.model, "browser_tts");
  assert.strictEqual(saved.legacy, "browser_tts");
});

test("an Eleven model stays Eleven and the legacy key matches it", () => {
  const saved = bindWith({
    aac_voice_model: "eleven_v4_turbo",
    elevenlabs_model: "piper_tts"
  });
  assert.strictEqual(saved.model, "eleven_v4_turbo");
  assert.strictEqual(saved.legacy, "eleven_v4_turbo");
});

if (failed) {
  console.error(failed + " failed");
  process.exit(1);
}
console.log("all ok");
