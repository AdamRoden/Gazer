/**
 * Voices: filters, panel DOM, and controller (model select, catalogs).
 * ElevenLabs API key lifecycle lives in AacElevenKey.
 * Exposes AacVoicesFilters, AacVoicesPanel, AacVoicesController, AacVoicesUi.
 */
(function (global) {
  "use strict";

  // ========== FILTERS ==========
  const LANG_NAME_TO_CODE = {
    english: "en", spanish: "es", french: "fr", german: "de",
    italian: "it", portuguese: "pt", polish: "pl", dutch: "nl",
    chinese: "zh", japanese: "ja", korean: "ko", arabic: "ar",
    hindi: "hi", russian: "ru"
  };

  function normalizeLangKey(raw) {
    const s = String(raw || "").trim().replace(/_/g, "-");
    if (!s) return "";
    const parts = s.split("-").filter(Boolean);
    if (!parts.length) return "";
    const lang = parts[0].toLowerCase();
    if (parts.length === 1) return lang;
    const region = parts[1].length === 2 || parts[1].length === 3
      ? parts[1].toUpperCase()
      : parts[1];
    return `${lang}-${region}`;
  }

  function languageFamily(key) {
    return String(key || "").split("-")[0].toLowerCase() || "";
  }

  function languageLabel(key) {
    const k = normalizeLangKey(key);
    if (!k) return "Unknown";
    try {
      const parts = k.split("-");
      const lang = parts[0];
      const region = parts[1] || "";
      const dnLang = new Intl.DisplayNames([navigator.language || "en"], { type: "language" });
      const base = dnLang.of(lang) || lang;
      if (region && region.length <= 3) {
        try {
          const dnReg = new Intl.DisplayNames([navigator.language || "en"], { type: "region" });
          return `${base} (${dnReg.of(region) || region})`;
        } catch (_) {
          return `${base} (${region})`;
        }
      }
      return base;
    } catch (_) {
      return k;
    }
  }

  function browserVoiceLangKey(voice) {
    return normalizeLangKey(voice && voice.lang);
  }

  function elevenVoiceLangKey(voice) {
    if (!voice) return "";
    const labels = voice.labels || {};
    const raw = labels.language || labels.Language || labels.accent || voice.language || "";
    const s = String(raw).trim();
    if (!s) return "";
    if (/^[a-z]{2}([-_][a-zA-Z]{2,})?$/i.test(s)) return normalizeLangKey(s);
    const lower = s.toLowerCase();
    for (const [name, code] of Object.entries(LANG_NAME_TO_CODE)) {
      if (lower === code || lower.includes(name)) return code;
    }
    return normalizeLangKey(s) || languageFamily(s) || "";
  }

  function matchesLanguageFilter(voiceLangKey, filter) {
    if (!filter || filter === "all") return true;
    const v = normalizeLangKey(voiceLangKey);
    const f = normalizeLangKey(filter);
    if (!f) return true;
    if (!v) return false;
    if (v === f) return true;
    if (!f.includes("-") && languageFamily(v) === f) return true;
    if (!v.includes("-") && languageFamily(f) === v) return true;
    return false;
  }

  /**
   * @returns {"male"|"female"|"unknown"}
   */
  function guessGenderFromText(text) {
    const s = String(text || "").toLowerCase().replace(/[_-]+/g, " ");
    if (!s) return "unknown";
    if (/\bfemale\b|\bwoman\b|\bgirl\b|\blady\b/.test(s)) return "female";
    if (/\bmale\b|\bman\b|\bboy\b|\bgentleman\b/.test(s)) return "male";
    if (/\b(zira|susan|hazel|linda|heather|samantha|karen|moira|tessa|fiona|victoria|kate|allison|ava|sara|salli|joanna|amy|emma|ivy|kendra|kimberly|olivia|aria|jenny|sonia)\b/.test(s)) {
      return "female";
    }
    if (/\b(david|mark|george|james|daniel|thomas|richard|brian|matthew|justin|kevin|eric|guy|ryan|alex|christopher|arthur|ravi|geraint)\b/.test(s)) {
      return "male";
    }
    return "unknown";
  }

  function guessBrowserGender(voice) {
    if (!voice) return "unknown";
    const g = String(voice.gender || "").toLowerCase();
    if (g === "male" || g === "female") return g;
    return guessGenderFromText(voice.name || "");
  }

  function guessElevenGender(voice) {
    if (!voice) return "unknown";
    const labels = voice.labels || {};
    const g = String(labels.gender || labels.Gender || "").toLowerCase();
    if (g === "male" || g === "female") return g;
    if (g.startsWith("m")) return "male";
    if (g.startsWith("f")) return "female";
    return guessGenderFromText(`${voice.name || ""} ${voice.description || ""}`);
  }

  function matchesGenderFilter(gender, filter) {
    if (!filter || filter === "all") return true;
    return gender === filter;
  }

  function getGenderFilterValue(selectEl) {
    const v = (selectEl && selectEl.value) || "all";
    return v === "male" || v === "female" ? v : "all";
  }

  function getLanguageFilterValue(selectEl) {
    const v = (selectEl && selectEl.value) || "all";
    return v && v !== "all" ? v : "all";
  }

  /**
   * Rebuild language <select> using language families only (en, es, …).
   * @param {HTMLSelectElement|null} sel
   * @param {string[]} langKeys — full keys from voices; families derived from these
   * @param {(s: string) => string} escapeHtml
   * @param {{ preferred?: string, defaultFilter?: string }} [options]
   */
  function rebuildLanguageFilterOptions(sel, langKeys, escapeHtml, options) {
    if (!sel) return;
    const esc = typeof escapeHtml === "function" ? escapeHtml : (s) => String(s ?? "");
    const defaultFilter = (options && options.defaultFilter) || "en";
    const preferredRaw =
      options && options.preferred != null ? String(options.preferred) : (sel.value || "");
    const wantsAll = preferredRaw === "all";
    // Prefer family of saved value (en-US → en)
    const preferred = !wantsAll && preferredRaw
      ? languageFamily(normalizeLangKey(preferredRaw) || preferredRaw)
      : "";

    const families = [...new Set(
      (langKeys || []).map((k) => languageFamily(normalizeLangKey(k) || k)).filter(Boolean)
    )].sort((a, b) => languageLabel(a).localeCompare(languageLabel(b), undefined, { sensitivity: "base" }));

    const opts = [`<option value="all">All languages</option>`];
    families.forEach((fam) => {
      opts.push(`<option value="${esc(fam)}">${esc(languageLabel(fam))}</option>`);
    });
    sel.innerHTML = opts.join("");

    if (wantsAll) {
      sel.value = "all";
    } else if (preferred && families.includes(preferred)) {
      sel.value = preferred;
    } else if (defaultFilter && families.includes(defaultFilter)) {
      sel.value = defaultFilter;
    } else {
      sel.value = "all";
    }
  }

  function compareVoicesByFavoriteThenName(aFav, aName, bFav, bName) {
    if (aFav !== bFav) return aFav ? -1 : 1;
    return String(aName || "").localeCompare(String(bName || ""), undefined, { sensitivity: "base" });
  }

  /**
   * Shared filter/sort for voice row models.
   * Each row: { searchText, langKey, gender, favorite, sortName, ... }
   */
  function filterSortVoiceRows(rows, filters) {
    const q = String((filters && filters.query) || "").toLowerCase().trim();
    const langFilter = (filters && filters.langFilter) || "all";
    const genderFilter = (filters && filters.genderFilter) || "all";
    return (rows || [])
      .filter((r) => {
        if (!q) return true;
        const hay = String(r.searchText != null ? r.searchText : r.label || "").toLowerCase();
        return hay.includes(q);
      })
      .filter((r) => matchesLanguageFilter(r.langKey, langFilter))
      .filter((r) => matchesGenderFilter(r.gender, genderFilter))
      .sort((a, b) => compareVoicesByFavoriteThenName(
        !!a.favorite,
        a.sortName || a.label || "",
        !!b.favorite,
        b.sortName || b.label || ""
      ));
  }

  global.AacVoicesFilters = {
    normalizeLangKey,
    languageFamily,
    languageLabel,
    browserVoiceLangKey,
    elevenVoiceLangKey,
    matchesLanguageFilter,
    guessGenderFromText,
    guessBrowserGender,
    guessElevenGender,
    matchesGenderFilter,
    getGenderFilterValue,
    getLanguageFilterValue,
    rebuildLanguageFilterOptions,
    compareVoicesByFavoriteThenName,
    filterSortVoiceRows
  };

  // ========== PANEL ==========
function defaultLoadKeys(storageKey) {
    try {
      const raw = localStorage.getItem(storageKey);
      if (raw == null || raw === "") return new Set();
      const arr = JSON.parse(raw);
      return new Set((Array.isArray(arr) ? arr : []).map((k) => String(k)));
    } catch (_) {
      return new Set();
    }
  }

  function defaultSaveKeys(storageKey, set) {
    try {
      localStorage.setItem(storageKey, JSON.stringify([...set]));
    } catch (_) {}
  }

  /**
   * One favorite store per provider (browser / eleven).
   * @param {string} storageKey
   * @param {{
   *   load?: (key: string) => Set<string>,
   *   save?: (key: string, set: Set<string>) => void,
   *   keyOf?: (item: any) => string
   * }} [opts]
   */
  function createFavoriteStore(storageKey, opts) {
    const o = opts || {};
    const load = typeof o.load === "function" ? o.load : defaultLoadKeys;
    const save = typeof o.save === "function" ? o.save : defaultSaveKeys;
    const keyOf = typeof o.keyOf === "function" ? o.keyOf : (item) => String(item ?? "");
    let set = load(storageKey);

    function keyFor(item) {
      return keyOf(item);
    }

    function has(item) {
      const k = keyFor(item);
      return !!k && set.has(k);
    }

    function toggle(item) {
      const k = keyFor(item);
      if (!k) return false;
      if (set.has(k)) set.delete(k);
      else set.add(k);
      save(storageKey, set);
      return set.has(k);
    }

    return { has, toggle, keyFor };
  }

  /**
   * @param {HTMLElement} listEl
   * @param {Array<{
   *   id: string,
   *   label: string,
   *   selected?: boolean,
   *   favorite?: boolean
   * }>} items
   * @param {{
   *   escapeHtml: (s: string) => string,
   *   emptyHtml?: string,
   *   onSelect: (item: object, row: HTMLElement) => void,
   *   onToggleFavorite?: (item: object) => void,
   *   onPreview?: (item: object, previewBtn: HTMLElement) => void|Promise<void>,
   *   previewTitle?: string
   * }} opts
   */
  function renderVoiceRows(listEl, items, opts) {
    if (!listEl) return;
    const escapeHtml = opts.escapeHtml || ((s) => String(s ?? ""));
    listEl.innerHTML = "";

    if (!items || !items.length) {
      listEl.innerHTML = opts.emptyHtml
        || `<div class="history-empty-notice">No matching voices found</div>`;
      return;
    }

    items.forEach((item) => {
      const fav = !!item.favorite;
      const row = document.createElement("div");
      row.className = `voice-item ${item.selected ? "selected" : ""}${fav ? " is-favorite" : ""}`;
      row.dataset.voiceId = String(item.id || "");

      row.innerHTML = `
        <button type="button" class="voice-fav-btn${fav ? " is-on" : ""}" title="${fav ? "Remove from favorites" : "Add to favorites"}" aria-label="${fav ? "Remove from favorites" : "Add to favorites"}" aria-pressed="${fav ? "true" : "false"}">
          <span class="material-symbols-outlined icon-small">${fav ? "star" : "star_border"}</span>
        </button>
        <span class="voice-item-name">${escapeHtml(item.label)}</span>
        <button class="voice-preview-btn" type="button" title="${escapeHtml(opts.previewTitle || "Preview Voice")}">
          <span class="material-symbols-outlined icon-small">play_arrow</span>
        </button>
      `;

      row.addEventListener("click", (e) => {
        if (e.target.closest("button")) return;
        if (typeof opts.onSelect === "function") opts.onSelect(item, row);
      });

      row.querySelector(".voice-fav-btn")?.addEventListener("click", (e) => {
        e.stopPropagation();
        if (typeof opts.onToggleFavorite === "function") opts.onToggleFavorite(item);
      });

      const previewBtn = row.querySelector(".voice-preview-btn");
      previewBtn?.addEventListener("click", (e) => {
        e.stopPropagation();
        if (typeof opts.onPreview === "function") opts.onPreview(item, previewBtn);
      });

      listEl.appendChild(row);
    });
  }

  function setActiveList(doc, mode) {
    const root = doc || document;
    root.getElementById("voice-list-browser")?.classList.toggle("active", mode === "browser");
    root.getElementById("voice-list-eleven")?.classList.toggle("active", mode === "eleven");
  }

  /**
   * Map → filter/sort → render.
   * @param {HTMLElement} listEl
   * @param {{
   *   voices: any[],
   *   toRow: (voice: any, index: number) => object,
   *   filters: { query?: string, langFilter?: string, genderFilter?: string },
   *   filterSort?: (rows: object[], filters: object) => object[],
   *   emptySourceHtml?: string,
   *   emptyHtml?: string,
   *   escapeHtml: (s: string) => string,
   *   previewTitle?: string,
   *   onSelect: function,
   *   onToggleFavorite?: function,
   *   onPreview?: function
   * }} opts
   */
  async function renderCatalog(listEl, opts) {
    if (!listEl || !opts) return;
    const voices = opts.voices || [];
    if (!voices.length) {
      listEl.innerHTML = opts.emptySourceHtml
        || opts.emptyHtml
        || `<div class="history-empty-notice">No voices available</div>`;
      return;
    }

    const mapped = voices.map((v, i) => opts.toRow(v, i));
    const filterSort = opts.filterSort || filterSortVoiceRows || ((rows) => rows);
    const rows = filterSort(mapped, opts.filters || {});

    renderVoiceRows(listEl, rows, {
      escapeHtml: opts.escapeHtml,
      emptyHtml: opts.emptyHtml || `<div class="history-empty-notice">No matching voices found</div>`,
      previewTitle: opts.previewTitle,
      onSelect: opts.onSelect,
      onToggleFavorite: opts.onToggleFavorite,
      onPreview: opts.onPreview
    });
  }

  global.AacVoicesPanel = {
    createFavoriteStore,
    renderVoiceRows,
    renderCatalog,
    setActiveList
  };

  global.AacVoicesUi = {
    Filters: global.AacVoicesFilters,
    Panel: global.AacVoicesPanel
  };
})(typeof window !== "undefined" ? window : globalThis);

