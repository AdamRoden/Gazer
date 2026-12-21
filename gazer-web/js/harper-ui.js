/**
 * Harper underlines and the "Did you mean" strip for the speak box.
 * Pure helpers are safe to call from Node tests. The worker starts from attach() or spellWord().
 */
(function (root, factory) {
  "use strict";
  const api = factory(root);
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  root.AacHarper = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  const DEBOUNCE_MS = 150;
  const scriptSrc = (typeof document !== "undefined" && document.currentScript && document.currentScript.src)
    ? document.currentScript.src
    : "";

  function clamp(n, lo, hi) {
    return Math.max(lo, Math.min(hi, n));
  }

  function num(value, fallback) {
    const n = Number(value);
    return Number.isFinite(n) ? n : fallback;
  }

  /**
   * Split `phrase` into ordered pieces. Underlined pieces carry the source lint index.
   * Spans are clamped, sorted by start, and overlaps are dropped (the earlier span wins).
   * @returns {{ text: string, lintIndex: number|null }[]}
   */
  function buildHighlightSegments(phrase, lints) {
    const text = phrase == null ? "" : String(phrase);
    const n = text.length;
    const list = Array.isArray(lints) ? lints : [];
    const spans = [];
    for (let i = 0; i < list.length; i++) {
      const lint = list[i] || {};
      const start = clamp(num(lint.start_utf16, 0), 0, n);
      const end = clamp(num(lint.end_utf16, 0), 0, n);
      if (end <= start) continue;
      spans.push({ start: start, end: end, lintIndex: i });
    }
    spans.sort((a, b) => a.start - b.start || a.end - b.end || a.lintIndex - b.lintIndex);
    const kept = [];
    let cursor = 0;
    for (let i = 0; i < spans.length; i++) {
      const span = spans[i];
      if (span.start < cursor) continue;
      kept.push(span);
      cursor = span.end;
    }
    const out = [];
    let at = 0;
    for (let i = 0; i < kept.length; i++) {
      const span = kept[i];
      if (span.start > at) out.push({ text: text.slice(at, span.start), lintIndex: null });
      out.push({ text: text.slice(span.start, span.end), lintIndex: span.lintIndex });
      at = span.end;
    }
    if (at < n) out.push({ text: text.slice(at), lintIndex: null });
    return out;
  }

  function suggestionList(lint) {
    return lint && Array.isArray(lint.suggestions) ? lint.suggestions : [];
  }

  /** Lint that contains or touches `caret`, else the latest lint that has a suggestion. */
  function activeLintIndex(lints, caret) {
    const list = Array.isArray(lints) ? lints : [];
    const pos = num(caret, 0);
    let touch = -1;
    for (let i = 0; i < list.length; i++) {
      const lint = list[i] || {};
      const start = num(lint.start_utf16, NaN);
      const end = num(lint.end_utf16, NaN);
      if (!Number.isFinite(start) || !Number.isFinite(end)) continue;
      if (start <= pos && pos <= end) {
        if (touch < 0) {
          touch = i;
          continue;
        }
        const prev = list[touch] || {};
        const prevEnd = num(prev.end_utf16, -1);
        const prevStart = num(prev.start_utf16, -1);
        if (end > prevEnd || (end === prevEnd && start > prevStart)) touch = i;
      }
    }
    if (touch >= 0) return touch;
    let best = -1;
    for (let i = 0; i < list.length; i++) {
      if (!suggestionList(list[i]).length) continue;
      if (best < 0) {
        best = i;
        continue;
      }
      const lint = list[i] || {};
      const prev = list[best] || {};
      const end = num(lint.end_utf16, -1);
      const start = num(lint.start_utf16, -1);
      const prevEnd = num(prev.end_utf16, -1);
      const prevStart = num(prev.start_utf16, -1);
      if (end > prevEnd || (end === prevEnd && start > prevStart)) best = i;
    }
    return best;
  }

  /** Replace `[start, end)` and park the caret at the end of the replacement. */
  function applySuggestionEdit(phrase, edit) {
    const text = phrase == null ? "" : String(phrase);
    const row = edit || {};
    const repl = row.replacement == null ? "" : String(row.replacement);
    const start = clamp(num(row.start_utf16, 0), 0, text.length);
    const end = clamp(num(row.end_utf16, start), start, text.length);
    return {
      text: text.slice(0, start) + repl + text.slice(end),
      caret: start + repl.length
    };
  }

  /**
   * Desktop `harperBubbleKey`: `|start:end:firstSuggestion` for each visible lint.
   * The first suggestion is its label (the string the chip shows).
   */
  /**
   * Horizontal left offset of the popup inside `.compose-box`.
   * Centers `cardWidth` on `spanCenter` (both in box coordinates) and clamps
   * to `[8, boxWidth - cardWidth - 8]`. Unmeasurable input stays at 8.
   */
  function popupLeft(spanCenter, cardWidth, boxWidth) {
    if (!Number.isFinite(spanCenter) || !Number.isFinite(cardWidth) || cardWidth <= 0
        || !Number.isFinite(boxWidth) || boxWidth <= 0) {
      return 8;
    }
    const hi = boxWidth - cardWidth - 8;
    if (hi < 8) return 8;
    return clamp(spanCenter - cardWidth / 2, 8, hi);
  }

  function placePopup(bar, backdrop) {
    if (!bar || !bar.style) return;
    const box = bar.closest ? bar.closest(".compose-box") : null;
    const mark = backdrop && backdrop.querySelector
      ? backdrop.querySelector(".harper-underline.is-active")
      : null;
    if (!box || typeof box.getBoundingClientRect !== "function" || !mark
        || typeof mark.getBoundingClientRect !== "function") {
      bar.style.left = "8px";
      return;
    }
    const boxRect = box.getBoundingClientRect();
    const span = mark.getBoundingClientRect();
    const center = (span.left + span.right) / 2 - boxRect.left;
    bar.style.left = popupLeft(center, bar.offsetWidth, boxRect.width) + "px";
  }

  function bubbleKey(lints) {
    const list = Array.isArray(lints) ? lints : [];
    let key = "";
    for (let i = 0; i < list.length; i++) {
      const lint = list[i] || {};
      const suggestions = suggestionList(lint);
      let front = "";
      if (suggestions.length) {
        const first = suggestions[0];
        if (typeof first === "string") front = first;
        else if (first && first.label != null) front = String(first.label);
        else if (first && first.replacement != null) front = String(first.replacement);
      }
      key += "|" + num(lint.start_utf16, 0) + ":" + num(lint.end_utf16, 0) + ":" + front;
    }
    return key;
  }

  /** `AacLanguage.getSettings()` → `lint_phrase` configJson. */
  function toWorkerConfig(settings) {
    const src = settings || {};
    const words = Array.isArray(src.dictionary) ? src.dictionary : [];
    const ignored = [];
    for (let i = 0; i < words.length; i++) ignored.push(words[i] == null ? "" : String(words[i]));
    return {
      dialect: src.dialect == null ? "American" : String(src.dialect),
      spelling: src.spelling !== false,
      grammar: src.grammar !== false,
      capitalization: src.capitalization !== false,
      punctuation: src.punctuation !== false,
      style: !!src.style,
      ignored_words: ignored
    };
  }

  function workerUrl() {
    if (scriptSrc) return new URL("harper-worker.js", scriptSrc);
    return "harper-worker.js";
  }

  let sharedWorker = null;
  let sharedFailed = false;
  let lintHandler = null;
  let lintFail = null;
  let spellSeq = 0;
  const spellWaiters = new Map();

  function onSharedMessage(event) {
    const msg = event.data || {};
    if (msg.type === "spell") {
      const done = spellWaiters.get(msg.id);
      spellWaiters.delete(msg.id);
      if (typeof done === "function") done(Array.isArray(msg.words) ? msg.words : []);
      return;
    }
    if (typeof lintHandler === "function") lintHandler(event);
  }

  function ensureSharedWorker() {
    if (sharedFailed) return null;
    if (sharedWorker) return sharedWorker;
    if (typeof root.Worker !== "function") {
      sharedFailed = true;
      return null;
    }
    try {
      sharedWorker = new root.Worker(workerUrl());
    } catch (_) {
      sharedFailed = true;
      sharedWorker = null;
      return null;
    }
    sharedWorker.onmessage = onSharedMessage;
    sharedWorker.onerror = function () {
      sharedFailed = true;
      try { sharedWorker.terminate(); } catch (_) {}
      sharedWorker = null;
      spellWaiters.forEach(function (done) { done([]); });
      spellWaiters.clear();
      if (typeof lintFail === "function") lintFail();
    };
    return sharedWorker;
  }

  function spellWord(word, done) {
    const finish = typeof done === "function" ? done : function () {};
    const client = ensureSharedWorker();
    if (!client) {
      finish([]);
      return;
    }
    const id = ++spellSeq;
    spellWaiters.set(id, finish);
    client.postMessage({ type: "spell", id: id, word: word == null ? "" : String(word) });
  }

  function readSettings(opts) {
    try {
      if (opts && typeof opts.getSettings === "function") {
        const got = opts.getSettings();
        return got || { enabled: false };
      }
    } catch (_) {}
    const Lang = root.AacLanguage;
    if (Lang && typeof Lang.getSettings === "function") {
      try {
        return Lang.getSettings() || { enabled: false };
      } catch (_) {}
    }
    return { enabled: false };
  }

  function attach(opts) {
    const options = opts || {};
    const textarea = options.textarea || null;
    const backdrop = options.backdrop || null;
    const bar = options.bar || null;
    if (!textarea || !backdrop || !bar) {
      return {
        onSettings: function () {},
        noteText: function () {},
        noteCaret: function () {}
      };
    }

    let ready = false;
    let failed = false;
    let seq = 0;
    let timer = 0;
    let rememberedPhrase = "";
    let inflight = null;
    let last = null;
    let closedKey = "";
    let pendingImmediate = false;

    function syncScroll() {
      const sb = Math.max(0, textarea.offsetWidth - textarea.clientWidth);
      const wrap = textarea.parentElement;
      if (wrap && wrap.style) wrap.style.setProperty("--harper-sb", sb + "px");
      backdrop.scrollTop = textarea.scrollTop;
      backdrop.scrollLeft = textarea.scrollLeft;
      if (!bar.hidden) placePopup(bar, backdrop);
    }

    function syncSpellcheck() {
      const settings = readSettings(options);
      const useHarper = !!(settings.enabled && ready && !failed && sharedWorker);
      textarea.spellcheck = !useHarper;
    }

    function clearUi() {
      last = null;
      backdrop.replaceChildren();
      bar.hidden = true;
      bar.replaceChildren();
      if (bar.style) bar.style.left = "8px";
      syncScroll();
    }

    function focusField() {
      try {
        textarea.focus({ preventScroll: true });
      } catch (_) {
        try { textarea.focus(); } catch (__) {}
      }
    }

    function schedule(immediate) {
      const settings = readSettings(options);
      const phrase = textarea.value == null ? "" : String(textarea.value);
      if (!settings.enabled || !phrase) {
        if (timer) clearTimeout(timer);
        timer = 0;
        seq += 1;
        inflight = null;
        clearUi();
        syncSpellcheck();
        return;
      }
      if (timer) clearTimeout(timer);
      timer = setTimeout(send, immediate ? 0 : DEBOUNCE_MS);
    }

    function ensureWorker() {
      lintHandler = onMessage;
      lintFail = function () {
        failed = true;
        ready = false;
        clearUi();
        syncSpellcheck();
      };
      const client = ensureSharedWorker();
      if (!client) {
        failed = true;
        syncSpellcheck();
        return null;
      }
      return client;
    }

    function send() {
      timer = 0;
      const settings = readSettings(options);
      const phrase = textarea.value == null ? "" : String(textarea.value);
      if (!settings.enabled || !phrase) {
        seq += 1;
        inflight = null;
        clearUi();
        syncSpellcheck();
        return;
      }
      const client = ensureWorker();
      if (!client) return;
      const id = ++seq;
      const caret = Number.isFinite(textarea.selectionStart) ? textarea.selectionStart : phrase.length;
      inflight = { id: id, phrase: phrase };
      client.postMessage({
        type: "lint",
        id: id,
        phrase: phrase,
        caret: caret,
        config: toWorkerConfig(settings)
      });
    }

    function onMessage(event) {
      const msg = event.data || {};
      if (!inflight || msg.id !== inflight.id) return;
      const phrase = inflight.phrase;
      if (textarea.value !== phrase) return;
      const settings = readSettings(options);
      if (!settings.enabled || !phrase) {
        clearUi();
        syncSpellcheck();
        return;
      }
      if (msg.type === "error") {
        if (!ready) {
          failed = true;
          clearUi();
        }
        syncSpellcheck();
        return;
      }
      if (msg.type !== "result" || !msg.result) return;
      ready = true;
      failed = false;
      last = { phrase: phrase, result: msg.result };
      syncSpellcheck();
      paint();
    }

    function commit(text, caret) {
      pendingImmediate = true;
      if (typeof options.commitText === "function") {
        options.commitText(text, caret);
      } else {
        textarea.value = text;
        const pos = clamp(num(caret, text.length), 0, text.length);
        try { textarea.setSelectionRange(pos, pos); } catch (_) {}
        try { textarea.dispatchEvent(new root.Event("input", { bubbles: true })); } catch (_) {}
      }
      focusField();
      if (pendingImmediate) {
        pendingImmediate = false;
        schedule(true);
      }
    }

    function rememberCleanPhrase(phrase, lints) {
      const Predict = root.VoicePredict;
      if (!Predict || typeof Predict.noteSpoken !== "function") return;
      // The worker hides a misspelling on the word still being typed. A trailing
      // space or sentence mark means every word was checked.
      if (!/[\s.?!]$/.test(String(phrase || ""))) return;
      const line = String(phrase).replace(/\s+/g, " ").trim();
      if (!line || line === rememberedPhrase) return;
      const list = Array.isArray(lints) ? lints : [];
      for (let i = 0; i < list.length; i++) {
        const group = String(list[i].group || "");
        if (group === "Spelling" || group === "Grammar") return;
      }
      rememberedPhrase = line;
      Predict.noteSpoken(line);
    }

    function ignoreWord(word) {
      if (typeof options.ignoreWord === "function") {
        options.ignoreWord(word);
        return;
      }
      const Lang = root.AacLanguage;
      if (Lang && typeof Lang.addDictionaryWord === "function") Lang.addDictionaryWord(word);
    }

    function button(label, className, onClick) {
      const el = document.createElement("button");
      el.type = "button";
      el.className = className;
      el.textContent = label;
      el.addEventListener("click", onClick);
      return el;
    }

    function paint() {
      const snap = last;
      if (!snap || textarea.value !== snap.phrase) {
        clearUi();
        return;
      }
      const result = snap.result || {};
      const lints = Array.isArray(result.lints) ? result.lints : [];
      rememberCleanPhrase(snap.phrase, lints);
      const preview = result.preview || {};
      const segments = buildHighlightSegments(snap.phrase, lints);
      backdrop.replaceChildren();
      const caretNow = Number.isFinite(textarea.selectionStart) ? textarea.selectionStart : snap.phrase.length;
      const activeIndex = activeLintIndex(lints, caretNow);
      for (let i = 0; i < segments.length; i++) {
        const seg = segments[i];
        if (seg.lintIndex == null) {
          backdrop.appendChild(document.createTextNode(seg.text));
        } else {
          const mark = document.createElement("span");
          mark.className = seg.lintIndex === activeIndex ? "harper-underline is-active" : "harper-underline";
          mark.textContent = seg.text;
          backdrop.appendChild(mark);
        }
      }
      syncScroll();

      const key = bubbleKey(lints);
      const dismissed = key !== "" && key === closedKey;
      const index = activeIndex;
      const active = index >= 0 ? lints[index] : null;
      const suggestions = active ? suggestionList(active).slice(0, 5) : [];
      const showPreview = !dismissed && !!preview.available && Array.isArray(preview.pieces) && preview.pieces.length > 0;
      const showFix = !dismissed && suggestions.length > 0;
      const showAll = showPreview && num(preview.applied_count, 0) > 1;
      const showIgnore = !dismissed && !!active && active.group === "Spelling";
      if (!showPreview && !showFix && !showIgnore) {
        bar.hidden = true;
        bar.replaceChildren();
        bar.style.left = "8px";
        return;
      }

      bar.hidden = false;
      bar.replaceChildren();
      if (showPreview) {
        const block = document.createElement("div");
        block.className = "harper-preview";
        const label = document.createElement("div");
        label.className = "harper-preview-label";
        label.textContent = "Did you mean";
        const sentence = document.createElement("div");
        sentence.className = "harper-preview-sentence";
        const pieces = preview.pieces;
        for (let i = 0; i < pieces.length; i++) {
          const piece = pieces[i] || {};
          const span = document.createElement("span");
          span.textContent = piece.text == null ? "" : String(piece.text);
          if (piece.marked) span.classList.add("is-marked");
          if (piece.active) span.classList.add("is-active");
          sentence.appendChild(span);
        }
        block.append(label, sentence);
        bar.appendChild(block);
      }

      const actions = document.createElement("div");
      actions.className = "harper-actions";
      if (showFix) {
        actions.appendChild(button("Fix", "harper-action", function () {
          const edit = suggestionList(active)[0];
          const next = applySuggestionEdit(textarea.value, edit);
          commit(next.text, next.caret);
        }));
      }
      if (showAll) {
        actions.appendChild(button("Fix all", "harper-action", function () {
          const next = preview.phrase == null ? "" : String(preview.phrase);
          commit(next, next.length);
        }));
      }
      actions.appendChild(button("×", "harper-action harper-dismiss", function () {
        closedKey = key;
        paint();
      }));
      const dismiss = actions.lastChild;
      if (dismiss) dismiss.setAttribute("aria-label", "Dismiss");
      bar.appendChild(actions);

      if (suggestions.length || showIgnore) {
        const chips = document.createElement("div");
        chips.className = "harper-chips";
        for (let i = 0; i < suggestions.length; i++) {
          const edit = suggestions[i] || {};
          const label = edit.label != null ? String(edit.label) : (edit.replacement == null ? "" : String(edit.replacement));
          chips.appendChild(button(label, "harper-chip", function () {
            const next = applySuggestionEdit(textarea.value, edit);
            commit(next.text, next.caret);
          }));
        }
        if (showIgnore) {
          chips.appendChild(button("Ignore", "harper-chip harper-ignore", function () {
            const start = clamp(num(active.start_utf16, 0), 0, textarea.value.length);
            const end = clamp(num(active.end_utf16, start), start, textarea.value.length);
            ignoreWord(textarea.value.slice(start, end));
            schedule(true);
          }));
        }
        bar.appendChild(chips);
      }
      placePopup(bar, backdrop);
    }

    function noteText() {
      syncScroll();
      const now = pendingImmediate;
      pendingImmediate = false;
      schedule(now);
    }

    function noteCaret() {
      if (pendingImmediate) return;
      schedule(false);
    }

    textarea.addEventListener("input", noteText);
    textarea.addEventListener("scroll", syncScroll, { passive: true });
    textarea.addEventListener("select", noteCaret);
    document.addEventListener("selectionchange", function () {
      if (document.activeElement !== textarea) return;
      noteCaret();
    });
    bar.addEventListener("mousedown", function (event) {
      const target = event.target;
      if (target && target.closest && target.closest("button")) event.preventDefault();
    });
    if (typeof root.ResizeObserver === "function") {
      try {
        const observer = new root.ResizeObserver(syncScroll);
        observer.observe(textarea);
      } catch (_) {}
    }
    root.addEventListener ? root.addEventListener("resize", syncScroll) : null;
    syncSpellcheck();
    schedule(false);

    return {
      onSettings: function () { schedule(true); },
      noteText: noteText,
      noteCaret: noteCaret
    };
  }

  return {
    buildHighlightSegments: buildHighlightSegments,
    activeLintIndex: activeLintIndex,
    applySuggestionEdit: applySuggestionEdit,
    bubbleKey: bubbleKey,
    popupLeft: popupLeft,
    placePopup: placePopup,
    toWorkerConfig: toWorkerConfig,
    attach: attach,
    spellWord: spellWord
  };
});
