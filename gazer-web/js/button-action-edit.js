/**
 * Button editor action row: type list, command stepper, and the fields
 * that follow the type. The button modal calls load and apply.
 */
(function (global) {
  "use strict";

  const ACTIONS = [
    ["speak", "Speak"],
    ["playSound", "Play sound"],
    ["assign", "Assign"],
    ["command", "Command"]
  ];
  const COMMANDS = [
    ["selectAll", "Select all"],
    ["deselect", "Deselect"],
    ["cut", "Cut"],
    ["copy", "Copy"],
    ["paste", "Paste"],
    ["undo", "Undo"],
    ["redo", "Redo"],
    ["openVoices", "Voices"],
    ["openStyles", "Styles"],
    ["openTags", "Tags"],
    ["openHistory", "History"],
    ["import", "Import"],
    ["export", "Export"]
  ];

  function indexOf(rows, id) {
    const i = rows.findIndex((row) => row[0] === id);
    return i < 0 ? 0 : i;
  }

  function install(ctx) {
    function syncFields() {
      const type = ACTIONS[indexOf(ACTIONS, ctx.modalAction)][0];
      ctx.modalAction = type;
      const val = ctx.$("button-action-val");
      if (val) val.textContent = ACTIONS[indexOf(ACTIONS, type)][1];
      const phrase = ctx.$("button-phrase-group");
      const audio = ctx.$("button-audio-group");
      const assign = ctx.$("button-assign-group");
      const command = ctx.$("button-command-group");
      if (phrase) phrase.hidden = type !== "speak";
      if (audio) audio.hidden = type !== "playSound";
      if (assign) assign.hidden = type !== "assign";
      if (command) command.hidden = type !== "command";
      const commandVal = ctx.$("button-command-val");
      if (commandVal) commandVal.textContent = COMMANDS[indexOf(COMMANDS, ctx.modalCommand)][1];
      const note = ctx.$("button-audio-note");
      if (note) {
        note.textContent = ctx.modalAudioData ? "Plays this clip" : "Plays this clip. No clip yet.";
      }
    }

    function paintSelection() {
      const type = ACTIONS[indexOf(ACTIONS, ctx.modalAction)][0];
      ACTIONS.forEach((row) => {
        const opt = document.getElementById("button-action-opt-" + row[0]);
        if (!opt) return;
        const selected = row[0] === type;
        opt.classList.toggle("is-selected", selected);
        opt.setAttribute("aria-selected", selected ? "true" : "false");
      });
    }

    function menuOpen() {
      const menu = document.getElementById("button-action-menu");
      return !!(menu && !menu.hidden);
    }

    function placeMenu() {
      const menu = document.getElementById("button-action-menu");
      const anchor = document.getElementById("button-action-row")
        || document.getElementById("button-action-edit");
      const floatMenu = global.AacFloatMenu;
      if (!menu || !anchor || menu.hidden || !floatMenu || typeof floatMenu.place !== "function") return;
      const rect = typeof anchor.getBoundingClientRect === "function"
        ? anchor.getBoundingClientRect()
        : null;
      floatMenu.place(menu, anchor, {
        prefer: "below",
        overflow: "shift",
        width: Math.max(rect ? Math.round(rect.width) : 0, 200),
        zIndex: 2102
      });
    }

    function closeMenu() {
      const menu = document.getElementById("button-action-menu");
      const btn = document.getElementById("button-action-edit");
      if (menu) menu.hidden = true;
      if (btn) btn.setAttribute("aria-expanded", "false");
      const floatMenu = global.AacFloatMenu;
      if (menu && floatMenu && typeof floatMenu.clear === "function") floatMenu.clear(menu);
    }

    function openMenu() {
      const menu = document.getElementById("button-action-menu");
      const btn = document.getElementById("button-action-edit");
      if (!menu || !btn) return;
      if (document.body && menu.parentElement !== document.body) document.body.appendChild(menu);
      paintSelection();
      menu.hidden = false;
      btn.setAttribute("aria-expanded", "true");
      placeMenu();
    }

    function pick(type) {
      const row = ACTIONS.find((item) => item[0] === type);
      if (!row) return;
      ctx.modalAction = row[0];
      if (ctx.modalAction === "command" && !ctx.modalCommand) ctx.modalCommand = COMMANDS[0][0];
      closeMenu();
      syncFields();
    }

    function load(btn) {
      closeMenu();
      const action = btn && btn.action && typeof btn.action === "object" ? btn.action : {};
      ctx.modalAction = ACTIONS[indexOf(ACTIONS, action.type)][0];
      ctx.modalCommand = COMMANDS[indexOf(COMMANDS, action.command || COMMANDS[0][0])][0];
      ctx.modalAudioData = btn && btn.audioData ? btn.audioData : null;
      ctx.modalAudioClear = false;
      const phrase = ctx.$("button-phrase-input");
      if (phrase) phrase.value = ctx.trim((btn && (btn.utteranceText || btn.sourceText)) || "");
      const voice = ctx.$("button-voice-input");
      const style = ctx.$("button-style-input");
      const tag = ctx.$("button-tag-input");
      if (voice) voice.value = action.voiceId || "";
      if (style) style.value = action.style || "";
      if (tag) tag.value = action.tag || "";
      paintVoice();
      const file = ctx.$("button-audio-file");
      if (file) file.value = "";
      syncFields();
    }

    function apply(btn) {
      if (!btn) return;
      const type = ACTIONS[indexOf(ACTIONS, ctx.modalAction)][0];
      if (type === "speak") {
        const phrase = ctx.trim(ctx.$("button-phrase-input")?.value || "");
        btn.utteranceText = phrase || null;
        btn.sourceText = phrase || btn.label || null;
        btn.action = { type: "speak" };
      } else if (type === "playSound") {
        if (ctx.modalAudioClear) {
          btn.audioData = null;
          btn.effectsBaked = false;
        } else if (ctx.modalAudioData) {
          btn.audioData = ctx.modalAudioData;
        }
        btn.utteranceText = null;
        btn.action = { type: "playSound" };
      } else if (type === "assign") {
        const action = { type: "assign" };
        const voiceId = ctx.trim(ctx.$("button-voice-input")?.value || "");
        const style = ctx.trim(ctx.$("button-style-input")?.value || "");
        const tag = ctx.trim(ctx.$("button-tag-input")?.value || "");
        if (voiceId) action.voiceId = voiceId;
        if (style) action.style = style;
        if (tag) action.tag = tag;
        btn.action = action;
      } else {
        btn.action = {
          type: "command",
          command: COMMANDS[indexOf(COMMANDS, ctx.modalCommand)][0]
        };
      }
      const rustAction = global.AacCompose && typeof global.AacCompose.normalizeButtonAction === "function"
        ? global.AacCompose.normalizeButtonAction(btn)
        : null;
      if (rustAction) btn.action = rustAction;
    }

    ctx.$("button-action-edit")?.addEventListener("click", (event) => {
      if (event && typeof event.stopPropagation === "function") event.stopPropagation();
      if (menuOpen()) closeMenu();
      else openMenu();
    });
    ACTIONS.forEach((row) => {
      ctx.$("button-action-opt-" + row[0])?.addEventListener("click", (event) => {
        if (event && typeof event.stopPropagation === "function") event.stopPropagation();
        pick(row[0]);
      });
    });
    ctx.$("button-command-down")?.addEventListener("click", () => {
      const next = (indexOf(COMMANDS, ctx.modalCommand) + COMMANDS.length - 1) % COMMANDS.length;
      ctx.modalCommand = COMMANDS[next][0];
      syncFields();
    });
    ctx.$("button-command-up")?.addEventListener("click", () => {
      const next = (indexOf(COMMANDS, ctx.modalCommand) + 1) % COMMANDS.length;
      ctx.modalCommand = COMMANDS[next][0];
      syncFields();
    });
    function paintVoice() {
      const input = ctx.$("button-voice-input");
      const val = ctx.$("button-voice-val");
      if (!val) return;
      const id = ctx.trim(input?.value || "");
      if (!id) {
        val.textContent = "None";
        return;
      }
      const named = typeof ctx.voiceLabel === "function" ? ctx.trim(ctx.voiceLabel(id) || "") : "";
      val.textContent = named || id;
    }

    ctx.$("button-voice-edit")?.addEventListener("click", () => {
      if (typeof ctx.pickVoice !== "function") return;
      const current = ctx.trim(ctx.$("button-voice-input")?.value || "");
      ctx.pickVoice(current, (id) => {
        const input = ctx.$("button-voice-input");
        if (input) input.value = ctx.trim(id || "");
        paintVoice();
      });
    });
    ctx.$("button-voice-none")?.addEventListener("click", () => {
      const input = ctx.$("button-voice-input");
      if (input) input.value = "";
      paintVoice();
    });
    ctx.$("button-style-none")?.addEventListener("click", () => {
      const input = ctx.$("button-style-input");
      if (input) input.value = "";
    });
    ctx.$("button-tag-none")?.addEventListener("click", () => {
      const input = ctx.$("button-tag-input");
      if (input) input.value = "";
    });
    ctx.$("button-audio-choose")?.addEventListener("click", () => ctx.$("button-audio-file")?.click());
    ctx.$("button-audio-clear")?.addEventListener("click", () => {
      ctx.modalAudioData = null;
      ctx.modalAudioClear = true;
      const file = ctx.$("button-audio-file");
      if (file) file.value = "";
      syncFields();
    });
    ctx.$("button-audio-file")?.addEventListener("change", () => {
      const file = ctx.$("button-audio-file")?.files && ctx.$("button-audio-file").files[0];
      if (!file || typeof FileReader === "undefined") return;
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result === "string") {
          ctx.modalAudioData = reader.result;
          ctx.modalAudioClear = false;
          syncFields();
        }
      };
      reader.readAsDataURL(file);
    });
    document.addEventListener("pointerdown", (event) => {
      if (!menuOpen()) return;
      const menu = document.getElementById("button-action-menu");
      const btn = document.getElementById("button-action-edit");
      const target = event && event.target;
      if (menu && target && typeof menu.contains === "function" && menu.contains(target)) return;
      if (btn && target && (target === btn || (typeof btn.contains === "function" && btn.contains(target)))) return;
      closeMenu();
    }, true);
    document.addEventListener("keydown", (event) => {
      if (!menuOpen() || !event || event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      closeMenu();
    }, true);
    document.addEventListener("scroll", () => {
      if (menuOpen()) placeMenu();
    }, true);
    if (typeof window.addEventListener === "function") {
      window.addEventListener("resize", () => {
        if (menuOpen()) placeMenu();
      });
    }
    const modal = document.getElementById("button-edit-modal");
    if (modal && typeof MutationObserver === "function") {
      const observer = new MutationObserver(() => {
        if (!modal.classList.contains("open")) closeMenu();
      });
      observer.observe(modal, { attributes: true, attributeFilter: ["class"] });
    }

    return { load, apply };
  }

  global.AacButtonActionEdit = { install };
})(typeof window !== "undefined" ? window : globalThis);
