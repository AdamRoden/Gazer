"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..", "..");
const fixtureDir = path.join(root, "shared-tests");

function el(tag) {
  return {
    tag: tag || "div",
    style: {},
    dataset: {},
    value: "",
    checked: false,
    disabled: false,
    hidden: false,
    className: "",
    id: "",
    type: "",
    title: "",
    innerHTML: "",
    textContent: "",
    children: [],
    classList: { add() {}, remove() {}, contains: () => false },
    appendChild(child) { this.children.push(child); return child; },
    setAttribute() {},
    addEventListener() {},
    querySelector() { return null; },
    focus() {},
    click() {}
  };
}

global.window = global;
global.document = {
  activeElement: null,
  documentElement: { style: { setProperty() {} } },
  body: el("body"),
  getElementById: () => null,
  querySelector: () => null,
  createElement: (tag) => el(tag),
  addEventListener() {}
};
global.getComputedStyle = () => ({
  getPropertyValue: () => "",
  rowGap: "4px",
  gap: "4px",
  paddingTop: "0",
  paddingBottom: "0",
  borderTopWidth: "0",
  borderBottomWidth: "0",
  lineHeight: "20px"
});

require("../js/speech-engines.js");
require("../js/eleven.js");
require("../js/voice-tags.js");
require("../js/compose.js");
require("../js/button-action-edit.js");
require("../js/topics-edit.js");
require("../js/topics.js");
require("../js/board-io.js");

const Speech = global.AacSpeechEngines;
const Eleven = global.AacEleven;
const Tags = global.AacVoiceTags;
const Compose = global.AacCompose;
let wasmApi = null;
const TopicsApi = global.AacTopics;
const BoardIo = global.AacBoardIo;

const appSrc = fs.readFileSync(path.join(root, "gazer-web/js/app.js"), "utf8");
const htmlSrc = fs.readFileSync(path.join(root, "gazer-web/index.html"), "utf8");

function extractConst(src, name) {
  const token = "const " + name + " = ";
  const at = src.indexOf(token);
  if (at < 0) throw new Error("missing " + name);
  const i = at + token.length;
  const open = src[i];
  const close = open === "[" ? "]" : "}";
  let depth = 0;
  for (let j = i; j < src.length; j++) {
    const ch = src[j];
    if (ch === '"' || ch === "'") {
      j++;
      while (j < src.length && src[j] !== ch) {
        if (src[j] === "\\") j++;
        j++;
      }
      continue;
    }
    if (ch === open) depth++;
    else if (ch === close) {
      depth--;
      if (depth === 0) return eval("(" + src.slice(i, j + 1) + ")");
    }
  }
  throw new Error("unclosed " + name);
}

const COLOR_PALETTE = extractConst(appSrc, "COLOR_PALETTE");
const SYMBOL_MIGRATION_MAP = extractConst(appSrc, "SYMBOL_MIGRATION_MAP");
const trim = (v) => (v == null ? "" : String(v)).trim();
const clamp = (val, min, max) => Math.max(min, Math.min(max, val));
const mapSymbol = (raw, fallback = "") => {
  const s = trim(raw);
  return SYMBOL_MIGRATION_MAP[s] || s || fallback;
};

function rangeSnap(raw, min, max, step) {
  const n = typeof raw === "number" ? raw : parseFloat(String(raw));
  if (!Number.isFinite(n)) return null;
  let x = Math.min(max, Math.max(min, n));
  const steps = Math.round((x - min) / step);
  x = min + steps * step;
  const places = (String(step).split(".")[1] || "").length;
  const scale = 10 ** places;
  x = Math.round(x * scale) / scale;
  if (x > max) x = max;
  if (x < min) x = min;
  return x;
}

function freshState() {
  return {
    theme: "system",
    accentColor: "",
    fontSize: 28,
    model: "browser_tts",
    speed: 1,
    pitch: 1,
    volume: 1
  };
}

