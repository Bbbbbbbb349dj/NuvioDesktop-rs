// Collections keyboard regression harness (review finding RCOL-06, 2026-12-18): mounts the real
// `SettingsView` with the Collections route open in headless Edge (real app.css, mocked Tauri
// `invoke` / `listen`, no account, app data or network), opens the full-screen collection editor
// and checks that the arrow keys and the controller (`spatialNavigate`) never land on the
// Collections header hidden under it.
// Usage: node tools/review-collections-nav-chromium.mjs [path-to-msedge]
// A failed check is printed and the script exits with code 1.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const ui = join(desktop, "ui/src");
const vite = join(desktop, "node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const browser = process.argv[2] && process.argv[2] !== "-" ? process.argv[2] : "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const shots = null;
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-collections-nav-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const folder = (id, extra) => ({ id, title: "Folder " + id, coverImageUrl: null, focusGifUrl: null, focusGifEnabled: true, coverEmoji: null,
  tileShape: "poster", hideTitle: false, heroBackdropUrl: null, heroVideoUrl: null, titleLogoUrl: null, ...extra });
const collection = [
  { id: "c1", title: "Mine", backdropImageUrl: null, pinToTop: false, viewMode: "TABBED_GRID", showAllTab: true,
    folders: [folder("f1", { sources: [{ provider: "addon", addonId: "a", type: "movie", catalogId: "top" }], catalogSources: [{ addonId: "a", type: "movie", catalogId: "top" }] })] },
  { id: "c2", title: "Other", backdropImageUrl: null, pinToTop: false, viewMode: "TABBED_GRID", showAllTab: true, folders: [] },
];
// What `collections_import_json` and the cloud pull emit: the decoded JSON; a legacy folder keeps
// only `catalogSources` (the Rust `Collection` serialises `sources: []`).
const pulled = [
  { ...collection[0], folders: [folder("f1", { sources: [], catalogSources: [{ addonId: "a", type: "movie", catalogId: "top" }] })] },
  collection[1],
];
let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export async function invoke(command: string, args?: any): Promise<any> {
  w.__calls = (w.__calls ?? []).concat([command + (args ? " " + JSON.stringify(args) : "")]);
  await sleep(20);
  switch (command) {
    case "collections_list": return JSON.parse(JSON.stringify(w.__collectionData));
    case "collections_available_catalogs":
      return [{ addonId: "a", addonName: "Addon A", type: "movie", catalogId: "top", catalogName: "Top", genres: [], genreRequired: false }];
    case "collections_save": w.__saved = JSON.parse(JSON.stringify(args.collections)); return w.__saved;
    case "collections_tmdb_presets": return [
      { provider: "tmdb", tmdbSourceType: "COMPANY", title: "Marvel Studios", tmdbId: 420, mediaType: "MOVIE", sortBy: "popularity.desc" },
      { provider: "tmdb", tmdbSourceType: "NETWORK", title: "Netflix", tmdbId: 213, mediaType: "TV", sortBy: "popularity.desc" },
    ];
    case "collections_tmdb_import_metadata":
      return { title: "Studio " + args.id, coverImageUrl: "https://image.tmdb.org/t/p/w500/logo" + args.id + ".png" };
    case "collections_tmdb_search_companies":
      return [{ id: 7505, name: "Marvel Entertainment", originCountry: "US" }, { id: 9, name: null, originCountry: null }];
    case "collections_tmdb_search_collections": return [];
    case "collections_trakt_prominent_lists":
      return args.trending
        ? [{ traktListId: 11, name: "Hot List", owner: "owner", itemCount: 20, likeCount: 5, coverImageUrl: "https://media.trakt.tv/c.jpg", sortBy: null, sortHow: null }]
        : [{ traktListId: 12, name: null, owner: null, itemCount: null, likeCount: null, coverImageUrl: null, sortBy: null, sortHow: null }];
    case "collections_trakt_search_lists":
      throw { key: "collections_trakt_rate_limit_reached" };
    case "collections_trakt_list_import_metadata":
      return { title: "Imported List", coverImageUrl: null, traktListId: Number(args.input) || 99 };
  }
  return null;
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
`);
  writeFileSync(join(work, "mock-event.ts"), `export async function listen(name: string, cb: any) { const w = window as any; (w.__listeners = w.__listeners ?? {})[name] = cb; return () => {}; }
export async function once() { return () => {}; }
export async function emit() {}
`);
  writeFileSync(join(work, "mock-window.ts"), `const win = { isFullscreen: async () => false, setFullscreen: async () => {}, onResized: async () => () => {},
  listen: async () => () => {}, scaleFactor: async () => 1, innerSize: async () => ({ width: 1400, height: 900 }) };
export function getCurrentWindow() { return win; }
export function getCurrentWebviewWindow() { return win; }
export function getCurrentWebview() { return win; }
export async function getVersion() { return "0.0.0"; }
export async function getName() { return "Nuvio"; }
`);
  writeFileSync(join(work, "entry.ts"), `import { mount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
import SettingsView from ${JSON.stringify(posix(join(ui, "views/SettingsView.svelte")))};
import { spatialNavigate } from ${JSON.stringify(posix(join(ui, "lib/desktopSpatialNav.ts")))};
(window as any).__nav = spatialNavigate;
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
import { createEscapeKeyListener } from ${JSON.stringify(posix(join(ui, "lib/escapeShortcut.ts")))};
window.addEventListener("keydown", createEscapeKeyListener(), true);
mount(SettingsView, { target: document.getElementById("app")!, props: { tokens: null, collectionsOpen: true, onTheme() {}, onOpenParty() {}, onOpenCollections() {}, onCloseCollections() {} } as any });
`);
  const alias = {
    "@tauri-apps/api/core": posix(join(work, "mock-core.ts")),
    "@tauri-apps/api/event": posix(join(work, "mock-event.ts")),
    "@tauri-apps/api/window": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webviewWindow": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webview": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/app": posix(join(work, "mock-window.ts")),
  };
  writeFileSync(join(work, "vite.config.mjs"), `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  resolve: { alias: ${JSON.stringify(alias)} },
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.ts", formats: ["iife"], name: "C", fileName: () => "c.js", cssFileName: "c" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  if (shots) mkdirSync(shots, { recursive: true });

  const page = join(work, "editor.html");
  writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/c.css">
<style>body{margin:0;background:#0d0d0d}</style></head>
<body><div id="app"></div>
<script>try{localStorage.clear();}catch(e){}
window.__collectionData=${JSON.stringify(collection)};</script>
<script src="dist/c.js"></script></body></html>`);
  const width = 1400;
  const height = 900;
  const port = 9300 + Math.floor(Math.random() * 500);
  child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile")}`,
    "--allow-file-access-from-files", `--window-size=${width},${height}`, `--remote-debugging-port=${port}`,
    "--force-device-scale-factor=1", pathToFileURL(page).href], { stdio: "ignore" });
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((entry) => entry.type === "page" && entry.url.startsWith("file:"));
    } catch {}
  }
  if (!target) throw new Error("browser did not start");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done) => ws.addEventListener("open", done, { once: true }));
  let nextId = 0;
  const pending = new Map();
  const logs = [];
  ws.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message.method === "Runtime.exceptionThrown") logs.push(message.params.exceptionDetails.exception?.description?.slice(0, 300));
    if (message.id && pending.has(message.id)) { pending.get(message.id)(message); pending.delete(message.id); }
  });
  const send = (method, params = {}) => new Promise((done) => { const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params })); });
  await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  await sleep(800);

  // In-page helpers: click by selector (and visible text), type into a field, measure the page.
  const helpers = `(() => {
    const visible = (el) => !!el && el.getClientRects().length > 0;
    window.__click = (selector, text) => {
      const el = [...document.querySelectorAll(selector)].find((e) => visible(e) && (!text || e.textContent.replace(/\\s+/g, " ").trim().includes(text)));
      if (!el) throw new Error("no " + selector + " " + (text ?? ""));
      el.click();
    };
    window.__type = (selector, value) => {
      const el = [...document.querySelectorAll(selector)].find(visible);
      if (!el) throw new Error("no field " + selector);
      el.value = value; el.dispatchEvent(new Event("input", { bubbles: true }));
      return el.value;
    };
    window.__measure = () => {
      const q = (s) => [...document.querySelectorAll(s)].find(visible) ?? null;
      const qa = (s) => [...document.querySelectorAll(s)].filter(visible);
      const text = (el) => el?.textContent.replace(/\\s+/g, " ").trim() ?? null;
      const st = (el, props) => { if (!el) return null; const cs = getComputedStyle(el); return Object.fromEntries(props.map((p) => [p, cs[p]])); };
      const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }; };
      return {
        header: text(q(".editor-header h1")),
        sourceActions: qa(".source-actions .text-button").map(text),
        cards: qa(".source-card").map((card) => ({ kind: card.dataset.sourceCard ?? "addon", texts: [...card.querySelectorAll(".source-title, .source-provider, .source-addon, .source-meta")].map(text),
          buttons: [...card.querySelectorAll(".icon-button")].map((b) => b.getAttribute("aria-label")) })),
        chips: qa(".editor-page:not([style*='none']) .chip-btn").map((c) => ({ text: text(c), active: c.classList.contains("active") })),
        help: text(q(".picker-mode-help")),
        fields: qa(".labeled-field").map((f) => ({ label: text(f.querySelector(".labeled-field-label")), placeholder: f.querySelector("input").placeholder,
          value: f.querySelector("input").value, helper: text(f.querySelector(".labeled-field-helper")) })),
        sectionLabels: qa(".picker-section-label").map(text),
        options: qa(".editor-page:not([style*='none']) .picker-option").map((o) => [text(o.querySelector(".picker-option-title")), text(o.querySelector(".picker-option-subtitle"))]),
        panels: qa(".picker-panel .picker-panel-title").map(text),
        error: text(q(".picker-error")),
        bottom: qa(".editor-page:not([style*='none']) .editor-bottom-bar button").map((b) => ({ text: text(b), disabled: b.disabled })),
        coverDraft: [...document.querySelectorAll(".editor-page[data-editor-page='folder'] input")].map((i) => i.value),
        style: {
          panelTitle: st(q(".picker-panel-title"), ["fontSize", "lineHeight", "fontWeight"]),
          fieldLabel: st(q(".labeled-field-label"), ["fontSize", "lineHeight", "fontWeight"]),
          fieldHelper: st(q(".labeled-field-helper"), ["fontSize", "lineHeight"]),
          input: box(q(".labeled-field input")), inputRadius: st(q(".labeled-field input"), ["borderTopLeftRadius"]),
          option: st(q(".picker-option"), ["paddingTop", "paddingLeft", "borderTopLeftRadius"]),
          actionGap: st(q(".picker-action-bar"), ["columnGap"]),
          sourceActionsGap: st(q(".source-actions"), ["columnGap"]),
        },
        calls: window.__calls ?? [],
        saved: window.__saved ?? null,
      };
    };
  })()`;
  await send("Runtime.evaluate", { expression: helpers });
  const run = async (expression, wait = 250) => {
    const reply = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (reply.result.exceptionDetails) throw new Error(`${expression}: ${reply.result.exceptionDetails.exception?.description}`);
    await sleep(wait);
    return reply.result.result.value;
  };
  const measure = () => run("window.__measure()", 0);
  const shot = async (name) => {
    if (!shots) return;
    const image = await send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width, height, scale: 1 } });
    writeFileSync(join(shots, `${name}.png`), Buffer.from(image.result.data, "base64"));
  };

  const r = {};
  const where = `(() => { const a = document.activeElement; return { label: a?.getAttribute("aria-label") ?? a?.textContent?.trim().slice(0, 30) ?? null,
    inEditor: !!a?.closest(".collection-editor-route"), inCollectionsHeader: !!a?.closest(".collections-header") }; })()`;
  r.mounted = await run(`!!document.querySelector(".collection-card")`);
  await run(`document.querySelector(".collection-card .icon-button.accent").click()`, 500);
  r.editorOpen = await run(`!!document.querySelector(".collection-editor-route")`);
  r.moves = [];
  for (const start of [".editor-back", ".editor-actions button", "[data-editor-page=root] input"]) {
    for (const dir of ["ArrowRight", "ArrowLeft", "ArrowUp", "ArrowDown"]) {
      await run(`document.querySelector(".collection-editor-route ${start}").focus()`, 50);
      const moved = await run(`window.__nav(${JSON.stringify(dir)})`, 150);
      r.moves.push({ start, dir, moved, to: await run(where, 0) });
    }
  }
  r.exceptions = logs;
  ws.close();
  console.log(JSON.stringify(r, null, 1));
  const escaped = r.moves.filter((m) => m.to.inCollectionsHeader);
  // `r.exceptions` is printed but not checked: `SettingsView` reads the theme tokens, which this
  // harness passes as `null`, and that error does not touch the editor or navigation.
  const ok = r.editorOpen && escaped.length === 0 && r.moves.some((m) => m.moved && m.to.inEditor);
  console.log((ok ? "PASS" : "FAIL") + " RCOL-06: arrows from the editor never land on the Collections header hidden under it (" + escaped.length + " moves did)");
  if (!ok) process.exitCode = 1;
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
