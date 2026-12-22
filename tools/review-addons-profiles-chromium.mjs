// Addons manager and Profiles UI audit (2026-12-18): mounts the real `AddonsPage`,
// `ProfileSelectionScreen`, `ProfileEditScreen` and `PinEntryDialog` in headless Edge with the real
// app.css, a mocked Tauri `invoke` and fake data (generic manifests, fake profiles; no account, no
// app data, no network), then measures layout and states for comparison with `AddonsScreen.kt`,
// `ProfileSelectionScreen.kt`, `ProfileEditScreen.kt` and `PinEntryDialog.kt` at `9419c682c`.
//
// Usage (Windows, from the repo root):
//   node tools/review-addons-profiles-chromium.mjs [path-to-msedge] [screenshot-dir]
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
const work = mkdtempSync(join(desktop, ".review-addons-profiles-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const svg = (fill) => "data:image/svg+xml;base64," + Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="${fill}"/></svg>`).toString("base64");

function manifest(id, extra = {}) {
  return {
    id, name: `Example ${id}`, description: `Generic test addon ${id}.`, version: "1.2.0", logoUrl: null,
    resources: [{ name: "catalog", types: ["movie"], idPrefixes: [] }, { name: "stream", types: ["movie", "series"], idPrefixes: [] }],
    types: ["movie", "series"], idPrefixes: ["tt"],
    catalogs: [{ type: "movie", id: "top", name: "Top", extra: [] }, { type: "series", id: "top", name: "Top", extra: [] }],
    behaviorHints: { configurable: true, configurationRequired: false, adult: false, p2p: false },
    transportUrl: `http://local.invalid/${id}/manifest.json`, ...extra,
  };
}
const addon = (id, extra = {}) => ({ manifestUrl: `http://local.invalid/${id}/manifest.json`, userSetName: null, enabled: true, isRefreshing: false, errorMessage: null, manifest: manifest(id), ...extra });
// A row whose manifest never loaded (pulled from the account, or the fetch failed): no manifest, no error in `addon_list`.
const PENDING = { manifestUrl: "http://local.invalid/pending/path/manifest.json?token=abc", userSetName: null, enabled: true, isRefreshing: false, errorMessage: null, manifest: null };
const ADDONS = [addon("a"), addon("b", { enabled: false }), PENDING];

const profile = (index, name, extra = {}) => ({ id: `p${index}`, user_id: "u", profile_index: index, name, avatar_color_hex: ["#1E88E5", "#E53935", "#43A047", "#FB8C00", "#8E24AA", "#00ACC1"][index - 1],
  avatar_id: null, avatar_url: null, profile_background_id: null, profile_background_url: null, uses_primary_addons: false, uses_primary_plugins: false,
  pin_enabled: false, pin_locked_until: null, created_at: "", updated_at: "", ...extra });
const AVATARS = Array.from({ length: 14 }, (_, i) => ({ id: `av${i}`, displayName: `Avatar ${i}`, category: "character", bgColor: "#334455", imageUrl: svg("#7788" + (10 + i)) }));
const PROFILES = [profile(1, "Primary"), profile(2, "Second", { pin_enabled: true }), profile(3, "Third", { avatar_id: "av1" }), profile(4, ""), profile(5, "Fifth")];
const state = (profiles, active = 1) => ({ profiles, activeProfile: profiles.find((p) => p.profile_index === active) ?? null, isLoaded: true, hasEverSelectedProfile: true, rememberLastProfileEnabled: false, activeProfileIndex: active });

const base = { width: 1600, height: 900 };
const scenarios = {
  "addons-list": { ...base, component: "addons", addons: ADDONS },
  "addons-empty": { ...base, component: "addons", addons: [] },
  // Refresh fails after 800 ms: measured while it runs (300 ms) and after (1300 ms).
  "addons-refresh-fails": { ...base, component: "addons", addons: [addon("a")], refreshFail: true, refreshDelay: 800, clickRefresh: true },
  // A list action refused by the backend (secondary profile using the primary addons).
  "addons-primary-toggle": { ...base, component: "addons", addons: [addon("a")], primaryRefuse: true, clickToggle: true },
  "addons-duplicate": { ...base, component: "addons", addons: [addon("a")], duplicate: true, typeUrl: "http://local.invalid/a/manifest.json" },
  "addons-consent": { ...base, component: "addons", addons: [addon("a")], tracking: true, typeUrl: "http://local.invalid/t/manifest.json" },
  "profiles-select": { ...base, component: "select", state: state(PROFILES) },
  "profiles-select-edit": { ...base, component: "select", state: state(PROFILES), clickManage: true },
  "profile-edit-new": { ...base, component: "edit", state: state(PROFILES), editIndex: null },
  "profile-edit-existing": { ...base, component: "edit", state: state(PROFILES), editIndex: 2 },
  "pin-dialog": { ...base, component: "pin", state: state(PROFILES) },
};

let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export async function invoke(command: string, args?: any): Promise<any> {
  const s = w.__scenario;
  w.__calls = (w.__calls ?? []).concat([{ t: Math.round(performance.now() - (w.__t0 ?? 0)), c: command }]);
  switch (command) {
    // The shell lays its runtime state (isRefreshing, errorMessage) over the stored list.
    case "addon_list": return s.addons.map((a: any) => ({ ...a, isRefreshing: !!w.__refreshing?.[a.manifestUrl] || a.isRefreshing, errorMessage: w.__errors?.[a.manifestUrl] ?? a.errorMessage }));
    case "addon_refresh": {
      w.__refreshing = { ...(w.__refreshing ?? {}), [args.manifestUrl]: true };
      w.__errors = { ...(w.__errors ?? {}), [args.manifestUrl]: null };
      w.__emitAddonsState?.();
      await sleep(s.refreshDelay ?? 0);
      w.__refreshing[args.manifestUrl] = false;
      if (s.refreshFail) w.__errors[args.manifestUrl] = "HTTP 500";
      w.__emitAddonsState?.();
      return null;
    }
    case "addon_set_enabled": if (s.primaryRefuse) throw "profile_primary_addons_required"; return s.addons;
    case "addon_install": if (s.duplicate) throw "addon_already_installed"; return s.addons[0];
    case "addon_inspect": if (s.duplicate) throw "addon_already_installed"; return { manifest: { ...s.addons[0].manifest, name: "Tracking example" }, tracking: !!s.tracking };
    case "profiles_state": return s.state;
    case "membership_access_get": return { tier: null, entitlements: [] };
    case "profiles_avatars": return w.__avatars;
    case "profiles_verify_pin": return { unlocked: false, retry_after_seconds: 0, message: null };
    default: return null;
  }
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
export class Channel { onmessage = () => {}; }
`);
  writeFileSync(join(work, "mock-event.ts"), `const w = window as any;
export async function listen(name: string, handler: (event: any) => void) {
  if (name === "addons-state") w.__emitAddonsState = () => handler({ payload: { manifests: false } });
  return () => {};
}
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
  writeFileSync(join(work, "entry.ts"), `import { mount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
import AddonsPage from ${JSON.stringify(posix(join(ui, "views/settings/AddonsPage.svelte")))};
import ProfileSelectionScreen from ${JSON.stringify(posix(join(ui, "views/ProfileSelectionScreen.svelte")))};
import ProfileEditScreen from ${JSON.stringify(posix(join(ui, "views/ProfileEditScreen.svelte")))};
import PinEntryDialog from ${JSON.stringify(posix(join(ui, "lib/profiles/PinEntryDialog.svelte")))};
import { startCloudEvents } from ${JSON.stringify(posix(join(ui, "lib/cloud.svelte.ts")))};
import { profileStore, verifyPin } from ${JSON.stringify(posix(join(ui, "lib/profiles.svelte.ts")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
w.__avatars = w.__avatarData;
w.__t0 = performance.now();
const s = w.__scenario;
if (s.state) { profileStore.state = s.state; profileStore.avatars = w.__avatars; }
startCloudEvents();
const target = document.getElementById("app")!;
if (s.component === "addons") mount(AddonsPage, { target });
if (s.component === "select") mount(ProfileSelectionScreen, { target, props: { onProfileSelected: () => {}, onEditProfile: () => {}, onAddProfile: () => {}, onHoverColorChange: () => {} } as any });
if (s.component === "edit") mount(ProfileEditScreen, { target, props: { profile: s.editIndex ? s.state.profiles.find((p: any) => p.profile_index === s.editIndex) : null, onBack: () => {}, onSaved: () => {} } as any });
if (s.component === "pin") mount(PinEntryDialog, { target, props: { profileName: "Second", onVerify: (pin: string) => verifyPin(2, pin), onDismiss: () => {} } as any });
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
    return {
      overview: qa(".overview-stat").map((e) => e.innerText.replace(/\\s+/g, " ").trim()),
      formMessage: q(".form-message")?.innerText ?? null,
      cards: qa(".addon-card").map((c) => ({ box: box(c), title: c.querySelector("h4")?.innerText, badges: [...c.querySelectorAll(".info-badge")].map((b) => b.innerText),
        body: [...c.querySelectorAll(".addon-body, .addon-summary, .addon-stale-error")].map((b) => b.className.replace(/svelte-\\S+/g, "").trim() + ": " + b.innerText),
        switch: box(c.querySelector(".addon-switch")), icon: st(c.querySelector(".addon-icon"), ["backgroundColor"]), divider: st(c.querySelector(".addon-divider"), ["backgroundColor"]) })),
      empty: q(".empty-title")?.innerText ?? null,
      consent: q(".consent-row") ? { row: box(q(".consent-row")), box: box(q(".consent-checkbox")) } : null,
      modal: qa("[role=dialog], [role=alertdialog]").map((d) => d.innerText.replace(/\\s+/g, " ").slice(0, 200)),
      select: qa(".card").length && q(".manage") ? { cards: qa(".screen .card").map((c) => ({ box: box(c), name: c.querySelector(".name")?.innerText, badge: c.querySelector(".badge")?.className.replace(/svelte-\\S+/g, "").trim() ?? null })),
        manage: { box: box(q(".manage")), text: q(".manage").innerText, anim: st(q(".manage"), ["animationDelay", "animationDuration"]) }, title: box(q("h1")) } : null,
      edit: q(".identity") ? { sections: qa(".list > section, .list > button, .list > header").map((e) => ({ tag: e.tagName, cls: e.className.replace(/svelte-\\S+/g, "").trim(), box: box(e), text: e.innerText.replace(/\\s+/g, " ").slice(0, 90) })),
        primaryRow: { row: box(q(".identity .row")), desc: box(q(".identity .row-desc")), title: st(q(".identity .row-title"), ["fontSize", "fontWeight"]) },
        avatarCells: qa(".avatar-choice").slice(0, 2).map(box), avatarCols: (() => { const xs = new Set(qa(".avatar-choice").map((e) => Math.round(e.getBoundingClientRect().left))); return xs.size; })() } : null,
      pin: q(".pin") ? { pin: box(q(".pin")), title: box(q(".pin h3")), dots: qa(".dot").map(box), keys: qa(".key").slice(0, 3).map(box), error: q(".pin p.error")?.innerText ?? null } : null,
      calls: window.__calls ?? [],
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
<style>:root{--nuvio-border:#252a2a}body{margin:0;background:#0d0d0d}#app{padding:24px 40px}</style></head>
<body><div id="app"></div>
<script>try{localStorage.clear();}catch(e){}
window.__scenarioData=${JSON.stringify(scenario)};
window.__avatarData=${JSON.stringify(AVATARS)};</script>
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
      if (message.id && pending.has(message.id)) { pending.get(message.id)(message); pending.delete(message.id); }
    });
    const send = (method, params = {}) => new Promise((done) => { const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params })); });
    const evaluate = async (expression) => { const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true }); return r.result.exceptionDetails ? { error: r.result.exceptionDetails.text } : r.result.result.value; };
    await send("Runtime.enable");
    await send("Emulation.setDeviceMetricsOverride", { width: scenario.width, height: scenario.height, deviceScaleFactor: 1, mobile: false });
    await send("Page.reload");
    await sleep(1800);
    const result = {};
    if (scenario.clickRefresh) {
      await evaluate(`document.querySelector(".addon-card .icon-button.accent").click()`);
      await sleep(300);
      result.during = await evaluate(measure);
      await sleep(1000);
    }
    if (scenario.clickToggle) { await evaluate(`document.querySelector(".addon-switch").click()`); await sleep(400); }
    if (scenario.typeUrl) {
      await evaluate(`(() => { const i = document.querySelector(".input-field"); i.value = ${JSON.stringify(scenario.typeUrl)}; i.dispatchEvent(new Event("input", { bubbles: true })); })()`);
      await sleep(200);
      await evaluate(`document.querySelector(".primary-button").click()`);
      await sleep(600);
    }
    if (scenario.clickManage) { await evaluate(`document.querySelector(".manage").click()`); await sleep(1200); }
    if (scenario.component === "pin") {
      for (const d of ["1", "2", "3", "4"]) { await evaluate(`document.querySelector(".pin").dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(d)}, bubbles: true }))`); await sleep(50); }
      await sleep(500);
    }
    result.final = await evaluate(measure);
    result.exceptions = logs;
    results[name] = result;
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