/** Mirrors applyImportedSettings plus the range inputs that function writes. */
function applySettings(raw, state) {
  const applied = {};
  if (!raw || typeof raw !== "object") return applied;
  if (raw.theme) {
    state.theme = String(raw.theme);
    applied.theme = state.theme;
  }
  if (Object.prototype.hasOwnProperty.call(raw, "accentColor")) {
    state.accentColor = raw.accentColor || "";
    applied.accentColor = state.accentColor;
  }
  if (Number.isFinite(Number(raw.fontSize))) {
    state.fontSize = clamp(parseInt(raw.fontSize, 10) || 28, 16, 48);
    applied.fontSize = state.fontSize;
  }
  if (raw.model) {
    state.model = Speech.normalizeModelId(raw.model);
    applied.model = state.model;
  }
  if (raw.speed != null && raw.speed !== "") {
    const n = typeof raw.speed === "number" ? raw.speed : parseFloat(String(raw.speed));
    if (Number.isFinite(n)) {
      state.speed = clamp(n, 0.25, 4);
      applied.speed = state.speed;
    }
  }
  if (raw.pitch != null && raw.pitch !== "") {
    const n = rangeSnap(raw.pitch, 0.5, 2, 0.1);
    if (n != null) {
      state.pitch = n;
      applied.pitch = n;
    }
  }
  if (raw.volume != null && raw.volume !== "") {
    const n = parseFloat(raw.volume);
    if (Number.isFinite(n)) {
      state.volume = clamp(Math.round(n), 1, 5);
      applied.volume = state.volume;
    }
  }
  return applied;
}

function projectButton(b) {
  return {
    id: b.id,
    label: b.label,
    symbol: b.symbol,
    color: b.color,
    sourceText: b.sourceText == null ? null : b.sourceText,
    utteranceText: b.utteranceText == null ? null : b.utteranceText,
    effectsBaked: !!b.effectsBaked,
    col: b.col,
    row: b.row,
    colSpan: b.colSpan,
    rowSpan: b.rowSpan
  };
}

function projectTopic(t) {
  return {
    id: t.id,
    name: t.name,
    icon: t.icon,
    color: t.color,
    gridCols: t.gridCols,
    gridRows: t.gridRows,
    buttons: (t.buttons || []).map(projectButton)
  };
}

function makeBoard(state) {
  let seq = 0;
  const topics = TopicsApi.create({
    $: () => el("button"),
    trim,
    clamp,
    generateId: () => "gen-" + (++seq),
    escapeHtml: (s) => String(s == null ? "" : s),
    lsGet: () => null,
    lsSet: () => true,
    COLOR_PALETTE,
    DEFAULT_GRID_ROWS: 2,
    getDefaultGridCols: () => 4,
    mapSymbol,
    soundCanvas: el("div"),
    openModal() {},
    closeModals() {},
    focusDisplayInput() {},
    announceLive() {},
    playSpeechSource() {},
    getText: () => "",
    getAssignSource: () => null,
    canAssignFromDisplay: () => false,
    isUtteranceSource: () => false,
    getUtteranceText: () => "",
    getButtonSourceText: (btn) => (btn && btn.sourceText) || "",
    isPortraitLayout: () => false,
    isFeatButtonInsert: () => false,
    syncChatUi() {},
    closePortraitSidebar() {},
    openTopic() {},
    onTopicDeleted() {},
    onTopicThreadsChanged() {},
    insertTextAtDisplayCaret() {},
    setColorField() {},
    getColorField: () => "",
    isLeftSidebarOpen: () => false,
    setSidebarOpen() {},
    initialTopicsRaw: [{
      id: "seed",
      name: "Seed",
      icon: "folder",
      color: "#000000",
      thread: "all",
      gridCols: 4,
      gridRows: 2,
      buttons: []
    }]
  });
  const io = BoardIo.create({
    topics,
    generateId: () => "gen-io-" + (++seq),
    lsSet: () => true,
    getSettings: () => ({
      theme: state.theme,
      accentColor: state.accentColor || "",
      fontSize: state.fontSize,
      model: state.model,
      speed: String(state.speed),
      pitch: String(state.pitch),
      volume: String(state.volume)
    }),
    applyImportedSettings: (settings) => applySettings(settings, state),
    onAfterImport() {},
    openModal() {},
    closeModals() {},
    announceLive() {},
    focusDisplayInput() {}
  });
  return { topics, io, state };
}

function liveSnap(board) {
  return {
    activeTopicId: board.topics.getActiveTopicId(),
    topics: board.topics.getTopicsList().map((t) => Object.assign(projectTopic(t), { thread: t.thread })),
    state: {
      theme: board.state.theme,
      accentColor: board.state.accentColor,
      fontSize: board.state.fontSize,
      model: board.state.model,
      speed: board.state.speed,
      pitch: board.state.pitch,
      volume: board.state.volume
    }
  };
}

function importReplace(doc) {
  const state = freshState();
  const board = makeBoard(state);
  try {
    board.io.importBoardFromObject(doc, "replace");
  } catch (err) {
    return { ok: false, error: err && err.message ? err.message : String(err), board: null };
  }
  const projected = applySettings(doc && doc.settings, freshState());
  return {
    ok: true,
    error: null,
    activeTopicId: board.topics.getActiveTopicId(),
    topics: board.topics.getTopicsList().map(projectTopic),
    settings: projected,
    board
  };
}

