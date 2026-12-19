"use strict";

const assert = require("assert");
require("../js/speech-engines.js");
require("../js/eleven.js");

const Eleven = global.AacEleven;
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

function same(actual, expected) {
  assert.deepStrictEqual(actual, expected);
}

function spoken(phrase, tag) {
  return Eleven.taggedSends(phrase, tag).map((send) => send.text);
}

const tests = [];

function add(name, fn) {
  tests.push([name, fn]);
}

add("untagged lines stay one request", () => {
  same(spoken("Hello, how are you?", ""), ["Hello, how are you?"]);
});

add("a standing style is repeated on each sentence", () => {
  same(spoken("Hello, how are you? I am here.", "happy"), [
    "[happy] Hello, how are you?",
    "[happy] I am here."
  ]);
});

add("one sentence stays one request", () => {
  same(spoken("Hello there", "whisper"), ["[whisper] Hello there"]);
});

add("a phrase that already starts with the style is not doubled", () => {
  same(spoken("[happy] Hello, there.", "happy"), [
    "[happy] Hello, there."
  ]);
});

add("an inline tag stays on its sentence", () => {
  same(spoken("[whisper] Hello, there. [loud] Bye, friend.", ""), [
    "[whisper] Hello, there.",
    "[loud] Bye, friend."
  ]);
});

add("a standing style stacks in front of an inline tag", () => {
  same(spoken("[whisper] Hello, there.", "happy"), [
    "[happy] [whisper] Hello, there."
  ]);
});

add("a tag in the middle of a sentence stays there", () => {
  same(spoken("Pay [laughs] now. Next.", "happy"), [
    "[happy] Pay [laughs] now.",
    "[happy] Next."
  ]);
});

add("a tag-only sentence rides along instead of being its own request", () => {
  same(spoken("Hello. [sighs] There. Again.", "happy"), [
    "[happy] Hello.",
    "[happy] [sighs] There.",
    "[happy] Again."
  ]);
  same(spoken("Hello. [sighs]", "happy"), ["[happy] Hello. [sighs]"]);
});

add("commas, times, domains, ellipsis, dashes, and newlines stay in the sentence", () => {
  same(spoken("Pay 1,000.50 today, thanks.", "happy"), [
    "[happy] Pay 1,000.50 today, thanks."
  ]);
  same(spoken("Meet at 3:30, please.", "happy"), [
    "[happy] Meet at 3:30, please."
  ]);
  same(spoken("Visit example.com, please.", "happy"), [
    "[happy] Visit example.com, please."
  ]);
  same(spoken("So did I. Then I left.", "happy"), [
    "[happy] So did I.",
    "[happy] Then I left."
  ]);
  same(spoken("Wait... what?", "happy"), ["[happy] Wait... what?"]);
  same(spoken("Wait — what?", "happy"), ["[happy] Wait — what?"]);
  same(spoken("Hello\nthere.", "happy"), ["[happy] Hello\nthere."]);
  same(spoken("[low, slow] Hello, there.", ""), [
    "[low, slow] Hello, there."
  ]);
});

add("later sentences name the text around them", () => {
  const sends = Eleven.taggedSends("So did I. Then I left. Done.", "happy");
  same(sends.map((send) => send.text), [
    "[happy] So did I.",
    "[happy] Then I left.",
    "[happy] Done."
  ]);
  same(sends[1].previousText, "[happy] So did I.");
  same(sends[1].nextText, "[happy] Done.");
  same(sends[0].previousText, "");
  same(sends[2].nextText, "");
});

function pcmResponse(bytes) {
  let sent = false;
  return {
    ok: true,
    headers: { get: () => "application/octet-stream" },
    body: {
      getReader: () => ({
        read: async () => {
          if (sent) return { done: true, value: undefined };
          sent = true;
          return { done: false, value: bytes };
        }
      })
    }
  };
}

function installFetch(handler) {
  const previous = global.fetch;
  const calls = [];
  const bodies = [];
  global.fetch = async (url, init) => {
    const body = JSON.parse(init.body);
    calls.push(body.text);
    bodies.push(body);
    return handler(body.text, calls);
  };
  return {
    calls,
    bodies,
    restore: () => { global.fetch = previous; }
  };
}

