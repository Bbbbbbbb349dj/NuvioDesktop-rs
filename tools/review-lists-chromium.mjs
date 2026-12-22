// List management review (2026-12-18): mounts the real `TrackingListPickerDialog` and
// `LibraryListManagementDialog` in a real Chromium (Edge or Chrome headless) with the real app.css,
// a mocked Tauri `invoke` and fake lists (no account, no app data, no network), then measures the
// key boxes of each scenario so they can be compared with the upstream values computed from code
// (`TrackingListPickerDialog.kt`, `Dialog.kt`, `LibraryListManagementDialog.kt`,
// `LibraryListEditor.kt`, `LibraryListRows.kt`, `BottomSheet.kt`).
//
// Usage (Windows, from the repo root):
//   node tools/review-lists-chromium.mjs [path-to-msedge-or-chrome] [screenshot-dir]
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
const work = mkdtempSync(join(desktop, ".review-lists-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// Invented list names. Provider ids/names mirror `library_membership.rs`.
const tab = (key, title, providerId, providerName, kind, extra = {}) => ({
  key, title, providerId, providerName, kind, selectionGroup: null, supportedContentTypes: null,
  isMembershipDestination: true, description: null, privacy: null, ...extra,
});
const simkl = (key, title, kind, types, dest = true) =>
  tab(key, title, "simkl", "Simkl", kind, { selectionGroup: "simkl:status", supportedContentTypes: types, isMembershipDestination: dest });
const ALL_TABS = [
  tab("local", "Nuvio Library", null, null, "WATCHLIST"),
  tab("watchlist", "Watchlist", "trakt", "Trakt", "WATCHLIST"),
  tab("personal:1", "Weekend picks", "trakt", "Trakt", "PERSONAL"),
  simkl("simkl:status:watching", "Watching", "STATUS", ["series", "anime"]),
  simkl("simkl:status:plantowatch", "Plan to Watch", "WATCHLIST", ["movie", "series", "anime"]),
  simkl("simkl:status:hold", "On Hold", "STATUS", ["series", "anime"]),
  simkl("simkl:status:completed", "Completed", "STATUS", ["movie", "series", "anime"], false),
  simkl("simkl:status:dropped", "Dropped", "STATUS", ["movie", "series", "anime"]),
  tab("mdblist:watchlist", "Watchlist", "mdblist", "MDBList", "WATCHLIST"),
  tab("mdblist:list:7", "Favourites", "mdblist", "MDBList", "PERSONAL", { privacy: "PRIVATE" }),
];
const MDB_TABS = [
  { key: "mdblist:watchlist", title: "Watchlist", providerId: "MDBLIST", kind: "WATCHLIST", isMembershipDestination: true, privacy: null },
  { key: "mdblist:list:7", title: "Favourites", providerId: "MDBLIST", kind: "PERSONAL", isMembershipDestination: true, privacy: "PRIVATE" },
  { key: "mdblist:list:8", title: "A much longer list name that keeps going to test the two line clamp", providerId: "MDBLIST", kind: "PERSONAL", isMembershipDestination: true, privacy: "PUBLIC" },
];
const ITEM = { id: "tt1000", type: "series", name: "Series A0", poster: null, banner: null, logo: null, description: null,
  releaseInfo: "2001", imdbRating: null, genres: [], posterShape: "poster", addonBaseUrl: null, landscapePoster: null, savedAtEpochMs: 0 };

let child;
try {
  writeFileSync(
    join(work, "mock-core.ts"),
    `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
export async function invoke(command: string, args?: any): Promise<any> {
  w.__calls = (w.__calls ?? []).concat([{ command, args }]);
  const s = w.__scenario;
  switch (command) {
    case "library_list_tabs": if (s.tabsNever) return new Promise(() => {}); return s.tabs;
    case "library_membership_snapshot": if (s.snapshotNever) return new Promise(() => {}); if (s.snapshotError) throw s.snapshotError; return s.snapshot ?? {};
    case "mdblist_library_tabs": return { tabs: s.mdbTabs ?? [], context: s.context === undefined ? "1:1" : s.context };
    case "mdblist_library_create_list": throw s.createError ?? "settings_mdblist_unavailable";
    default: return null;
  }
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
export class Channel { onmessage = () => {}; }
`,
  );
  writeFileSync(join(work, "mock-event.ts"), `export async function listen() { return () => {}; }\nexport async function once() { return () => {}; }\nexport async function emit() {}\n`);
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
import Picker from ${JSON.stringify(posix(join(ui, "lib/TrackingListPickerDialog.svelte")))};
import Manager from ${JSON.stringify(posix(join(ui, "lib/LibraryListManagementDialog.svelte")))};
import { libraryListPicker } from ${JSON.stringify(posix(join(ui, "lib/listPicker.svelte.ts")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
const target = document.getElementById("app")!;
if (w.__scenario.component === "picker") {
  mount(Picker, { target });
  libraryListPicker.request = { item: ${JSON.stringify(ITEM)}, tabs: w.__scenario.preloadTabs ? w.__scenario.tabs : undefined };
} else {
  mount(Manager, { target, props: { onClose: () => { w.__closed = true; } } });
}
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

  const seriesTabs = ALL_TABS.filter((t) => !t.supportedContentTypes || t.supportedContentTypes.includes("series"));
  const scenarios = {
    "picker-full": { component: "picker", tabs: seriesTabs, snapshot: { local: true, "simkl:status:watching": true, "personal:1": true } },
    "picker-local-only": { component: "picker", tabs: [ALL_TABS[0]], snapshot: { local: false } },
    "picker-pending": { component: "picker", tabs: seriesTabs, snapshotNever: true },
    "picker-opened-with-tabs": { component: "picker", tabs: seriesTabs, preloadTabs: true, tabsNever: true, snapshotNever: true },
    "picker-loading": { component: "picker", tabsNever: true },
    "picker-error": { component: "picker", tabs: seriesTabs, snapshotError: "trakt_lists_load_failed" },
    "manage-create": { component: "manager", mdbTabs: MDB_TABS },
    "manage-list": { component: "manager", mdbTabs: MDB_TABS, clicks: [".text-button"] },
    "manage-empty": { component: "manager", mdbTabs: [MDB_TABS[0]], clicks: [".text-button"] },
    "manage-edit": { component: "manager", mdbTabs: MDB_TABS, clicks: [".text-button", ".list-row"] },
    "manage-delete": { component: "manager", mdbTabs: MDB_TABS, clicks: [".text-button", ".list-row", ".text-button.danger"] },
    "manage-context-changed": { component: "manager", mdbTabs: MDB_TABS, type: "New list", createError: "library_list_context_changed", clicks: [".nuvio-primary-button"] },
    "manage-no-context": { component: "manager", mdbTabs: MDB_TABS, context: null },
    "manage-error": { component: "manager", mdbTabs: MDB_TABS, type: "New list", clicks: [".nuvio-primary-button"] },
  };
  if (shots) mkdirSync(shots, { recursive: true });

  const measure = `(() => {
    const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }; };
    const st = (el, props) => { if (!el) return null; const cs = getComputedStyle(el); return Object.fromEntries(props.map((p) => [p, cs[p]])); };
    const q = (s) => document.querySelector(s);
    const qa = (s) => [...document.querySelectorAll(s)];
    const TXT = ["color", "fontSize", "lineHeight", "fontWeight"];
    const surface = q(".dialog-surface, .sheet-frame");
    return {
      container: surface?.className, surface: box(surface), surfaceStyle: st(surface, ["borderTopLeftRadius", "paddingTop", "rowGap"]),
      title: q(".dialog-title")?.textContent, titleStyle: st(q(".dialog-title"), TXT),
      message: q(".dialog-message, .subtitle")?.textContent, messageStyle: st(q(".dialog-message, .subtitle"), TXT),
      error: q(".error, .error-message")?.textContent ?? null, errorStyle: st(q(".error, .error-message"), TXT),
      loading: box(q(".loading")), loadingText: st(q(".loading span"), TXT),
      options: box(q(".options")),
      optionRows: qa(".options button").map((el) => ({ text: el.textContent.trim(), checked: el.getAttribute("aria-checked"), disabled: el.disabled, box: box(el),
        style: st(el, ["backgroundColor", "color", "fontSize", "lineHeight", "fontWeight", "opacity", "paddingTop", "paddingLeft", "borderTopLeftRadius"]),
        label: st(el.querySelector(".option-label"), ["color", "fontWeight"]) })),
      header: box(q(".dialog-header")),
      deleteActions: box(q(".delete-actions")),
      buttons: qa(".dialog-surface button, .sheet-frame button").filter((b) => !b.closest(".options") && !b.closest(".list-rows")).map((b) => ({ text: b.textContent.trim() || b.getAttribute("aria-label"), cls: b.className, disabled: b.disabled, box: box(b), icons: b.querySelectorAll("svg").length, style: st(b, ["backgroundColor", "color", "fontSize", "fontWeight", "borderTopLeftRadius"]) })),
      listRows: qa(".list-row").map((el) => ({ text: el.innerText.replace(/\\n/g, " | "), box: box(el), icons: el.querySelectorAll("svg").length, style: st(el, ["backgroundColor", "paddingTop", "paddingLeft", "columnGap"]), title: st(el.querySelector(".list-title"), TXT), privacy: st(el.querySelector(".list-privacy"), TXT) })),
      empty: q(".empty-lists") ? { text: q(".empty-lists").innerText, icons: q(".empty-lists").querySelectorAll("svg").length, style: st(q(".empty-lists p") ?? q(".empty-lists"), TXT) } : null,
      field: { label: st(q(".field-label"), TXT), labelBox: box(q(".field-label")), input: box(q(".field input")), inputStyle: st(q(".field input"), ["backgroundColor", "borderTopColor", "borderTopLeftRadius", "fontSize"]) },
      privacy: qa(".privacy-option").map((el) => ({ text: el.textContent.trim(), icons: el.querySelectorAll("svg").length, box: box(el), style: st(el, ["backgroundColor", "color", "borderTopColor", "justifyContent", "fontSize"]) })),
      privacyDescription: st(q(".privacy-description"), TXT), deleteMessage: st(q(".delete-message"), TXT),
      active: document.activeElement?.outerHTML.slice(0, 120),
      closed: window.__closed === true,
      calls: (window.__calls ?? []).map((c) => c.command),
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
<script>try{localStorage.clear();}catch(e){}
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
    await sleep(1200);
    if (scenario.type) {
      await send("Runtime.evaluate", { expression: `(() => { const i = document.querySelector(".field input"); i.value = ${JSON.stringify(scenario.type)}; i.dispatchEvent(new Event("input", { bubbles: true })); })()` });
      await sleep(300);
    }
    for (const selector of scenario.clicks ?? []) {
      await send("Runtime.evaluate", { expression: `(() => { const all = [...document.querySelectorAll(${JSON.stringify(selector)})]; const el = all.find((b) => /create|save/i.test(b.textContent)) ?? all[0]; el?.click(); })()` });
      await sleep(600);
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