let textState = { text: "", caret: 0 };
const display = Compose.createDisplay({
  displayInput: { focus() {}, setSelectionRange() {}, style: {}, value: "" },
  getText: () => textState.text,
  setText: (val, pos) => {
    textState.text = val == null ? "" : String(val);
    textState.caret = pos == null ? textState.text.length : pos;
  },
  focusDisplayInput() {},
  announceLive() {},
  openModal() {},
  closeModals() {},
  isFeatMessageWords: () => false,
  getSavedSelection: () => ({ start: textState.caret, end: textState.caret }),
  setSavedSelection() {}
});

function loadText(text, caret) {
  textState.text = text == null ? "" : String(text);
  textState.caret = caret == null ? textState.text.length : caret;
}

function isProperName(input) {
  const names = Array.isArray(input.proper) ? input.proper : [];
  return (word) => names.indexOf(word) >= 0;
}

function applyEdit(text, edit, plain) {
  if (!edit.apply) return plain;
  return {
    text: text.slice(0, edit.start) + edit.text + text.slice(edit.end),
    caret: edit.caret
  };
}

function phraseInsert(input) {
  const text = String(input.text || "");
  const caret = input.caret;
  const ch = String(input.ch || "");
  const edit = Compose.planPhraseInsert(text, caret, ch, isProperName(input));
  return applyEdit(text, edit, {
    text: text.slice(0, caret) + ch + text.slice(caret),
    caret: caret + ch.length
  });
}

function phraseBackspace(input) {
  const text = String(input.text || "");
  const caret = input.caret;
  const edit = Compose.planPhraseBackspace(text, caret, !!input.punctUndo, isProperName(input));
  return applyEdit(text, edit, caret <= 0
    ? { text, caret: 0 }
    : { text: text.slice(0, caret - 1) + text.slice(caret), caret: caret - 1 });
}

async function speakPlan(input) {
  const phrase = input.phrase == null ? "" : String(input.phrase);
  const selected = input.model == null ? "" : String(input.model);
  const voiceId = input.voiceId || "";
  const prepared = Eleven.prepareSpeakRequest({
    phrase,
    model: selected,
    speed: input.speed,
    pitch: input.pitch
  });
  const engine = await Speech.resolveEngine({
    selectedModel: selected,
    offline: false,
    elevenVoiceId: voiceId,
    hasElevenApiKey: true
  });
  if (engine.id === "browser") {
    return {
      route: "browser",
      modelId: prepared.modelId,
      voiceId,
      speed: prepared.fx.speed,
      spokenText: prepared.text,
      requests: []
    };
  }
  const sends = Eleven.taggedSends(phrase, input.tag || "");
  return {
    route: "eleven",
    modelId: prepared.modelId,
    voiceId,
    speed: prepared.fx.speed,
    spokenText: null,
    requests: sends.map((send) => {
      const req = { text: send.text, modelId: prepared.modelId, voiceId };
      if (send.previousText) req.previousText = send.previousText;
      if (send.nextText) req.nextText = send.nextText;
      return req;
    })
  };
}

function prepareSpeak(input) {
  const prepared = Eleven.prepareSpeakRequest({
    phrase: input.phrase,
    model: input.model,
    speed: input.speed,
    pitch: input.pitch
  });
  return {
    modelId: prepared.modelId,
    text: prepared.text,
    speed: prepared.fx.speed,
    pitch: prepared.fx.pitch,
    body: prepared.body
      ? { text: prepared.body.text, modelId: prepared.body.model_id }
      : null
  };
}

function buttonRaw(input) {
  if (input && typeof input === "object" && !Array.isArray(input)
      && Object.keys(input).length === 1
      && Object.prototype.hasOwnProperty.call(input, "raw")) {
    return String(input.raw);
  }
  return JSON.stringify(input || {});
}

function runButtonOp(name, input) {
  if (!wasmApi || typeof wasmApi[name] !== "function") {
    throw new Error(name + " is missing from the wasm build");
  }
  return JSON.parse(wasmApi[name](buttonRaw(input)));
}

