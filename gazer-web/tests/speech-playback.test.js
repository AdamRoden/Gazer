"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.join(__dirname, "..");
const appSrc = fs.readFileSync(path.join(root, "js", "app.js"), "utf8");
const htmlSrc = fs.readFileSync(path.join(root, "index.html"), "utf8");

let failed = 0;

function test(name, fn) {
  try {
    const result = fn();
    if (result && typeof result.then === "function") {
      return result.then(
        () => console.log("ok  " + name),
        (err) => {
          failed += 1;
          console.error("FAIL " + name);
          console.error(err && err.stack || err);
        }
      );
    }
    console.log("ok  " + name);
  } catch (err) {
    failed += 1;
    console.error("FAIL " + name);
    console.error(err && err.stack || err);
  }
  return Promise.resolve();
}

function browserSnap(value, min, step) {
  const n = Math.round((value - min) / step);
  return min + n * step;
}

function loadSnapTenth() {
  const clampLine = appSrc.match(/const clamp = \(val, min, max\) => [^\n]+/);
  const start = appSrc.indexOf("function snapTenth(");
  const end = appSrc.indexOf("function getSpeechSpeed(");
  if (!clampLine || start < 0 || end < 0) throw new Error("snapTenth moved");
  const sandbox = {};
  vm.runInContext(
    clampLine[0] + "\n" + appSrc.slice(start, end) + "\nthis.snapTenth = snapTenth;",
    vm.createContext(sandbox)
  );
  return sandbox.snapTenth;
}

function makeEl(id, value) {
  const listeners = {};
  return {
    id,
    value: value == null ? "" : String(value),
    textContent: "",
    innerHTML: "",
    className: "",
    hidden: false,
    disabled: false,
    title: "",
    style: {},
    classList: {
      toggle() {},
      add() {},
      remove() {},
      contains() { return false; }
    },
    addEventListener(type, fn) {
      (listeners[type] = listeners[type] || []).push(fn);
    },
    dispatchEvent(ev) {
      (listeners[ev.type] || []).forEach((fn) => fn(ev));
      return true;
    },
    focus() {},
    setSelectionRange() {},
    removeAttribute() {},
    setAttribute() {},
    remove() {},
    appendChild() {},
    click() {}
  };
}

