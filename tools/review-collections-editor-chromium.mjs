// Collections editor regression harness (review findings RCOL-01, 03, 04, 05, 07; 2026-12-18):
// mounts the real `CollectionsPage` in headless Edge with the real app.css and a mocked Tauri
// `invoke` / `listen` (no account, app data or network) and checks it against
// `CollectionEditorScreen.kt` / `CollectionEditorRepository.kt` at 9419c682c: the page keeps the
// `collections-changed` payload of a pull or import (RCOL-01, Rust half in
// `collections::tests::an_unrelated_save_after_a_pull_keeps_legacy_catalog_sources`), the editor
// back stack with Escape, the new-folder defaults (RCOL-03), `NuvioInputField` (RCOL-04), the GIF
// switch (RCOL-05) and UUID ids (RCOL-07).
// Usage: node tools/review-collections-editor-chromium.mjs [path-to-msedge]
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
const work = mkdtempSync(join(desktop, ".review-collections-editor-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const folder = (id, extra) => ({ id, title: "Folder " + id, coverImageUrl: null, focusGifUrl: null, focusGifEnabled: true, mobileFocusGifEnabled: true, coverEmoji: null,
  tileShape: "poster", hideTitle: false, heroBackdropUrl: null, heroVideoUrl: null, titleLogoUrl: null, ...extra });
