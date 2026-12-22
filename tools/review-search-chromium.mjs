// Search and Discover review (2026-12-18): mounts the real `SearchView` in headless Edge with the
// real app.css, a mocked Tauri `invoke` and fake catalogs (no account, no app data, no network),
// then measures layout, states, debounce, history writes, pagination and duplicate-key handling
// for comparison with `SearchScreen.kt`, `SearchDiscoverContent.kt` and `SearchRepository.kt`.
//
// Usage (Windows, from the repo root):
//   node tools/review-search-chromium.mjs [path-to-msedge] [screenshot-dir]
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const ui = join(desktop, "ui/src");
const vite = join(desktop, "node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const browser =
  process.argv[2] && process.argv[2] !== "-"
    ? process.argv[2]
    : "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const shots = process.argv[3];
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-search-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const POSTER =
  "data:image/svg+xml;base64," +
  Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="300" height="450"><rect width="300" height="450" fill="#556677"/></svg>`).toString("base64");

function fakeItems(prefix, type, count) {
  return Array.from({ length: count }, (_, index) => ({
    id: `${prefix}${index}`, type, name: `Title ${prefix}${index}`, poster: POSTER, banner: null, logo: null, posterShape: "poster",
    description: null, releaseInfo: "2021", rawReleaseDate: null, imdbRating: null, genres: [], landscapePoster: null,
    runtime: null, status: null, ageRating: null, language: null,
  }));
}
const extra = (name, isRequired = false, options = []) => ({ name, isRequired, options, optionsLimit: 1 });
const catalog = (type, id, name, extras) => ({ type, id, name, extra: extras });
function addon(id, catalogs, url = id) {
  return { manifestUrl: `http://local/${url}/manifest.json`, userSetName: null, enabled: true, isRefreshing: false, errorMessage: null,
    manifest: { id, name: `Addon ${id}`, description: "", version: "1.0.0", logoUrl: null, resources: [], types: ["movie", "series"], idPrefixes: [],
      catalogs, behaviorHints: { configurable: false, configurationRequired: false, adult: false, p2p: false }, transportUrl: `http://local/${url}/manifest.json` } };
}
const CATALOGS = [
  catalog("movie", "top", "Popular", [extra("skip"), extra("genre", false, ["Action", "Drama"])]),
  catalog("series", "top", "Popular", [extra("skip"), extra("genre", false, ["Action", "Drama"])]),
  catalog("movie", "search", "Search", [extra("search", true)]),
  catalog("series", "search", "Search", [extra("search", true)]),
];
const A = addon("a", CATALOGS);
// The same addon installed twice with two configurations: same manifest id, two URLs.
const A2 = addon("a", CATALOGS, "a-second-config");

const base = {
  width: 1600, height: 900, addons: [A], history: [], historyEnabled: true, catalogKey: null,
  pageSize: 20, searchDelayMs: 300, searchEmpty: false, serverSearch: [], serverSearchFail: false, titleLibraries: [],
};
const scenarios = {
  "discover-1600x900": { ...base },
  "discover-1280x800": { ...base, width: 1280, height: 800 },
  // Two grid rows fill less than the viewport: no scroll event can happen.
  "discover-short-2560x1440": { ...base, width: 2560, height: 1440, pageSize: 20 },
  "discover-scroll-end": { ...base, scrollEnd: true },
  "search-typing": { ...base, type: "matrix", measureAt: 200, extraWait: 0 },
  "search-results": { ...base, type: "matrix", measureAt: 1500 },
  "search-all-empty": { ...base, type: "matrix", searchEmpty: true, measureAt: 1500 },
  "search-dup-addons": { ...base, addons: [A, A2], type: "matrix", measureAt: 1500 },
  "discover-dup-open": { ...base, addons: [A, A2], click: ".filters .chip:nth-of-type(2)" },
  "no-addons": { ...base, addons: [], type: null },
  "no-addons-search": { ...base, addons: [], type: "matrix", measureAt: 1500 },
  "server-only-search-fail": { ...base, addons: [], type: "matrix", measureAt: 1500, serverSearchFail: true,
    titleLibraries: [{ connectionId: "s1", addonName: "Server One", title: "Server One · Films", library: { id: "lib1", name: "Films", kind: "movie" } }] },
  "recent-searches": { ...base, history: ["alpha", "beta"] },
  // Search, open a result (or switch tab) and come back.
  "remount-after-search": { ...base, type: "matrix", measureAt: 1500, remount: true },
  // Pick a genre, scroll the grid, open a result and come back.
  "remount-after-genre": { ...base, genre: "Drama", scrollTo: 500, remount: true },
};

