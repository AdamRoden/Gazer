"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const web = path.join(__dirname, "..");
const html = fs.readFileSync(path.join(web, "index.html"), "utf8");
const css = fs.readFileSync(path.join(web, "css", "app.css"), "utf8");
const appJs = fs.readFileSync(path.join(web, "js", "app.js"), "utf8");

const layoutAt = html.indexOf('<div class="app-layout">');
const titleAt = html.indexOf(
  '<div class="standalone-titlebar" id="standalone-titlebar" aria-hidden="true"><span class="standalone-titlebar-title">Gazer</span></div>'
);
const shellAt = html.indexOf('<div class="app-shell">', layoutAt);
assert.ok(layoutAt >= 0 && titleAt > layoutAt && shellAt > titleAt, "title bar is the first child of .app-layout");

assert.ok(/\.standalone-titlebar\s*\{[^}]*display:\s*none/.test(css), "title bar hidden by default");
assert.ok(
  css.includes("@media (display-mode: standalone), (display-mode: fullscreen)") &&
    css.includes("html.is-standalone .standalone-titlebar { display: flex; }"),
  "title bar shows for standalone and fullscreen, and for html.is-standalone"
);
assert.ok(css.includes("height: max(calc(env(safe-area-inset-top, 0px) + 12px), 36px);"), "title bar clears status bar and notification zone");
assert.ok(css.includes("flex: 0 0 auto;") && css.includes("-webkit-user-select: none;"), "title bar is a non-interactive flex band");
assert.ok(
  /\.app-shell\s*\{[^}]*flex:\s*1\s*1\s*auto;[^}]*min-height:\s*0/.test(css),
  ".app-shell stays the flexible column under the title bar"
);

assert.ok(appJs.includes('root.classList.toggle("is-standalone", standaloneNav || standaloneMq)'));
assert.ok(appJs.includes('window.matchMedia("(display-mode: standalone)")'));
assert.ok(appJs.includes("nav.standalone"));

