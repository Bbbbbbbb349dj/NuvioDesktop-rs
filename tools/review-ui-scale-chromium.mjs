// Desktop UI and text scale review (SC-01/SC-02/PIP-08, docs/audits/2026-12-17-ui-scale.md).
// Mounts real port components (Home shelf + poster cards, Settings rows, DialogSurface, Sidebar,
// the PiP placeholder) with fixture data in a real Chromium (Edge headless) with the real app.css
// and measures them in DIPs at the main WebView zoom `ui_scale::refresh` applies:
// desktopUiScaleForWindow(inner DIPs) = clamp(min(w / 1280, h / 820), 1, 1.18). The zoom is
// emulated as WebView2 applies it: CSS viewport / zoom, device pixels per CSS px x zoom.
// Upstream (`Theme.kt:200,239-242`): dp x desktopUiScale, sp x desktopUiScale x 1.08. Each
// scenario runs twice: "before" forces `--nuvio-font-scale: 1` (text as before SC-01), "after"
// is the app as shipped; only "after" is checked against upstream.
//
// Usage (Windows, repo root): node tools/review-ui-scale-chromium.mjs [outDir] [browser]
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const ui = join(desktop, "ui/src");
const fonts = join(desktop, "ui/public/fonts");
const vite = join(desktop, "node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const outDir = resolve(process.argv[2] ?? join(root, "target/review-ui-scale"));
const browser = process.argv[3] ?? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
mkdirSync(outDir, { recursive: true });
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-ui-scale-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const imp = (rel) => JSON.stringify(posix(join(ui, rel)));

let child;
try {
  writeFileSync(join(work, "entry.ts"), `import { mount } from "svelte";
import HomeCatalogRowSection from ${imp("lib/home/HomeCatalogRowSection.svelte")};
import SettingsRow from ${imp("lib/settings/SettingsRow.svelte")};
import DialogSurface from ${imp("lib/dialog/DialogSurface.svelte")};
import Sidebar from ${imp("lib/Sidebar.svelte")};
import PipPlaceholder from ${imp("lib/PipPlaceholder.svelte")};
const items = Array.from({ length: 14 }, (_, i) => ({
  id: "tt" + i, type: "movie", name: "Sample Title " + (i + 1), poster: null, banner: null, logo: null,
  posterShape: "poster", description: null, releaseInfo: "2020", rawReleaseDate: null,
  imdbRating: null, genres: [], landscapePoster: null, runtime: null, status: null,
}));
const errors: string[] = [];
const safe = (name: string, fn: () => void) => { try { fn(); } catch (e) { errors.push(name + ": " + e); } };
safe("home", () => mount(HomeCatalogRowSection, { target: document.getElementById("home")!, props: {
  title: "Popular Movies", items, posterStyle: null, padX: 24, scrollKey: "audit", onOpen: () => {}, onViewAll: () => {},
} as any }));
safe("settings", () => {
  const t = document.getElementById("settings")!;
  mount(SettingsRow, { target: t, props: { title: "Playback", description: "Player, subtitles and audio", icon: null, value: null, onclick: () => {} } as any });
  mount(SettingsRow, { target: t, props: { title: "Language", description: null, icon: null, value: "English", onclick: () => {} } as any });
});
safe("dialog", () => mount(DialogSurface, { target: document.getElementById("dialog")!, props: {
  title: "Remove from library?", message: "This title will be removed from your library on all devices.", onDismissRequest: () => {},
} as any }));
safe("sidebar", () => mount(Sidebar, { target: document.getElementById("sidebar")!, props: { current: "home", onNavigate: () => {} } as any }));
safe("pip", () => mount(PipPlaceholder, { target: document.getElementById("pip")!, props: {
  title: "Playing in picture-in-picture", restoreLabel: "Restore", onRestore: () => {},
} as any }));
(window as any).__mountErrors = errors;
`);
  writeFileSync(join(work, "vite.config.mjs"),
    `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.ts", formats: ["iife"], name: "H", fileName: () => "h.js", cssFileName: "h" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  const face = (file, weight) =>
    `@font-face{font-family:"JetBrains Sans";src:url("${pathToFileURL(join(fonts, file))}");font-weight:${weight}}`;
  writeFileSync(join(work, "page.html"), `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/h.css">
<style>${face("jetbrains_sans_regular.ttf", 400)}${face("jetbrains_sans_semibold.ttf", 600)}${face("jetbrains_sans_bold.ttf", 700)}
body{margin:0;background:#0d0d0d;color:#f5f7f8;overflow:hidden}
#sidebar{position:fixed;left:0;top:0;bottom:0}
main{margin-left:84px;padding-top:16px}
#settings{width:720px;margin:12px 24px;background:#151515;border-radius:16px}
#dialog{position:relative;height:260px}
#dialog .dialog-scrim{display:none}
#dialog .dialog-surface{position:absolute !important;left:24px;top:8px;transform:none !important}
#pip{position:relative;height:160px}
#pip .pip-placeholder{position:absolute !important}
</style><style id="variant"></style></head>
<body><div id="sidebar"></div><main><div id="home"></div><div id="settings"></div><div id="dialog"></div><div id="pip"></div></main>
<script src="dist/h.js"></script></body></html>`);

  const port = 9300 + Math.floor(Math.random() * 500);
  child = spawn(browser, [
    "--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile")}`,
    "--allow-file-access-from-files", "--hide-scrollbars", `--remote-debugging-port=${port}`, "about:blank",
  ], { stdio: "ignore" });
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((entry) => entry.type === "page");
    } catch {}
  }
  if (!target) throw new Error("browser did not start");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done) => ws.addEventListener("open", done, { once: true }));
  let nextId = 0;
  const pending = new Map();
  ws.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) { pending.get(message.id)(message); pending.delete(message.id); }
  });
  const send = (method, params = {}) => new Promise((done) => {
    const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async (expression) => {
    const reply = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (reply.result.exceptionDetails) throw new Error(JSON.stringify(reply.result.exceptionDetails));
    return reply.result.result.value;
  };
  await send("Page.enable");

  const measure = () => evaluate(`(() => {
    const q = (s) => document.querySelector(s);
    const box = (s) => { const el = q(s); if (!el) return null; const r = el.getBoundingClientRect(); const st = getComputedStyle(el);
      return { w: +r.width.toFixed(1), h: +r.height.toFixed(1), font: st.fontSize, line: st.lineHeight }; };
    return { viewport: innerWidth + "x" + innerHeight, dpr: devicePixelRatio, mountErrors: window.__mountErrors,
      shelfTitle: box("#home .shelf-title"), posterCard: box("#home .card"), posterArt: box("#home .art"),
      posterTitle: box("#home .title"), posterFallback: box("#home .fallback-title"),
      postersVisible: [...document.querySelectorAll("#home .card")].filter((c) => c.getBoundingClientRect().right <= innerWidth).length,
      settingsRow: box("#settings .row"), settingsTitle: box("#settings .row-title"), settingsDesc: box("#settings .row-desc"),
      dialogSurface: box("#dialog .dialog-surface"), dialogTitle: box("#dialog .dialog-title"), dialogMessage: box("#dialog .dialog-message"),
      sidebar: box("#sidebar .sidebar"), sidebarLabel: box("#sidebar .label"), sidebarIcon: box("#sidebar .icon"),
      pipTitle: box("#pip .pip-placeholder-title"), pipButton: box("#pip .pip-restore-button") };
  })()`);

  // Client areas in DIPs: 1280x800 (zoom 1), 1600x900 (zoom 1.098), 1920x1080 (zoom 1.18), and
  // maximized (taskbar 48 DIP, caption ~31 DIP) 1080p at 100 % (1.18) and 150 % (1.0).
  const uiScale = (w, h) => Math.min(Math.max(Math.min(w / 1280, h / 820), 1), 1.18);
  const scenarios = [
    { name: "1280x800", w: 1280, h: 800, dpr: 1 },
    { name: "1600x900", w: 1600, h: 900, dpr: 1 },
    { name: "1920x1080", w: 1920, h: 1080, dpr: 1 },
    { name: "1080p-100pct", w: 1920, h: 1001, dpr: 1 },
    { name: "1080p-150pct", w: 1280, h: 667, dpr: 1.5 },
  ];
  // Upstream text styles (sp: size / line height) of the measured elements.
  const upstreamText = {
    shelfTitle: [18, 24], // titleLarge, `HomeCatalogRowSection`
    settingsTitle: [15, 22], // bodyLarge, `SettingsComponents.kt:375`
    settingsDesc: [14, 20], // bodyMedium
    dialogTitle: [18, 24], // titleLarge
    dialogMessage: [14, 20], // bodyMedium
    pipTitle: [16, 20], // titleMedium, `PlayerEngine.desktop.kt:397-401`
    pipButton: [14, 18], // labelLarge (Material 3 Button)
  };
  // Upstream dp sizes that must not take the text scale.
  const upstreamDp = { sidebarIconW: 24, pipButtonMinH: 40 };
  const results = {};
  const failures = [];
  const near = (actual, expected) => Math.abs(actual - expected) <= 0.06;
  for (const s of scenarios) {
    for (const variant of ["before", "after"]) {
      const zoom = uiScale(s.w, s.h);
      await send("Emulation.setDeviceMetricsOverride", {
        width: Math.round(s.w / zoom), height: Math.round(s.h / zoom), deviceScaleFactor: s.dpr * zoom, mobile: false,
      });
      await send("Page.navigate", { url: pathToFileURL(join(work, "page.html")).href });
      for (let i = 0; i < 50 && !(await evaluate(`!!document.querySelector("#home .card")`)); i++) await sleep(100);
      await evaluate(`document.getElementById("variant").textContent = ${JSON.stringify(variant === "before" ? ":root{--nuvio-font-scale:1}" : "")}; true`);
      await evaluate(`document.fonts.ready.then(() => true)`);
      await sleep(500);
      const m = await measure();
      m.zoom = zoom;
      // Text sizes in DIPs (CSS px x zoom) next to upstream sp x desktopUiScale x 1.08.
      m.textDip = {};
      for (const [key, [size, line]] of Object.entries(upstreamText)) {
        const el = m[key];
        if (!el) { if (variant === "after") failures.push(`${s.name}: ${key} not mounted`); continue; }
        const font = +(parseFloat(el.font) * zoom).toFixed(2);
        const lineDip = +(parseFloat(el.line) * zoom).toFixed(2);
        const want = [+(size * zoom * 1.08).toFixed(2), +(line * zoom * 1.08).toFixed(2)];
        m.textDip[key] = { font, line: lineDip, upstream: want };
        if (variant === "after" && !(near(font, want[0]) && near(lineDip, want[1]))) {
          failures.push(`${s.name}: ${key} ${font}/${lineDip} DIP, upstream ${want[0]}/${want[1]}`);
        }
      }
      if (variant === "after") {
        const icon = m.sidebarIcon ? +(m.sidebarIcon.w * zoom).toFixed(2) : null;
        if (icon === null || !near(icon, upstreamDp.sidebarIconW * zoom)) failures.push(`${s.name}: sidebar icon ${icon} DIP, upstream ${upstreamDp.sidebarIconW * zoom}`);
        const pipH = m.pipButton ? +(m.pipButton.h * zoom).toFixed(2) : null;
        if (pipH === null || !near(pipH, upstreamDp.pipButtonMinH * zoom)) failures.push(`${s.name}: PiP button ${pipH} DIP tall, upstream ${upstreamDp.pipButtonMinH * zoom}`);
      }
      results[`${s.name}/${variant}`] = m;
      const shot = await send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(outDir, `review-ui-scale-${s.name}-${variant}.png`), Buffer.from(shot.result.data, "base64"));
    }
  }
  console.log(JSON.stringify(results, null, 2));
  writeFileSync(join(outDir, "review-ui-scale-chromium.json"), JSON.stringify(results, null, 2));
  ws.close();
  if (failures.length > 0) {
    console.error("FAILED checks:\n" + failures.join("\n"));
    process.exitCode = 1;
  } else {
    console.log(`text scale checks passed (${scenarios.length} scenarios)`);
  }
} finally {
  child?.kill();
  await sleep(300);
  try { rmSync(work, { recursive: true, force: true }); } catch {}
}
