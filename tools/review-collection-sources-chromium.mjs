// Collection editor TMDB / Trakt source pickers review (2026-12-18): mounts the real
// `CollectionsPage` in headless Edge with the real app.css, a mocked Tauri `invoke` (local TMDB
// and Trakt answers, no account, no app data, no network), then walks the folder page, the TMDB
// picker (Presets, Custom with filters, Production search), the Trakt picker (featured lists,
// edit, error) and the final save, checking them against `CollectionEditorScreen.kt` and
// `CollectionEditorRepository.kt` at 9419c682c.
//
// Usage (Windows, from the repo root):
//   node tools/review-collection-sources-chromium.mjs [path-to-msedge] [screenshot-dir]
// A failed check is printed and the script exits with code 1.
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
const work = mkdtempSync(join(desktop, ".review-collection-sources-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const collection = {
  id: "c1", title: "My Collection", backdropImageUrl: null, pinToTop: false, viewMode: "TABBED_GRID", showAllTab: true,
  folders: [{
    id: "f1", title: "Folder One", coverImageUrl: null, focusGifUrl: null, focusGifEnabled: true, mobileFocusGifEnabled: true, coverEmoji: null,
    tileShape: "poster", hideTitle: false, catalogSources: [], heroBackdropUrl: null, heroVideoUrl: null, titleLogoUrl: null,
    sources: [
      { provider: "addon", addonId: "a", type: "movie", catalogId: "top" },
      { provider: "tmdb", tmdbSourceType: "DISCOVER", title: "Top Action", mediaType: "MOVIE", sortBy: "vote_count.desc",
        filters: { withGenres: "28", voteAverageGte: 7.0 }, otherClientField: "kept" },
      { provider: "trakt", title: "Weekend Watch", traktListId: 42, mediaType: "TV", sortBy: "rank", sortHow: "asc" },
    ],
  }],
};

let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export async function invoke(command: string, args?: any): Promise<any> {
  w.__calls = (w.__calls ?? []).concat([command + (args ? " " + JSON.stringify(args) : "")]);
  await sleep(20);
  switch (command) {
    case "collections_list": return JSON.parse(JSON.stringify(w.__collection ? [w.__collection] : []));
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
  writeFileSync(join(work, "mock-event.ts"), `export async function listen() { return () => {}; }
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
import CollectionsPage from ${JSON.stringify(posix(join(ui, "views/settings/CollectionsPage.svelte")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__collection = w.__collectionData;
mount(CollectionsPage, { target: document.getElementById("app")!, props: {} as any });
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
  await run(`window.__click(".collection-card .icon-button.accent")`);
  await run(`window.__click(".folder-card .icon-button.accent")`);
  r.folder = await measure();
  await shot("folder-page");

  await run(`window.__click("[data-editor-action='add-tmdb']")`);
  r.presets = await measure();
  await shot("tmdb-presets");
  await run(`window.__click(".picker-option", "Marvel Studios")`, 400);
  r.afterPreset = await measure();

  await run(`window.__click("[data-editor-action='add-tmdb']")`);
  await run(`window.__click(".chip-btn", "Custom")`);
  await run(`window.__click(".quick-chips .chip-btn", "Comedy")`);
  r.ratingText = await run(`window.__type("input[data-field='voteAverageGte']", "8")`, 100);
  r.yearText = await run(`window.__type("input[data-field='year']", "abc")`, 100);
  await run(`window.__type("input[data-field='tmdb-title']", "Feel Good")`);
  r.custom = await measure();
  await shot("tmdb-custom");
  await run(`window.__click(".editor-bottom-bar .primary-button")`, 400);
  r.afterCustom = await measure();

  await run(`window.__click("[data-editor-action='add-tmdb']")`);
  await run(`window.__click(".chip-btn", "Production")`);
  r.productionEmpty = await measure();
  await run(`window.__type("input[data-field='tmdb-input']", "marvel")`);
  await run(`window.__click("[data-picker-action='search']")`);
  r.production = await measure();
  await shot("tmdb-production");
  await run(`window.__click(".picker-option", "Marvel Entertainment")`, 400);
  r.afterCompany = await measure();

  await run(`window.__click("[data-editor-action='add-trakt']")`, 400);
  r.trakt = await measure();
  await shot("trakt-picker");
  await run(`window.__type("input[data-field='trakt-input']", "horror")`);
  await run(`window.__click("[data-picker-action='search']")`);
  r.traktError = await measure();
  await run(`window.__click(".picker-option", "Hot List")`, 400);
  r.afterTrending = await measure();

  await run(`window.__click("[data-source-card='trakt'] .icon-button.accent")`, 400);
  r.traktEdit = await measure();
  await shot("trakt-edit");
  await run(`window.__click(".chip-btn", "Recently Added")`);
  await run(`window.__click(".editor-bottom-bar .primary-button")`, 400);
  r.afterEdit = await measure();

  await run(`window.__click(".editor-page[data-editor-page='folder'] .editor-bottom-bar .primary-button")`);
  await run(`window.__click(".editor-page[data-editor-page='root'] .editor-bottom-bar .primary-button")`, 400);
  r.saved = (await measure()).saved;
  r.exceptions = logs;
  ws.close();

  const titles = (m) => m.cards.map((card) => card.texts[0]);
  const savedSources = r.saved?.[0]?.folders?.[0]?.sources ?? [];
  const checks = [
    ["folder: TMDB, Add Trakt List, Add Catalog actions", JSON.stringify(r.folder.sourceActions) === JSON.stringify(["TMDB", "Add Trakt List", "Add Catalog"])],
    ["folder: 4 dp between the source actions", r.folder.style.sourceActionsGap?.columnGap === "4px"],
    ["folder: TMDB card title, provider and subtitle", JSON.stringify(r.folder.cards[1]) === JSON.stringify({ kind: "tmdb", texts: ["Top Action", "TMDB", "TMDB Discover • Movies • Most Voted"], buttons: ["Remove"] })],
    ["folder: Trakt card with edit and remove", JSON.stringify(r.folder.cards[2]) === JSON.stringify({ kind: "trakt", texts: ["Weekend Watch", "Trakt", "Series • List Order • Ascending • ID 42"], buttons: ["Edit", "Remove"] })],
    ["tmdb: header TMDB Sources", r.presets.header === "TMDB Sources"],
    ["tmdb: eight mode chips, Presets selected", r.presets.chips.length === 8 && r.presets.chips[0].active && r.presets.chips.map((c) => c.text).join("|") === "Presets|Public List|Production|Network|Collection|Person|Director|Custom"],
    ["tmdb: presets help and list, no bottom bar", r.presets.help === "Pick a ready-made source. You can edit or remove it after adding." && r.presets.sectionLabels[0] === "PRESETS"
      && JSON.stringify(r.presets.options) === JSON.stringify([["Marvel Studios", "Production • Movies • Popular"], ["Netflix", "Network • Series • Popular"]]) && r.presets.bottom.length === 0],
    ["tmdb: a preset asks the TMDB metadata and returns to the folder", r.afterPreset.header === "Edit Folder" && r.afterPreset.calls.some((c) => c.startsWith('collections_tmdb_import_metadata {"sourceType":"COMPANY","id":420}'))
      && titles(r.afterPreset).at(-1) === "Marvel Studios"],
    ["tmdb: a cover source fills an empty folder cover", r.afterPreset.coverDraft.includes("https://image.tmdb.org/t/p/w500/logo420.png")],
    ["tmdb custom: Type, Sort and Filters panels", JSON.stringify(r.custom.panels) === JSON.stringify(["Type", "Sort", "Filters"])],
    ["tmdb custom: no id field, display title first", r.custom.fields[0].label === "Display title" && r.custom.fields[0].placeholder === "Best Action Movies, Korean Dramas, 2024 Animation"],
    ["tmdb custom: quick genre chip fills the genre ids", r.custom.fields.find((f) => f.label === "Genre IDs")?.value === "35"],
    ["tmdb custom: ratings print like Kotlin doubles, bad numbers clear", r.ratingText === "8.0" && r.yearText === ""],
    ["tmdb custom: watch region placeholder US", r.custom.fields.at(-1)?.label === "Watch region" && r.custom.fields.at(-1)?.placeholder === "US"],
    ["tmdb custom: Add Source enabled without an id", JSON.stringify(r.custom.bottom) === JSON.stringify([{ text: "Add Source", disabled: false }])],
    ["tmdb custom: field styles (bodyMedium Medium label, bodySmall helper, sp x 1.08 (SC-01), 56 dp field, 12 dp corners)",
      r.custom.style.fieldLabel?.fontSize === "15.12px" && r.custom.style.fieldLabel?.fontWeight === "500" && r.custom.style.fieldHelper?.fontSize === "12.96px"
      && r.custom.style.input?.h === 56 && r.custom.style.inputRadius?.borderTopLeftRadius === "12px"],
    ["tmdb custom: panel title titleMedium (16 sp x 1.08) SemiBold", r.custom.style.panelTitle?.fontSize === "17.28px" && r.custom.style.panelTitle?.fontWeight === "600"],
    ["tmdb custom: source added with the typed title", titles(r.afterCustom).at(-1) === "Feel Good" && r.afterCustom.header === "Edit Folder"],
    ["tmdb production: Search + disabled Add Source until an id is typed", JSON.stringify(r.productionEmpty.bottom) === JSON.stringify([{ text: "Search", disabled: false }, { text: "Add Source", disabled: true }])],
    ["tmdb production: 10 dp action bar", r.productionEmpty.style.actionGap?.columnGap === "10px"],
    ["tmdb production: company results with country and fallback title", r.production.sectionLabels[0] === "SEARCH RESULTS"
      && JSON.stringify(r.production.options) === JSON.stringify([["Marvel Entertainment", "Production • US"], ["TMDB Company 9", "Production"]])],
    ["tmdb production: option row 12/14 dp padding, 12 dp corners", r.production.style.option?.paddingTop === "12px" && r.production.style.option?.paddingLeft === "14px" && r.production.style.option?.borderTopLeftRadius === "12px"],
    ["tmdb production: a company result is added", titles(r.afterCompany).at(-1) === "Marvel Entertainment"],
    ["trakt: header Trakt Lists, Both selected", r.trakt.header === "Trakt Lists" && r.trakt.chips.find((c) => c.text === "Both")?.active === true],
    ["trakt: trending and popular sections", JSON.stringify(r.trakt.sectionLabels) === JSON.stringify(["TRENDING LISTS", "POPULAR LISTS"])
      && JSON.stringify(r.trakt.options) === JSON.stringify([["Hot List", "owner • 20 items • 5 likes"], ["Trakt List 12", "Trakt public list"]])],
    ["trakt: Search and disabled Add Source", JSON.stringify(r.trakt.bottom) === JSON.stringify([{ text: "Search", disabled: false }, { text: "Add Source", disabled: true }])],
    ["trakt: a failed search shows the upstream message", r.traktError.error === "Trakt rate limit reached"],
    ["trakt: Both adds a movie and a series source with suffixes", JSON.stringify(titles(r.afterTrending).slice(-2)) === JSON.stringify(["Hot List Movies", "Hot List Series"])],
    ["trakt edit: header, prefilled id and title, Save", r.traktEdit.header === "Edit Trakt List" && r.traktEdit.fields[0].value === "42" && r.traktEdit.fields[1].value === "Weekend Watch"
      && r.traktEdit.bottom.at(-1)?.text === "Save" && r.traktEdit.chips.find((c) => c.text === "Series")?.active === true],
    ["trakt edit: the edited list is replaced in place", JSON.stringify(r.afterEdit.cards[2]?.texts) === JSON.stringify(["Weekend Watch", "Trakt", "Series • Recently Added • Ascending • ID 42"])],
    ["save: upstream field names and values", (() => {
      const tmdb = savedSources.find((s) => s.title === "Feel Good");
      const trakt = savedSources.find((s) => s.title === "Weekend Watch");
      const preset = savedSources.find((s) => s.title === "Marvel Studios");
      return tmdb?.provider === "tmdb" && tmdb.tmdbSourceType === "DISCOVER" && tmdb.mediaType === "MOVIE" && tmdb.sortBy === "popularity.desc"
        && tmdb.filters?.withGenres === "35" && tmdb.filters?.voteAverageGte === 8 && tmdb.filters?.year === null
        && trakt?.provider === "trakt" && trakt.traktListId === 42 && trakt.mediaType === "TV" && trakt.sortBy === "added" && trakt.sortHow === "asc"
        && preset?.tmdbSourceType === "COMPANY" && preset.tmdbId === 420 && preset.filters === undefined
        && savedSources[0].provider === "addon" && savedSources[0].title === undefined;
    })()],
    ["save: fields other clients wrote stay on the source", savedSources.find((s) => s.title === "Top Action")?.otherClientField === "kept"],
    ["no exceptions", r.exceptions.length === 0],
  ];
  console.log(JSON.stringify(r, null, 1));
  const failures = checks.filter(([, ok]) => !ok).map(([label]) => label);
  if (failures.length > 0) {
    console.error("FAILED checks:\n" + failures.join("\n"));
    process.exitCode = 1;
  } else {
    console.error(`all checks passed (${checks.length})`);
  }
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