async function runCase(entry) {
  const input = entry.input || {};
  switch (entry.op) {
    case "tokenize":
      return {
        tokens: display.tokenizeDisplayWords(input.text).map((t) => ({
          text: t.text, start: t.start, end: t.end
        }))
      };
    case "padInsert":
      return { text: display.padInsertAgainstNeighbors(input.text, input.start, input.end, input.insert) };
    case "removeWord": {
      loadText(input.text, String(input.text || "").length);
      display.removeDisplayWordAt(input.index);
      return { text: textState.text, caret: textState.caret };
    }
    case "deleteWordBefore": {
      loadText(input.text, input.caret);
      display.deleteWholeWordBeforeCaret();
      return { text: textState.text, caret: textState.caret };
    }
    case "phraseInsert":
      return phraseInsert(input);
    case "phraseBackspace":
      return phraseBackspace(input);
    case "normalizeModel":
      return { modelId: Speech.normalizeModelId(input.model == null ? "" : String(input.model)) };
    case "speakPlan":
      return speakPlan(input);
    case "prepareSpeak":
      return prepareSpeak(input);
    case "defaultTagNames":
      return { names: Tags.DEFAULT_TAGS.slice() };
    case "defaultTagFavorites":
      return { favorites: Tags.defaultCatalog().favorites.slice() };
    case "normalizeTag":
      return { name: Tags.normalizeName(input.raw) };
    case "normalizeButton":
      return runButtonOp("normalizeButtonJson", input);
    case "planButton":
      return runButtonOp("planButtonJson", input);
    case "importReplace": {
      const result = importReplace(input);
      const view = result.ok
        ? {
          ok: true,
          activeTopicId: result.activeTopicId,
          topics: result.topics,
          settings: result.settings
        }
        : { ok: false, error: result.error };
      if (entry.roundTrip && result.ok && result.board) {
        const before = liveSnap(result.board);
        const exported = result.board.io.buildBoardExport();
        const again = importReplace(exported);
        if (!again.ok || !again.board) {
          throw new Error("round trip import failed: " + (again.error || ""));
        }
        assert.deepStrictEqual(canon(liveSnap(again.board)), canon(before));
      }
      return view;
    }
    default:
      throw new Error("unknown op " + entry.op);
  }
}

function canon(v) {
  if (Array.isArray(v)) return v.map(canon);
  if (v && typeof v === "object") {
    const out = {};
    for (const key of Object.keys(v).sort()) out[key] = canon(v[key]);
    return out;
  }
  if (typeof v === "number" && Number.isFinite(v)) return Math.round(v * 1e9) / 1e9;
  return v;
}

function resolveExpect(expect) {
  if (expect && typeof expect === "object"
      && (Object.prototype.hasOwnProperty.call(expect, "web")
        || Object.prototype.hasOwnProperty.call(expect, "desktop"))) {
    if (!Object.prototype.hasOwnProperty.call(expect, "web")
      || !Object.prototype.hasOwnProperty.call(expect, "desktop")) {
      throw new Error("split expect needs both web and desktop");
    }
    return expect.web;
  }
  return expect;
}

function loadCases(file) {
  const doc = JSON.parse(fs.readFileSync(path.join(fixtureDir, file), "utf8"));
  if (!Array.isArray(doc.cases)) throw new Error(file + " has no cases");
  return doc.cases;
}

function assertLongPhraseRemoval() {
  const words = [];
  for (let i = 0; i < 14; i++) words.push("w" + i);
  const phrase = words.join(" ");
  const expected = words.slice(0, 13).join(" ");
  function check(label) {
    loadText(phrase, 3);
    display.removeDisplayWordAt(13);
    assert.strictEqual(textState.text, expected, label + " last word");
    assert.strictEqual(textState.caret, expected.length, label + " caret");
    loadText(phrase, 4);
    display.removeDisplayWordAt(99);
    assert.strictEqual(textState.text, phrase, label + " out of range text");
    assert.strictEqual(textState.caret, 4, label + " out of range caret");
    loadText(phrase, 2);
    display.removeDisplayWordAt(-1);
    assert.strictEqual(textState.text, phrase, label + " negative text");
    assert.strictEqual(textState.caret, 2, label + " negative caret");
  }
  if (!Compose.coreReady()) throw new Error("long phrase removal needs the wasm core");
  check("wasm");
  Compose.setCoreEnabled(false);
  if (Compose.coreReady()) throw new Error("js fallback did not stick");
  check("js");
  Compose.setCoreEnabled(true);
}

function loadWasmCore() {
  const glue = path.join(root, "gazer-core-wasm/target/nodejs/gazer_core_wasm.js");
  if (!fs.existsSync(glue)) {
    throw new Error("gazer-core wasm was not built (" + glue + "). Run tools/build-core-wasm.sh");
  }
  wasmApi = require(glue);
  Compose.attachCore(wasmApi);
  if (!Compose.coreReady()) throw new Error("WASM core did not load");
}

