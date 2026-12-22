// Streams list rendering review (TST-29, 2026-12-21): mounts the real `StreamsPanel` in headless
// Chromium (or Edge) with the real app.css, a mocked Tauri `invoke` and invented aggregator-style
// streams (no account, no app data, no network). One addon answers 50, 300 or 600 streams at once and
// a second one 100 more 2 s later; the page measures, from each batch's delivery, when it is painted,
// the long tasks, the stream cards in the DOM and a scripted scroll. Checks: with 600 streams fewer
// than 60 cards in the DOM and the first batch painted within the budget.
//
// Usage (from the repo root):
//   node tools/review-streams-chromium.mjs [path-to-chromium-or-msedge] [budget-ms]
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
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
const budgetMs = Number(process.argv[3] ?? 250);
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-streams-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// Invented streams in the shape of an aggregator addon (two-line name, three-line description).
function streams(n, seed, prefix, title, addonId, addonName) {
  let state = seed;
  const rnd = () => ((state = (state * 1103515245 + 12345) % 2147483648) / 2147483648);
  const pick = (list) => list[Math.floor(rnd() * list.length)];
  const qualities = [["4k", "2160p", "HDR"], ["4k", "2160p", "DV"], ["1080p", "1080p", ""], ["720p", "720p", ""]];
  const out = [];
  for (let i = 0; i < n; i++) {
    const [q, res, hdr] = pick(qualities);
    const size = 0.7 + rnd() * 79;
    const file = `${title.replaceAll(" ", ".")}.2024.${res}.${pick(["BluRay.REMUX", "WEB-DL", "WEBRip"])}.${hdr ? hdr + "." : ""}${pick(["HEVC", "x264", "AV1"])}.${pick(["TrueHD.Atmos.7.1", "DDP.5.1", "AAC.2.0"])}-${pick(["FLUX", "NTb", "SPARKS"])}.mkv`;
    out.push({
      name: `[RD+] ${prefix}\n${q}${hdr ? " " + hdr : ""}`,
      title: null,
      description: `${file}\n👤 ${1 + Math.floor(rnd() * 2500)} 💾 ${size.toFixed(1)} GB ⚙️ ${pick(["1337x", "YTS", "Nyaa"])}\n${pick(["🇬🇧", "🇬🇧 / 🇫🇷", "Multi Audio / 🇬🇧 / 🇪🇸"])}`,
      url: `http://127.0.0.1:1/${prefix}/${i}.mkv`, infoHash: null, fileIdx: null, externalUrl: null, sourceName: null,
      addonName, addonId, addonLogo: null, badges: [], externalSubtitles: [],
      behaviorHints: { videoHash: null, bingeGroup: `${prefix}|${q}`, notWebReady: false, filename: file,
        videoSize: Math.round(size * 1024 ** 3), proxyHeaders: null },
    });
  }
  return out;
}

const AGG = "addon:http://127.0.0.1:1/agg/manifest.json";
const LATE = "addon:http://127.0.0.1:1/late/manifest.json";
const scenarios = Object.fromEntries([50, 300, 600].map((n) => [`s${n}`, {
  n, width: 1600, height: 960,
  agg: streams(n, n, "Aggregator", `Render Test ${n}`, AGG, "Aggregator"),
  late: streams(100, 7 + n, "LateSource", `Render Test ${n}`, LATE, "LateSource"),
}]));