const collection = [
  { id: "c1", title: "Mine", backdropImageUrl: null, pinToTop: false, viewMode: "TABBED_GRID", showAllTab: true,
    folders: [folder("f1", { sources: [{ provider: "addon", addonId: "a", type: "movie", catalogId: "top" }], catalogSources: [{ addonId: "a", type: "movie", catalogId: "top" }] })] },
  { id: "c2", title: "Other", backdropImageUrl: null, pinToTop: false, viewMode: "TABBED_GRID", showAllTab: true, folders: [] },
];
// What `collections_import_json` and the cloud pull emit since RCOL-01 (`changed_payload`): a
// folder that only had legacy `catalogSources` arrives with them as `sources`.
const pulled = [
  { ...collection[0], title: "Pulled", folders: [folder("f1", { sources: [{ provider: "addon", addonId: "a", type: "movie", catalogId: "top" }],
    catalogSources: [{ addonId: "a", type: "movie", catalogId: "top" }] })] },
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
    case "collections_save": w.__saved = JSON.parse(JSON.stringify(args.collections)); w.__savedEdited = args.editedCollectionId; return w.__saved;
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
import CollectionsPage from ${JSON.stringify(posix(join(ui, "views/settings/CollectionsPage.svelte")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
import { createEscapeKeyListener } from ${JSON.stringify(posix(join(ui, "lib/escapeShortcut.ts")))};
window.addEventListener("keydown", createEscapeKeyListener(), true);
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
  const key = (k) => run(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, bubbles: true }))`, 450);
  r.mgmt = await run(`[...document.querySelectorAll(".collection-card .collection-name")].map((e) => e.textContent)`);
  await run(`window.__listeners["collections-changed"]({ payload: ${JSON.stringify(pulled)} })`);
  await run(`[...document.querySelectorAll(".collection-card")].find((c) => c.textContent.includes("Other")).querySelector(".icon-button.error").click()`);
  await run(`[...document.querySelectorAll("button")].find((b) => b.textContent.trim() === "Delete" && !b.closest(".collection-card")).click()`, 400);
  r.savedAfterPull = await run(`JSON.parse(JSON.stringify(window.__saved))`);
  await run(`document.querySelector(".collection-card .icon-button.accent").focus(); document.querySelector(".collection-card .icon-button.accent").click()`, 400);
  await run(`document.querySelector(".folder-card .icon-button.accent").focus(); document.querySelector(".folder-card .icon-button.accent").click()`, 400);
  r.folderCards = await run(`[...document.querySelectorAll("[data-editor-page='folder'] .source-card .source-title")].map((e) => e.textContent)`);
  await run(`document.querySelector("[data-editor-action='add-catalog']").focus(); document.querySelector("[data-editor-action='add-catalog']").click()`, 400);
  r.pageAfterCatalogs = await run(`document.querySelector(".editor-header h1")?.textContent`);
  await key("Escape");
  r.afterEsc1 = await run(`[document.querySelector(".editor-header h1")?.textContent, document.activeElement?.dataset?.editorAction ?? document.activeElement?.className]`);
  await key("Escape");
  r.afterEsc2 = await run(`[document.querySelector(".editor-header h1")?.textContent, document.activeElement?.className]`);
  await key("Escape");
  r.afterEsc3 = await run(`[!!document.querySelector(".collection-editor-route"), document.activeElement?.className]`);
  await run(`document.querySelector(".collection-card .icon-button.accent").click()`, 400);
  await run(`document.querySelector("[data-editor-action='add-folder']").click()`, 400);
  r.newFolder = await run(`(() => { const p = document.querySelector("[data-editor-page='folder']"); const i = p.querySelector("input");
    const f = i.closest(".field"); const cs = getComputedStyle(i);
    return { header: document.querySelector(".editor-header h1").textContent, title: i.value, placeholder: i.placeholder,
      floatingLabel: f?.querySelector("label")?.textContent ?? null, radius: cs.borderTopLeftRadius,
      saveDisabled: p.querySelector(".editor-bottom-bar button").disabled }; })()`);
  r.coverChips = await run(`[...document.querySelectorAll("[data-editor-page='folder'] .chip-btn")].slice(0, 3).map((c) => ({ text: c.textContent.trim(), active: c.classList.contains("active"), icon: !!c.querySelector("svg") }))`);
  // RCOL-05: turn "Show GIF when configured" off, save the folder and the collection.
  await run(`document.querySelector("[data-editor-page='folder'] [role='switch'][aria-label='Show GIF When Configured']").click()`);
  await run(`document.querySelector("[data-editor-page='folder'] .editor-bottom-bar button").click()`, 300);
  await run(`document.querySelector("[data-editor-page='root'] .editor-bottom-bar button").click()`, 400);
  r.savedEdit = await run(`({ edited: window.__savedEdited, collection: JSON.parse(JSON.stringify(window.__saved)).find((c) => c.id === window.__savedEdited) })`);
  // RCOL-07: a new collection gets a UUID.
  const waitFor = async (expression) => {
    for (let i = 0; i < 40; i++) if (await run(expression, 100)) return true;
    return false;
  };
  await waitFor(`!document.querySelector(".collection-editor-route")`);
  await run(`document.querySelector(".collections-management .primary-button").click()`, 300);
  await waitFor(`document.querySelector(".editor-header h1")?.textContent === "New Collection"`);
  await run(`window.__type("[data-editor-page='root'] input", "Fresh")`, 100);
  await waitFor(`document.querySelector("[data-editor-page='root'] .editor-bottom-bar button")?.disabled === false`);
  await run(`document.querySelector("[data-editor-page='root'] .editor-bottom-bar button").click()`, 100);
  await waitFor(`window.__savedEdited !== "c1"`);
  r.newCollectionId = await run(`window.__savedEdited`);
  r.exceptions = logs;
  ws.close();
  const c1 = r.savedAfterPull?.find((c) => c.id === "c1")?.folders?.[0];
  const newFolder = r.savedEdit?.collection?.folders?.at(-1);
  const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
  const checks = [
    ["RCOL-01: the page keeps the pulled payload; deleting another collection saves the legacy folder with its source",
      r.savedAfterPull?.length === 1 && r.savedAfterPull[0].title === "Pulled" && c1?.sources?.length === 1 && c1.catalogSources?.length === 1],
    ["editor: opening a legacy folder shows its catalog source (resolvedSources)", r.folderCards.length === 1],
    ["back stack: Escape on the catalog picker returns to the folder page", r.afterEsc1[0] === "Edit Folder"],
    ["back stack: Escape on the folder page returns to the collection root", r.afterEsc2[0] === "Edit Collection"],
    ["back stack: Escape on the root closes the editor", r.afterEsc3[0] === false],
    ["RCOL-03: upstream prefills a new folder with collections_editor_new_folder and Save is enabled", r.newFolder.title === "New Folder" && r.newFolder.saveDisabled === false],
    ["RCOL-04: upstream NuvioInputField shows its text as a placeholder, no floating label", r.newFolder.floatingLabel === null && r.newFolder.placeholder !== " "],
    ["RCOL-03: a new folder starts with no cover (None selected); cover chips have no check icon",
      JSON.stringify(r.coverChips) === JSON.stringify([{ text: "None", active: true, icon: false }, { text: "Emoji", active: false, icon: false }, { text: "Image URL", active: false, icon: false }])],
    ["RCOL-05: the editor save names the edited collection; the GIF switch writes mobileFocusGifEnabled, not focusGifEnabled",
      r.savedEdit?.edited === "c1" && newFolder?.mobileFocusGifEnabled === false && newFolder?.focusGifEnabled === true],
    ["RCOL-07: new collection and folder ids are UUIDs", uuid.test(r.newCollectionId ?? "") && uuid.test(newFolder?.id ?? "")],
    ["no exceptions", r.exceptions.length === 0],
  ];
  console.log(JSON.stringify(r, null, 1));
  for (const [label, ok] of checks) console.log((ok ? "PASS " : "FAIL ") + label);
  if (checks.some(([, ok]) => !ok)) process.exitCode = 1;
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
