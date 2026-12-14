/**
 * Compose surface: display field (caret, chips, tags) + overflow menu.
 * Primary export: AacCompose.createDisplay / AacCompose.createActions.
 */
(function (global) {
  "use strict";

  function parseTagsList(str) {
    return String(str || "")
      .split(",")
      .map((t) => t.trim())
      .filter(Boolean);
  }

  /** NBSP stays inside a word. Other Unicode spaces still separate tokens. */
  const WORD_TOKEN_RE = /(?:\S|\u00A0)+/g;

  /**
   * gazer-core via wasm-bindgen. Null until the module loads.
   * A failed load (file://, missing build, old browser) leaves this null
   * and every rule below keeps its JS body. setCoreEnabled(false) forces
   * that path without dropping the module (shared-golden runs both).
   */
  let coreApi = null;
  let coreEnabled = true;
  const CORE_EXPORTS = [
    "planPhraseInsert",
    "planPhraseBackspace",
    "tokenizeDisplayWords",
    "padInsert",
    "removeToken",
    "deleteWordBefore",
    "isProperName"
  ];

  function coreReady() {
    return !!(coreEnabled && coreApi);
  }

  function attachCore(api) {
    if (!api) {
      coreApi = null;
      return;
    }
    for (let i = 0; i < CORE_EXPORTS.length; i++) {
      if (typeof api[CORE_EXPORTS[i]] !== "function") {
        coreApi = null;
        return;
      }
    }
    coreApi = api;
  }

  function setCoreEnabled(on) {
    coreEnabled = !!on;
  }

  /** Classic script, async. Never throws and never blocks startup. */
  function bootCore() {
    try {
      if (typeof document === "undefined" || !document.currentScript || !document.currentScript.src) return;
      if (typeof document.createElement !== "function") return;
      const glue = new URL("core/gazer_core_wasm.js", document.currentScript.src);
      const script = document.createElement("script");
      script.async = true;
      script.src = glue.href;
      script.onload = () => {
        try {
          const bindgen = globalThis.wasm_bindgen;
          if (typeof bindgen !== "function") return;
          Promise.resolve(bindgen()).then(() => {
            attachCore(bindgen);
            try { global.dispatchEvent(new Event("gazer-core-ready")); } catch (_) {}
          }).catch(() => {});
        } catch (_) {}
      };
      script.onerror = () => {};
      const parent = document.head || document.documentElement || document.body;
      if (parent && typeof parent.appendChild === "function") parent.appendChild(script);
    } catch (_) {}
  }

  function isLetter(ch) {
    return !!ch && ch.toLowerCase() !== ch.toUpperCase();
  }

  function isLetterOrNumber(ch) {
    return isLetter(ch) || (!!ch && /\p{N}/u.test(ch));
  }

  function isSpace(ch) {
    return !!ch && /\s/u.test(ch);
  }

  function sentenceEnd(ch) {
    return ch === "." || ch === "?" || ch === "!";
  }

  function stuckPunct(ch) {
    return ch === "." || ch === "," || ch === ";" || ch === ":" || ch === "?" || ch === "!";
  }

  function wordChar(ch) {
    return isLetterOrNumber(ch) || ch === "'" || ch === "\u2019";
  }

  function closer(ch) {
    return isSpace(ch) || ch === "'" || ch === "\u2019" || stuckPunct(ch);
  }

  function atSentenceStart(text, caret) {
    let i = caret;
    while (i > 0 && isSpace(text[i - 1])) i--;
    if (i <= 0) return true;
    return sentenceEnd(text[i - 1]);
  }

  function letterStart(text, end) {
    let i = end;
    while (i > 0 && isLetter(text[i - 1])) i--;
    return i;
  }

  function allLower(word) {
    if (!word) return false;
    for (let i = 0; i < word.length; i++) {
      const ch = word[i];
      if (!isLetter(ch) || ch !== ch.toLowerCase()) return false;
    }
    return true;
  }

  function titleCase(word) {
    if (!word || !isLetter(word[0]) || word[0] !== word[0].toUpperCase()) return false;
    for (let i = 1; i < word.length; i++) {
      const ch = word[i];
      if (!isLetter(ch) || ch !== ch.toLowerCase()) return false;
    }
    return true;
  }

  function capitalize(word) {
    if (!word) return "";
    return word[0].toUpperCase() + word.slice(1);
  }

  function wantsCapital(text, tokenStart, word, isProper) {
    if (!allLower(word)) return false;
    if (word === "i" || atSentenceStart(text, tokenStart)) return true;
    return word.length >= 3 && typeof isProper === "function" && !!isProper(word);
  }

  /**
   * Desktop phrase auto-type. `apply` false means insert or delete one character.
   * `isProper` receives the lowercase lexicon form.
   */
  /** Shared proper-name list. False until the wasm module has loaded. */
  function isProperName(word) {
    if (!coreReady()) return false;
    return !!coreApi.isProperName(String(word || ""));
  }

  function planPhraseInsert(text, caret, ch, isProper) {
    if (coreReady()) {
      return coreApi.planPhraseInsert(
        text == null ? "" : String(text),
        caret,
        ch == null ? "" : String(ch),
        isProper
      );
    }
    return planPhraseInsertJs(text, caret, ch, isProper);
  }

  function planPhraseInsertJs(text, caret, ch, isProper) {
    const src = String(text || "");
    const out = { apply: false, start: 0, end: 0, text: "", caret: caret, punctUndo: false };
    if (caret < 0 || caret > src.length || !ch || String(ch).length !== 1) return out;
    const mark = String(ch);
    const hit = (start, replacement, punctUndo) => {
      out.apply = true;
      out.start = start;
      out.end = caret;
      out.text = replacement;
      out.caret = start + replacement.length;
      out.punctUndo = !!punctUndo;
    };
    const wordAt = letterStart(src, caret);
    const word = src.slice(wordAt, caret);
    if (stuckPunct(mark) && caret >= 2 && isSpace(src[caret - 1]) && wordChar(src[caret - 2])) {
      const nameAt = letterStart(src, caret - 1);
      const name = src.slice(nameAt, caret - 1);
      const pulled = mark + " ";
      if (wantsCapital(src, nameAt, name, isProper)) hit(nameAt, capitalize(name) + pulled, true);
      else hit(caret - 1, pulled, true);
      return out;
    }
    if (mark === " " && word.toLowerCase() === "im") {
      hit(wordAt, "I'm ", false);
      return out;
    }
    if ((mark === " " || mark === "'" || stuckPunct(mark)) && wantsCapital(src, wordAt, word, isProper)) {
      hit(wordAt, capitalize(word) + mark, false);
    }
    return out;
  }

  function planPhraseBackspace(text, caret, punctUndo, isProper) {
    if (coreReady()) {
      return coreApi.planPhraseBackspace(
        text == null ? "" : String(text),
        caret,
        !!punctUndo,
        isProper
      );
    }
    return planPhraseBackspaceJs(text, caret, punctUndo, isProper);
  }

  function planPhraseBackspaceJs(text, caret, punctUndo, isProper) {
    const src = String(text || "");
    const out = { apply: false, start: 0, end: 0, text: "", caret: caret, punctUndo: false };
    if (caret <= 0 || caret > src.length) return out;
    if (punctUndo && caret >= 2 && isSpace(src[caret - 1]) && stuckPunct(src[caret - 2])
        && (caret < 3 || wordChar(src[caret - 3]))) {
      out.apply = true;
      out.start = caret - 2;
      out.end = caret;
      out.text = " ";
      out.caret = caret - 1;
      return out;
    }
    if (!closer(src[caret - 1])) return out;
    const tokenEnd = caret - 1;
    const start = letterStart(src, tokenEnd);
    const word = src.slice(start, tokenEnd);
    if (!titleCase(word)) return out;
    const lower = word.toLowerCase();
    if (!wantsCapital(src, start, lower, isProper)) return out;
    out.apply = true;
    out.start = start;
    out.end = caret;
    out.text = lower;
    out.caret = start + lower.length;
    return out;
  }

  /**
   * Display field helpers: caret, chips, tags, insert/delete, undo/redo history.
   * d.setText is the raw paint path (no history). Use commitText for tracked edits.
   * @param {{
   *   displayInput: HTMLTextAreaElement,
   *   getText: () => string,
   *   setText: (val: string, caret?: number) => void,
   *   focusDisplayInput: () => void,
   *   announceLive: (msg: string) => void,
   *   openModal: (id: string) => void,
   *   closeModals: () => void,
   *   isFeatMessageWords: () => boolean,
   *   getSavedSelection: () => { start: number|null, end: number|null },
   *   setSavedSelection: (sel: { start: number|null, end: number|null }) => void,
   *   getCurrentFontSize?: () => number,
   *   onAfterAutosize?: () => void,
   *   insertChunk?: (chunk: string) => void,
   *   canInsertTag?: () => boolean
   * }} deps
   */
  function createDisplay(deps) {
    const d = deps || {};
    for (const key of [
      "displayInput", "getText", "setText", "focusDisplayInput", "announceLive",
      "openModal", "closeModals", "isFeatMessageWords",
      "getSavedSelection", "setSavedSelection"
    ]) {
      if (d[key] === undefined || d[key] === null) {
        throw new Error(`AacCompose.createDisplay missing required dep: ${key}`);
      }
    }

    const displayInput = d.displayInput;
    let savedTagsList = [];
    let savedTagsInputTimer = null;

    // ---- Undo / redo (owns history; raw paint stays d.setText) ----
    const HISTORY_LIMIT = 80;
    /** @type {{ text: string, caret: number }[]} */
    let undoStack = [];
    /** @type {{ text: string, caret: number }[]} */
    let redoStack = [];
    let knownText = displayInput ? String(displayInput.value || "") : "";
    let caretBeforeNative = 0;
    let applyQuiet = false;
    /** Coalesce rapid native typing into one undo step. */
    let lastNativeKind = "";
    let lastNativeAt = 0;
    const NATIVE_COALESCE_MS = 800;

    function readCaret() {
      try {
        if (typeof displayInput.selectionStart === "number") return displayInput.selectionStart;
      } catch (_) {}
      const saved = d.getSavedSelection() || {};
      if (saved.start != null && Number.isFinite(saved.start)) return saved.start;
      return d.getText().length;
    }

    function pushUndo(prev) {
      if (!prev) return;
      const last = undoStack[undoStack.length - 1];
      if (last && last.text === prev.text) return;
      undoStack.push(prev);
      if (undoStack.length > HISTORY_LIMIT) undoStack.shift();
      redoStack = [];
    }

    function saveNativeSelection() {
      try {
        d.setSavedSelection({
          start: displayInput.selectionStart,
          end: displayInput.selectionEnd
        });
      } catch (_) {}
    }

    /**
     * Tracked text mutation. Prefer this over d.setText for user edits.
     * @param {string} val
     * @param {number} [caret]
     * @param {{ skipHistory?: boolean }} [opts]
     */
    function commitText(val, caret, opts) {
      const next = val == null ? "" : String(val);
      const skip = !!(opts && opts.skipHistory);
      if (!skip && knownText !== next) {
        pushUndo({ text: knownText, caret: readCaret() });
        lastNativeKind = "";
      }
      applyQuiet = true;
      try {
        const pos = caret == null ? next.length : caret;
        d.setText(next, pos);
        knownText = next;
      } finally {
        applyQuiet = false;
      }
    }

    function resetHistory() {
      undoStack = [];
      redoStack = [];
      knownText = d.getText();
      lastNativeKind = "";
    }

    function noteNativeBeforeEdit() {
      caretBeforeNative = readCaret();
    }

    /**
     * @param {InputEvent|Event} [e]
     */
    function onNativeInput(e) {
      if (applyQuiet) return;
      // Mid-IME: wait for compositionend / final input.
      if (e && e.isComposing) return;
      try {
        if (displayInput && displayInput.composing) return;
      } catch (_) {}

      const next = d.getText();
      if (next === knownText) return;

      const now = Date.now();
      const grew =
        next.length > knownText.length
        && next.slice(0, knownText.length) === knownText;
      const shrunk =
        next.length < knownText.length
        && knownText.slice(0, next.length) === next;

      // Coalesce rapid insert bursts (one undo for a word typed quickly).
      if (
        grew
        && lastNativeKind === "insert"
        && now - lastNativeAt < NATIVE_COALESCE_MS
      ) {
        knownText = next;
        lastNativeAt = now;
        saveNativeSelection();
        return;
      }

      pushUndo({ text: knownText, caret: caretBeforeNative });
      if (grew) lastNativeKind = "insert";
      else if (shrunk) lastNativeKind = "delete";
      else lastNativeKind = "other";
      lastNativeAt = now;
      knownText = next;
      saveNativeSelection();
    }

    function undo() {
      if (!undoStack.length) return false;
      const cur = { text: d.getText(), caret: readCaret() };
      const prev = undoStack.pop();
      redoStack.push(cur);
      commitText(prev.text, prev.caret, { skipHistory: true });
      d.focusDisplayInput();
      return true;
    }

    function redo() {
      if (!redoStack.length) return false;
      const cur = { text: d.getText(), caret: readCaret() };
      const next = redoStack.pop();
      undoStack.push(cur);
      if (undoStack.length > HISTORY_LIMIT) undoStack.shift();
      commitText(next.text, next.caret, { skipHistory: true });
      d.focusDisplayInput();
      return true;
    }

    function selectAll() {
      try {
        displayInput.focus({ preventScroll: true });
        const len = d.getText().length;
        displayInput.setSelectionRange(0, len);
        d.setSavedSelection({ start: 0, end: len });
      } catch (_) {
        try {
          displayInput.focus();
          displayInput.select();
        } catch (__) {}
      }
    }

    function deselect() {
      try {
        const len = d.getText().length;
        displayInput.focus({ preventScroll: true });
        displayInput.setSelectionRange(len, len);
        d.setSavedSelection({ start: len, end: len });
      } catch (_) {}
    }

    async function clipboard(op) {
      const text = d.getText();
      const { start, end } = getDisplayCaretRange();
      const a = Math.min(start, end);
      const b = Math.max(start, end);
      if (op === "copy" || op === "cut") {
        const slice = a !== b ? text.slice(a, b) : text;
        if (slice && navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(slice).catch(() => {});
        }
        if (op === "cut" && a !== b) commitText(text.slice(0, a) + text.slice(b), a);
      } else if (op === "paste" && navigator.clipboard?.readText) {
        const clip = await navigator.clipboard.readText().catch(() => "");
        if (!clip) return;
        if (typeof d.insertChunk === "function") d.insertChunk(clip);
        else {
          const next = text.slice(0, a) + clip + text.slice(b);
          commitText(next, a + clip.length);
        }
      }
    }

    function tokenizeDisplayWords(text) {
      if (coreReady()) {
        const tokens = coreApi.tokenizeDisplayWords(text == null ? "" : String(text));
        const out = [];
        const n = tokens && typeof tokens.length === "number" ? tokens.length : 0;
        for (let i = 0; i < n; i++) {
          const t = tokens[i] || {};
          out.push({
            text: t.text == null ? "" : String(t.text),
            start: t.start,
            end: t.end
          });
        }
        return out;
      }
      const tokens = [];
      const re = new RegExp(WORD_TOKEN_RE.source, "g");
      let m;
      while ((m = re.exec(String(text || ""))) !== null) {
        tokens.push({ text: m[0], start: m.index, end: m.index + m[0].length });
      }
      return tokens;
    }

    function removeDisplayWordAt(index) {
      const text = d.getText();
      const tokens = tokenizeDisplayWords(text);
      if (index < 0 || index >= tokens.length) return;
      if (coreReady()) {
        const edit = coreApi.removeToken(text == null ? "" : String(text), index);
        if (!edit || edit.text == null) return;
        const next = String(edit.text);
        const caret = Number.isFinite(Number(edit.caret)) ? Number(edit.caret) : next.length;
        commitText(next, caret);
        d.announceLive("Removed " + tokens[index].text);
        d.focusDisplayInput();
        return;
      }
      const t = tokens[index];
      let start = t.start;
      let end = t.end;
      if (end < text.length && /\s/.test(text[end])) end += 1;
      else if (start > 0 && /\s/.test(text[start - 1])) start -= 1;
      const next = text.slice(0, start) + text.slice(end);
      commitText(next, Math.min(start, next.length));
      d.announceLive(`Removed ${t.text}`);
      d.focusDisplayInput();
    }

    function syncComposeStrip() {
      const strip = document.getElementById("compose-strip");
      const chips = document.getElementById("compose-chips");
      if (!strip || !chips) return;
      chips.innerHTML = "";
      if (!d.isFeatMessageWords()) {
        strip.classList.remove("has-items");
        strip.classList.remove("has-audio");
        return;
      }
      const tokens = tokenizeDisplayWords(d.getText());
      if (!tokens.length) {
        strip.classList.remove("has-items");
        return;
      }
      strip.classList.add("has-items");
      tokens.forEach((tok, i) => {
        const chip = document.createElement("div");
        chip.className = "compose-chip";
        chip.setAttribute("role", "listitem");
        const textEl = document.createElement("span");
        textEl.className = "compose-chip-text";
        textEl.textContent = tok.text;
        const removeBtn = document.createElement("button");
        removeBtn.type = "button";
        removeBtn.className = "compose-chip-remove";
        removeBtn.title = "Remove word";
        removeBtn.setAttribute("aria-label", "Remove " + tok.text);
        const removeIcon = document.createElement("span");
        removeIcon.className = "material-symbols-outlined";
        removeIcon.textContent = "close";
        removeBtn.appendChild(removeIcon);
        chip.append(textEl, removeBtn);
        removeBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          removeDisplayWordAt(i);
        });
        chips.appendChild(chip);
      });
    }

    function getDisplayCaretRange() {
      const len = d.getText().length;
      if (document.activeElement === displayInput && typeof displayInput.selectionStart === "number") {
        return {
          start: displayInput.selectionStart,
          end: typeof displayInput.selectionEnd === "number"
            ? displayInput.selectionEnd
            : displayInput.selectionStart
        };
      }
      const saved = d.getSavedSelection() || {};
      let start = saved.start;
      let end = saved.end;
      if (start == null || !Number.isFinite(start)) start = len;
      if (end == null || !Number.isFinite(end)) end = start;
      start = Math.max(0, Math.min(start, len));
      end = Math.max(0, Math.min(end, len));
      return { start, end };
    }

    function padInsertAgainstNeighbors(text, start, end, insert) {
      let piece = insert == null ? "" : String(insert);
      if (coreReady()) {
        const src = text == null ? "" : String(text);
        const a = Number(start);
        const b = Number(end);
        // gazer_core::pad_insert pads at one caret. Collapse a selection
        // first so the neighbor after the range is the character at `end`.
        if (Number.isFinite(a) && Number.isFinite(b) && a !== b) {
          const lo = a < b ? a : b;
          const hi = a > b ? a : b;
          return coreApi.padInsert(src.slice(0, lo) + src.slice(hi), lo, piece);
        }
        return coreApi.padInsert(src, Number.isFinite(a) ? a : 0, piece);
      }
      if (!piece) return piece;
      const before = start > 0 ? text[start - 1] : "";
      const after = end < text.length ? text[end] : "";
      if (before && !/\s/.test(before) && !/^\s/.test(piece)) piece = ` ${piece}`;
      if (after && !/\s/.test(after) && !/\s$/.test(piece)) piece = `${piece} `;
      return piece;
    }

    function insertTextAtDisplayCaret(raw) {
      const insert = raw == null ? "" : String(raw);
      if (!insert) {
        d.focusDisplayInput();
        return;
      }
      const text = d.getText();
      const { start, end } = getDisplayCaretRange();
      const padded = padInsertAgainstNeighbors(text, start, end, insert);
      const next = text.substring(0, start) + padded + text.substring(end);
      const newCaret = start + padded.length;
      commitText(next, newCaret);
      d.focusDisplayInput();
    }

    function deleteWholeWordBeforeCaret() {
      const text = d.getText();
      const { start, end } = getDisplayCaretRange();
      if (start !== end) {
        commitText(text.substring(0, start) + text.substring(end), start);
        d.focusDisplayInput();
        return;
      }
      if (coreReady()) {
        const edit = coreApi.deleteWordBefore(text == null ? "" : String(text), start);
        const next = edit && edit.text != null ? String(edit.text) : String(text || "");
        const caret = edit && Number.isFinite(Number(edit.caret)) ? Number(edit.caret) : start;
        if (next !== text || caret !== start) commitText(next, caret);
        d.focusDisplayInput();
        return;
      }
      if (start <= 0) {
        d.focusDisplayInput();
        return;
      }
      let i = start;
      while (i > 0 && /\s/.test(text[i - 1])) i--;
      while (i > 0 && !/\s/.test(text[i - 1])) i--;
      commitText(text.substring(0, i) + text.substring(start), i);
      d.focusDisplayInput();
    }

    function readSavedTags() {
      if (typeof d.listSavedTags === "function") {
        const listed = d.listSavedTags();
        if (Array.isArray(listed)) return listed.slice();
      }
      return savedTagsList.slice();
    }

    function persistSavedTags(tags) {
      const incoming = Array.isArray(tags) ? tags.slice() : [];
      if (typeof d.persistSavedTags === "function") d.persistSavedTags(incoming);
      savedTagsList = readSavedTags();
    }

    function tagsListToText(tags) {
      return (tags || []).join(", ");
    }

    function renderTagInsertGrid(tags) {
      const grid = document.getElementById("tag-insert-grid");
      if (!grid) return;
      grid.innerHTML = "";
      const list = Array.isArray(tags) ? tags : [];
      if (list.length === 0) {
        grid.innerHTML = `<div class="tag-insert-empty">No saved tags. Add some below (comma-separated).</div>`;
        return;
      }
      list.forEach((tag) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "tag-insert-btn";
        btn.textContent = tag;
        btn.title = `Insert [${tag}]`;
        btn.addEventListener("click", () => {
          insertBracketTag(tag);
          d.closeModals();
        });
        grid.appendChild(btn);
      });
    }

    function openTagInsertModal() {
      if (typeof d.canInsertTag === "function" && !d.canInsertTag()) return;
      savedTagsList = readSavedTags();
      const savedInput = document.getElementById("saved-tags-input");
      if (savedInput) savedInput.value = tagsListToText(savedTagsList);
      renderTagInsertGrid(savedTagsList);
      const customInput = document.getElementById("insert-tag-input");
      if (customInput) customInput.value = "";
      d.openModal("tag-insert-modal");
      requestAnimationFrame(() => {
        const el = document.getElementById("insert-tag-input");
        if (!el) return;
        try {
          el.focus({ preventScroll: true });
          el.select();
        } catch (_) {
          try { el.focus(); } catch (__) {}
        }
      });
    }

    function onSavedTagsInputChange() {
      const input = document.getElementById("saved-tags-input");
      if (!input) return;
      const tags = parseTagsList(input.value);
      renderTagInsertGrid(tags);
      clearTimeout(savedTagsInputTimer);
      savedTagsInputTimer = setTimeout(() => {
        persistSavedTags(tags);
        renderTagInsertGrid(savedTagsList);
      }, 250);
    }

    function insertBracketTag(rawOverride) {
      const insertInput = document.getElementById("insert-tag-input");
      const raw = (rawOverride != null ? String(rawOverride) : (insertInput?.value || "")).trim();
      if (!raw) return;
      insertTextAtDisplayCaret(`[${raw}]`);
    }

    function syncSpeakClearToDisplayHeight() {
      if (!displayInput) return;
      const styles = getComputedStyle(displayInput);
      const padY = (parseFloat(styles.paddingTop) || 0) + (parseFloat(styles.paddingBottom) || 0);
      let lineH = parseFloat(styles.lineHeight);
      if (!Number.isFinite(lineH) || styles.lineHeight === "normal") {
        const fontSize = typeof d.getCurrentFontSize === "function" ? d.getCurrentFontSize() : 28;
        lineH = fontSize * 1.35;
      }
      const size = Math.max(36, Math.min(52, Math.ceil(lineH + padY)));
      document.documentElement.style.setProperty("--display-ctrl-size", `${size}px`);
    }

    function autosizeDisplayInput() {
      if (!displayInput) return;
      syncSpeakClearToDisplayHeight();
      /* Height comes from the compose row, which fills the gap under the board. */
      displayInput.style.height = "";
      if (typeof d.onAfterAutosize === "function") d.onAfterAutosize();
    }

    function bind() {
      // Native hardware typing / delete that bypasses commitText
      displayInput.addEventListener("beforeinput", (e) => {
        if (e && e.inputType === "deleteContentBackward" && !e.isComposing
            && typeof d.composeBackspace === "function") {
          e.preventDefault();
          d.composeBackspace();
          return;
        }
        noteNativeBeforeEdit();
      });
      displayInput.addEventListener("input", (e) => onNativeInput(e));
      displayInput.addEventListener("compositionend", () => {
        // Final composed string may not re-fire a meaningful history step if we skipped mid-IME.
        noteNativeBeforeEdit();
        onNativeInput({ isComposing: false });
      });
      displayInput.addEventListener("keydown", (e) => {
        if (!e.metaKey && !e.ctrlKey && (e.key === "Backspace" || e.key === "Delete")) {
          noteNativeBeforeEdit();
        }
      });

      document.getElementById("saved-tags-input")?.addEventListener("input", onSavedTagsInputChange);
      document.getElementById("saved-tags-input")?.addEventListener("change", () => {
        const input = document.getElementById("saved-tags-input");
        if (!input) return;
        persistSavedTags(parseTagsList(input.value));
        input.value = tagsListToText(savedTagsList);
        renderTagInsertGrid(savedTagsList);
      });
      document.getElementById("insert-tag-btn")?.addEventListener("click", () => openTagInsertModal());
      document.getElementById("insert-tag-input")?.addEventListener("keydown", (e) => {
        if (e.key !== "Enter") return;
        e.preventDefault();
        const raw = (document.getElementById("insert-tag-input")?.value || "").trim();
        if (!raw) return;
        insertBracketTag(raw);
        const customInput = document.getElementById("insert-tag-input");
        if (customInput) customInput.value = "";
        d.closeModals();
      });
    }

    return {
      tokenizeDisplayWords,
      removeDisplayWordAt,
      syncComposeStrip,
      getDisplayCaretRange,
      padInsertAgainstNeighbors,
      insertTextAtDisplayCaret,
      deleteWholeWordBeforeCaret,
      openTagInsertModal,
      insertBracketTag,
      syncSpeakClearToDisplayHeight,
      autosizeDisplayInput,
      commitText,
      resetHistory,
      undo,
      redo,
      selectAll,
      deselect,
      clipboard,
      canUndo: () => undoStack.length > 0,
      canRedo: () => redoStack.length > 0,
      bind
    };
  }

  /**
   * Actions opens the board grid over the topic buttons. Clear, Pin, and Replay
   * stay the composer icon buttons. `run("pin")` still pins from the hotkey.
   */
  function createActions(deps) {
    const d = deps || {};
    if (typeof d.runCommand !== "function") {
      throw new Error("AacCompose.createActions missing required dep: runCommand");
    }

    const composeActionsBtn = document.getElementById("compose-actions-btn");
    const panel = document.getElementById("board-actions");
    const wrap = document.getElementById("sound-canvas-wrap");

    function isOpen() {
      return !!(panel && !panel.hidden);
    }

    function paintVolume() {
      const src = document.getElementById("volume-slider");
      const mirror = document.getElementById("board-volume");
      const label = document.getElementById("board-volume-label");
      const shown = document.getElementById("val-volume");
      if (mirror && src && mirror.value !== src.value) mirror.value = src.value;
      if (label) {
        label.textContent = shown && shown.textContent ? shown.textContent : (src ? src.value : "");
      }
    }

    function setOpen(open) {
      if (!panel || !composeActionsBtn) return;
      panel.hidden = !open;
      if (wrap) wrap.classList.toggle("is-actions", !!open);
      composeActionsBtn.setAttribute("aria-expanded", open ? "true" : "false");
      if (open) paintVolume();
    }

    function run(id) {
      if (id === "new" && typeof d.clearDisplayText === "function") d.clearDisplayText();
      else if (id === "pin" && typeof d.startAssignFromDisplay === "function") d.startAssignFromDisplay();
      else if (id === "replay" && typeof d.replayLastSpeech === "function") d.replayLastSpeech();
      else if (id === "copy" && typeof d.copy === "function") d.copy();
      else if (id === "paste" && typeof d.paste === "function") d.paste();
      else d.runCommand(id);
    }

    function bind() {
      composeActionsBtn?.addEventListener("click", (e) => {
        e.stopPropagation();
        setOpen(!isOpen());
      });
      panel?.addEventListener("click", (e) => {
        const btn = e.target.closest ? e.target.closest("[data-act]") : null;
        if (!btn || !panel.contains(btn)) return;
        const act = btn.getAttribute("data-act");
        if (!act || act === "volume") return;
        e.stopPropagation();
        if (act === "close") {
          setOpen(false);
          return;
        }
        if (act === "volumeDown" || act === "volumeUp") {
          if (typeof d.stepVolume === "function") d.stepVolume(act === "volumeDown" ? -1 : 1);
          paintVolume();
          return;
        }
        if (act === "edit") {
          setOpen(false);
          if (typeof d.editBoard === "function") d.editBoard();
          return;
        }
        d.runCommand(act);
      });
      document.getElementById("board-volume")?.addEventListener("input", () => {
        const src = document.getElementById("volume-slider");
        const mirror = document.getElementById("board-volume");
        if (!src || !mirror || src.value === mirror.value) {
          paintVolume();
          return;
        }
        src.value = mirror.value;
        src.dispatchEvent(new Event("input", { bubbles: true }));
        paintVolume();
      });
      document.getElementById("volume-slider")?.addEventListener("input", paintVolume);
      const replay = () => {
        if (typeof d.replayLastSpeech === "function") d.replayLastSpeech();
      };
      document.getElementById("compose-replay-btn")?.addEventListener("click", replay);
      document.getElementById("textarea-replay-btn")?.addEventListener("click", replay);
    }

    return {
      bind,
      isOpen,
      setOpen,
      render() {},
      run
    };
  }

  /**
   * Language Control helpers. Required compose exports stay in CORE_EXPORTS so
   * an older wasm build still attaches. These call coreApi when that build
   * has the function, and the JS body otherwise (file://, tests, old wasm).
   */
  const HARPER_DIALECTS = ["American", "British", "Canadian", "Australian", "Indian"];
  const MAX_HARPER_DICTIONARY = 2000;
  const MAX_HARPER_REPLACEMENTS = 64;
  const MAX_HARPER_DICTIONARY_LINES = 5000;
  const QT_SPACE = new Set([
    0x0009, 0x000A, 0x000B, 0x000C, 0x000D,
    0x001C, 0x001D, 0x001E, 0x001F,
    0x0020, 0x00A0, 0x1680,
    0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200A,
    0x2028, 0x2029, 0x202F, 0x205F, 0x3000
  ]);
  const HARPER_LINT_GROUPS = [
    ["AvoidCurses", "Style"],
    ["BoringWords", "Style"],
    ["BoundaryError", "Punctuation"],
    ["Capitalization", "Capitalization"],
    ["CapitalizePersonalPronouns", "Capitalization"],
    ["Eggcorn", "Spelling"],
    ["EllipsisLength", "Punctuation"],
    ["Enhancement", "Style"],
    ["Formatting", "Punctuation"],
    ["LongSentences", "Style"],
    ["Malapropism", "Spelling"],
    ["Miscellaneous", "Style"],
    ["Nonstandard", "Style"],
    ["NumberSuffixCapitalization", "Capitalization"],
    ["Punctuation", "Punctuation"],
    ["QuoteSpacing", "Punctuation"],
    ["Readability", "Style"],
    ["Redundancy", "Style"],
    ["Regionalism", "Style"],
    ["RepeatedWords", "Style"],
    ["Repetition", "Style"],
    ["SentenceCapitalization", "Capitalization"],
    ["Spaces", "Punctuation"],
    ["SpellCheck", "Spelling"],
    ["SpelledNumbers", "Style"],
    ["Spelling", "Spelling"],
    ["Style", "Style"],
    ["Typo", "Spelling"],
    ["UnclosedQuotes", "Punctuation"],
    ["WrongApostrophe", "Punctuation"]
  ];

  function coreFn(name) {
    if (!coreReady() || typeof coreApi[name] !== "function") return null;
    return coreApi[name];
  }

  /** Slim button JSON for the Rust planner. Audio bytes stay on the host. */
  function buttonCorePayload(btn) {
    const payload = {
      label: btn.label || "",
      sourceText: btn.sourceText || "",
      utteranceText: btn.utteranceText || ""
    };
    if (btn.clipId) payload.clipId = btn.clipId;
    if (btn.audioData && String(btn.audioData).trim()) payload.hasAudio = true;
    if (btn.action) payload.action = btn.action;
    return JSON.stringify(payload);
  }

  function normalizeButtonAction(btn) {
    const fn = coreFn("normalizeButtonJson");
    if (!fn || !btn) return null;
    try {
      const parsed = JSON.parse(fn(buttonCorePayload(btn)));
      if (!parsed || typeof parsed !== "object" || !parsed.action || typeof parsed.action !== "object") {
        return null;
      }
      return parsed.action;
    } catch (_) {
      return null;
    }
  }

  function planButton(btn) {
    const fn = coreFn("planButtonJson");
    if (!fn || !btn) return null;
    try {
      const parsed = JSON.parse(fn(buttonCorePayload(btn)));
      if (!parsed || typeof parsed !== "object") return null;
      return parsed;
    } catch (_) {
      return null;
    }
  }

  function qtTrim(text) {
    const s = String(text || "");
    let start = 0;
    let end = s.length;
    while (start < end && QT_SPACE.has(s.charCodeAt(start))) start += 1;
    while (end > start && QT_SPACE.has(s.charCodeAt(end - 1))) end -= 1;
    return s.slice(start, end);
  }

  function wordUnit(unit) {
    if (unit === 0x27 || unit === 0x2D) return true;
    const ch = String.fromCharCode(unit);
    return /\p{L}/u.test(ch) || /\p{Nd}/u.test(ch);
  }

  function closerUnit(unit) {
    return unit === 0x20 || unit === 0x2E || unit === 0x3F || unit === 0x21;
  }

  function qtToLower(text) {
    let out = "";
    for (const ch of String(text || "")) out += ch.toLowerCase();
    return out;
  }

  function simpleLowerUnit(unit) {
    if (unit >= 0xD800 && unit <= 0xDFFF) return unit;
    const lower = String.fromCharCode(unit).toLowerCase();
    if (lower.length !== 1) return unit;
    return lower.charCodeAt(0);
  }

  function asStringList(value) {
    if (!value || typeof value.length !== "number") return [];
    const out = [];
    for (let i = 0; i < value.length; i++) out.push(value[i] == null ? "" : String(value[i]));
    return out;
  }

  function asRules(value) {
    if (!value || typeof value.length !== "number") return [];
    const out = [];
    for (let i = 0; i < value.length; i++) {
      const row = value[i] || {};
      out.push({
        from: row.from == null ? "" : String(row.from),
        to: row.to == null ? "" : String(row.to)
      });
    }
    return out;
  }

  function canonicalHarperDialect(raw) {
    const fn = coreFn("canonicalHarperDialect");
    if (fn) return String(fn(raw == null ? "" : String(raw)));
    const key = qtToLower(qtTrim(raw));
    for (let i = 0; i < HARPER_DIALECTS.length; i++) {
      if (qtToLower(HARPER_DIALECTS[i]) === key) return HARPER_DIALECTS[i];
    }
    return HARPER_DIALECTS[0];
  }

  function harperIsWordToken(text) {
    const fn = coreFn("harperIsWordToken");
    if (fn) return !!fn(text == null ? "" : String(text));
    const s = String(text || "");
    if (!s.length) return false;
    for (let i = 0; i < s.length; i++) {
      if (!wordUnit(s.charCodeAt(i))) return false;
    }
    return true;
  }

  function normalizeHarperDictionary(words) {
    const fn = coreFn("normalizeHarperDictionary");
    if (fn) return asStringList(fn(words || []));
    const out = [];
    const seen = new Set();
    const list = words && typeof words.length === "number" ? words : [];
    for (let i = 0; i < list.length; i++) {
      const word = qtToLower(qtTrim(list[i] == null ? "" : String(list[i])));
      if (!harperIsWordToken(word) || seen.has(word)) continue;
      seen.add(word);
      out.push(word);
      if (out.length >= MAX_HARPER_DICTIONARY) break;
    }
    return out;
  }

  function normalizeHarperReplacements(rules) {
    const fn = coreFn("normalizeHarperReplacements");
    if (fn) return asRules(fn(rules || []));
    const out = [];
    const seen = new Set();
    const list = rules && typeof rules.length === "number" ? rules : [];
    for (let i = 0; i < list.length; i++) {
      const row = list[i] || {};
      const from = qtTrim(row.from == null ? "" : String(row.from));
      const to = qtTrim(row.to == null ? "" : String(row.to));
      const key = qtToLower(from);
      if (!harperIsWordToken(from) || !to || seen.has(key)) continue;
      seen.add(key);
      out.push({ from, to });
      if (out.length >= MAX_HARPER_REPLACEMENTS) break;
    }
    return out;
  }

  function harperDictionaryLines(words) {
    const fn = coreFn("harperDictionaryLines");
    if (fn) return asStringList(fn(words || []));
    const out = [];
    const seen = new Set();
    const list = words && typeof words.length === "number" ? words : [];
    const push = (units) => {
      if (!units.length || out.length >= MAX_HARPER_DICTIONARY_LINES) {
        units.length = 0;
        return;
      }
      const text = String.fromCharCode.apply(null, units);
      units.length = 0;
      if (!text || seen.has(text)) return;
      seen.add(text);
      out.push(text);
    };
    for (let i = 0; i < list.length && out.length < MAX_HARPER_DICTIONARY_LINES; i++) {
      const raw = list[i] == null ? "" : String(list[i]);
      const token = [];
      for (let u = 0; u < raw.length; u++) {
        const unit = raw.charCodeAt(u);
        if (wordUnit(unit)) token.push(simpleLowerUnit(unit));
        else push(token);
      }
      push(token);
    }
    return out;
  }

  function harperOpenToken(phrase, caret) {
    const fn = coreFn("harperOpenToken");
    if (fn) {
      const hit = fn(phrase == null ? "" : String(phrase), caret) || {};
      if (!hit.open) return { open: false, start: 0, end: 0 };
      return { open: true, start: hit.start | 0, end: hit.end | 0 };
    }
    const src = String(phrase || "");
    const n = src.length;
    let at = caret | 0;
    if (at < 0) at = 0;
    if (at > n) at = n;
    let i = 0;
    while (i < n) {
      if (!wordUnit(src.charCodeAt(i))) {
        i += 1;
        continue;
      }
      const wordStart = i;
      while (i < n && wordUnit(src.charCodeAt(i))) i += 1;
      const wordEnd = i;
      const inside = at > wordStart && at < wordEnd;
      const unfinished = at === wordEnd && (wordEnd === n || !closerUnit(src.charCodeAt(wordEnd)));
      if (inside || unfinished) return { open: true, start: wordStart, end: wordEnd };
    }
    return { open: false, start: 0, end: 0 };
  }

  function matchHarperAutoReplace(phrase, caret, inserted, rules) {
    const fn = coreFn("matchHarperAutoReplace");
    if (fn) {
      const hit = fn(
        phrase == null ? "" : String(phrase),
        caret,
        inserted == null ? "" : String(inserted),
        rules || []
      ) || {};
      if (!hit.matched) return { matched: false, start: 0, end: 0, text: "" };
      return {
        matched: true,
        start: hit.start | 0,
        end: hit.end | 0,
        text: hit.text == null ? "" : String(hit.text)
      };
    }
    const mark = String(inserted || "");
    if (mark.length !== 1 || !closerUnit(mark.charCodeAt(0))) {
      return { matched: false, start: 0, end: 0, text: "" };
    }
    const src = String(phrase || "");
    const at = caret | 0;
    if (at < 0 || at > src.length) return { matched: false, start: 0, end: 0, text: "" };
    let start = at;
    while (start > 0 && wordUnit(src.charCodeAt(start - 1))) start -= 1;
    if (start === at) return { matched: false, start: 0, end: 0, text: "" };
    const token = qtToLower(src.slice(start, at));
    const list = rules && typeof rules.length === "number" ? rules : [];
    let best = null;
    let bestLen = -1;
    for (let i = 0; i < list.length; i++) {
      const row = list[i] || {};
      const from = row.from == null ? "" : String(row.from);
      const to = qtTrim(row.to == null ? "" : String(row.to));
      if (!harperIsWordToken(from) || !to) continue;
      if (qtToLower(from) !== token) continue;
      if (!best || from.length > bestLen) {
        best = { to };
        bestLen = from.length;
      }
    }
    if (!best) return { matched: false, start: 0, end: 0, text: "" };
    return { matched: true, start, end: at, text: best.to + mark };
  }

  function harperLintGroup(kindOrRule) {
    const fn = coreFn("harperLintGroup");
    if (fn) return String(fn(kindOrRule == null ? "" : String(kindOrRule)));
    const key = qtToLower(qtTrim(kindOrRule));
    for (let i = 0; i < HARPER_LINT_GROUPS.length; i++) {
      if (qtToLower(HARPER_LINT_GROUPS[i][0]) === key) return HARPER_LINT_GROUPS[i][1];
    }
    return "Grammar";
  }

  function harperGroupEnabled(group, filter) {
    const fn = coreFn("harperGroupEnabled");
    if (fn) return !!fn(group == null ? "" : String(group), filter || {});
    const name = String(group || "");
    const flags = {
      Spelling: "spelling",
      Grammar: "grammar",
      Capitalization: "capitalization",
      Punctuation: "punctuation",
      Style: "style"
    };
    const key = flags[name];
    if (!key) return false;
    const defaults = {
      spelling: true,
      grammar: true,
      capitalization: true,
      punctuation: true,
      style: false
    };
    if (!filter || filter[key] == null) return defaults[key];
    return !!filter[key];
  }

  global.AacCompose = {
    createDisplay,
    createActions,
    planPhraseInsert,
    planPhraseBackspace,
    isProperName,
    canonicalHarperDialect,
    harperIsWordToken,
    normalizeHarperDictionary,
    normalizeHarperReplacements,
    harperDictionaryLines,
    harperOpenToken,
    matchHarperAutoReplace,
    harperLintGroup,
    harperGroupEnabled,
    normalizeButtonAction,
    planButton,
    coreReady,
    attachCore,
    setCoreEnabled
  };

  bootCore();
})(typeof window !== "undefined" ? window : globalThis);