function bootApp(stored) {
  const storage = new Map(Object.entries(stored || {}));
  const elements = new Map();
  const listeners = {};
  const el = (id, value) => {
    if (!elements.has(id)) elements.set(id, makeEl(id, value));
    return elements.get(id);
  };
  el("display-input", "");
  el("speed-slider", "1.6");
  el("pitch-slider", "0.7");
  el("val-speed", "1.60");
  el("val-pitch", "0.70");
  el("volume-slider", "1");
  el("val-volume", "100%");

  function api() {
    const cache = new Map();
    const handler = {
      get(_target, prop) {
        if (prop === "then") return undefined;
        if (!cache.has(prop)) cache.set(prop, new Proxy(function () {}, handler));
        return cache.get(prop);
      },
      apply() {
        return new Proxy(function () {}, handler);
      }
    };
    return new Proxy(function () {}, handler);
  }

  const sandbox = {
    console,
    Map,
    Set,
    Math,
    Number,
    String,
    parseInt,
    parseFloat,
    isFinite,
    localStorage: {
      getItem(key) { return storage.has(key) ? storage.get(key) : null; },
      setItem(key, value) { storage.set(key, String(value)); },
      removeItem(key) { storage.delete(key); }
    },
    document: {
      documentElement: { style: { setProperty() {} } },
      body: { classList: { contains() { return false; }, add() {}, remove() {}, toggle() {} } },
      activeElement: null,
      addEventListener() {},
      getElementById(id) { return el(id); },
      querySelector() { return null; },
      querySelectorAll() { return []; }
    },
    navigator: { onLine: true, language: "en" },
    location: { protocol: "file:" },
    speechSynthesis: { getVoices() { return []; }, cancel() {} },
    requestAnimationFrame(fn) { fn(); },
    setTimeout,
    clearTimeout,
    addEventListener(type, fn) {
      (listeners[type] = listeners[type] || []).push(fn);
    },
    matchMedia() {
      return { matches: false, addEventListener() {}, removeEventListener() {} };
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  [
    "AacSpeechEngines", "AacEleven", "AacElevenHandoff", "AacElevenKey",
    "AacVoiceStyles", "AacVoiceTags", "AacVoicesFilters", "AacVoicesPanel",
    "AacVoicesController", "AacSpeechPlayback", "AacOutputDevice", "AacTopicsEdit",
    "AacTopics", "AacWorkspace", "AacCompose", "AacHistoryUi", "AacIconStudio",
    "AacColorPicker", "AacBoardIo", "AacSpeechItems", "AacShellUi", "AacFeatures",
    "AacKeyboard", "AacAudioFx"
  ].forEach((name) => { sandbox[name] = api(); });

  vm.createContext(sandbox);
  vm.runInContext(appSrc, sandbox, { filename: "app.js" });
  (listeners.DOMContentLoaded || []).forEach((fn) => fn());
  return { storage, elements, el };
}

function fakeAudioContext() {
  const log = [];
  let gainDest = null;
  const ctx = {
    state: "running",
    async resume() { log.push("resume"); this.state = "running"; },
    createBuffer(channels, length, sampleRate) {
      const data = Array.from({ length: channels }, () => new Float32Array(length));
      return {
        length,
        numberOfChannels: channels,
        sampleRate,
        getChannelData(index) { return data[index]; },
        copyToChannel(src, index) {
          data[index].set(src.subarray(0, data[index].length));
        }
      };
    },
    createBufferSource() {
      const source = {
        buffer: null,
        playbackRate: { value: 99 },
        connect() { log.push("source-connect"); },
        disconnect() {},
        start(when) {
          log.push("start");
          source.started = when;
        },
        onended: null
      };
      log.push("source");
      return source;
    },
    createGain() {
      return {
        gain: { value: 0 },
        connect(node) { gainDest = node; log.push("gain-connect"); },
        disconnect() {}
      };
    }
  };
  return {
    ctx,
    log,
    gainDest() { return gainDest; }
  };
}

function makeSpeech(hooks) {
  require(path.join(root, "js", "speech-engines.js"));
  require(path.join(root, "js", "speech-playback.js"));
  const Engines = global.AacSpeechEngines;
  const history = [];
  const order = [];
  const outputNode = { id: "speakers" };
  const ctx = {
    state: "running",
    async resume() {},
    async decodeAudioData() {
      order.push("decode");
      return { id: "decoded" };
    }
  };
  const processed = { id: "processed" };
  let finishEncode = null;
  const blob = new Blob([new Uint8Array(16)], { type: "audio/wav" });
  const api = global.AacSpeechPlayback.create({
    AudioFx: {
      normalizeFx(fx) {
        const src = fx || {};
        return {
          speed: Number(src.speed) || 1,
          pitch: Number(src.pitch) || 1
        };
      },
      isIdentityFx(fx) {
        return Math.abs(fx.speed - 1) < 1e-6 && Math.abs(fx.pitch - 1) < 1e-6;
      },
      applyFxToBuffer(_ctx, _buf, _fx) {
        order.push("fx");
        return processed;
      },
      async playBuffer(opts) {
        order.push("play");
        hooks.onPlay(opts, processed, outputNode);
        if (typeof opts.onStarted === "function") opts.onStarted();
        return true;
      },
      audioBufferToMp3DataUrl(buf) {
        order.push("encode");
        assert.strictEqual(buf, processed);
        return new Promise((resolve) => {
          finishEncode = () => resolve("data:audio/mpeg;base64,QQ");
        });
      },
      async playUrl() {
        order.push("playUrl");
        return false;
      },
      bakeEffects() {
        order.push("bake");
        throw new Error("bake should not run before playback");
      }
    },
    Eleven: {
      taggedSends(phrase) { return [phrase]; },
      phraseHasInlineTags() { return false; },
      hasNonTagSpeechContent(text) { return String(text || "").trim().length > 0; },
      stripInlineTags(text) { return String(text || ""); },
      async playStream(opts) {
        order.push("stream");
        if (typeof hooks.onStream === "function") hooks.onStream(opts);
      }
    },
    SpeechEngines: {
      normalizeModelId: Engines.normalizeModelId,
      resolveEngine: Engines.resolveEngine,
      async produce(_engine, payload) {
        order.push("download");
        if (typeof hooks.onProduce === "function") hooks.onProduce(payload);
        return {
          blob,
          modelId: payload.model || "eleven_v4_turbo",
          voiceId: payload.voiceId,
          fx: { speed: payload.speed, pitch: payload.pitch }
        };
      }
    },
    Output: {
      context() { return ctx; },
      async prepare() { return { ok: true, ctx, node: outputNode }; },
      async applyElement() { return true; },
      watch() {}
    },
    modelSelect: hooks.modelSelect || { value: "eleven_v4_turbo" },
    volumeGainMax: 5,
    getVolumeGain: () => 2,
    getSpeechSpeed: hooks.getSpeechSpeed,
    getSpeechPitch: hooks.getSpeechPitch,
    getSpeechFx() {
      return { speed: hooks.getSpeechSpeed(), pitch: hooks.getSpeechPitch() };
    },
    modelId: Engines.normalizeModelId,
    lsGet(key) { return key === "elevenlabs_key" ? "sk_test" : null; },
    trim(value) { return String(value == null ? "" : value).trim(); },
    withTimeout(promise) { return promise; },
    async blobToDataUrl() { return ""; },
    getSpeakText() { return ""; },
    getVoiceSelection() { return { elevenVoiceId: "voice-1", browserVoiceIndex: 0 }; },
    addToHistory(...args) { history.push(args); },
    isUtteranceSource() { return false; },
    getUtteranceText() { return ""; },
    focusDisplayInput() {},
    announceLive() {}
  });
  return { api, order, history, outputNode, processed, finishEncode: () => finishEncode };
}

const tests = [];

tests.push(["speed slider step lands on exact 1", () => {
  const tag = htmlSrc.match(/<input[^>]*id="speed-slider"[^>]*>/);
  assert.ok(tag, "speed slider");
  assert.ok(tag[0].includes('min="0.3"'));
  assert.ok(tag[0].includes('max="4.0"'));
  assert.ok(tag[0].includes('step="0.1"'));
  assert.ok(tag[0].includes('value="1.0"'));
  assert.ok(htmlSrc.includes('for="speed-slider"'));
  assert.ok(htmlSrc.includes('style="--range-mark: 0.189189;"'));
  const mark = (1.0 - 0.3) / (4.0 - 0.3);
  assert.strictEqual(mark.toFixed(6), "0.189189");
  assert.strictEqual(browserSnap(1, 0.3, 0.1), 1);
  assert.notStrictEqual(browserSnap(1, 0.25, 0.1), 1);
}]);

tests.push(["pitch slider keeps 0.1 steps through 1", () => {
  const tag = htmlSrc.match(/<input[^>]*id="pitch-slider"[^>]*>/);
  assert.ok(tag[0].includes('min="0.5"'));
  assert.ok(tag[0].includes('max="2.0"'));
  assert.ok(tag[0].includes('step="0.1"'));
  assert.ok(tag[0].includes('value="1.0"'));
  assert.strictEqual(browserSnap(1, 0.5, 0.1), 1);
}]);

tests.push(["speech speed and pitch snap to one decimal", () => {
  const snapTenth = loadSnapTenth();
  assert.strictEqual(snapTenth("1.0", 0.3, 4), 1);
  assert.strictEqual(snapTenth("1.00", 0.3, 4), 1);
  assert.strictEqual(snapTenth("1.04", 0.3, 4), 1);
  assert.strictEqual(snapTenth("1.05", 0.3, 4), 1.1);
  assert.strictEqual(snapTenth("0.24", 0.3, 4), 0.3);
  assert.strictEqual(snapTenth("4.4", 0.3, 4), 4);
  assert.strictEqual(snapTenth("1.0", 0.5, 2), 1);
  assert.strictEqual(snapTenth(1, 0.5, 2), 1);
  const speedFn = appSrc.slice(appSrc.indexOf("function getSpeechSpeed("), appSrc.indexOf("function getSpeechPitch("));
  const pitchFn = appSrc.slice(appSrc.indexOf("function getSpeechPitch("), appSrc.indexOf("function getSpeechFx("));
  assert.match(speedFn, /snapTenth\(speedSlider\?\.value, SPEECH_SPEED_MIN, SPEECH_SPEED_MAX\)/);
  assert.match(pitchFn, /snapTenth\(pitchSlider\?\.value, SPEECH_PITCH_MIN, SPEECH_PITCH_MAX\)/);
  assert.ok(!appSrc.includes("currentSpeechSpeed"));
}]);

tests.push(["session start uses 1.0 and ignores stored speed and pitch", () => {
  const Sync = require(path.join(root, "js", "account-sync.js"));
  assert.ok(Sync.SYNC_KEYS.includes("elevenlabs_speed"));
  assert.ok(Sync.SYNC_KEYS.includes("aac_pitch"));
  const sliderFn = appSrc.slice(
    appSrc.indexOf("function syncSpeechSlider("),
    appSrc.indexOf("function syncVolumeSlider(")
  );
  assert.ok(sliderFn.includes("paint(1)"));
  assert.ok(!sliderFn.includes("lsGet"));

  const { storage, el } = bootApp({
    elevenlabs_speed: "1.6",
    aac_pitch: "0.7",
    elevenlabs_volume: "2"
  });
  assert.strictEqual(el("speed-slider").value, "1.0");
  assert.strictEqual(el("val-speed").textContent, "1.00");
  assert.strictEqual(el("pitch-slider").value, "1.0");
  assert.strictEqual(el("val-pitch").textContent, "1.00");
  assert.strictEqual(storage.get("elevenlabs_speed"), "1.6");
  assert.strictEqual(storage.get("aac_pitch"), "0.7");
  assert.strictEqual(el("volume-slider").value, "2");

  el("speed-slider").value = "1.06";
  el("speed-slider").dispatchEvent({ type: "input" });
  assert.strictEqual(el("speed-slider").value, "1.1");
  assert.strictEqual(el("val-speed").textContent, "1.10");
  assert.strictEqual(storage.get("elevenlabs_speed"), "1.1");

  el("pitch-slider").value = "1.04";
  el("pitch-slider").dispatchEvent({ type: "input" });
  assert.strictEqual(el("pitch-slider").value, "1.0");
  assert.strictEqual(el("val-pitch").textContent, "1.00");
  assert.strictEqual(storage.get("aac_pitch"), "1.0");
}]);

tests.push(["playBuffer starts the processed buffer with gain and sink", async () => {
  require(path.join(root, "js", "audio-fx.js"));
  const AudioFx = global.AacAudioFx;
  const originalEncode = AudioFx.audioBufferToMp3DataUrl;
  AudioFx.audioBufferToMp3DataUrl = () => {
    throw new Error("encode must not run inside playBuffer");
  };
  try {
    const rig = fakeAudioContext();
    rig.ctx.state = "suspended";
    const outputNode = { id: "speakers" };
    const buffer = { id: "ready" };
    let tracked = null;
    let stopped = 0;
    const ok = await AudioFx.playBuffer({
      buffer,
      gain: 3,
      gainMax: 5,
      getContext: () => rig.ctx,
      outputNode,
      stopPrevious() { stopped += 1; },
      trackSource(source) { tracked = source; },
      onStarted() { rig.log.push("started"); }
    });
    assert.strictEqual(ok, true);
    assert.strictEqual(stopped, 1);
    assert.strictEqual(rig.ctx.state, "running");
    assert.ok(rig.log.indexOf("resume") < rig.log.indexOf("start"));
    assert.strictEqual(tracked.buffer, buffer);
    assert.strictEqual(tracked.playbackRate.value, 1);
    assert.strictEqual(tracked.started, 0);
    assert.strictEqual(rig.gainDest(), outputNode);
    assert.ok(rig.log.includes("started"));
  } finally {
    AudioFx.audioBufferToMp3DataUrl = originalEncode;
  }
}]);

tests.push(["applyFxToBuffer result is what playBuffer starts", async () => {
  const AudioFx = global.AacAudioFx;
  const rig = fakeAudioContext();
  const samples = new Float32Array(180);
  for (let i = 0; i < samples.length; i++) samples[i] = Math.sin(i / 6);
  const original = rig.ctx.createBuffer(1, samples.length, 8000);
  original.copyToChannel(samples, 0);
  const processed = AudioFx.applyFxToBuffer(rig.ctx, original, { speed: 2, pitch: 1 });
  assert.ok(processed.length < original.length);
  let played = null;
  const ok = await AudioFx.playBuffer({
    buffer: processed,
    gain: 1,
    getContext: () => rig.ctx,
    outputNode: { id: "speakers" },
    trackSource(source) { played = source.buffer; }
  });
  assert.strictEqual(ok, true);
  assert.strictEqual(played, processed);
}]);

tests.push(["selected eleven v4 is the model sent to ElevenLabs", async () => {
  let streamed = null;
  const identity = makeSpeech({
    getSpeechSpeed: () => 1,
    getSpeechPitch: () => 1,
    modelSelect: { value: "eleven_v4" },
    onStream(opts) { streamed = opts; }
  });
  await identity.api.speakPhrase("Hello there", { recordHistory: false });
  assert.strictEqual(streamed.model, "eleven_v4");

  let produced = null;
  const baked = makeSpeech({
    getSpeechSpeed: () => 1.4,
    getSpeechPitch: () => 1,
    modelSelect: { value: "eleven_v4" },
    onProduce(payload) { produced = payload; }
  });
  await baked.api.speakPhrase("Hello there", { recordHistory: false });
  assert.strictEqual(produced.model, "eleven_v4");
}]);

tests.push(["identity speed and pitch keep the PCM stream", async () => {
  const { api, order } = makeSpeech({
    getSpeechSpeed: () => 1,
    getSpeechPitch: () => 1,
    onPlay() { throw new Error("direct buffer play on identity fx"); }
  });
  await api.speakPhrase("Hello there", { recordHistory: true, showLoading: false });
  assert.deepStrictEqual(order, ["stream"]);
}]);

tests.push(["non-identity fx plays the AudioBuffer before MP3 history", async () => {
  let played = null;
  const rig = makeSpeech({
    getSpeechSpeed: () => 1.5,
    getSpeechPitch: () => 1.2,
    onPlay(opts, processed, outputNode) {
      played = opts;
      assert.strictEqual(opts.buffer, processed);
      assert.strictEqual(opts.outputNode, outputNode);
      assert.strictEqual(opts.gain, 2);
      assert.strictEqual(opts.gainMax, 5);
    }
  });
  await rig.api.speakPhrase("Hello there", { recordHistory: true, showLoading: false });
  assert.deepStrictEqual(rig.order, ["download", "decode", "fx", "play"]);
  assert.strictEqual(rig.history.length, 0);
  assert.strictEqual(played.buffer.id, "processed");
  await new Promise((resolve) => setTimeout(resolve, 30));
  assert.ok(rig.order.indexOf("play") < rig.order.indexOf("encode"));
  assert.strictEqual(rig.history.length, 0);
  rig.finishEncode()();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.strictEqual(rig.history.length, 1);
  assert.strictEqual(rig.history[0][0], "Hello there");
  assert.strictEqual(rig.history[0][3], "data:audio/mpeg;base64,QQ");
  assert.strictEqual(rig.history[0][4].effectsBaked, true);
  assert.ok(!rig.order.includes("playUrl"));
  assert.ok(!rig.order.includes("bake"));
  assert.ok(!rig.order.includes("stream"));
}]);

(async () => {
  for (const [name, fn] of tests) {
    await test(name, fn);
  }
  if (failed) {
    console.error(failed + " failed");
    process.exit(1);
  }
})();
