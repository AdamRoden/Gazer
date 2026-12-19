/**
 * Speech engine resolution and audio production: browser | eleven.
 * Canonical home for app-wide model id normalization.
 * A saved Piper id (the engine is gone) normalizes to browser TTS.
 */
(function (global) {
  "use strict";

  /** Eleven v4 Turbo is the default when a caller omits the model. Older ids migrate here. */
  const ELEVEN_MODEL_ID = "eleven_v4_turbo";

  const MODEL_ALIASES = {
    browser_tts: "browser_tts",
    piper_tts: "browser_tts",
    eleven_v4_turbo: ELEVEN_MODEL_ID,
    eleven_v4: "eleven_v4",
    eleven_v3: ELEVEN_MODEL_ID,
    eleven_flash_v2_5: ELEVEN_MODEL_ID,
    eleven_flash_v2: ELEVEN_MODEL_ID,
    eleven_multilingual_v2: ELEVEN_MODEL_ID,
    eleven_turbo_v2_5: ELEVEN_MODEL_ID,
    eleven_turbo_v2: ELEVEN_MODEL_ID
  };

  /** listMode = active voice list in the panel; engine = produce path. */
  const MODEL_UI = {
    browser_tts: { listMode: "browser", engine: "browser" },
    eleven_v4: { listMode: "eleven", engine: "eleven" },
    eleven_v4_turbo: { listMode: "eleven", engine: "eleven" }
  };

  function normalizeModelId(id) {
    return MODEL_ALIASES[String(id || "")] || "browser_tts";
  }

  function voiceListModeForModel(modelId) {
    const mid = normalizeModelId(modelId);
    return (MODEL_UI[mid] && MODEL_UI[mid].listMode) || "browser";
  }

  function isElevenModel(modelId) {
    return voiceListModeForModel(modelId) === "eleven";
  }

  /**
   * @param {{
   *   selectedModel: string,
   *   offline: boolean,
   *   elevenVoiceId: string,
   *   hasElevenApiKey?: boolean
   * }} ctx
   */
  async function resolveEngine(ctx) {
    const model = normalizeModelId(ctx.selectedModel);
    const offline = !!ctx.offline;
    const hasKey = !!ctx.hasElevenApiKey;
    const hasVoice = !!(ctx.elevenVoiceId);

    if (model === "browser_tts") {
      return { id: "browser" };
    }

    if (offline) {
      return { id: "browser", reason: "offline_eleven" };
    }
    if (!hasKey) {
      return {
        id: "eleven",
        modelId: model,
        voiceId: ctx.elevenVoiceId,
        missingConfig: true,
        reason: "eleven_no_key"
      };
    }
    if (!hasVoice) {
      return {
        id: "eleven",
        modelId: model,
        voiceId: ctx.elevenVoiceId,
        missingConfig: true,
        reason: "eleven_no_voice"
      };
    }
    return { id: "eleven", modelId: model, voiceId: ctx.elevenVoiceId };
  }

  /**
   * Full ElevenLabs clip for a later bake. Live playback stays in AacEleven.playStream.
   * Several phrases are downloaded separately and stitched into one PCM buffer.
   * collectPcm returns modelId and fx from the request. Callers bake that fx.
   */
  async function produceEleven(engine, payload, deps) {
    const Eleven = (deps && deps.Eleven) || global.AacEleven;
    if (!Eleven || typeof Eleven.collectPcm !== "function" || typeof Eleven.pcm16ToWavBlob !== "function") {
      throw new Error("AacEleven missing");
    }
    const voiceId = payload.voiceId || engine.voiceId;
    const collected = await Eleven.collectPcm({
      phrase: payload.phrase,
      phrases: payload.phrases,
      voiceId,
      apiKey: payload.apiKey,
      speed: payload.speed,
      pitch: payload.pitch,
      signal: payload.signal,
      abort: payload.abort
    });
    return {
      id: "eleven",
      blob: Eleven.pcm16ToWavBlob(collected.pcm, collected.sampleRate),
      modelId: collected.modelId,
      voiceId,
      fx: collected.fx
    };
  }

  /**
   * Produce a WAV/blob clip for buffered ElevenLabs.
   * Browser TTS stays in the app shell. Identity ElevenLabs playback stays in playStream.
   */
  async function produce(engine, payload, deps) {
    if (!engine || engine.id !== "eleven") {
      throw new Error("produce() is for buffered ElevenLabs");
    }
    return produceEleven(engine, payload, deps);
  }

  global.AacSpeechEngines = {
    ELEVEN_MODEL_ID,
    MODEL_ALIASES,
    MODEL_UI,
    normalizeModelId,
    voiceListModeForModel,
    isElevenModel,
    resolveEngine,
    produce
  };
})(typeof window !== "undefined" ? window : globalThis);
