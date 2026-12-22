// Remaining UI review (2026-12-18, UIX-01..UIX-08): mounts the real `DownloadsView`,
// `PlaybackAudioPage` and `AuthScreen` in a real Chromium (Edge or Chrome headless) with the real
// app.css, a mocked Tauri `invoke` and fake data (no account, no app data, no network), then
// measures the boxes and styles to compare with the upstream values computed from code
// (`DownloadsScreen.kt`, `DownloadRows.kt`, `DownloadArtwork.kt`, `DownloadActionSheet.kt`,
// `Components.kt`, `PlaybackAudioSettings.kt`, `DeviceLinkAuthSection.kt`).
//
// Usage (Windows, from the repo root):
//   node tools/review-ui-remaining-chromium.mjs [path-to-msedge-or-chrome] [screenshot-dir]
// SCENARIOS=a,b limits the run; FONT_SCALE=1.08 applies the app text scale.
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
const WIDTH = 1400;
const HEIGHT = 900;
const FONT_SCALE = Number(process.env.FONT_SCALE ?? "1");
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-ui-remaining-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const MB = 1024 * 1024;
const GB = 1024 * MB;
// Invented titles; no real releases.
const base = {
  contentType: "movie", parentMetaType: "movie", logo: null, poster: null, background: null,
  seasonNumber: null, episodeNumber: null, episodeTitle: null, episodeThumbnail: null,
  streamTitle: "Stream", streamSubtitle: null, providerName: "Local addon", providerAddonId: null,
  sourceUrl: "http://127.0.0.1/none", sourceHeaders: {}, sourceResponseHeaders: {}, torrentSource: null,
  subtitleRequests: [], sourceSubtitles: [], localFileUri: null, fileName: "file.mkv", errorMessage: null,
  updatedAtEpochMs: 0,
};
const episode = (id, show, season, number, title, extra) => ({
  ...base, id, contentType: "series", parentMetaType: "series", parentMetaId: show, videoId: `${show}:${season}:${number}`,
  title: show === "tt9000002" ? "Harbour Lights" : "Quiet Valley", seasonNumber: season, episodeNumber: number, episodeTitle: title, ...extra,
});
const ITEMS = [
  { ...base, id: "m1", parentMetaId: "tt9000001", videoId: "tt9000001", title: "Paper Kites", status: "Downloading", downloadedBytes: 1.2 * GB, totalBytes: 3 * GB, createdAtEpochMs: 10 },
  episode("e1", "tt9000002", 1, 2, "The Lighthouse", { status: "Paused", downloadedBytes: 300 * MB, totalBytes: 900 * MB, createdAtEpochMs: 9 }),
  episode("e2", "tt9000002", 1, 3, "Low Tide", { status: "Failed", downloadedBytes: 0, totalBytes: null, errorMessage: null, createdAtEpochMs: 8 }),
  { ...base, id: "m2", parentMetaId: "tt9000003", videoId: "tt9000003", title: "North Line", status: "Downloading", downloadedBytes: 420 * MB, totalBytes: null, createdAtEpochMs: 7,
    torrentSource: { infoHash: "0".repeat(40), fileIdx: 0, filename: null, trackers: [] } },
  { ...base, id: "m3", parentMetaId: "tt9000004", videoId: "tt9000004", title: "Glass Orchard", status: "Completed", downloadedBytes: 2.4 * GB, totalBytes: 2.4 * GB, createdAtEpochMs: 6 },
  episode("e3", "tt9000005", 1, 1, "Arrival", { status: "Completed", downloadedBytes: 700 * MB, totalBytes: 700 * MB, createdAtEpochMs: 5 }),
  episode("e4", "tt9000005", 1, 2, "Second Light", { status: "Completed", downloadedBytes: 710 * MB, totalBytes: 710 * MB, createdAtEpochMs: 4 }),
  episode("e5", "tt9000005", 2, 1, "Return", { status: "Downloading", downloadedBytes: 100 * MB, totalBytes: 800 * MB, createdAtEpochMs: 3 }),
];
const WATCH = {
  m3: { isWatched: false, progress: 0.4, remainingMs: 50 * 60_000 },
  e3: { isWatched: true, progress: 1, remainingMs: 0 },
  e4: { isWatched: false, progress: 0.25, remainingMs: 30 * 60_000 },
};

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
    case "downloads_state": return { items: s.items ?? [], torrentStats: {}, queuedTorrentIds: [] };
    case "downloads_watch_statuses": return s.watch ?? {};
    case "audio_settings_get": return s.audio;
    case "audio_settings_set": return { ...s.audio, ...args.settings };
    case "player_settings_get": return { externalPlayerEnabled: false };
    case "auth_link": {
      args.updates.onmessage({ phase: "waiting", code: "ABCD-1234", url: s.linkUrl });
      if (s.completing) setTimeout(() => args.updates.onmessage({ phase: "completing" }), 50);
      return new Promise(() => {});
    }
    default: return null;
  }
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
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
import Downloads from ${JSON.stringify(posix(join(ui, "views/DownloadsView.svelte")))};
import Audio from ${JSON.stringify(posix(join(ui, "views/settings/PlaybackAudioPage.svelte")))};
import Auth from ${JSON.stringify(posix(join(ui, "views/AuthScreen.svelte")))};
import { session } from ${JSON.stringify(posix(join(ui, "lib/session.svelte.ts")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
const s = w.__scenario;
const target = document.getElementById("app")!;
if (s.component === "downloads") {
  mount(Downloads, { target, props: { initialShowId: s.showId ?? null, posterStyle: { cornerRadiusDp: 12 },
    onBack: () => {}, onOpenDownload: () => {}, onOpenDetails: () => {} } });
} else if (s.component === "audio") {
  target.className = "settings-root";
  mount(Audio, { target });
} else {
  session.status = { link: true, custom: s.custom ?? null } as any;
  mount(Auth, { target, props: { notice: false } });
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

  const AUDIO = { preferredLanguage: "device", secondaryLanguage: null, rememberAudioDelayPerDevice: true,
    downmixEnabled: false, audioOutputChannels: "2.0", maintainOriginalAudioOnDownmix: true, decoderPriority: 1 };
  const scenarios = {
    "downloads-root": { component: "downloads", items: ITEMS, watch: WATCH },
    "downloads-show": { component: "downloads", items: ITEMS, watch: WATCH, showId: "tt9000005" },
    "downloads-empty": { component: "downloads", items: [] },
    "downloads-sheet": { component: "downloads", items: ITEMS, watch: WATCH, clicks: [".more"] },
    "audio": { component: "audio", audio: AUDIO },
    "audio-downmix": { component: "audio", audio: { ...AUDIO, decoderPriority: 2, downmixEnabled: true } },
    "auth-link-custom": { component: "auth", custom: "self-hosted.example", linkUrl: "https://self-hosted.example/link", clicks: [".guest"] },
    "auth-link-completing": { component: "auth", linkUrl: "https://nuvio.tv/link", completing: true, clicks: [".guest"] },
  };
  if (shots) mkdirSync(shots, { recursive: true });

  const measure = `(() => {
    const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }; };
    const st = (el, props) => { if (!el) return null; const cs = getComputedStyle(el); return Object.fromEntries(props.map((p) => [p, cs[p]])); };
    const q = (s) => document.querySelector(s);
    const qa = (s) => [...document.querySelectorAll(s)];
    const TXT = ["color", "fontSize", "lineHeight", "fontWeight"];
    return {
      header: box(q(".header")), title: q(".header .title, .page-title")?.textContent?.trim(), titleStyle: st(q(".header .title"), [...TXT, "letterSpacing"]),
      headerButtons: qa(".header button").map((b) => ({ label: b.getAttribute("aria-label"), box: box(b) })),
      scroll: st(q(".scroll"), ["paddingTop", "paddingLeft", "paddingRight", "paddingBottom", "rowGap"]),
      summary: q(".summary")?.textContent?.trim(), summaryStyle: st(q(".summary"), TXT),
      sections: qa(".section-header").map((el) => ({ text: el.innerText.replace(/\\n/g, " | "), label: st(el.querySelector(".section-label"), [...TXT, "letterSpacing"]), action: st(el.querySelector(".section-action"), TXT), detail: st(el.querySelector(".section-detail"), TXT) })),
      rows: qa(".scroll .row").map((el) => ({
        text: el.innerText.replace(/\\n/g, " | "), box: box(el),
        art: box(el.querySelector(".thumb, .poster")), artRadius: st(el.querySelector(".thumb, .poster"), ["borderTopLeftRadius"]),
        title: st(el.querySelector(".row-title"), TXT), subtitle: st(el.querySelector(".row-subtitle"), TXT), status: st(el.querySelector(".row-status"), TXT),
        trailing: box(el.querySelector(".transfer, .more, .chevron")), trailingColor: st(el.querySelector(".transfer, .more, .chevron"), ["color"]),
        ring: el.querySelector(".ring") ? { box: box(el.querySelector(".ring-box")), cls: el.querySelector(".ring").className, bg: st(el.querySelector(".ring"), ["backgroundImage", "backgroundColor"]) } : null,
        progress: box(el.querySelector(".watch-progress")),
      })),
      empty: q(".empty") ? { text: q(".empty").innerText.replace(/\\n/g, " | "), icon: box(q(".empty-icon")), title: st(q(".empty-title"), TXT), message: st(q(".empty-message"), TXT) } : null,
      sheet: q(".sheet-frame") ? { frame: box(q(".sheet-frame")), header: box(q(".sheet-header")), text: q(".sheet").innerText.replace(/\\n/g, " | "),
        title: st(q(".sheet-title"), TXT), subtitle: st(q(".sheet-subtitle"), TXT), meta: st(q(".sheet-meta"), TXT),
        actions: qa(".sheet-action").map((b) => ({ text: b.innerText.trim(), box: box(b) })) } : null,
      settings: qa(".settings-section").map((el) => ({ label: el.querySelector(".section-label")?.textContent, rows: [...el.querySelectorAll(".group > *")].filter((r) => !r.classList.contains("divider")).map((r) => ({ text: r.innerText.replace(/\\n/g, " | "), disabled: r.matches("[disabled], .disabled, [aria-disabled='true']") || !!r.querySelector("[disabled]") })) })),
      link: q(".link") ? { text: q(".link").innerText.replace(/\\n/g, " | "), button: q(".link .primary")?.innerText?.trim(), spinner: !!q(".link .primary canvas") } : null,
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
<style>body{margin:0;background:#0d0d0d} :root{--nuvio-font-scale:${FONT_SCALE}}</style></head>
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
    for (const selector of scenario.clicks ?? []) {
      await send("Runtime.evaluate", { expression: `(() => { const all = [...document.querySelectorAll(${JSON.stringify(selector)})]; const el = all.find((b) => /link|code/i.test(b.textContent)) ?? all[0]; el?.click(); })()` });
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
