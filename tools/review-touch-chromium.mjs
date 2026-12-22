// Touch review (TCH-xx, 2026-12-21 audit): mounts the real `CalendarPhoneLayout` and
// `MaterialSlider` in headless Edge with the real app.css and a mocked Tauri `invoke` (no account,
// no app data, no network) and drives them with CDP touch and mouse input. The Home hero is in
// `review-home-chromium.mjs` (scenario `hero-swipe`).
//
// Usage (Windows, from the repo root):
//   node tools/review-touch-chromium.mjs [path-to-msedge]
// A failed check is printed and the script exits with code 1.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { mouseDrag, touchDrag } from "./review-drag-scroll.mjs";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const ui = join(desktop, "ui/src");
const vite = join(desktop, "node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const browser = process.argv[2] ?? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-touch-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
export async function invoke(): Promise<any> { return null; }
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
import CalendarPhoneLayout from ${JSON.stringify(posix(join(ui, "lib/calendar/CalendarPhoneLayout.svelte")))};
import MaterialSlider from ${JSON.stringify(posix(join(ui, "lib/settings/MaterialSlider.svelte")))};
import { desktopVerticalDragScroll } from ${JSON.stringify(posix(join(ui, "lib/desktopDragScroll.ts")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
const target = document.getElementById("app")!;
if (location.hash === "#calendar") {
  const today = 20440;
  const iso = (day: number) => new Date(day * 86_400_000).toISOString().slice(0, 10);
  const days = Array.from({ length: 8 }, (_, d) => ({ epochDay: today + d, entries: Array.from({ length: 30 }, (_, e) => ({
    key: d + ":" + e, contentId: "tmdb:" + (100 + e), contentType: "series", name: "Show " + e, poster: null, background: null,
    episode: { video_id: "tmdb:" + (100 + e) + ":1:" + d, season: 1, episode: d + 1, title: "Episode", released: iso(today + d), thumbnail: null },
    releasedAt: (today + d) * 86_400_000 })) }));
  const calendarState = { days, daysByDate: Object.fromEntries(days.map((day) => [String(day.epochDay), day])), today, firstMonth: { year: 2025, month: 1 },
    lastMonth: { year: 2027, month: 12 }, focusDayIndex: 0, hasRefreshed: true, isRefreshing: false, isLoading: false, blurUnwatchedEpisodes: false,
    useEpisodeThumbnails: true, watchedKeys: [], completedRefreshes: 1, targetsSignature: "" };
  const date = new Date(today * 86_400_000);
  const cells = Array.from({ length: 42 }, (_, i) => ({ epochDay: today - 20 + i, dayOfMonth: (i % 30) + 1, inMonth: true, isToday: i === 20, poster: null, background: null, overflow: 0 }));
  target.style.height = "100vh";
  mount(CalendarPhoneLayout, { target, props: { calendarState: calendarState as any, viewMode: "MONTH", month: { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1 },
    selectedDay: today, firstDayOfWeek: 1, cells, onViewModeChange() {}, onMonthChange() {}, onDaySelected() {}, onEntryClick() { w.__opened = (w.__opened ?? 0) + 1; }, onBack() {} } });
} else {
  target.style.cssText = "height:100vh;overflow-y:auto";
  const box = target.appendChild(document.createElement("div"));
  box.style.cssText = "width:400px;margin:200px 100px 3000px";
  desktopVerticalDragScroll(target, undefined);
  w.__slider = 0;
  mount(MaterialSlider, { target: box, props: { value: 0, min: 0, max: 100, step: 1, label: "Slider", oninput: (value: number) => (w.__slider = value), onchange: () => (w.__changed = (w.__changed ?? 0) + 1) } });
}
`);
  const alias = {
    "@tauri-apps/api/core": posix(join(work, "mock-core.ts")),
    "@tauri-apps/api/event": posix(join(work, "mock-event.ts")),
    "@tauri-apps/api/window": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webviewWindow": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webview": posix(join(work, "mock-window.ts")),
  };
  writeFileSync(join(work, "vite.config.mjs"), `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })], resolve: { alias: ${JSON.stringify(alias)} },
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.svelte.ts", formats: ["iife"], name: "T", fileName: () => "t.js", cssFileName: "t" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  const page = join(work, "page.html");
  writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8"><link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}"><link rel="stylesheet" href="dist/t.css">
<style>body{margin:0}</style></head><body><div id="app"></div><script src="dist/t.js"></script></body></html>`);

  const checks = [];
  for (const name of ["calendar", "slider"]) {
    const port = 9300 + Math.floor(Math.random() * 500);
    child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions", "--disable-sync", "--no-default-browser-check",
      `--user-data-dir=${join(work, "profile-" + name)}`, "--allow-file-access-from-files", "--window-size=900,1000",
      `--remote-debugging-port=${port}`, "--force-device-scale-factor=1", `${pathToFileURL(page).href}#${name}`], { stdio: "ignore" });
    let target;
    for (let i = 0; i < 100 && !target; i++) {
      await sleep(100);
      try {
        target = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((entry) => entry.type === "page" && entry.url.startsWith("file:"));
      } catch {}
    }
    if (!target) throw new Error("browser did not start");
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((done) => ws.addEventListener("open", done, { once: true }));
    let nextId = 0;
    const pending = new Map();
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      pending.get(message.id)?.(message);
      pending.delete(message.id);
    });
    const send = (method, params = {}) => new Promise((done) => { const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params })); });
    const evaluate = async (expression) => {
      const { result } = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
      if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? "evaluation failed");
      return result.result.value;
    };
    await sleep(1200);
    await send("Page.bringToFront");
    if (name === "calendar") {
      const state = () => evaluate(`({ month: Math.round(document.querySelector(".phone-month-panel").getBoundingClientRect().height), scrollTop: Math.round(document.querySelector(".phone-scroll").scrollTop), max: document.querySelector(".phone-scroll").scrollHeight - document.querySelector(".phone-scroll").clientHeight, rows: document.querySelectorAll(".phone-content button").length, opened: window.__opened ?? 0 })`);
      const open = await state();
      for (const [label, drag] of [["touch", touchDrag], ["mouse", mouseDrag]]) {
        const from = { x: 450, y: 850 };
        await drag(send, sleep, from, 90, 6);
        await sleep(900);
        const collapsed = await state();
        checks.push([`TCH-05 ${label}: a short drag up collapses the month and leaves the list ${JSON.stringify([open, collapsed])}`,
          collapsed.month < open.month - 100 && collapsed.scrollTop === 0]);
        await drag(send, sleep, from, 300, 10);
        await sleep(1500);
        const scrolled = await state();
        checks.push([`TCH-05 ${label}: collapsed, the next drag scrolls the list ${JSON.stringify(scrolled)}`, scrolled.month === collapsed.month && scrolled.scrollTop > 200]);
        await evaluate(`document.querySelector(".phone-scroll").scrollTop = 0`);
        await sleep(200);
        await drag(send, sleep, { x: 450, y: 500 }, -120, 6);
        await sleep(900);
        const reopened = await state();
        checks.push([`TCH-05 ${label}: a drag down at the top opens the month ${JSON.stringify(reopened)}`, reopened.month === open.month && reopened.scrollTop === 0]);
        checks.push([`TCH-05 ${label}: no drag opens a title`, reopened.opened === 0]);
      }
    } else {
      const at = { x: 120, y: 222 };
      await touchDrag(send, sleep, at, 0, 10, 200);
      await sleep(300);
      const slider = await evaluate(`({ value: window.__slider, changed: window.__changed ?? 0, scrollTop: document.getElementById("app").scrollTop })`);
      checks.push([`a touch drag moves a settings slider and not the list ${JSON.stringify(slider)}`, slider.value > 40 && slider.changed >= 1 && slider.scrollTop === 0]);
    }
    ws.close();
    child.kill();
    await sleep(300);
  }
  for (const [label, ok] of checks) console.log(`${ok ? "ok  " : "FAIL"} ${label}`);
  if (checks.some(([, ok]) => !ok)) process.exitCode = 1;
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true });
}
