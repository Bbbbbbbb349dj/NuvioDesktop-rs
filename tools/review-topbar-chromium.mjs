// Top navigation bar review (TST-01, 2026-12-18): mounts the real `NavBar` in headless Edge with
// the real app.css and a mocked Tauri `invoke` (no account, no app data, no network), then measures
// the pill track, the selection pill, the icons and labels, and samples the pill across a click
// and a held press, for comparison with `DesktopNavigationBar.kt`, `JellyNavigationBar.kt`,
// `JellyTabs.kt`, `JellyDrawing.kt` and `JellyMotion.kt` (upstream `9419c682c`).
//
// Usage (Windows, from the repo root):
//   node tools/review-topbar-chromium.mjs [path-to-msedge] [screenshot-dir] [navbar-component]
// The optional third argument mounts another NavBar file (used for the before/after evidence).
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
const shots = process.argv[3] && process.argv[3] !== "-" ? process.argv[3] : null;
const component = process.argv[4] ? resolve(process.argv[4]) : join(ui, "lib/NavBar.svelte");
const legacy = !!process.argv[4];
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-topbar-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const GREEN = "#43a047";
const scenarios = {
  "home-hero-1280": { width: 1280, height: 400, current: "home", accent: GREEN },
  "search-1280": { width: 1280, height: 400, current: "search", accent: GREEN, animate: "library", press: "home" },
  "library-1700-white": { width: 1700, height: 400, current: "library", accent: "#f5f5f5" },
  "home-760-blue": { width: 760, height: 400, current: "home", accent: "#1e88e5" },
  "settings-profile-1280": { width: 1280, height: 400, current: "settings", accent: GREEN, profile: true },
  "search-text-1.08": { width: 1280, height: 400, current: "search", accent: GREEN, fontScale: 1.08 },
  // SC-02: the WebView zoom keeps one CSS px per dp; the window is 1.18 times wider in pixels.
  "search-zoom-1.18": { width: 1084, height: 340, current: "search", accent: GREEN, dpr: 1.18 },
  "compact-glow-off": { width: 1280, height: 400, current: "search", accent: GREEN, style: "compact", glow: false },
};

// `DesktopNavigationBar`: icon 26 / 28 / 30 dp by window width, track `(icon + 20 + 64 f) * 4 + 8`
// by `icon + 20`, 10 dp from the top. `jellyPillPath`: inset 4 dp, one tab wide, `height - 8`.
function expected(scenario, fraction) {
  const icon = scenario.width < 800 ? 26 : scenario.width > 1600 ? 30 : 28;
  const w = (icon + 20 + 64 * fraction) * 4 + 8;
  const h = icon + 20;
  const index = ["home", "search", "library", "settings"].indexOf(scenario.current);
  const tab = (w - 8) / 4;
  return { icon, w, h, top: 10, pill: { x: 4 + index * tab, y: 4, w: tab, h: h - 8 }, tab };
}

const near = (a, b, tolerance = 0.6) => a != null && Math.abs(a - b) <= tolerance;