let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export async function invoke(command: string, args?: any): Promise<any> {
  const s = w.__scenario;
  const tag = command === "catalog_fetch" ? ":" + args.request.kind + ":" + args.request.catalogId + ":" + (args.request.search ?? "") + ":" + (args.request.genre ?? "") + ":" + (args.request.skip ?? 0)
    : command === "search_history_add" || command === "servers_search" ? ":" + (args.query) : command === "discover_catalog_key_set" ? ":" + args.key : "";
  w.__calls = (w.__calls ?? []).concat([{ t: Math.round(performance.now() - (w.__t0 ?? 0)), c: command + tag }]);
  switch (command) {
    case "addon_list": return s.addons;
    case "home_catalog_settings_get": return { heroEnabled: true, showCatalogType: true, hideUnreleasedContent: false, followAddonsOrder: true, items: [] };
    case "search_history": return s.historyEnabled ? s.history : [];
    case "search_history_enabled": return s.historyEnabled;
    case "search_history_add": return null;
    case "discover_catalog_key": return s.catalogKey;
    case "discover_catalog_key_set": return null;
    case "servers_title_libraries": return s.titleLibraries;
    // One entry per server target (connection × movie/series), with the failure code when it failed.
    case "servers_search": await sleep(s.searchDelayMs); if (s.serverSearchFail) return [{ key: "server:s1:search.movie:" + args.query, connectionName: "Server One", kind: "movie", addonName: "Server One", items: [], error: "UNREACHABLE" }]; return s.serverSearch;
    case "catalog_fetch": {
      const r = args.request;
      if (r.search) { await sleep(s.searchDelayMs); if (s.searchEmpty) return { items: [], rawItemCount: 0 };
        const items = w.__fake(r.kind[0] + "s", r.kind, 8); return { items, rawItemCount: items.length }; }
      await sleep(60);
      const skip = r.skip ?? 0;
      const items = w.__fake(r.kind[0] + (r.genre ?? "") + "_" + skip + "_", r.kind, s.pageSize);
      return { items, rawItemCount: items.length };
    }
    case "network_probe": return "Online";
    default: return null;
  }
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
export class Channel { onmessage = () => {}; }
`);
  writeFileSync(join(work, "mock-event.ts"), `export async function listen() { return () => {}; }
export async function once() { return () => {}; }
export async function emit() {}
`);
  writeFileSync(join(work, "mock-window.ts"), `const win = { listen: async () => () => {}, onResized: async () => () => {}, isFullscreen: async () => false,
  setFullscreen: async () => {}, onFocusChanged: async () => () => {}, label: "main" };
export function getCurrentWindow() { return win; }
export function getCurrentWebviewWindow() { return win; }
export function getCurrentWebview() { return win; }
export async function getVersion() { return "0.0.0"; }
export async function getName() { return "Nuvio"; }
`);
  writeFileSync(join(work, "entry.ts"), `import { mount, unmount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
import SearchView from ${JSON.stringify(posix(join(ui, "views/SearchView.svelte")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
w.__fake = w.__fakeItems;
w.__t0 = performance.now();
w.__errors = [];
window.addEventListener("error", (e) => w.__errors.push(String(e.message).slice(0, 300)));
window.addEventListener("unhandledrejection", (e) => w.__errors.push(String(e.reason).slice(0, 300)));
const posterStyle = { widthDp: 126, heightDp: 189, cornerRadiusDp: 12, catalogLandscapeModeEnabled: false,
  hideLabelsEnabled: false, hoverPreviewEnabled: false, hoverPreviewOpenDelayMillis: 0, hoverPreviewTrailerEnabled: false,
  hoverPreviewTrailerSoundEnabled: false, hoverPreviewTrailerStartSeconds: 0, homeHeroTrailerEnabled: false,
  alwaysShowLandscapeClearlogo: false, animatedArtworkMode: "Off", showLibraryBadge: true, homeBackgroundMode: "Off" };
const props = { posterStyle, topChromePadding: null, onOpen: (item: any) => { w.__opened = item.id; } } as any;
let instance = mount(SearchView, { target: document.getElementById("app")!, props });
// App.svelte unmounts SearchView when Details opens or another tab is selected, then mounts it again.
w.__remount = async () => { await unmount(instance); w.__calls = []; instance = mount(SearchView, { target: document.getElementById("app")!, props }); };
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
    lib: { entry: "entry.ts", formats: ["iife"], name: "S", fileName: () => "s.js", cssFileName: "s" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });

  if (shots) mkdirSync(shots, { recursive: true });
  const measure = `(() => {
    const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }; };
    const st = (el, props) => { if (!el) return null; const cs = getComputedStyle(el); return Object.fromEntries(props.map((p) => [p, cs[p]])); };
    const q = (s) => document.querySelector(s);
    const qa = (s) => [...document.querySelectorAll(s)];
    const rows = qa(".grid-pad .grid .row.lazy");
    return {
      title: { box: box(q(".title")), text: q(".title")?.textContent, style: st(q(".title"), ["fontSize", "lineHeight", "fontWeight", "fontFamily"]) },
      input: { box: box(q(".input-field")), style: st(q(".input-field"), ["borderTopWidth", "borderTopLeftRadius", "backgroundColor"]), placeholder: q(".input-field input")?.placeholder },
      discoverTitle: { box: box(q(".discover-title")), style: st(q(".discover-title"), ["fontSize", "lineHeight", "fontWeight", "fontFamily"]) },
      chips: qa(".filters .chip").map((c) => ({ box: box(c), text: c.textContent.trim(), disabled: c.disabled })),
      context: { box: box(q(".discover-context")), text: q(".discover-context")?.textContent?.trim() },
      gridRows: rows.length,
      columns: rows[0] ? rows[0].querySelectorAll(".tile").length : null,
      firstTile: box(rows[0]?.querySelector(".tile")), firstPoster: box(rows[0]?.querySelector(".poster")),
      rowGap: rows[1] ? Math.round(rows[1].getBoundingClientRect().top - rows[0].getBoundingClientRect().bottom) : null,
      skeletonGridRows: qa(".grid-pad .skeleton-tile").length,
      skeletonRows: qa(".skeleton-row").length,
      shelves: qa(".shelf").map((el) => ({ box: box(el), title: el.querySelector(".shelf-title")?.textContent, cards: el.querySelectorAll(".poster, [data-poster-card], .card").length })),
      empty: (() => { const el = q(".grid-pad .empty, .page-pad, .grid-pad"); const card = q(".page-pad > *, .grid-pad > :not(.grid)"); return card ? { text: card.innerText.replace(/\\s+/g, " ").slice(0, 240), box: box(card) } : null; })(),
      recent: q(".recent") ? { box: box(q(".recent")), title: box(q(".recent-title")), rows: qa(".recent-row").map((r) => ({ box: box(r), text: r.innerText.trim() })) } : null,
      menu: q(".menu") ? qa(".menu .item").map((i) => i.innerText.trim()) : null,
      loadingFooter: !!q(".loading-footer"),
      calls: window.__calls ?? [],
      errors: window.__errors ?? [],
      scrollY: Math.round(window.scrollY), docHeight: document.documentElement.scrollHeight,
    };
  })()`;

  const results = {};
  const only = process.env.SCENARIOS?.split(",");
  for (const [name, scenario] of Object.entries(scenarios)) {
    if (only && !only.includes(name)) continue;
    const page = join(work, `${name}.html`);
    writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/s.css">
<style>body{margin:0;background:#0d0d0d}</style></head>
<body><div id="app"></div>
<script>try{localStorage.clear();}catch(e){}
window.__scenarioData=${JSON.stringify(scenario)};
window.__fakeItems=${fakeItems.toString().replace(/POSTER/g, JSON.stringify(POSTER))};</script>
<script src="dist/s.js"></script></body></html>`);
    const port = 9300 + Math.floor(Math.random() * 500);
    child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile-" + name)}`,
      "--allow-file-access-from-files", `--window-size=${scenario.width},${scenario.height}`, `--remote-debugging-port=${port}`,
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
      if (message.method === "Runtime.consoleAPICalled" && message.params.type === "error") logs.push("console.error: " + JSON.stringify(message.params.args.map((a) => a.value ?? a.description)).slice(0, 300));
      if (message.id && pending.has(message.id)) { pending.get(message.id)(message); pending.delete(message.id); }
    });
    const send = (method, params = {}) => new Promise((done) => { const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params })); });
    await send("Runtime.enable");
    await send("Emulation.setDeviceMetricsOverride", { width: scenario.width, height: scenario.height, deviceScaleFactor: 1, mobile: false });
    await send("Page.reload");
    await sleep(1500);
    if (scenario.history.length) { await send("Runtime.evaluate", { expression: `document.querySelector(".input-field input").blur(); document.querySelector(".input-field input").focus()` }); await sleep(300); }
    if (scenario.scrollEnd) { await send("Runtime.evaluate", { expression: `window.scrollTo(0, document.documentElement.scrollHeight)` }); await sleep(800); }
    if (scenario.genre) {
      await send("Runtime.evaluate", { expression: `document.querySelector(".filters .chip:nth-of-type(3)").click()` }); await sleep(300);
      await send("Runtime.evaluate", { expression: `[...document.querySelectorAll(".menu .item")].find((i) => i.innerText.trim() === ${JSON.stringify(scenario.genre)}).click()` }); await sleep(800);
    }
    if (scenario.scrollTo) { await send("Runtime.evaluate", { expression: `window.scrollTo(0, ${scenario.scrollTo})` }); await sleep(800); }
    if (scenario.click) { await send("Runtime.evaluate", { expression: `document.querySelector(${JSON.stringify(scenario.click)})?.click()` }); await sleep(400); }
    if (scenario.type) {
      await send("Runtime.evaluate", { expression: `(() => { const i = document.querySelector(".input-field input"); i.focus(); i.value = ${JSON.stringify(scenario.type)}; i.dispatchEvent(new Event("input", { bubbles: true })); window.__typedAt = Math.round(performance.now() - window.__t0); })()` });
      await sleep(scenario.measureAt ?? 1500);
    }
    if (scenario.remount) {
      const before = await send("Runtime.evaluate", { expression: `({ query: document.querySelector(".input-field input").value, genre: document.querySelector(".filters .chip:nth-of-type(3)")?.textContent.trim() ?? null, scrollY: Math.round(window.scrollY), shelves: document.querySelectorAll(".shelf").length, tiles: document.querySelectorAll(".grid-pad .poster").length })`, returnByValue: true });
      await send("Runtime.evaluate", { expression: "window.__remount()", awaitPromise: true }); await sleep(1500);
      const after = await send("Runtime.evaluate", { expression: `({ query: document.querySelector(".input-field input").value, genre: document.querySelector(".filters .chip:nth-of-type(3)")?.textContent.trim() ?? null, scrollY: Math.round(window.scrollY), shelves: document.querySelectorAll(".shelf").length, tiles: document.querySelectorAll(".grid-pad .poster").length })`, returnByValue: true });
      scenario.__remount = { before: before.result.result.value, after: after.result.result.value };
    }
    const reply = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
    results[name] = reply.result.exceptionDetails ? { error: reply.result.exceptionDetails } : reply.result.result.value;
    const typed = await send("Runtime.evaluate", { expression: "window.__typedAt ?? null", returnByValue: true });
    results[name].typedAt = typed.result.result.value;
    results[name].exceptions = logs;
    if (scenario.__remount) results[name].remount = scenario.__remount;
    if (shots) {
      const shot = await send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: scenario.width, height: scenario.height, scale: 1 } });
      writeFileSync(join(shots, `${name}.png`), Buffer.from(shot.result.data, "base64"));
    }
    ws.close();
    child.kill();
    child = undefined;
    await sleep(300);
  }
  console.log(JSON.stringify(results, null, 1));
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