(function (global) {
  "use strict";

  const MODEL_STORAGE_KEY = "aac_voice_model";
  const LEGACY_MODEL_STORAGE_KEY = "elevenlabs_model";
  const VOICE_LANG_FILTER_KEY = "aac_voice_language_filter";
  const DEFAULT_VOICE_LANG_FILTER = "en";
  const FAV_BROWSER_KEY = "aac_fav_browser_voices";
  const FAV_ELEVEN_KEY = "aac_fav_eleven_voices";
  const PREVIEW_TEXT = "This is a preview.";
  const VOICE_TAG_STORAGE_KEY = "aac_eleven_voice_tag";
  const VOICE_STYLES_STORAGE_KEY = "aac_voice_styles";

  /**
   * @param {{
   *   $: (id: string) => HTMLElement|null,
   *   lsGet: (k: string, fb?: any) => any,
   *   lsSet: (k: string, v: any) => void,
   *   escapeHtml: (s: string) => string,
   *   modelSelect: HTMLSelectElement|null,
   *   SpeechEngines: object,
   *   Eleven: object,
   *   ElevenKey: object,
   *   VoicesFilters: object,
   *   VoicesPanel: object,
   *   getSpeechSpeed: () => number,
   *   getSpeechPitch: () => number,
   *   getVolumeGain: () => number,
   *   playElevenPreview: (req: object) => Promise<void>,
   *   applyOutputSink?: (el: HTMLAudioElement) => Promise<boolean|void>,
   *   openModal: (id: string) => void,
   *   closeModals: () => void,
   *   focusDisplayInput: () => void,
   *   closePortraitSidebar?: () => void,
   *   onVoiceContextChanged?: () => void,
   *   onVoiceTagEnter?: () => void,
   *   showMain?: (tab: string, opts?: { replace?: boolean }) => void,
   *   VoiceStyles?: object,
   *   setVoiceStylesOpen?: (open: boolean) => boolean,
   *   isVoiceStylesOpen?: () => boolean
   * }} deps
   */
  function create(deps) {
    const d = deps || {};
    const $ = d.$;
    const lsGet = d.lsGet;
    const lsSet = d.lsSet;
    const escapeHtml = d.escapeHtml;
    const modelSelect = d.modelSelect;
    const SpeechEngines = d.SpeechEngines;
    const Eleven = d.Eleven;
    const ElevenKey = d.ElevenKey;
    const VF = d.VoicesFilters;
    const Panel = d.VoicesPanel;

    if (!SpeechEngines || !VF || !Panel || !Eleven || !ElevenKey) {
      throw new Error("AacVoicesController requires SpeechEngines, Eleven, ElevenKey, VoicesFilters, VoicesPanel");
    }
    if (typeof d.playElevenPreview !== "function") {
      throw new Error("AacVoicesController requires playElevenPreview");
    }

    let browserVoiceIndex = (() => {
      const raw = lsGet("aac_browser_voice_index", "");
      if (raw === "" || raw == null) return "";
      const n = parseInt(raw, 10);
      return Number.isNaN(n) ? "" : n;
    })();

    let elevenVoiceId = lsGet("elevenlabs_voice", "") || "";
    let elevenVoicesCache = [];
    let elevenLoadError = false;
    let languageFilterSource = "";
    let voiceSearchTimeout = null;

    const favBrowser = Panel.createFavoriteStore(FAV_BROWSER_KEY, {
      keyOf: (voice) => (voice ? `${voice.name || ""}\u0000${voice.lang || ""}` : "")
    });
    const favEleven = Panel.createFavoriteStore(FAV_ELEVEN_KEY, {
      keyOf: (id) => String(id || "")
    });

    function modelId(id) {
      return SpeechEngines.normalizeModelId(id);
    }

    function readStoredModel() {
      let raw = lsGet(MODEL_STORAGE_KEY, null);
      if (raw == null || raw === "") {
        raw = lsGet(LEGACY_MODEL_STORAGE_KEY, "browser_tts");
      }
      const mid = modelId(raw || "browser_tts");
      // Both keys sync. A stale piper_tts on either one would otherwise go back to the cloud.
      if (lsGet(MODEL_STORAGE_KEY, "") !== mid) lsSet(MODEL_STORAGE_KEY, mid);
      if (lsGet(LEGACY_MODEL_STORAGE_KEY, "") !== mid) lsSet(LEGACY_MODEL_STORAGE_KEY, mid);
      return mid;
    }

    function persistModel(mid) {
      const id = modelId(mid);
      lsSet(MODEL_STORAGE_KEY, id);
      lsSet(LEGACY_MODEL_STORAGE_KEY, id);
      return id;
    }

    function currentVoiceGroup() {
      return SpeechEngines.voiceListModeForModel(modelSelect?.value);
    }

    function selectedModel() {
      return modelId(modelSelect?.value);
    }

    function hasElevenApiKey() {
      return ElevenKey.hasApiKey();
    }

    function isVoicesPanelOpen() {
      return !!$("voices-panel")?.classList.contains("open");
    }

    /** Set while the button editor is choosing a voice. Does not change the standing voice. */
    let voicePick = null;

    const DEFAULT_VOICE_MODEL = "browser_tts";

    /** Switch off Eleven models when key is missing or rejected by the API. */
    function fallbackToDefaultModel() {
      const mid = persistModel(DEFAULT_VOICE_MODEL);
      if (modelSelect) modelSelect.value = mid;
      syncSelectedVoiceSummary();
      if (isVoicesPanelOpen()) {
        applyVoiceModelList("browser", { resetSearch: false });
      }
      notifyVoiceContextChanged();
      return mid;
    }

    function isElevenModelSelected() {
      return SpeechEngines.isElevenModel(selectedModel());
    }

    /** Apply UI model without always persisting (used while API-key sheet is open). */
    function applyModelUi(mid, { persist = true } = {}) {
      const id = modelId(mid);
      if (persist) persistModel(id);
      if (modelSelect) modelSelect.value = id;
      syncSelectedVoiceSummary();
      if (isVoicesPanelOpen()) {
        applyVoiceModelList(SpeechEngines.voiceListModeForModel(id), { resetSearch: false });
      }
      notifyVoiceContextChanged();
      return id;
    }

    /**
     * Clear invalid/empty key and return to browser TTS when on an Eleven model.
     * @param {{ clearKey?: boolean, silent?: boolean, message?: string, loadError?: boolean }} [opts]
     */
    function handleInvalidElevenKey(opts) {
      return ElevenKey.revokeAndFallback(opts);
    }

    /** Shell overlay/Escape closed modals — finish API-key cancel side effects. */
    function onApiKeyModalDismissed() {
      ElevenKey.onShellModalsClosed();
    }

    function modelLabelForSummary(model) {
      const mid = modelId(model);
      if (mid === "browser_tts") return "Browser";
      if (mid === "eleven_v4") return "v4";
      if (mid === "eleven_v4_turbo") return "v4 Turbo";
      return "Voice";
    }

    /** Empty and the word "none" both mean no standing tag. */
    function canonicalVoiceTag(raw) {
      const tag = Eleven.normalizeStandingTag(raw);
      if (tag.toLowerCase() === "none") return "";
      return tag;
    }

    function readStoredVoiceTag() {
      return canonicalVoiceTag(lsGet(VOICE_TAG_STORAGE_KEY, ""));
    }

    const VoiceStyles = d.VoiceStyles || global.AacVoiceStyles || null;
    let styleCatalog = null;

    function loadStyleCatalog() {
      if (!VoiceStyles) return { styles: [], favorites: [] };
      const stored = lsGet(VOICE_STYLES_STORAGE_KEY, null);
      if (stored == null || stored === "") return VoiceStyles.defaultCatalog();
      try {
        const raw = JSON.parse(stored);
        if (raw == null) return VoiceStyles.defaultCatalog();
        return VoiceStyles.parseCatalog(raw);
      } catch (_) {
        return VoiceStyles.defaultCatalog();
      }
    }

    function ensureStyleCatalog() {
      if (!styleCatalog) styleCatalog = loadStyleCatalog();
      return styleCatalog;
    }

    function currentStyleKey() {
      const input = $("voice-tag-input");
      const raw = input && document.activeElement === input ? input.value : readStoredVoiceTag();
      const tag = canonicalVoiceTag(raw);
      return tag ? tag.toLowerCase() : "";
    }

    function saveStyleCatalog(next) {
      styleCatalog = next;
      if (VoiceStyles) lsSet(VOICE_STYLES_STORAGE_KEY, VoiceStyles.serialize(next));
    }

    const styleList = (global.AacVoiceCatalogList && VoiceStyles)
      ? global.AacVoiceCatalogList.create({
          api: {
            keyOf: VoiceStyles.keyOf,
            isFavorite: VoiceStyles.isFavorite,
            add: VoiceStyles.addStyle,
            toggleFavorite: VoiceStyles.toggleFavorite,
            trash: VoiceStyles.trashStyle
          },
          dataset: "style",
          noun: "style",
          ids: {
            favorites: "voice-tag-list",
            empty: "voice-style-empty",
            editor: "voice-styles-editor-list",
            status: "voice-styles-status",
            editBtn: "voice-style-edit-btn",
            addInput: "voice-style-add-input",
            addBtn: "voice-style-add-btn",
            closeBtn: "voice-styles-close-btn"
          },
          getCatalog: ensureStyleCatalog,
          save: saveStyleCatalog,
          currentKey: currentStyleKey,
          nameTitle: (_name, selected) => (selected ? "In use" : "Use this style"),
          onFavorite: (name) => chooseVoiceStyle(name),
          onEditName: (name) => applyVoiceStyle(name),
          isOpen: () => typeof d.isVoiceStylesOpen === "function" && d.isVoiceStylesOpen(),
          setOpen: (open) => typeof d.setVoiceStylesOpen === "function" && d.setVoiceStylesOpen(open)
        })
      : { bind() {}, paint() {}, open() {}, close() { return false; } };

    function syncVoiceTagRow() {
      const group = $("voice-tag-group");
      const input = $("voice-tag-input");
      const show = isElevenModelSelected();
      if (group) group.hidden = !show;
      if (show && input && document.activeElement !== input) input.value = readStoredVoiceTag();
      if (show) styleList.paint();
      else if (typeof d.isVoiceStylesOpen === "function" && d.isVoiceStylesOpen()) closeVoiceStyles();
    }

    function persistVoiceTagDraft() {
      const input = $("voice-tag-input");
      if (!input) return "";
      const tag = canonicalVoiceTag(input.value);
      lsSet(VOICE_TAG_STORAGE_KEY, tag);
      styleList.paint();
      return tag;
    }

    function commitVoiceTagFromInput() {
      const input = $("voice-tag-input");
      if (!input) return "";
      const tag = persistVoiceTagDraft();
      input.value = tag;
      styleList.paint();
      return tag;
    }

    function applyVoiceStyle(style) {
      const input = $("voice-tag-input");
      if (!input) return "";
      input.value = canonicalVoiceTag(style);
      return commitVoiceTagFromInput();
    }

    function setElevenVoiceId(id) {
      const next = String(id || "").trim();
      if (!next) return;
      elevenVoiceId = next;
      lsSet("elevenlabs_voice", elevenVoiceId);
      syncSelectedVoiceSummary();
    }

    function setBrowserVoiceIndex(id) {
      const n = parseInt(id, 10);
      if (!Number.isFinite(n) || n < 0) return;
      browserVoiceIndex = n;
      lsSet("aac_browser_voice_index", String(n));
      syncSelectedVoiceSummary();
    }

    function chooseVoiceStyle(style) {
      const tag = applyVoiceStyle(style);
      if (typeof d.isVoiceStylesOpen === "function" && d.isVoiceStylesOpen()) closeVoiceStyles();
      return tag;
    }

    function openVoiceStyles() {
      styleList.open();
    }

    function closeVoiceStyles() {
      return styleList.close();
    }

    /** Tag sent with ElevenLabs speech. Empty means none. The field writes storage as the user types. */
    function getStandingVoiceTag() {
      if (!isElevenModelSelected()) return "";
      return readStoredVoiceTag();
    }

    function notifyVoiceContextChanged() {
      syncVoiceTagRow();
      if (typeof d.onVoiceContextChanged === "function") d.onVoiceContextChanged();
    }

    function syncSelectedVoiceSummary() {
      const el = $("selected-voice-summary");
      if (!el) return;
      const model = selectedModel();
      const group = currentVoiceGroup();
      const engine = modelLabelForSummary(model);
      let voicePart = "Select voice…";
      if (group === "browser") {
        const voices = window.speechSynthesis.getVoices();
        const v = (browserVoiceIndex !== "" && voices[browserVoiceIndex])
          ? voices[browserVoiceIndex]
          : voices[0];
        voicePart = v ? v.name : "Select voice…";
      } else {
        const selected = (elevenVoicesCache || []).find((v) => v.voice_id === elevenVoiceId);
        voicePart = selected
          ? selected.name
          : (elevenVoiceId ? "ElevenLabs voice" : "Select voice…");
      }
      el.textContent = `${engine} · ${voicePart}`;
    }

    function getVoiceSearchQuery() {
      return ($("voice-search-input")?.value || "").toLowerCase().trim();
    }

    function getVoiceGenderFilter() {
      return VF.getGenderFilterValue($("voice-gender-filter"));
    }

    function getVoiceLanguageFilter() {
      return VF.getLanguageFilterValue($("voice-language-filter"));
    }

    function getPreferredVoiceLanguageFilter() {
      const saved = lsGet(VOICE_LANG_FILTER_KEY, null);
      if (saved == null || saved === "") return DEFAULT_VOICE_LANG_FILTER;
      return saved;
    }

    function rebuildLanguageFilterOptions(langKeys, source) {
      if (source && source === languageFilterSource && $("voice-language-filter")?.options?.length > 1) {
        return;
      }
      if (source) languageFilterSource = source;
      VF.rebuildLanguageFilterOptions(
        $("voice-language-filter"),
        langKeys,
        escapeHtml,
        {
          preferred: getPreferredVoiceLanguageFilter(),
          defaultFilter: DEFAULT_VOICE_LANG_FILTER
        }
      );
    }

    function ensureDefaultBrowserVoice(voices) {
      if (!voices || !voices.length) return;
      const idxValid = browserVoiceIndex !== "" && voices[browserVoiceIndex];
      if (!idxValid) {
        browserVoiceIndex = 0;
        lsSet("aac_browser_voice_index", "0");
      }
    }

    function liftPickPanel(panel) {
      if (!panel || panel.dataset.pickLifted === "1") {
        panel?.classList.add("voices-panel--pick");
        return;
      }
      if (!document.body || typeof document.body.appendChild !== "function") return;
      panel.dataset.pickLifted = "1";
      panel._pickHome = panel.parentElement;
      panel._pickNext = panel.nextSibling;
      document.body.appendChild(panel);
      panel.classList.add("voices-panel--pick");
    }

    function unmountPickPanel() {
      const panel = $("voices-panel");
      if (!panel || panel.dataset.pickLifted !== "1") return;
      panel.classList.remove("voices-panel--pick");
      delete panel.dataset.pickLifted;
      const home = panel._pickHome;
      const next = panel._pickNext;
      panel._pickHome = null;
      panel._pickNext = null;
      if (!home || typeof home.appendChild !== "function") return;
      if (next && next.parentNode === home && typeof home.insertBefore === "function") {
        home.insertBefore(panel, next);
      } else {
        home.appendChild(panel);
      }
    }

    function acceptVoicePick(id) {
      const pick = voicePick;
      closeVoicesPanel({ focus: false });
      const chosen = String(id || "").trim();
      if (pick && typeof pick.onPick === "function") pick.onPick(chosen);
    }

    let modelSelectLocked = false;

    function lockModelSelect(locked) {
      if (!modelSelect) return;
      if (locked) {
        if (modelSelectLocked) return;
        modelSelectLocked = true;
        modelSelect.disabled = true;
        return;
      }
      if (!modelSelectLocked) return;
      modelSelectLocked = false;
      modelSelect.disabled = false;
    }

    /** Open the voice catalog over the button editor. onPick receives the id. */
    function pickVoice(currentId, onPick) {
      const panel = $("voices-panel");
      if (!panel || typeof onPick !== "function") return false;
      if (!document.body || typeof document.body.appendChild !== "function") return false;
      voicePick = { id: String(currentId || "").trim(), onPick };
      lockModelSelect(true);
      liftPickPanel(panel);
      applyVoiceModelList(currentVoiceGroup(), { resetSearch: true });
      panel.classList.add("open");
      panel.setAttribute("aria-hidden", "false");
      return true;
    }

    function voiceLabel(id) {
      const raw = String(id || "").trim();
      if (!raw) return "";
      const cached = (elevenVoicesCache || []).find((v) => String(v.voice_id) === raw);
      if (cached && cached.name) return String(cached.name);
      const voices = (typeof window !== "undefined" && window.speechSynthesis)
        ? window.speechSynthesis.getVoices()
        : [];
      const idx = Number(raw);
      if (Number.isInteger(idx) && idx >= 0 && voices[idx] && voices[idx].name) {
        return String(voices[idx].name);
      }
      return raw;
    }

    function closeVoicesPanel(opts) {
      const pick = voicePick;
      voicePick = null;
      const panel = $("voices-panel");
      const open = !!(panel && panel.classList.contains("open"));
      if (open) {
        panel.classList.remove("open");
        panel.setAttribute("aria-hidden", "true");
      }
      if (pick) {
        lockModelSelect(false);
        unmountPickPanel();
      }
      if (!open) return;
      if (pick || (opts && opts.focus === false)) return;
      const voiceForm = $("voice-form");
      if (voiceForm && !voiceForm.hidden) {
        try { voiceForm.focus({ preventScroll: true }); } catch (_) { voiceForm.focus(); }
        return;
      }
      if (typeof d.focusDisplayInput === "function") d.focusDisplayInput();
    }

    function selectVoice(persist) {
      persist();
      syncSelectedVoiceSummary();
      setTimeout(() => closeVoicesPanel(), 200);
    }

    function setLoading(listEl, message) {
      if (listEl) {
        listEl.innerHTML = `<div class="history-empty-notice">${message || "Loading voices..."}</div>`;
      }
    }

    /** Provider configs: load, row map, select, preview — one catalog path. */
    const providers = {
      browser: {
        listId: "voice-list-browser",
        source: "browser",
        async loadVoices() {
          const voices = window.speechSynthesis.getVoices();
          ensureDefaultBrowserVoice(voices);
          return voices;
        },
        langKey: (v) => VF.browserVoiceLangKey(v),
        toRow: (voice, index) => ({
          voice,
          index,
          id: String(index),
          label: `${voice.name} (${voice.lang})`,
          favorite: favBrowser.has(voice),
          selected: String(browserVoiceIndex) === String(index),
          langKey: VF.browserVoiceLangKey(voice),
          gender: VF.guessBrowserGender(voice),
          searchText: `${voice.name} ${voice.lang}`,
          sortName: voice.name
        }),
        onSelect: (item) => {
          selectVoice(() => {
            browserVoiceIndex = item.index;
            lsSet("aac_browser_voice_index", String(item.index));
          });
        },
        onToggleFavorite: (item) => favBrowser.toggle(item.voice),
        onPreview: (item) => {
          window.speechSynthesis.cancel();
          const utterance = new SpeechSynthesisUtterance(PREVIEW_TEXT);
          utterance.voice = item.voice;
          utterance.rate = d.getSpeechSpeed();
          utterance.volume = d.getVolumeGain();
          utterance.pitch = d.getSpeechPitch();
          window.speechSynthesis.speak(utterance);
        }
      },

      eleven: {
        listId: "voice-list-eleven",
        source: "eleven",
        emptySourceHtml: () => {
          if (elevenLoadError) {
            return `<div class="history-empty-notice">Could not load voices. Check API Key.</div>`;
          }
          if (!hasElevenApiKey()) {
            return `<div class="history-empty-notice">Add an ElevenLabs API key to load voices.</div>`;
          }
          return `<div class="history-empty-notice">No ElevenLabs voices found.</div>`;
        },
        async loadVoices(listEl) {
          if (elevenVoicesCache.length) {
            elevenLoadError = false;
            return elevenVoicesCache;
          }
          const apiKey = ElevenKey.getApiKey();
          if (!apiKey) {
            elevenLoadError = false;
            if (isElevenModelSelected()) fallbackToDefaultModel();
            return [];
          }
          setLoading(listEl, "Loading ElevenLabs voices...");
          try {
            const validated = await Eleven.validateApiKey(apiKey);
            if (!validated.ok) {
              if (validated.reason === "invalid") {
                handleInvalidElevenKey({
                  clearKey: true,
                  loadError: true,
                  silent: false,
                  message: "ElevenLabs API key is invalid. Switched to browser voice."
                });
                return [];
              }
              // Network/other — keep key, show error state
              elevenVoicesCache = [];
              elevenLoadError = true;
              return [];
            }
            elevenVoicesCache = validated.voices || [];
            elevenLoadError = false;
            return elevenVoicesCache;
          } catch (_) {
            elevenVoicesCache = [];
            elevenLoadError = true;
            return [];
          }
        },
        langKey: (v) => VF.elevenVoiceLangKey(v),
        toRow: (voice) => ({
          voice,
          id: voice.voice_id,
          label: `${voice.name} (${voice.category || "General"})`,
          favorite: favEleven.has(voice.voice_id),
          selected: elevenVoiceId === voice.voice_id,
          langKey: VF.elevenVoiceLangKey(voice),
          gender: VF.guessElevenGender(voice),
          searchText: `${voice.name} ${voice.category || ""}`,
          sortName: voice.name
        }),
        onSelect: (item) => {
          selectVoice(() => {
            elevenVoiceId = item.voice.voice_id;
            lsSet("elevenlabs_voice", elevenVoiceId);
          });
        },
        onToggleFavorite: (item) => favEleven.toggle(item.voice.voice_id),
        onPreview: async (item, previewBtn) => {
          const icon = previewBtn.querySelector(".material-symbols-outlined");
          if (icon) icon.textContent = "hourglass_top";
          previewBtn.disabled = true;
          const resetPreview = () => {
            if (icon) icon.textContent = "play_arrow";
            previewBtn.disabled = false;
          };
          try {
            const apiKey = ElevenKey.getApiKey();
            if (!apiKey) throw new Error("No API key");
            await d.playElevenPreview({
              phrase: PREVIEW_TEXT,
              voiceId: item.voice.voice_id,
              apiKey,
              model: selectedModel(),
              speed: d.getSpeechSpeed(),
              pitch: d.getSpeechPitch()
            });
            resetPreview();
          } catch (err) {
            resetPreview();
            if (err && err.code === "eleven_auth") {
              handleInvalidElevenKey({
                clearKey: true,
                loadError: true,
                silent: false,
                message: "ElevenLabs API key is invalid. Switched to browser voice."
              });
              return;
            }
            alert("Could not preview voice.");
          }
        }
      }
    };

    function routeVoicePick(provider) {
      const toRow = provider.toRow;
      const onSelect = provider.onSelect;
      provider.toRow = (voice, index) => {
        const row = toRow(voice, index);
        if (voicePick) row.selected = String(voicePick.id) === String(row.id);
        return row;
      };
      provider.onSelect = (item) => {
        if (voicePick) {
          acceptVoicePick(String(item && item.id != null ? item.id : ""));
          return;
        }
        onSelect(item);
      };
    }
    routeVoicePick(providers.browser);
    routeVoicePick(providers.eleven);

    async function renderProviderCatalog(group) {
      const mode = group || currentVoiceGroup();
      const provider = providers[mode] || providers.browser;
      const list = $(provider.listId);
      if (!list) return;

      let voices;
      try {
        voices = await provider.loadVoices(list);
      } catch (_) {
        voices = [];
      }

      rebuildLanguageFilterOptions(
        (voices || []).map((v) => provider.langKey(v)),
        provider.source
      );
      syncSelectedVoiceSummary();

      await Panel.renderCatalog(list, {
        voices: voices || [],
        emptySourceHtml: typeof provider.emptySourceHtml === "function"
          ? provider.emptySourceHtml()
          : undefined,
        filters: {
          query: getVoiceSearchQuery(),
          langFilter: getVoiceLanguageFilter(),
          genderFilter: getVoiceGenderFilter()
        },
        filterSort: VF.filterSortVoiceRows,
        escapeHtml,
        previewTitle: provider.previewTitle,
        toRow: (voice, index) => provider.toRow(voice, index),
        onSelect: (item) => provider.onSelect(item),
        onToggleFavorite: (item) => {
          provider.onToggleFavorite(item);
          renderProviderCatalog(mode);
        },
        onPreview: (item, btn) => provider.onPreview(item, btn)
      });
    }

    /** Set active list + render. Providers own fetch/loading. */
    function applyVoiceModelList(mode, { resetSearch = false } = {}) {
      const group = mode || currentVoiceGroup();
      Panel.setActiveList(document, group);
      if (resetSearch && $("voice-search-input")) $("voice-search-input").value = "";
      languageFilterSource = "";
      renderProviderCatalog(group);
      return group;
    }

    function openVoicesPanel(mode) {
      if (typeof d.showMain === "function") {
        try { d.showMain("voice", { replace: true }); } catch (_) {}
      }
      const group = applyVoiceModelList(mode || currentVoiceGroup(), { resetSearch: true });
      const panel = $("voices-panel");
      panel?.classList.add("open");
      panel?.setAttribute("aria-hidden", "false");
      if (group === "eleven" && !hasElevenApiKey()) {
        ElevenKey.openApiKeyModal({
          previousModel: readStoredModel(),
          pendingModel: selectedModel()
        });
      }
    }

    function activeListMode() {
      if ($("voice-list-eleven")?.classList.contains("active")) return "eleven";
      if ($("voice-list-browser")?.classList.contains("active")) return "browser";
      return currentVoiceGroup();
    }

    function refreshActiveVoiceList() {
      renderProviderCatalog(activeListMode());
    }

    /** Invalidate Eleven cache and refresh list/summary once. */
    function updateApiKeyStatus() {
      ElevenKey.paintApiKeyButton();
      elevenVoicesCache = [];
      elevenLoadError = false;
      if (!hasElevenApiKey() && isElevenModelSelected()) {
        fallbackToDefaultModel();
        return;
      }
      if (isVoicesPanelOpen() && currentVoiceGroup() === "eleven") {
        renderProviderCatalog("eleven");
      } else if (hasElevenApiKey()) {
        providers.eleven.loadVoices(null).then(() => syncSelectedVoiceSummary());
      } else {
        syncSelectedVoiceSummary();
      }
    }

    /** Apply cache/load-error updates from AacElevenKey. */
    function onElevenKeyStateChanged(state) {
      const s = state || {};
      if (s.clearCache) elevenVoicesCache = [];
      if (Array.isArray(s.voices)) elevenVoicesCache = s.voices;
      if (typeof s.loadError === "boolean") elevenLoadError = s.loadError;
      if (!s.refreshList) {
        syncSelectedVoiceSummary();
        return;
      }
      if (!hasElevenApiKey() && isElevenModelSelected()) {
        // Fallback handled by key module / model revert; still refresh summary.
        syncSelectedVoiceSummary();
        return;
      }
      if (isVoicesPanelOpen() && currentVoiceGroup() === "eleven") {
        renderProviderCatalog("eleven");
      } else if (hasElevenApiKey() && s.voices) {
        syncSelectedVoiceSummary();
      } else {
        syncSelectedVoiceSummary();
      }
    }

    function bind() {
      const savedModel = readStoredModel();
      if (modelSelect) modelSelect.value = savedModel;

      $("open-voices")?.addEventListener("click", () => openVoicesPanel());
      $("close-voices-panel-btn")?.addEventListener("click", closeVoicesPanel);
      const voiceTagInput = $("voice-tag-input");
      voiceTagInput?.addEventListener("input", persistVoiceTagDraft);
      voiceTagInput?.addEventListener("change", commitVoiceTagFromInput);
      voiceTagInput?.addEventListener("blur", commitVoiceTagFromInput);
      voiceTagInput?.addEventListener("keydown", (event) => {
        if (event.key !== "Enter" || event.shiftKey || event.ctrlKey || event.metaKey || event.altKey) return;
        if (event.isComposing || event.keyCode === 229) return;
        event.preventDefault();
        commitVoiceTagFromInput();
        if (typeof d.onVoiceTagEnter === "function") d.onVoiceTagEnter();
      });
      voiceTagInput?.addEventListener("click", () => {
        voiceTagInput.select();
      });
      $("voice-style-clear-btn")?.addEventListener("click", () => {
        applyVoiceStyle("");
      });
      $("voice-styles-clear-btn")?.addEventListener("click", () => {
        applyVoiceStyle("");
      });
      styleList.bind();

      modelSelect?.addEventListener("change", (e) => {
        const previousModel = readStoredModel();
        const mid = modelId(e.target.value);
        // Do not persist Eleven until a key is present (or validated via modal).
        if (SpeechEngines.isElevenModel(mid) && !hasElevenApiKey()) {
          applyModelUi(mid, { persist: false });
          ElevenKey.openApiKeyModal({
            previousModel,
            pendingModel: mid
          });
          return;
        }
        applyModelUi(mid, { persist: true });
      });

      $("voice-search-input")?.addEventListener("input", () => {
        clearTimeout(voiceSearchTimeout);
        voiceSearchTimeout = setTimeout(refreshActiveVoiceList, 200);
      });

      $("voice-gender-filter")?.addEventListener("change", () => {
        refreshActiveVoiceList();
      });

      $("voice-language-filter")?.addEventListener("change", () => {
        const sel = $("voice-language-filter");
        if (sel) lsSet(VOICE_LANG_FILTER_KEY, sel.value || DEFAULT_VOICE_LANG_FILTER);
        refreshActiveVoiceList();
      });

      if (typeof window !== "undefined" && window.speechSynthesis) {
        window.speechSynthesis.onvoiceschanged = () => {
          if (currentVoiceGroup() === "browser") {
            if (isVoicesPanelOpen()) renderProviderCatalog("browser");
            else syncSelectedVoiceSummary();
          }
        };
      }

      ElevenKey.paintApiKeyButton();
      syncSelectedVoiceSummary();
      notifyVoiceContextChanged();
    }

    if (typeof document !== "undefined" && document.addEventListener) {
      document.addEventListener("keydown", (event) => {
        if (!voicePick || !event || event.key !== "Escape") return;
        event.preventDefault();
        if (typeof event.stopPropagation === "function") event.stopPropagation();
        if (typeof event.stopImmediatePropagation === "function") event.stopImmediatePropagation();
        closeVoicesPanel({ focus: false });
      }, true);
    }

    function setModel(id) {
      const mid = persistModel(id);
      if (modelSelect) {
        modelSelect.value = mid;
        modelSelect.dispatchEvent(new Event("change"));
      } else {
        syncSelectedVoiceSummary();
        notifyVoiceContextChanged();
      }
      return mid;
    }

    // Minimal public surface for the app shell
    return {
      bind,
      setModel,
      syncSelectedVoiceSummary,
      updateApiKeyStatus,
      onElevenKeyStateChanged,
      onApiKeyModalDismissed,
      handleInvalidElevenKey,
      revokeAndFallback: handleInvalidElevenKey,
      fallbackToDefaultModel,
      applyModelUi,
      selectedModel,
      isElevenModelSelected,
      isVoicesPanelOpen,
      openVoicesPanel,
      closeVoicesPanel,
      pickVoice,
      voiceLabel,
      hasElevenApiKey,
      getBrowserVoiceIndex: () => browserVoiceIndex,
      getElevenVoiceId: () => elevenVoiceId,
      setElevenVoiceId,
      setBrowserVoiceIndex,
      applyVoiceStyle,
      getStandingVoiceTag,
      openVoiceStyles,
      closeVoiceStyles
    };
  }

  global.AacVoicesController = {
    MODEL_STORAGE_KEY,
    LEGACY_MODEL_STORAGE_KEY,
    create
  };
})(typeof window !== "undefined" ? window : globalThis);

