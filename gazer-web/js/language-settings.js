/**
 * Language Control settings for the speak page.
 * Abbreviations expand through AacCompose.matchHarperAutoReplace.
 * Checker underlines and the suggestion strip live in harper-ui.js.
 */
(function (root, factory) {
  "use strict";
  const api = factory(root);
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  root.AacLanguage = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  const KEY_ENABLED = "aac_harper_enabled";
  const KEY_DIALECT = "aac_harper_dialect";
  const KEY_REPLACEMENTS = "aac_harper_replacements";
  const KEY_DICTIONARY = "aac_harper_dictionary";
  const MAX_REPLACEMENTS = 64;
  const MAX_DICTIONARY = 2000;
  const FILTERS = {
    spelling: { key: "aac_harper_spelling", fallback: true },
    grammar: { key: "aac_harper_grammar", fallback: true },
    capitalization: { key: "aac_harper_capitalization", fallback: true },
    punctuation: { key: "aac_harper_punctuation", fallback: true },
    style: { key: "aac_harper_style", fallback: false }
  };

  const listeners = [];

  function composeApi() {
    return root.AacCompose || null;
  }

  function storage() {
    try {
      return root.localStorage || null;
    } catch (_) {
      return null;
    }
  }

  function lsGet(key) {
    const ls = storage();
    if (!ls) return null;
    try {
      return ls.getItem(key);
    } catch (_) {
      return null;
    }
  }

  function lsSet(key, value) {
    const ls = storage();
    if (!ls) return;
    try {
      ls.setItem(key, value);
    } catch (_) {}
  }

  function readJson(key) {
    const raw = lsGet(key);
    if (raw == null || raw === "") return null;
    try {
      return JSON.parse(raw);
    } catch (_) {
      return null;
    }
  }

  function readBool(key, fallback) {
    const raw = lsGet(key);
    if (raw == null || raw === "") return fallback;
    return raw === "1" || raw === "true";
  }

  function copyRules(rules) {
    const out = [];
    const list = rules && typeof rules.length === "number" ? rules : [];
    for (let i = 0; i < list.length; i++) {
      const row = list[i] || {};
      out.push({
        from: row.from == null ? "" : String(row.from),
        to: row.to == null ? "" : String(row.to)
      });
    }
    return out;
  }

  function copyWords(words) {
    const out = [];
    const list = words && typeof words.length === "number" ? words : [];
    for (let i = 0; i < list.length; i++) out.push(list[i] == null ? "" : String(list[i]));
    return out;
  }

  function readReplacements() {
    const raw = readJson(KEY_REPLACEMENTS);
    const rows = Array.isArray(raw) ? raw : [];
    const api = composeApi();
    if (api && typeof api.normalizeHarperReplacements === "function") {
      return copyRules(api.normalizeHarperReplacements(rows));
    }
    return [];
  }

  function readDictionary() {
    const raw = readJson(KEY_DICTIONARY);
    const words = Array.isArray(raw) ? raw : [];
    const api = composeApi();
    if (api && typeof api.normalizeHarperDictionary === "function") {
      return copyWords(api.normalizeHarperDictionary(words));
    }
    return [];
  }

  function writeReplacements(items) {
    lsSet(KEY_REPLACEMENTS, JSON.stringify(copyRules(items)));
    emit();
  }

  function writeDictionary(items) {
    lsSet(KEY_DICTIONARY, JSON.stringify(copyWords(items)));
    emit();
  }

  function emit() {
    const snapshot = listeners.slice();
    for (let i = 0; i < snapshot.length; i++) {
      try {
        snapshot[i]();
      } catch (_) {}
    }
  }

  function getSettings() {
    const api = composeApi();
    const stored = lsGet(KEY_DIALECT);
    const dialect = api && typeof api.canonicalHarperDialect === "function"
      ? api.canonicalHarperDialect(stored == null ? "" : String(stored))
      : "American";
    const filter = {};
    Object.keys(FILTERS).forEach((name) => {
      filter[name] = readBool(FILTERS[name].key, FILTERS[name].fallback);
    });
    return {
      enabled: readBool(KEY_ENABLED, true),
      dialect,
      spelling: filter.spelling,
      grammar: filter.grammar,
      capitalization: filter.capitalization,
      punctuation: filter.punctuation,
      style: filter.style,
      replacements: readReplacements(),
      dictionary: readDictionary()
    };
  }

  function setEnabled(on) {
    lsSet(KEY_ENABLED, on ? "1" : "0");
    emit();
  }

  function setDialect(name) {
    const api = composeApi();
    const canon = api && typeof api.canonicalHarperDialect === "function"
      ? api.canonicalHarperDialect(name == null ? "" : String(name))
      : "American";
    lsSet(KEY_DIALECT, canon);
    emit();
  }

  function setFilterFlag(key, on) {
    const spec = FILTERS[key];
    if (!spec) return false;
    lsSet(spec.key, on ? "1" : "0");
    emit();
    return true;
  }

  function fail(error, items) {
    return { ok: false, error, items: copyRules(items) };
  }

  function failWord(error, items) {
    return { ok: false, error, items: copyWords(items) };
  }

  function sameShortForm(probe, a, b) {
    const left = probe([{ from: a, to: "x" }]);
    const right = probe([{ from: b, to: "y" }]);
    if (!left || !left.length || !right || !right.length) return false;
    const merged = probe([
      { from: left[0].from, to: "x" },
      { from: right[0].from, to: "y" }
    ]);
    return !merged || merged.length < 2;
  }

  function addReplacement(from, to) {
    const current = readReplacements();
    const api = composeApi();
    const probe = api && api.normalizeHarperReplacements;
    if (typeof probe !== "function") {
      return fail("Type a short form with no spaces", current);
    }
    const fromRows = probe([{ from: from == null ? "" : String(from), to: "x" }]);
    if (!fromRows || !fromRows.length) return fail("Type a short form with no spaces", current);
    const kept = probe([{ from: fromRows[0].from, to: to == null ? "" : String(to) }]);
    if (!kept || !kept.length) return fail("Type the expansion", current);
    for (let i = 0; i < current.length; i++) {
      if (sameShortForm(probe, current[i].from, kept[0].from)) {
        return fail("That abbreviation is already in the list", current);
      }
    }
    if (current.length >= MAX_REPLACEMENTS) return fail("The abbreviation list is full", current);
    const items = copyRules(probe(current.concat([kept[0]])));
    writeReplacements(items);
    return { ok: true, items };
  }

  function removeReplacement(from) {
    const api = composeApi();
    const probe = api && api.normalizeHarperReplacements;
    const current = readReplacements();
    const next = current.filter((row) => {
      if (typeof probe !== "function") return String(row.from) !== String(from || "");
      return !sameShortForm(probe, row.from, from == null ? "" : String(from));
    });
    if (next.length !== current.length) writeReplacements(next);
    return copyRules(next);
  }

  function addDictionaryWord(word) {
    const current = readDictionary();
    const api = composeApi();
    const norm = api && api.normalizeHarperDictionary;
    if (typeof norm !== "function") return failWord("Type one word", current);
    const one = norm([word == null ? "" : String(word)]);
    if (!one || !one.length) return failWord("Type one word", current);
    const token = String(one[0]);
    if (current.indexOf(token) >= 0) return failWord("That word is already ignored", current);
    if (current.length >= MAX_DICTIONARY) return failWord("The ignore list is full", current);
    const items = copyWords(norm(current.concat([token])));
    if (items.length === current.length) return failWord("That word is already ignored", current);
    writeDictionary(items);
    return { ok: true, items };
  }

  function removeDictionaryWord(word) {
    const api = composeApi();
    const norm = api && api.normalizeHarperDictionary;
    const current = readDictionary();
    const token = typeof norm === "function" ? norm([word == null ? "" : String(word)]) : [];
    const key = token && token.length ? String(token[0]) : "";
    if (!key) return copyWords(current);
    const next = current.filter((have) => have !== key);
    if (next.length !== current.length) writeDictionary(next);
    return copyWords(next);
  }

  function matchAutoReplace(phrase, caret, inserted) {
    const api = composeApi();
    const empty = { matched: false, start: 0, end: 0, text: "" };
    if (!api || typeof api.matchHarperAutoReplace !== "function") return empty;
    const hit = api.matchHarperAutoReplace(
      phrase == null ? "" : String(phrase),
      caret,
      inserted == null ? "" : String(inserted),
      readReplacements()
    ) || {};
    if (!hit.matched) return empty;
    return {
      matched: true,
      start: hit.start | 0,
      end: hit.end | 0,
      text: hit.text == null ? "" : String(hit.text)
    };
  }

  function subscribe(fn) {
    if (typeof fn !== "function") return function () {};
    listeners.push(fn);
    return function () {
      const index = listeners.indexOf(fn);
      if (index >= 0) listeners.splice(index, 1);
    };
  }

  return {
    KEY_ENABLED,
    KEY_DIALECT,
    KEY_REPLACEMENTS,
    KEY_DICTIONARY,
    FILTERS,
    getSettings,
    setEnabled,
    setDialect,
    setFilterFlag,
    addReplacement,
    removeReplacement,
    addDictionaryWord,
    removeDictionaryWord,
    matchAutoReplace,
    subscribe
  };
});
