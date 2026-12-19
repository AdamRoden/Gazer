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

test("eleven v4 stays eleven v4 and is not rewritten to turbo", () => {
  const saved = bindWith({
    aac_voice_model: "eleven_v4",
    elevenlabs_model: "eleven_v4"
  });
  assert.strictEqual(saved.model, "eleven_v4");
  assert.strictEqual(saved.legacy, "eleven_v4");
});

function element(tag) {
  const node = {
    tag,
    id: "",
    className: "",
    hidden: false,
    value: "",
    textContent: "",
    innerHTML: "",
    children: [],
    dataset: {},
    style: {},
    parentElement: null,
    parentNode: null,
    nextSibling: null,
    attributes: {},
    listeners: {},
    classList: null,
    appendChild(child) {
      if (child.parentElement && child.parentElement.children) {
        const at = child.parentElement.children.indexOf(child);
        if (at >= 0) child.parentElement.children.splice(at, 1);
      }
      child.parentElement = node;
      child.parentNode = node;
      node.children.push(child);
      const prev = node.children[node.children.length - 2];
      if (prev) prev.nextSibling = child;
      child.nextSibling = null;
      return child;
    },
    insertBefore(child, ref) {
      if (child.parentElement && child.parentElement.children) {
        const at = child.parentElement.children.indexOf(child);
        if (at >= 0) child.parentElement.children.splice(at, 1);
      }
      child.parentElement = node;
      child.parentNode = node;
      const at = node.children.indexOf(ref);
      if (at < 0) node.children.push(child);
      else node.children.splice(at, 0, child);
      return child;
    },
    setAttribute(name, value) { node.attributes[name] = String(value); },
    getAttribute(name) { return node.attributes[name]; },
    addEventListener(type, fn) {
      node.listeners[type] = node.listeners[type] || [];
      node.listeners[type].push(fn);
    },
    querySelector() {
      return { addEventListener() {}, querySelector() { return null; }, disabled: false };
    },
    focus() {}
  };
  node.classList = {
    contains(name) { return node.className.split(/\s+/).includes(name); },
    add(name) {
      if (!node.classList.contains(name)) node.className = (node.className + " " + name).trim();
    },
    remove(name) {
      node.className = node.className.split(/\s+/).filter((part) => part && part !== name).join(" ");
    },
    toggle(name, on) {
      const has = node.classList.contains(name);
      const next = on == null ? !has : !!on;
      if (next) node.classList.add(name);
      else node.classList.remove(name);
    }
  };
  return node;
}

function clickRow(row) {
  const event = { target: { closest() { return null; } } };
  (row.listeners.click || []).forEach((fn) => fn(event));
}

const pending = [];

function testAsync(name, fn) {
  const job = (async () => {
    try {
      await fn();
      console.log("ok  " + name);
    } catch (err) {
      failed += 1;
      console.error("FAIL " + name);
      console.error(err && err.stack || err);
    }
  })();
  pending.push(job);
  return job;
}

