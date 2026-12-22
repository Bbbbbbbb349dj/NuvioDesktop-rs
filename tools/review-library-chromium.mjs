// Library screen review (2026-12-17): mounts the real `LibraryView` in a real Chromium (Edge or
// Chrome headless) with the real app.css, a mocked Tauri `invoke` and fake library data (no
// account, no app data, no network), then measures the key boxes of each scenario so they can be
// compared with the upstream values computed from code (`LibraryScreen.kt`, `ShelfComponents.kt`,
// `PosterGrid.kt`, `DropdownChip.kt`).
//
// Usage (Windows, from the repo root):
//   node tools/review-library-chromium.mjs [path-to-msedge-or-chrome] [screenshot-dir]
// Prints one JSON object per scenario. With a screenshot directory, saves `<scenario>.png`.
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
    : process.platform === "win32"
      ? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
      : "google-chrome";
const shots = process.argv[3];
const WIDTH = 1600;
const HEIGHT = 900;
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-library-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// Fake library: titles, years and genres are invented. Posters are left empty (no network).
const MOVIE_GENRES = [["Drama"], ["Action", "Thriller"], ["Comedy"], ["Drama", "Romance"], ["Sci-Fi"]];
function fakeItems(type, count, offset = 0) {
  return Array.from({ length: count }, (_, index) => ({
    id: `${type === "movie" ? "tt" : "ts"}${1000 + offset + index}`,
    type,
    name: `${type === "movie" ? "Movie" : "Series"} ${String.fromCharCode(65 + ((index + offset) % 26))}${index}`,
    poster: null,
    banner: null,
    logo: null,
    description: null,
    releaseInfo: String(1990 + ((index * 7 + offset) % 34)),
    imdbRating: null,
    genres: MOVIE_GENRES[index % MOVIE_GENRES.length],
    posterShape: "poster",
    addonBaseUrl: null,
    landscapePoster: null,
    savedAtEpochMs: 1_700_000_000_000 - (index + offset) * 3_600_000,
  }));
}