function runStandaloneMarker(env) {
  const end = appJs.indexOf("})();");
  assert.ok(end > 0);
  const classes = new Set();
  const sandbox = {
    document: {
      documentElement: {
        classList: {
          toggle(name, on) {
            if (on) classes.add(name);
            else classes.delete(name);
          }
        }
      }
    },
    navigator: env.navigator || {},
    matchMedia: env.matchMedia || (() => ({ matches: false }))
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(appJs.slice(0, end + 4), sandbox, { filename: "app.js" });
  return classes;
}

assert.ok(runStandaloneMarker({ navigator: { standalone: true } }).has("is-standalone"));
assert.ok(runStandaloneMarker({
  navigator: {},
  matchMedia: (q) => ({ matches: q === "(display-mode: standalone)" })
}).has("is-standalone"));
assert.ok(!runStandaloneMarker({ navigator: {}, matchMedia: () => ({ matches: false }) }).has("is-standalone"));
assert.ok(!runStandaloneMarker({ navigator: {} }).has("is-standalone"));

function bootOsk() {
  const listeners = { document: {} };
  let active = null;

  function classList() {
    const set = new Set();
    return {
      add(name) { set.add(name); },
      toggle(name, on) {
        const force = on === undefined ? !set.has(name) : !!on;
        if (force) set.add(name);
        else set.delete(name);
        return force;
      },
      contains(name) { return set.has(name); }
    };
  }

  function makeEl(tag) {
    const node = {
      tagName: tag,
      id: "",
      className: "",
      type: "",
      hidden: false,
      disabled: false,
      textContent: "",
      innerHTML: "",
      dataset: {},
      style: { setProperty() {} },
      attrs: {},
      children: [],
      parentElement: null,
      classList: classList(),
      clientWidth: 0,
      offsetWidth: 0,
      setAttribute(k, v) { this.attrs[k] = String(v); },
      getAttribute(k) { return Object.prototype.hasOwnProperty.call(this.attrs, k) ? this.attrs[k] : null; },
      removeAttribute(k) { delete this.attrs[k]; },
      appendChild(child) {
        child.parentElement = this;
        this.children.push(child);
        return child;
      },
      removeChild(child) {
        const i = this.children.indexOf(child);
        if (i >= 0) this.children.splice(i, 1);
        child.parentElement = null;
        return child;
      },
      contains(other) {
        if (!other) return false;
        if (other === this) return true;
        return this.children.some((child) => child.contains && child.contains(other));
      },
      closest(sel) {
        let n = this;
        while (n) {
          if (sel.charAt(0) === "#" && n.id === sel.slice(1)) return n;
          if (sel === ".harper-bar" && n.classList.contains("harper-bar")) return n;
          if (sel === "button" && n.tagName === "button") return n;
          if (sel.startsWith(".") && n.className && n.className.split(/\s+/).includes(sel.slice(1))) return n;
          if (sel.includes(",")) {
            const parts = sel.split(",").map((s) => s.trim());
            for (let i = 0; i < parts.length; i++) {
              const hit = n.closest(parts[i]);
              if (hit === n) return n;
            }
          }
          n = n.parentElement;
        }
        return null;
      },
      getBoundingClientRect() { return { height: 0, width: 0 }; },
      querySelector(sel) {
        const has = (n, name) => String(n.className || "").split(/\s+/).includes(name) || n.classList.contains(name);
        const stack = this.children.slice();
        while (stack.length) {
          const n = stack.shift();
          if (sel === ".osk-key.char" && has(n, "osk-key") && has(n, "char")) return n;
          if (sel === ".osk-key" && has(n, "osk-key")) return n;
          if (sel === "button" && n.tagName === "button") return n;
          stack.push(...n.children);
        }
        return null;
      },
      addEventListener(type, fn) {
        (this.listeners[type] = this.listeners[type] || []).push(fn);
      },
      listeners: {},
      focus() {
        active = this;
        (this.listeners.focus || []).forEach((fn) => fn({ type: "focus", target: this }));
        (this.listeners.focusin || []).forEach((fn) => fn({ type: "focusin", target: this }));
      },
      blurTo(related) {
        const from = this;
        active = related || document.body;
        const ev = { type: "blur", target: from, relatedTarget: related || null };
        (this.listeners.blur || []).forEach((fn) => fn(ev));
        (listeners.document.focusout || []).forEach((fn) => fn({ type: "focusout", target: from, relatedTarget: related || null }));
      }
    };
    const inner = node.innerHTML;
    Object.defineProperty(node, "innerHTML", {
      get() { return inner; },
      set(v) {
        if (v === "") node.children.length = 0;
      }
    });
    return node;
  }

  const document = {
    activeElement: null,
    body: null,
    addEventListener(type, fn) {
      (listeners.document[type] = listeners.document[type] || []).push(fn);
    },
    createElement: (tag) => makeEl(tag),
    createDocumentFragment() {
      return { appendChild(c) { return c; } };
    }
  };
  Object.defineProperty(document, "activeElement", {
    get() { return active; },
    set(v) { active = v; }
  });
  document.body = makeEl("body");
  active = document.body;

  const storage = new Map();
  const layouts = [];
  const panel = makeEl("div");
  panel.id = "osk-panel";
  const input = makeEl("textarea");
  input.id = "display-input";
  const toggle = makeEl("input");
  toggle.checked = false;
  toggle.closest = () => null;
  toggle.parentElement = { hidden: false, setAttribute() {} };

  const sandbox = {
    console,
    setTimeout,
    clearTimeout,
    queueMicrotask,
    requestAnimationFrame(fn) { return setTimeout(fn, 0); },
    document,
    navigator: {},
    matchMedia() { return { matches: false, addEventListener() {}, addListener() {} }; },
    localStorage: {
      getItem(k) { return storage.has(k) ? storage.get(k) : null; },
      setItem(k, v) { storage.set(k, String(v)); }
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(web, "js", "osk.js"), "utf8"), sandbox, { filename: "osk.js" });

  sandbox.VoiceOsk.bindCompose({
    panel,
    settingsToggle: toggle,
    displayInput: input,
    getText: () => "",
    setText() {},
    getCaret: () => ({ start: 0, end: 0 }),
    composeInsert() {},
    lsGet: (k, fb) => (storage.has(k) ? storage.get(k) : fb),
    lsSet: (k, v) => storage.set(k, String(v)),
    onLayout: (info) => layouts.push(info)
  });

  return { sandbox, panel, input, toggle, storage, layouts, document };
}

(async () => {
  const off = bootOsk();
  off.storage.set("aac_osk_default_v3", "1");
  off.storage.set("aac_osk_visible", "1");
  const ctx = bootOsk();
  // Re-bind with preference already stored. bootOsk binds once at the end with empty storage,
  // so set keys first via a dedicated boot.
  ctx.sandbox.VoiceOsk.setVisible(false);

  function bootPrefOn() {
    const box = bootOsk();
    // bindCompose already ran against empty storage. Drive preference through setVisible
    // after blurring so we can observe the unfocused enabled state, then re-apply.
    return box;
  }

  const box = bootPrefOn();
  // Preference on, compose not focused: panel stays hidden, toggle stays checked, soft KB stays suppressed.
  box.input.blurTo(null);
  box.document.activeElement = box.document.body;
  box.sandbox.VoiceOsk.setVisible(true);
  // setVisible focuses the field, which shows the panel. Blur away to prove auto-hide.
  assert.strictEqual(box.document.activeElement, box.input);
  assert.strictEqual(box.panel.hidden, false);
  assert.ok(box.panel.classList.contains("osk-open"));
  assert.strictEqual(box.toggle.checked, true);
  assert.strictEqual(box.input.getAttribute("inputmode"), "none");

  const other = box.document.createElement("input");
  other.id = "modal-field";
  box.input.blurTo(other);
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, true, "hides when focus leaves the compose field");
  assert.ok(!box.panel.classList.contains("osk-open"));
  assert.ok(box.document.body.classList.contains("osk-visible"), "body.osk-visible tracks enabled, not shown");
  assert.strictEqual(box.toggle.checked, true, "settings toggle stays on while auto-hidden");
  assert.strictEqual(box.input.getAttribute("inputmode"), "none", "soft keyboard stays suppressed");
  assert.ok(box.layouts.some((info) => info.oskVisible === false));

  box.input.focus();
  assert.strictEqual(box.panel.hidden, false, "shows again when the compose field is focused");
  assert.ok(box.document.body.classList.contains("osk-visible"));

  const key = box.panel.querySelector(".osk-key");
  assert.ok(key, "keyboard built a key");
  let prevented = false;
  key.listeners.pointerdown.forEach((fn) => {
    const ev = { target: key, preventDefault() { prevented = true; } };
    fn(ev);
  });
  assert.strictEqual(prevented, true, "key pointerdown does not steal focus");
  prevented = false;
  box.panel.listeners.mousedown.forEach((fn) => {
    fn({ target: key, preventDefault() { prevented = true; } });
  });
  assert.strictEqual(prevented, true, "panel mousedown keeps compose focus");

  box.input.blurTo(key);
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, false, "stays open when focus is inside #osk-panel");

  const harper = box.document.createElement("div");
  harper.id = "harper-bar";
  harper.classList.add("harper-bar");
  harper.className = "harper-bar";
  const harperBtn = box.document.createElement("button");
  harper.appendChild(harperBtn);
  box.input.blurTo(harperBtn);
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, false, "stays open when focus is inside .harper-bar");

  // Leaving .harper-bar to an outside button hides the OSK too.
  const outsideBtn = box.document.createElement("button");
  harperBtn.blurTo(outsideBtn);
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, true, "hides when focus leaves .harper-bar to outside element");

  const sidebar = box.document.createElement("aside");
  sidebar.id = "sidebar-left";
  const topicBtn = box.document.createElement("button");
  topicBtn.className = "topic-rail-btn";
  sidebar.appendChild(topicBtn);
  const navBtn = box.document.createElement("button");
  navBtn.className = "sidebar-nav-btn";
  sidebar.appendChild(navBtn);

  box.input.focus();
  box.input.blurTo(topicBtn);
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, false, "topics sidebar keeps the keyboard open");

  topicBtn.blurTo(navBtn);
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, false, "Voice, History, and Settings buttons stay in the sidebar");

  const voiceForm = box.document.createElement("section");
  voiceForm.id = "voice-form";
  navBtn.blurTo(voiceForm);
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, true, "opening Voice, History, or Settings hides the keyboard");

  box.input.focus();
  box.input.blurTo(null);
  box.document.activeElement = box.input;
  await new Promise((r) => setTimeout(r, 0));
  assert.strictEqual(box.panel.hidden, false, "null relatedTarget does not hide when focus is still in the field");

  // Unfocused + enabled from a fresh bind (no setVisible focus).
  const stored = new Map([
    ["aac_osk_default_v3", "1"],
    ["aac_osk_visible", "1"]
  ]);
  const cold = bootOsk();
  cold.storage.clear();
  for (const [k, v] of stored) cold.storage.set(k, v);
  // bindCompose already consumed empty storage. Call it again.
  cold.sandbox.VoiceOsk.bindCompose({
    panel: cold.panel,
    settingsToggle: cold.toggle,
    displayInput: cold.input,
    getText: () => "",
    setText() {},
    getCaret: () => ({ start: 0, end: 0 }),
    lsGet: (k, fb) => (cold.storage.has(k) ? cold.storage.get(k) : fb),
    lsSet: (k, v) => cold.storage.set(k, String(v)),
    onLayout() {}
  });
  assert.strictEqual(cold.document.activeElement === cold.input, false);
  assert.strictEqual(cold.panel.hidden, true, "enabled OSK stays hidden until the compose field is focused");
  assert.strictEqual(cold.toggle.checked, true);
  assert.strictEqual(cold.input.getAttribute("inputmode"), "none");
  assert.ok(cold.document.body.classList.contains("osk-visible"), "enabled + unfocused keeps body.osk-visible");
  assert.strictEqual(cold.storage.get("aac_osk_visible"), "1");

  // Focus while enabled re-asserts inputmode=none, hides the system keyboard, and opens the panel.
  let hides = 0;
  cold.sandbox.navigator.virtualKeyboard = { hide() { hides++; } };
  cold.input.removeAttribute("inputmode");
  cold.input.focus();
  assert.strictEqual(cold.panel.hidden, false, "focus opens #osk-panel while enabled");
  assert.ok(cold.panel.classList.contains("osk-open"));
  assert.strictEqual(cold.input.getAttribute("inputmode"), "none", "focus re-asserts inputmode=none");
  assert.ok(hides > 0, "focus hides the system virtual keyboard");

  // Disabled: body.osk-visible off and inputmode removed.
  cold.sandbox.VoiceOsk.setVisible(false);
  assert.strictEqual(cold.toggle.checked, false);
  assert.ok(!cold.document.body.classList.contains("osk-visible"), "disabled clears body.osk-visible");
  assert.strictEqual(cold.input.getAttribute("inputmode"), null, "disabled removes inputmode");
  cold.input.blurTo(null);
  await new Promise((r) => setTimeout(r, 0));
  cold.input.focus();
  assert.strictEqual(cold.input.getAttribute("inputmode"), null, "focus while disabled does not suppress system keyboard");
  assert.strictEqual(cold.panel.hidden, true);
  assert.ok(!cold.document.body.classList.contains("osk-visible"));

  console.log("standalone-osk.test.js ok");
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