testAsync("picking a voice writes the choice and leaves the standing voice", async () => {
  const { storage, sandbox } = loadApp();
  storage.set("aac_browser_voice_index", "0");
  const voices = [
    { name: "Aria", lang: "en-US" },
    { name: "Guy", lang: "en-US" }
  ];
  sandbox.speechSynthesis.getVoices = () => voices;
  const home = element("div");
  const body = element("body");
  const panel = element("div");
  panel.id = "voices-panel";
  const browserList = element("div");
  browserList.id = "voice-list-browser";
  const elevenList = element("div");
  elevenList.id = "voice-list-eleven";
  home.appendChild(panel);
  const byId = {
    "voices-panel": panel,
    "voice-list-browser": browserList,
    "voice-list-eleven": elevenList
  };
  sandbox.document.body = body;
  sandbox.document.getElementById = (id) => byId[id] || null;
  sandbox.document.createElement = (tag) => element(tag);
  sandbox.document.addEventListener = () => {};
  let showedMain = false;
  const modelSelect = {
    value: "browser_tts",
    disabled: false,
    addEventListener() {}
  };
  const api = sandbox.AacVoicesController.create({
    $(id) { return byId[id] || null; },
    lsGet(key, fallback = null) {
      return storage.has(key) ? storage.get(key) : fallback;
    },
    lsSet(key, value) {
      storage.set(key, String(value));
    },
    escapeHtml(value) { return String(value ?? ""); },
    modelSelect,
    SpeechEngines: sandbox.AacSpeechEngines,
    Eleven: { normalizeStandingTag(raw) { return String(raw || "").trim(); } },
    ElevenKey: {
      hasApiKey() { return false; },
      paintApiKeyButton() {},
      openApiKeyModal() { throw new Error("key modal opened during pick"); }
    },
    VoicesFilters: sandbox.AacVoicesFilters,
    VoicesPanel: sandbox.AacVoicesPanel,
    getSpeechSpeed() { return 1; },
    getSpeechPitch() { return 1; },
    getVolumeGain() { return 1; },
    playElevenPreview() { return Promise.resolve(); },
    showMain() { showedMain = true; }
  });
  api.bind();
  assert.strictEqual(api.voiceLabel("1"), "Guy");
  let chosen = null;
  let calls = 0;
  assert.strictEqual(api.pickVoice("1", (id) => {
    chosen = id;
    calls += 1;
  }), true);
  assert.strictEqual(modelSelect.disabled, true);
  assert.strictEqual(showedMain, false);
  assert.strictEqual(panel.parentElement, body);
  assert.ok(panel.classList.contains("open"));
  for (let i = 0; i < 20 && browserList.children.length < 2; i += 1) {
    await new Promise((resolve) => setTimeout(resolve, 0));
  }
  assert.strictEqual(browserList.children.length, 2);
  assert.ok(browserList.children[1].className.includes("selected"));
  assert.ok(!browserList.children[0].className.includes("selected"));
  clickRow(browserList.children[1]);
  assert.strictEqual(chosen, "1");
  assert.strictEqual(calls, 1);
  assert.strictEqual(storage.get("aac_browser_voice_index"), "0");
  assert.strictEqual(api.getBrowserVoiceIndex(), 0);
  assert.strictEqual(panel.parentElement, home);
  assert.ok(!panel.classList.contains("open"));
  assert.strictEqual(modelSelect.disabled, false);

  calls = 0;
  api.pickVoice("0", () => { calls += 1; });
  api.closeVoicesPanel({ focus: false });
  assert.strictEqual(calls, 0);
  assert.strictEqual(panel.parentElement, home);
  assert.strictEqual(storage.get("aac_browser_voice_index"), "0");
});

testAsync("the button editor stores the voice the catalog returns", async () => {
  const sandbox = { console, document: { getElementById() { return null; }, addEventListener() {} } };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(__dirname, "..", "js", "button-action-edit.js"), "utf8"), sandbox);
  const input = { value: "" };
  const val = { textContent: "" };
  const edit = { listeners: {}, addEventListener(type, fn) { this.listeners[type] = fn; } };
  const api = sandbox.AacButtonActionEdit.install({
    $(id) {
      if (id === "button-voice-input") return input;
      if (id === "button-voice-val") return val;
      if (id === "button-voice-edit") return edit;
      return { addEventListener() {}, setAttribute() {}, classList: { toggle() {}, contains() { return false; } } };
    },
    trim(value) { return String(value || "").trim(); },
    modalAction: "assign",
    modalCommand: "",
    pickVoice(current, onPick) { onPick("1"); },
    voiceLabel(id) { return id === "1" ? "Guy" : ""; }
  });
  edit.listeners.click();
  assert.strictEqual(input.value, "1");
  assert.strictEqual(val.textContent, "Guy");
  api.load({ action: { type: "assign", voiceId: "1" } });
  assert.strictEqual(val.textContent, "Guy");
  const btn = {};
  api.apply(btn);
  assert.strictEqual(btn.action.voiceId, "1");
  assert.strictEqual(btn.action.type, "assign");
});

(async () => {
  await Promise.all(pending);
  if (failed) {
    console.error(failed + " failed");
    process.exit(1);
  }
  console.log("all ok");
})();