let child;
try {
  writeFileSync(
    join(work, "mock-core.ts"),
    `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
export async function invoke(command: string, args?: any): Promise<any> {
  w.__calls = (w.__calls ?? []).concat([command]);
  const s = w.__scenario;
  switch (command) {
    case "library_state": return s.library;
    case "library_provider_order": return null;
    case "library_membership_lookup": return [];
    // Every queried title is saved: the Library screen must still draw no "in library" badge.
    case "library_membership_contains_many":
      return Object.fromEntries((args?.items ?? []).map((q: any) => [\`\${q.kind}|\${q.id}\`.toLowerCase(), true]));
    case "servers_list": return { connections: [], revision: 0 };
    case "network_probe": return "Online";
    case "downloads_state": return { items: [] };
    case "debrid_settings_get": return { settings: { cloudLibraryEnabled: true, providers: (s.cloud?.providers ?? []).map((p: any) => ({ id: p.providerId, connected: true, apiKeyHash: "fake" })) }, deviceAuth: null };
    case "cloud_library_refresh": return s.cloud ?? { isLoaded: true, isEnabled: true, isRefreshing: false, providers: [] };
    default: return null;
  }
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
export class Channel { onmessage = () => {}; }
`,
  );
  writeFileSync(
    join(work, "mock-event.ts"),
    `export async function listen() { return () => {}; }
export async function once() { return () => {}; }
export async function emit() {}
`,
  );
  writeFileSync(
    join(work, "mock-window.ts"),
    `const win = { listen: async () => () => {}, onResized: async () => () => {}, isFullscreen: async () => false,
  setFullscreen: async () => {}, onFocusChanged: async () => () => {}, label: "main" };
export function getCurrentWindow() { return win; }
export function getCurrentWebviewWindow() { return win; }
export function getCurrentWebview() { return win; }
export async function getVersion() { return "0.0.0"; }
export async function getName() { return "Nuvio"; }
`,
  );
  writeFileSync(
    join(work, "entry.ts"),
    `import { mount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
import LibraryView from ${JSON.stringify(posix(join(ui, "views/LibraryView.svelte")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
const posterStyle = { widthDp: 126, heightDp: 189, cornerRadiusDp: 12, catalogLandscapeModeEnabled: false,
  hideLabelsEnabled: false, hoverPreviewEnabled: false, hoverPreviewOpenDelayMillis: 0, hoverPreviewTrailerEnabled: false,
  hoverPreviewTrailerSoundEnabled: false, hoverPreviewTrailerStartSeconds: 0, homeHeroTrailerEnabled: false,
  alwaysShowLandscapeClearlogo: false, animatedArtworkMode: "Off", showLibraryBadge: true, homeBackgroundMode: "Off" };
mount(LibraryView, { target: document.getElementById("app")!, props: {
  posterStyle, topChromePadding: null, onOpen: () => {}, onSectionViewAll: () => {}, onOpenSettings: () => {},
  onOpenCalendar: () => {}, onOpenDownloads: () => {}, onCloudFilePlay: () => {},
} as any });
`,
  );
  const alias = {
    "@tauri-apps/api/core": posix(join(work, "mock-core.ts")),
    "@tauri-apps/api/event": posix(join(work, "mock-event.ts")),
    "@tauri-apps/api/window": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webviewWindow": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webview": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/app": posix(join(work, "mock-window.ts")),
  };
  writeFileSync(
    join(work, "vite.config.mjs"),
    `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  resolve: { alias: ${JSON.stringify(alias)} },
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.ts", formats: ["iife"], name: "L", fileName: () => "l.js", cssFileName: "l" } } };\n`,
  );
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });

  const local = fakeItems("movie", 24).concat(fakeItems("series", 9, 40));
  const traktSections = [
    { type: "watchlist", displayTitle: "Watchlist", items: fakeItems("movie", 20, 3) },
    { type: "list:1", displayTitle: "Favourites", items: fakeItems("series", 6, 60) },
  ];
  const file = (id, name, sizeBytes) => ({ id, name, sizeBytes, mimeType: null, playable: true, playbackUrl: null });
  const FAKE_CLOUD = {
    isLoaded: true, isEnabled: true, isRefreshing: false,
    providers: [{ providerId: "torbox", providerName: "TorBox", isLoading: false, errorMessage: null, items: [
      { providerId: "torbox", providerName: "TorBox", id: "a1", type: "Torrent", name: "Sample Pack One", status: "DOWNLOADING", sizeBytes: 8_000_000_000, progressFraction: 0.42,
        files: [file("f1", "sample.one.e01.mkv", 1_400_000_000), file("f2", "sample.one.e02.mkv", 1_350_000_000)] },
      { providerId: "torbox", providerName: "TorBox", id: "a2", type: "Usenet", name: "Sample Two", status: "COMPLETED", sizeBytes: 2_100_000_000, progressFraction: 1,
        files: [file("f3", "sample.two.mkv", 2_100_000_000)] },
      { providerId: "torbox", providerName: "TorBox", id: "a3", type: "WebDownload", name: "Sample Three", status: null, sizeBytes: null, progressFraction: null, files: [] },
    ] }],
  };
  const scenarios = {
    "local-horizontal": { layout: "HORIZONTAL", library: { sourceMode: "LOCAL", items: local, sections: [], isLoaded: true, isLoading: false, errorMessage: null } },
    "local-vertical": { layout: "VERTICAL", library: { sourceMode: "LOCAL", items: local, sections: [], isLoaded: true, isLoading: false, errorMessage: null } },
    "trakt-horizontal": { layout: "HORIZONTAL", library: { sourceMode: "TRAKT", items: [], sections: traktSections, isLoaded: true, isLoading: false, errorMessage: null } },
    "trakt-vertical": { layout: "VERTICAL", library: { sourceMode: "TRAKT", items: [], sections: traktSections, isLoaded: true, isLoading: false, errorMessage: null } },
    "mdblist-horizontal": { layout: "HORIZONTAL", library: { sourceMode: "MDBLIST", items: [], sections: traktSections, isLoaded: true, isLoading: false, errorMessage: null } },
    "local-empty": { layout: "HORIZONTAL", library: { sourceMode: "LOCAL", items: [], sections: [], isLoaded: true, isLoading: false, errorMessage: null } },
    "simkl-failed": { layout: "HORIZONTAL", library: { sourceMode: "SIMKL", items: [], sections: [], isLoaded: true, isLoading: false, errorMessage: "HTTP 500" } },
    "cloud-list": { layout: "HORIZONTAL", click: ".source-switch > :nth-child(2)", library: { sourceMode: "LOCAL", items: local, sections: [], isLoaded: true, isLoading: false, errorMessage: null }, cloud: FAKE_CLOUD },
    "cloud-picker": { layout: "HORIZONTAL", click: ".source-switch > :nth-child(2)", then: ".cloud-row", library: { sourceMode: "LOCAL", items: local, sections: [], isLoaded: true, isLoading: false, errorMessage: null }, cloud: FAKE_CLOUD },
    "trakt-loading": { layout: "HORIZONTAL", library: { sourceMode: "TRAKT", items: [], sections: [], isLoaded: false, isLoading: true, errorMessage: null } },
  };
  if (shots) mkdirSync(shots, { recursive: true });

  const measure = `(() => {
    const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }; };
    const style = (el, props) => { if (!el) return null; const cs = getComputedStyle(el); return Object.fromEntries(props.map((p) => [p, cs[p]])); };
    const q = (s) => document.querySelector(s);
    const qa = (s) => [...document.querySelectorAll(s)];
    const shelf = q(".shelf");
    const firstCard = shelf ? shelf.querySelector("button, [role=button]") : null;
    return {
      title: q(".title")?.textContent,
      titleBox: box(q(".title")),
      header: box(q(".header")),
      actions: qa(".actions > *").map((el) => ({ label: el.getAttribute("aria-label") ?? el.querySelector("[aria-label]")?.getAttribute("aria-label"), box: box(el), bg: getComputedStyle(el).backgroundColor, border: getComputedStyle(el).borderTopWidth })),
      sourceChips: qa(".source-switch > *").map((el) => ({ text: el.textContent.trim(), box: box(el), style: style(el, ["backgroundColor", "color", "fontSize", "fontWeight", "borderTopWidth"]) })),
      controls: box(q(".controls")),
      dropdownChips: qa(".controls .chip").map((el) => ({ text: el.textContent.trim(), box: box(el) })),
      shelves: qa(".shelf").slice(0, 3).map((el) => ({ box: box(el), head: box(el.querySelector(".shelf-head")), title: el.querySelector(".shelf-title")?.textContent, titleTag: el.querySelector(".shelf-title")?.tagName, viewAll: box(el.querySelector(".view-all")), card: box(el.querySelector(".poster-card, .card, article, .shelf-scroll button")) })),
      grid: box(q(".grid")),
      gridRow: box(q(".grid .row")),
      gridTiles: qa(".grid .row:first-child .tile").slice(0, 3).map(box),
      gridColumns: getComputedStyle(q(".grid") ?? document.body).getPropertyValue("--grid-columns"),
      libraryBadges: qa(".library-badge").length,
      emptyCard: (q(".pad") ? { text: q(".pad").innerText.slice(0, 200), box: box(q(".pad").firstElementChild) } : null),
      cloud: {
        toolbar: box(q(".cloud-toolbar")), refresh: (() => { const b = q(".cloud-toolbar .icon-button"); return b ? { box: box(b), color: getComputedStyle(b).color, svgFill: getComputedStyle(b.querySelector("svg")).fill } : null; })(),
        search: box(q(".cloud-search")), searchStyle: style(q(".cloud-search"), ["boxShadow", "borderTopWidth", "backgroundColor", "borderTopLeftRadius"]),
        rows: qa(".cloud-row").map((el) => ({ box: box(el), bg: getComputedStyle(el).backgroundColor, opacity: getComputedStyle(el).opacity, play: el.querySelector(".cloud-row-play") ? getComputedStyle(el.querySelector(".cloud-row-play")).color : null })),
        picker: box(q(".cloud-picker")), back: (() => { const b = q(".cloud-picker .icon-button"); return b ? { box: box(b), color: getComputedStyle(b).color } : null; })(),
        files: qa(".cloud-file-row").map((el) => ({ box: box(el), bg: getComputedStyle(el).backgroundColor })),
      },
      calls: [...new Set(window.__calls ?? [])],
    };
  })()`;

  const results = {};
  const only = process.env.SCENARIOS?.split(",");
  for (const [name, scenario] of Object.entries(scenarios)) {
    if (only && !only.includes(name)) continue;
    const page = join(work, `${name}.html`);
    writeFileSync(
      page,
      `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/l.css">
<style>body{margin:0;background:#0d0d0d}</style></head>
<body><div id="app"></div>
<script>try{localStorage.clear();localStorage.setItem("nuvio.libraryDisplaySettings", JSON.stringify({layout_mode:${JSON.stringify(scenario.layout)},sort_option:"DEFAULT"}));}catch(e){}
window.__scenarioData=${JSON.stringify(scenario)};</script>
<script src="dist/l.js"></script></body></html>`,
    );
    const port = 9300 + Math.floor(Math.random() * 500);
    child = spawn(browser, [
      "--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile-" + name)}`,
      "--allow-file-access-from-files", `--window-size=${WIDTH},${HEIGHT}`, `--remote-debugging-port=${port}`,
      "--force-device-scale-factor=1", pathToFileURL(page).href,
    ], { stdio: "ignore" });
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
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id && pending.has(message.id)) {
        pending.get(message.id)(message);
        pending.delete(message.id);
      }
    });
    const send = (method, params = {}) =>
      new Promise((done) => {
        const id = ++nextId;
        pending.set(id, done);
        ws.send(JSON.stringify({ id, method, params }));
      });
    await send("Emulation.setDeviceMetricsOverride", { width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false });
    await sleep(1500);
    for (const selector of [scenario.click, scenario.then].filter(Boolean)) {
      await send("Runtime.evaluate", { expression: `document.querySelector(${JSON.stringify(selector)})?.click()` });
      await sleep(800);
    }
    const reply = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
    results[name] = reply.result.exceptionDetails ? { error: reply.result.exceptionDetails } : reply.result.result.value;
    if (shots) {
      const shot = await send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: WIDTH, height: HEIGHT, scale: 1 } });
      writeFileSync(join(shots, `${name}.png`), Buffer.from(shot.result.data, "base64"));
    }
    ws.close();
    child.kill();
    child = undefined;
    await sleep(300);
  }
  console.log(JSON.stringify(results, null, 2));
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