function lockSources() {
  const start = appSrc.indexOf("    function applyImportedSettings(settings) {");
  const next = appSrc.indexOf("\n    BoardIo = BoardIoApi.create", start);
  if (start < 0 || next < 0) throw new Error("applyImportedSettings moved");
  const fn = appSrc.slice(start, next);
  assert.ok(fn.includes("settings.piperVoice is a stale field from older exports. Ignore it."));
  assert.ok(fn.includes("if (settings.model) Voices.setModel(settings.model);"));
  assert.ok(!fn.includes("setModel(settings.piperVoice)"));
  assert.ok(fn.includes("fireSlider(speedSlider, settings.speed);"));
  assert.ok(fn.includes("fireSlider(pitchSlider, settings.pitch);"));
  assert.ok(!fn.includes("currentSpeechSpeed"));
  assert.ok(fn.includes("clamp(Math.round(n), 1, VOLUME_STOP_COUNT)"));
  assert.ok(fn.includes("Features.importFrom(settings);"));
  assert.ok(appSrc.includes('let currentFontSize = parseInt(lsGet("aac_font_size", "28"), 10) || 28;'));
  assert.ok(appSrc.includes('let currentTheme = lsGet("aac_theme", "system") || "system";'));
  assert.ok(appSrc.includes('let customAccentColor = lsGet("aac_accent_color", "") || "";'));
  assert.ok(appSrc.includes("const DEFAULT_GRID_ROWS = 2;"));
  assert.ok(appSrc.includes("const DEFAULT_GRID_COLS_LANDSCAPE = 4;"));
  assert.ok(htmlSrc.includes('id="speed-slider" min="0.3" max="4.0" step="0.1"'));
  assert.ok(htmlSrc.includes('id="pitch-slider" min="0.5" max="2.0" step="0.1"'));
  assert.ok(htmlSrc.includes('id="volume-slider" min="1" max="5" step="1"'));
}

(async () => {
  const failures = [];
  try {
    lockSources();
  } catch (err) {
    failures.push("source lock: " + (err && err.stack || err));
  }
  try {
    loadWasmCore();
    assertLongPhraseRemoval();
  } catch (err) {
    failures.push("wasm load: " + (err && err.stack || err));
  }
  const files = ["text-rules.json", "eleven-request.json", "workspace-aac.json", "button-actions.json"];
  let count = 0;
  for (const file of files) {
    let cases = [];
    try {
      cases = loadCases(file);
    } catch (err) {
      failures.push(file + ": " + err.message);
      continue;
    }
    const seen = new Set();
    for (const entry of cases) {
      if (!entry.id || seen.has(entry.id)) {
        failures.push(file + " duplicate or missing id " + entry.id);
      } else {
        seen.add(entry.id);
      }
    }
    if (file === "text-rules.json" && cases.length !== 40) {
      failures.push("text-rules.json expected 40 cases, got " + cases.length);
    }
    if (file === "button-actions.json" && cases.length !== 54) {
      failures.push("button-actions.json expected 54 cases, got " + cases.length);
    }
    // Text rules run through gazer-core wasm, then again with the JS fallback forced.
    const passes = file === "text-rules.json" ? ["wasm", "js"] : [""];
    for (const pass of passes) {
      if (pass === "wasm") {
        Compose.setCoreEnabled(true);
        if (!Compose.coreReady()) {
          failures.push("text-rules wasm pass: core did not load");
          continue;
        }
      } else if (pass === "js") {
        Compose.setCoreEnabled(false);
        if (Compose.coreReady()) {
          failures.push("text-rules js pass: fallback did not stick");
          continue;
        }
      }
      for (const entry of cases) {
        if (!entry.id || !seen.has(entry.id)) continue;
        count++;
        try {
          const actual = await runCase(entry);
          assert.deepStrictEqual(canon(actual), canon(resolveExpect(entry.expect)));
        } catch (err) {
          failures.push((pass ? pass + " " : "") + entry.id + "\n" + (err && err.stack || err));
        }
      }
    }
  }
  Compose.setCoreEnabled(true);
  if (failures.length) {
    console.error(failures.join("\n\n"));
    console.error(failures.length + " failed, " + count + " cases");
    process.exit(1);
  }
  console.log("ok  " + count + " shared golden cases");
})().catch((err) => {
  console.error(err && err.stack || err);
  process.exit(1);
});