add("collectPcm stitches each breath in order", async () => {
  const fake = installFetch((text) => {
    const marker = text.indexOf("there") === -1 ? 1 : 2;
    return pcmResponse(new Uint8Array([marker, 0, marker, 0]));
  });
  try {
    const collected = await Eleven.collectPcm({
      phrases: ["[happy] Hello,", "[happy] there."],
      voiceId: "voice",
      apiKey: "key",
      speed: 1,
      pitch: 1
    });
    same(fake.calls, ["[happy] Hello,", "[happy] there."]);
    same(Array.from(collected.pcm), [1, 0, 1, 0, 2, 0, 2, 0]);
    assert.strictEqual(collected.sampleRate, 24000);
    assert.strictEqual(collected.modelId, "eleven_v4_turbo");
    assert.strictEqual(fake.bodies[0].model_id, "eleven_v4_turbo");
    assert.strictEqual(fake.bodies[1].model_id, "eleven_v4_turbo");
  } finally {
    fake.restore();
  }
});

add("collectPcm sends eleven v4 on every breath", async () => {
  const fake = installFetch(() => pcmResponse(new Uint8Array([1, 0])));
  try {
    const collected = await Eleven.collectPcm({
      phrases: ["Hello,", "there."],
      voiceId: "voice",
      apiKey: "key",
      model: "eleven_v4",
      speed: 1,
      pitch: 1
    });
    assert.strictEqual(collected.modelId, "eleven_v4");
    assert.strictEqual(fake.bodies.length, 2);
    assert.strictEqual(fake.bodies[0].model_id, "eleven_v4");
    assert.strictEqual(fake.bodies[1].model_id, "eleven_v4");
    assert.strictEqual(fake.bodies[0].next_text, "there.");
    assert.strictEqual(fake.bodies[0].previous_text, undefined);
    assert.strictEqual(fake.bodies[1].previous_text, "Hello,");
    assert.strictEqual(fake.bodies[1].next_text, undefined);
  } finally {
    fake.restore();
  }
});

function fakeContext() {
  const starts = [];
  return {
    starts,
    state: "running",
    currentTime: 0,
    createGain: () => ({
      gain: { value: 1 },
      connect() {},
      disconnect() {}
    }),
    createBuffer: (_ch, length, rate) => ({
      duration: length / rate,
      copyToChannel() {}
    }),
    createBufferSource: () => {
      const src = {
        connect() {},
        start(when) { starts.push(when); },
        disconnect() {},
        onended: null
      };
      const realStart = src.start.bind(src);
      src.start = (when) => {
        realStart(when);
        setTimeout(() => { if (src.onended) src.onended(); }, 0);
      };
      return src;
    }
  };
}

add("playStream plays breaths in order and reports one clip", async () => {
  const fake = installFetch((text) => {
    const marker = text.indexOf("there") === -1 ? 11 : 22;
    return pcmResponse(new Uint8Array([marker, 0, marker, 0]));
  });
  const ctx = fakeContext();
  let started = 0;
  let ended = 0;
  let saved = null;
  try {
    await Eleven.playStream({
      phrases: ["[happy] Hello,", "[happy] there."],
      voiceId: "voice",
      apiKey: "key",
      speed: 1,
      pitch: 1,
      gain: 1,
      getContext: async () => ctx,
      outputNode: {},
      onStarted: () => { started += 1; },
      onEnded: () => { ended += 1; },
      onPcm: (pcm) => { saved = Array.from(pcm); }
    });
    assert.strictEqual(started, 1);
    assert.strictEqual(ended, 1);
    same(fake.calls, ["[happy] Hello,", "[happy] there."]);
    same(saved, [11, 0, 11, 0, 22, 0, 22, 0]);
    assert.ok(ctx.starts.length >= 2);
    assert.ok(ctx.starts[1] >= ctx.starts[0]);
  } finally {
    fake.restore();
  }
});

add("a failed later breath is not saved", async () => {
  const fake = installFetch((text) => {
    if (text.indexOf("there") !== -1) {
      return { ok: false, status: 500, body: { cancel: async () => {} } };
    }
    return pcmResponse(new Uint8Array([1, 0]));
  });
  const ctx = fakeContext();
  let saved = false;
  try {
    await Eleven.playStream({
      phrases: ["[happy] Hello,", "[happy] there."],
      voiceId: "voice",
      apiKey: "key",
      speed: 1,
      pitch: 1,
      gain: 1,
      getContext: async () => ctx,
      outputNode: {},
      onPcm: () => { saved = true; }
    });
    assert.fail("expected the second breath to fail");
  } catch (err) {
    assert.ok(err);
    assert.strictEqual(saved, false);
  } finally {
    fake.restore();
  }
});

(async () => {
  for (let i = 0; i < tests.length; i++) {
    await test(tests[i][0], tests[i][1]);
  }
  if (failed) {
    console.error(failed + " failed");
    process.exit(1);
  }
})();