let child;
const results = {};
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const deliver = (channel: any, event: any, label: string) => {
  const at = performance.now();
  channel.onmessage(event);
  requestAnimationFrame(() => requestAnimationFrame(() => {
    w.__batches.push({ label, paint: performance.now() - at, cards: document.querySelectorAll(".stream-card").length });
  }));
};
export async function invoke(command: string, args?: any): Promise<any> {
  const s = w.__scenario;
  switch (command) {
    case "streams_sources": return { sources: [
      { addonId: "${AGG}", addonName: "Aggregator", preferred: false },
      { addonId: "${LATE}", addonName: "LateSource", preferred: false }],
      installedOrder: ["Aggregator", "LateSource"], emptyReason: null, embedded: null };
    case "streams_search": {
      const channel = args.onEvent;
      await sleep(30);
      deliver(channel, { kind: "addon", addonId: "${AGG}", streams: s.agg, error: null, loading: false }, "first " + s.agg.length);
      await sleep(2000);
      deliver(channel, { kind: "addon", addonId: "${LATE}", streams: s.late, error: null, loading: false }, "late " + s.late.length);
      await sleep(50);
      channel.onmessage({ kind: "done" });
      return null;
    }
    case "stream_auto_play_context": return { settings: { mode: "MANUAL", reuseLastLinkEnabled: false, source: "ALL_SOURCES" }, autoPlayEnabled: false, persistedBingeGroup: null };
    case "network_probe": return "Online";
    case "plugins_state": return { pluginsEnabled: false, groupStreamsByRepository: false, repositories: [], scrapers: [] };
    case "plugins_enabled_scrapers": return [];
    default: return null;
  }
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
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
  writeFileSync(join(work, "entry.ts"), `import { mount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
import StreamsPanel from ${JSON.stringify(posix(join(ui, "views/StreamsPanel.svelte")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
w.__batches = [];
w.__longTasks = [];
try {
  new PerformanceObserver((list) => { for (const e of list.getEntries()) w.__longTasks.push(Math.round(e.duration)); })
    .observe({ type: "longtask", buffered: true });
} catch {}
const meta = { id: "tst29:" + w.__scenario.n, type: "movie", name: "Render Test " + w.__scenario.n, description: "Invented.",
  logo: null, poster: null, background: null };
mount(StreamsPanel, { target: document.getElementById("app")!, props: {
  meta, title: meta.name, logo: null, poster: null, background: null, episode: null, onClose: () => {},
} as any });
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
  build: { outDir: "dist", emptyOutDir: true, minify: true, cssCodeSplit: false,
    lib: { entry: "entry.ts", formats: ["iife"], name: "H", fileName: () => "h.js", cssFileName: "h" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: process.platform === "win32" });

  const scroll = `(async () => {
    const list = document.querySelector(".stream-list");
    const gaps = []; let last = performance.now();
    for (let f = 0; f < 90; f++) { list.scrollTop += 60; await new Promise((d) => requestAnimationFrame(d)); const now = performance.now(); gaps.push(now - last); last = now; }
    gaps.sort((a, b) => a - b);
    const avg = gaps.reduce((a, b) => a + b, 0) / gaps.length;
    const cards = document.querySelectorAll(".stream-card").length;
    list.scrollTop = 0;
    return { avg: +avg.toFixed(1), p95: +gaps[Math.floor(gaps.length * 0.95)].toFixed(1), max: Math.round(gaps[gaps.length - 1]), cards };
  })()`;
  for (const [name, scenario] of Object.entries(scenarios)) {
    const page = join(work, `${name}.html`);
    writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/h.css">
<style>body{margin:0;background:#0d0d0d}</style></head>
<body><div id="app"></div>
<script>try{localStorage.clear();}catch(e){}
window.__scenarioData=${JSON.stringify(scenario)};</script>
<script src="dist/h.js"></script></body></html>`);
    const port = 9300 + Math.floor(Math.random() * 500);
    child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions", "--disable-sync",
      "--no-default-browser-check", `--user-data-dir=${join(work, "profile-" + name)}`, "--allow-file-access-from-files",
      `--window-size=${scenario.width},${scenario.height}`, `--remote-debugging-port=${port}`, "--force-device-scale-factor=1",
      pathToFileURL(page).href], { stdio: "ignore" });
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
    const exceptions = [];
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.method === "Runtime.exceptionThrown") exceptions.push(message.params.exceptionDetails.exception?.description?.slice(0, 300));
      if (message.id && pending.has(message.id)) { pending.get(message.id)(message); pending.delete(message.id); }
    });
    const send = (method, params = {}) => new Promise((done) => { const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params })); });
    const evaluate = async (expression) => (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.result?.value;
    await send("Runtime.enable");
    await send("Page.reload");
    await sleep(3500);
    const state = await evaluate(`({ batches: window.__batches, longTasks: window.__longTasks })`);
    const scrolled = await evaluate(scroll);
    // A focused card keeps the focus, and its neighbours stay drawn, after a scroll away
    // (keyboard and controller moves go on from it).
    const focus = await evaluate(`(async () => {
      const frame = () => new Promise((d) => requestAnimationFrame(d));
      const list = document.querySelector(".stream-list");
      const card = [...document.querySelectorAll(".stream-card")][3];
      const row = (el) => el?.closest("[data-row-key]")?.dataset.rowKey ?? null;
      card.focus(); await frame();
      const before = row(document.activeElement);
      list.scrollTop += 6000; await frame(); await frame(); await frame();
      const after = row(document.activeElement);
      const keys = [...document.querySelectorAll("[data-row-key]")].map((e) => e.dataset.rowKey);
      const at = keys.indexOf(before);
      list.scrollTop = 0;
      return { kept: before !== null && before === after, neighbours: at > 0 && at < keys.length - 1 };
    })()`);
    results[name] = { ...state, scroll: scrolled, focus, exceptions };
    ws.close();
    child.kill();
    child = null;
    await sleep(300);
  }
} finally {
  if (child) child.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true });
}

const checks = [];
const s600 = results.s600;
const first = s600?.batches?.find((batch) => batch.label.startsWith("first"));
checks.push([`600 streams: fewer than 60 cards in the DOM (${s600?.scroll?.cards})`, (s600?.scroll?.cards ?? 999) < 60]);
checks.push([`600 streams: first batch painted within ${budgetMs} ms (${first ? Math.round(first.paint) : "?"} ms)`, !!first && first.paint < budgetMs]);
for (const [name, result] of Object.entries(results)) {
  checks.push([`${name}: no exception`, result.exceptions.length === 0]);
  checks.push([`${name}: the focused card keeps the focus and its neighbours after a scroll away`, !!result.focus?.kept && !!result.focus?.neighbours]);
}
console.log(JSON.stringify(results, null, 1));
for (const [label, ok] of checks) console.log(`${ok ? "PASS" : "FAIL"} ${label}`);
process.exitCode = checks.every(([, ok]) => ok) ? 0 : 1;