let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
export async function invoke(command: string): Promise<any> { (window as any).__calls = ((window as any).__calls ?? []).concat([command]); return null; }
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
`);
  writeFileSync(join(work, "entry.svelte.ts"), `import { mount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
import { profileStore } from ${JSON.stringify(posix(join(ui, "lib/profiles.svelte.ts")))};
import NavBar from ${JSON.stringify(posix(component))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
const s = w.__scenario;
if (s.profile) {
  const profile = { id: "p1", user_id: "u", profile_index: 1, name: "Tester", avatar_color_hex: "#E53935", avatar_id: null, avatar_url: null,
    profile_background_id: null, profile_background_url: null, uses_primary_addons: true, uses_primary_plugins: true, pin_enabled: false,
    pin_locked_until: null, created_at: "" };
  profileStore.state = { profiles: [profile], activeProfile: profile, isLoaded: true, hasEverSelectedProfile: true,
    rememberLastProfileEnabled: true, activeProfileIndex: 1 } as any;
}
const props = $state({ current: s.current, style: s.style ?? "adaptive", glow: s.glow ?? true, heroEnabled: true,
  onNavigate: (route: string) => { w.__navigations = (w.__navigations ?? []).concat([route]); props.current = route; } });
mount(NavBar, { target: document.getElementById("app")!, props });
`);
  const alias = {
    "@tauri-apps/api/core": posix(join(work, "mock-core.ts")),
    "@tauri-apps/api/event": posix(join(work, "mock-event.ts")),
    "@tauri-apps/api/window": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webviewWindow": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webview": posix(join(work, "mock-window.ts")),
  };
  // `$state` in the entry needs the runes compiler: it is a `.svelte.ts` module.
  writeFileSync(join(work, "main.ts"), `import "./entry.svelte.ts";\n`);
  writeFileSync(join(work, "vite.config.mjs"), `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  resolve: { alias: ${JSON.stringify(alias)} },
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "main.ts", formats: ["iife"], name: "T", fileName: () => "t.js", cssFileName: "t" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  if (shots) mkdirSync(shots, { recursive: true });

  // The highlight: the new pill's clip path, or the old `.item.active` box.
  const measure = `(() => {
    const r = (el) => { const b = el.getBoundingClientRect(); return { x: +b.left.toFixed(2), y: +b.top.toFixed(2), w: +b.width.toFixed(2), h: +b.height.toFixed(2) }; };
    const track = document.querySelector(".track");
    const t = r(track);
    let pill = null;
    const pillEl = document.querySelector(".pill");
    if (pillEl) {
      const nums = (getComputedStyle(pillEl).clipPath.match(/-?\\d+(\\.\\d+)?/g) ?? []).map(Number);
      const xs = nums.filter((_, i) => i % 2 === 0), ys = nums.filter((_, i) => i % 2 === 1);
      const d = getComputedStyle(pillEl).clipPath;
      const pts = [...d.matchAll(/([MHVA])([^MHVAZ]*)/g)];
      let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
      for (const [, cmd, args] of pts) { const a = args.trim().split(/[ ,]+/).map(Number);
        if (cmd === "M") { minX = Math.min(minX, a[0]); maxX = Math.max(maxX, a[0]); minY = Math.min(minY, a[1]); maxY = Math.max(maxY, a[1]); }
        if (cmd === "H") { minX = Math.min(minX, a[0]); maxX = Math.max(maxX, a[0]); }
        if (cmd === "V") { minY = Math.min(minY, a[0]); maxY = Math.max(maxY, a[0]); }
        if (cmd === "A") { minX = Math.min(minX, a[5]); maxX = Math.max(maxX, a[5]); minY = Math.min(minY, a[6]); maxY = Math.max(maxY, a[6]); } }
      pill = { x: +minX.toFixed(2), y: +minY.toFixed(2), w: +(maxX - minX).toFixed(2), h: +(maxY - minY).toFixed(2) };
    } else {
      const active = document.querySelector(".item.active");
      if (active) { const a = r(active); pill = { x: +(a.x - t.x).toFixed(2), y: +(a.y - t.y).toFixed(2), w: a.w, h: a.h }; }
    }
    const slots = [...document.querySelectorAll(".row.inset:not(.pill .row) .slot, .item")];
    const icons = slots.map((slot) => { const svg = slot.querySelector("svg"); if (!svg) return null; const s = r(slot), i = r(svg);
      return { slotCenter: +(s.x + s.w / 2 - t.x).toFixed(2), iconCenter: +(i.x + i.w / 2 - t.x).toFixed(2), iconW: i.w, iconCenterY: +(i.y + i.h / 2 - t.y).toFixed(2) }; });
    const labels = slots.map((slot) => { const l = slot.querySelector(".label"); return l ? { w: r(l).w, opacity: getComputedStyle(l).opacity, font: getComputedStyle(l).fontSize, weight: getComputedStyle(l).fontWeight } : null; });
    const fill = document.querySelector(".pill-fill") ?? document.querySelector(".item.active");
    return { track: t, pill, icons, labels, fill: fill ? getComputedStyle(fill).backgroundColor : null,
      glow: [...document.querySelectorAll(".glow")].map((g) => getComputedStyle(g).backgroundImage !== "none").some(Boolean)
        || [...document.querySelectorAll(".item.active")].some((el) => getComputedStyle(el, "::after").backgroundImage !== "none"),
      navigations: window.__navigations ?? [] };
  })()`;

  const results = {};
  const failures = [];
  const only = process.env.SCENARIOS?.split(",");
  for (const [name, scenario] of Object.entries(scenarios)) {
    if (only && !only.includes(name)) continue;
    const page = join(work, `${name}.html`);
    writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/t.css">
<style>:root{--nuvio-accent:${scenario.accent};--nuvio-font-scale:${scenario.fontScale ?? 1}}
body{margin:0;min-height:200vh;background:linear-gradient(90deg,#b9a93c,#d8cc5a)}</style></head>
<body><div id="app"></div>
<script>window.__scenario=${JSON.stringify(scenario)};</script>
<script src="dist/t.js"></script></body></html>`);
    const port = 9300 + Math.floor(Math.random() * 500);
    child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile-" + name)}`,
      "--allow-file-access-from-files", `--window-size=${Math.round(scenario.width * (scenario.dpr ?? 1))},${Math.round(scenario.height * (scenario.dpr ?? 1))}`,
      `--remote-debugging-port=${port}`, `--force-device-scale-factor=${scenario.dpr ?? 1}`, pathToFileURL(page).href], { stdio: "ignore" });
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
    const evaluate = async (expression) => (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.result?.value;
    await send("Runtime.enable");
    await send("Page.reload");
    await sleep(1200);
    const result = (results[name] = await evaluate(measure));
    result.exceptions = logs;
    const fraction = scenario.style === "compact" || (scenario.current === "home") ? 0 : 1;
    const want = expected(scenario, fraction);
    const check = (label, ok) => { if (!ok) failures.push(`${name}: ${label}`); (result.checks ??= []).push([label, !!ok]); };
    check(`track ${want.w}x${want.h}`, near(result.track.w, want.w) && near(result.track.h, want.h));
    check("track 10 dp from the top", near(result.track.y, want.top));
    check(`pill ${JSON.stringify(want.pill)}`, result.pill && near(result.pill.x, want.pill.x) && near(result.pill.y, want.pill.y) &&
      near(result.pill.w, want.pill.w) && near(result.pill.h, want.pill.h));
    check("pill inside the track (4 dp margin)", result.pill && result.pill.y >= 3.5 && result.pill.y + result.pill.h <= want.h - 3.5);
    check("icons centred in their slot", result.icons.filter(Boolean).every((i) => fraction === 1 || near(i.iconCenter, i.slotCenter)));
    check(`icons ${want.icon - 10} dp`, result.icons.filter(Boolean).every((i) => near(i.iconW, want.icon - 10)));
    check("icons vertically centred", result.icons.filter(Boolean).every((i) => near(i.iconCenterY, want.h / 2)));
    check("no glow at rest", !result.glow);
    check("no exceptions", logs.length === 0);
    if (shots) {
      const shot = await send("Page.captureScreenshot", { clip: { x: result.track.x - 24, y: 0, width: result.track.w + 48, height: 80, scale: 3 } });
      writeFileSync(join(shots, `${name}.png`), Buffer.from(shot.result.data, "base64"));
    }
    if (scenario.animate) {
      // A click on another tab: pointer down, 60 ms, pointer up, sampling the pill every frame.
      const box = await evaluate(`(() => { const el = document.querySelector('[data-route="${scenario.animate}"]') ?? [...document.querySelectorAll(".item")][["home","search","library","settings"].indexOf("${scenario.animate}")]; const b = el.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
      await evaluate(`(() => { window.__samples = []; const t0 = performance.now(); const tick = () => { const m = ${measure}; window.__samples.push({ t: Math.round(performance.now() - t0), x: m.pill?.x, w: m.pill?.w, h: m.pill?.h, glow: m.glow }); if (performance.now() - t0 < 900) requestAnimationFrame(tick); }; requestAnimationFrame(tick); return true; })()`);
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: box.x, y: box.y });
      await send("Input.dispatchMouseEvent", { type: "mousePressed", x: box.x, y: box.y, button: "left", clickCount: 1 });
      await sleep(60);
      await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: box.x, y: box.y, button: "left", clickCount: 1 });
      await sleep(1000);
      result.animation = await evaluate("window.__samples");
      result.afterClick = await evaluate(measure);
      const xs = result.animation.map((s) => s.x).filter((x) => x != null);
      const distinct = new Set(xs.map((x) => Math.round(x))).size;
      check("pill slides over several frames", distinct >= 4);
      check("click navigates once", JSON.stringify(result.afterClick.navigations) === JSON.stringify([scenario.animate]));
      const target = { ...scenario, current: scenario.animate };
      const settled = expected(target, 1).pill;
      check("pill settles on the clicked tab", near(result.afterClick.pill?.x, settled.x) && near(result.afterClick.pill?.w, settled.w));
    }
    if (scenario.press) {
      // A held press: the pill jumps under the pointer, grows 1.3x and the glow shows.
      const box = await evaluate(`(() => { const el = document.querySelector('[data-route="${scenario.press}"]') ?? [...document.querySelectorAll(".item")][0]; const b = el.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: box.x, y: box.y });
      await send("Input.dispatchMouseEvent", { type: "mousePressed", x: box.x, y: box.y, button: "left", clickCount: 1 });
      await sleep(400);
      result.held = await evaluate(measure);
      if (shots) {
        const t = result.held.track;
        const shot = await send("Page.captureScreenshot", { clip: { x: t.x - 24, y: 0, width: t.w + 48, height: 80, scale: 3 } });
        writeFileSync(join(shots, `${name}-held.png`), Buffer.from(shot.result.data, "base64"));
      }
      await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: box.x, y: box.y, button: "left", clickCount: 1 });
      await sleep(900);
      check("held press shows the glow", result.held.glow);
      check("held press grows the pill (1.3x)", result.held.pill && result.held.pill.h > expected(scenario, 1).pill.h * 1.2);
    }
    ws.close();
    child.kill();
    await sleep(300);
  }
  if (shots) writeFileSync(join(shots, "results.json"), JSON.stringify(results, null, 1));
  for (const [name, result] of Object.entries(results)) {
    const failed = (result.checks ?? []).filter(([, ok]) => !ok).map(([label]) => label);
    console.log(`${name}: track ${result.track.w}x${result.track.h}, pill ${JSON.stringify(result.pill)}` +
      (result.held ? `, held pill ${JSON.stringify(result.held.pill)}` : "") +
      (result.animation ? `, pill x over the click ${JSON.stringify(result.animation.map((s) => s.x == null ? null : Math.round(s.x)).filter((x, i, a) => i === 0 || x !== a[i - 1]))}` : "") +
      ` — ${failed.length ? "FAIL " + failed.join("; ") : "ok"}`);
  }
  if (!legacy && failures.length) {
    console.error("FAILED:\n" + failures.join("\n"));
    process.exitCode = 1;
  } else if (legacy) {
    console.error("Legacy component (evidence only), failed checks:\n" + failures.join("\n"));
  }
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true });
}
