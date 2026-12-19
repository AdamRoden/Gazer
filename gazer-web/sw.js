/* Gazer web service worker — offline shell + app assets */
const CACHE_NAME = "gazer-web-v12";
const PRECACHE = [
  "./",
  "./index.html",
  "./css/app.css",
  "./js/firebase-config.js",
  "./js/starter-boards.js",
  "./js/account-sync.js",
  "./js/account-google.js",
  "./js/account.js",
  "./js/app.js",
  "./js/vendor/lame.min.js",
  "./js/audio-fx.js",
  "./js/keyboard.js",
  "./js/eleven.js",
  "./js/eleven-handoff.js",
  "./js/eleven-key.js",
  "./js/speech-engines.js",
  "./js/output-device.js",
  "./js/speech-playback.js",
  "./js/voice-styles.js",
  "./js/voice-catalog-list.js",
  "./js/voice-tags.js",
  "./js/voices.js",
  "./js/button-action-edit.js",
  "./js/topics-edit.js",
  "./js/topics.js",
  "./js/workspace.js",
  "./js/compose.js",
  "./js/language-settings.js",
  "./js/harper-ui.js",
  "./js/harper-worker.js",
  "./js/core/gazer_core_wasm.js",
  "./js/core/gazer_core_wasm_bg.wasm",
  "./js/hotkeys.js",
  "./js/history-ui.js",
  "./js/shell-ui.js",
  "./js/icon-studio.js",
  "./js/color-picker.js",
  "./js/board-io.js",
  "./js/predict-data.js",
  "./js/predict-type.js",
  "./js/predict.js",
  "./js/osk.js",
  "./data/word-class-10k.json.gz",
  "./manifest.webmanifest",
  "./favicon.ico",
  "./icon.png",
  "./icon-192.png",
  "./icon-maskable.png",
  "./apple-touch-icon.png"
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME)
      .then((cache) => cache.addAll(PRECACHE))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(keys.map((key) => {
        // Previous shells of this app only. The Voice app's aac-workspace-* caches share this origin.
        if (key.indexOf("gazer-web-") === 0 && key !== CACHE_NAME) return caches.delete(key);
        // Piper models are unused. Return that Cache Storage to the device.
        if (key === "aac-piper-models-v1") return caches.delete(key);
        return null;
      }))
    ).then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;

  const url = new URL(req.url);
  // Only handle same-origin app shell; let CDN/API (fonts, ElevenLabs) hit the network
  if (url.origin !== self.location.origin) return;

  // Harper's wasm is large and loaded on first lint. Cache-first so a later visit
  // does not download it again. The whole cache, including this file, drops when CACHE_NAME changes.
  if (url.pathname.indexOf("/js/harper/") !== -1) {
    event.respondWith(
      caches.open(CACHE_NAME).then((cache) => cache.match(req).then((cached) => {
        if (cached) return cached;
        return fetch(req).then((res) => {
          if (!res || !res.ok) return res;
          const copy = res.clone();
          return cache.put(req, copy).catch(() => {}).then(() => res);
        });
      })).catch(() => caches.match(req))
    );
    return;
  }

  // SPA navigations: always prefer the app shell (hash routes live client-side)
  const isNavigate = req.mode === "navigate" ||
    (req.destination === "document") ||
    (req.headers.get("accept") || "").includes("text/html");

  if (isNavigate) {
    event.respondWith(
      fetch(req)
        .then((res) => {
          if (res && res.ok) {
            const copy = res.clone();
            caches.open(CACHE_NAME).then((cache) => cache.put("./index.html", copy)).catch(() => {});
          }
          return res;
        })
        .catch(() => caches.match("./index.html"))
    );
    return;
  }

  event.respondWith(
    fetch(req)
      .then((res) => {
        if (
          res &&
          res.ok &&
          (url.pathname.endsWith(".html") ||
            url.pathname.endsWith(".js") ||
            url.pathname.endsWith(".css") ||
            url.pathname.endsWith(".webmanifest") ||
            url.pathname.endsWith(".svg"))
        ) {
          const copy = res.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put(req, copy)).catch(() => {});
        }
        return res;
      })
      .catch(() => caches.match(req).then((cached) => cached || caches.match("./index.html")))
  );
});
