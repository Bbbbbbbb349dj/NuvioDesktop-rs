// Hidden-scrollbar review (2026-12-17): mounts the real Home `VirtualShelf` (poster row) and the
// episode-rail `ShelfRow showScrollbar` in a real Chromium (Edge/Chrome headless) with the real
// app.css, then measures
//   - whether a drawn horizontal scrollbar sits under each row (`.horizontal-scrollbar`),
//   - whether a native scrollbar takes space (`offsetHeight - clientHeight`) on the row scroller
//     and on a `overflow-y: auto` panel with and without `scrollbar-width: thin`,
//   - that the row still scrolls with a real mouse wheel (shift+wheel and horizontal wheel),
//     a real mouse drag (`desktopDragScroll`) and keyboard arrows (`desktopSpatialNav`).
// Input goes through the DevTools protocol (`Input.dispatch*`), i.e. real browser input.
//
// Usage (Windows, from the repo root):
//   node tools/review-scrollbars-chromium.mjs [path-to-msedge-or-chrome] [screenshot.png]
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const ui = join(desktop, "ui/src");
const vite = join(desktop, "node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const browser =
  process.argv[2] ??
  (process.platform === "win32"
    ? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
    : "google-chrome");
const screenshot = process.argv[3];
const posix = (path) => path.replaceAll("\\", "/");
// Inside apps/desktop so the entry resolves `svelte` from its node_modules; removed at the end.
const work = mkdtempSync(join(desktop, ".review-scrollbars-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

let child;
try {
  writeFileSync(
    join(work, "entry.ts"),
    `import { mount, createRawSnippet } from "svelte";
import VirtualShelf from ${JSON.stringify(posix(join(ui, "lib/home/VirtualShelf.svelte")))};
import ShelfRow from ${JSON.stringify(posix(join(ui, "lib/ShelfRow.svelte")))};
import * as nav from ${JSON.stringify(posix(join(ui, "lib/desktopSpatialNav.ts")))};
(window as any).nav = nav;
const items = Array.from({ length: 30 }, (_, i) => ({
  id: "tt" + i, type: "movie", name: "Item " + i, poster: null, banner: null, logo: null,
  posterShape: "poster", description: null, releaseInfo: "2020", rawReleaseDate: null,
  imdbRating: null, genres: [], landscapePoster: null, runtime: null, status: null,
}));
mount(VirtualShelf, { target: document.getElementById("home")!, props: {
  items, baseWidth: 150, radius: 12, hideLabels: false, landscapeMode: false, padX: 24,
  scrollKey: "review", onOpen: () => {},
} as any });
const cards = Array.from({ length: 12 }, (_, i) => '<button class="ep" id="ep' + i + '">E' + (i + 1) + '</button>').join("");
mount(ShelfRow, { target: document.getElementById("episodes")!, props: {
  rowClass: "scroll-row episodes", showScrollbar: true, rowStyle: "gap:12px",
  children: createRawSnippet(() => ({ render: () => '<div style="display:contents">' + cards + '</div>' })),
} as any });
`,
  );
  writeFileSync(
    join(work, "vite.config.mjs"),
    `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.ts", formats: ["iife"], name: "H", fileName: () => "h.js", cssFileName: "h" } } };\n`,
  );
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  writeFileSync(
    join(work, "page.html"),
    `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/h.css">
<style>body{margin:0;background:#0d0d0d;color:#fff}main{width:1200px;padding:24px}
.ep{width:280px;height:158px;flex:none}
.panel{height:120px;width:300px;overflow-y:auto;margin-top:24px}.panel div{height:600px}
.thin{scrollbar-width:thin}</style></head>
<body><main><section class="shelf"><h2>Home</h2><div id="home"></div></section>
<section class="shelf"><h2>Episodes</h2><div id="episodes"></div></section>
<div id="panel-none" class="panel"><div></div></div><div id="panel-thin" class="panel thin"><div></div></div>
</main><script src="dist/h.js"></script></body></html>`,
  );

  const port = 9300 + Math.floor(Math.random() * 500);
  child = spawn(browser, [
    "--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile")}`,
    "--allow-file-access-from-files", "--window-size=1400,1000", `--remote-debugging-port=${port}`,
    pathToFileURL(join(work, "page.html")).href,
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
  const evaluate = async (expression) => {
    const reply = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (reply.result.exceptionDetails) throw new Error(JSON.stringify(reply.result.exceptionDetails));
    return reply.result.result.value;
  };
  const mouse = (type, x, y, extra = {}) =>
    send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, ...extra });

  for (let i = 0; i < 50 && !(await evaluate(`!!document.querySelector("#home .shelf-scroll")`)); i++) await sleep(100);
  await sleep(400);

  const out = {};
  out.rows = await evaluate(`[...document.querySelectorAll(".shelf-scroll")].map((row) => ({
    row: row.className.replace("shelf-scroll", "").trim(),
    drawnScrollbarUnderRow: !!row.closest(".shelf-wrap").querySelector(".horizontal-scrollbar"),
    nativeScrollbarPx: row.offsetHeight - row.clientHeight,
    scrollable: row.scrollWidth > row.clientWidth,
  }))`);
  out.panels = await evaluate(`["panel-none", "panel-thin"].map((id) => {
    const el = document.getElementById(id);
    return { id, nativeScrollbarPx: el.offsetWidth - el.clientWidth };
  })`);

  const row = `document.querySelector("#home .shelf-scroll")`;
  const box = await evaluate(`(() => { const r = ${row}.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
  const scrollLeft = () => evaluate(`${row}.scrollLeft`);
  const reset = () => evaluate(`(${row}.scrollLeft = 0, new Promise((done) => setTimeout(done, 100)))`);

  // Shift + vertical wheel (Windows mouse wheel over a shelf) and a horizontal trackpad wheel.
  await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: box.x, y: box.y, deltaX: 0, deltaY: 300, modifiers: 8 });
  await sleep(600);
  out.shiftWheelScrollLeft = await scrollLeft();
  await reset();
  await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: box.x, y: box.y, deltaX: 300, deltaY: 0 });
  await sleep(600);
  out.horizontalWheelScrollLeft = await scrollLeft();
  await reset();

  // Mouse drag to the left by 400 px (`desktopDragScroll`).
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: box.x, y: box.y, button: "none", buttons: 0 });
  await mouse("mousePressed", box.x, box.y, { clickCount: 1 });
  for (let step = 1; step <= 20; step++) {
    await mouse("mouseMoved", box.x - step * 20, box.y);
    await sleep(16);
  }
  await sleep(60);
  await mouse("mouseReleased", box.x - 400, box.y, { clickCount: 1 });
  await sleep(800);
  out.dragScrollLeft = await scrollLeft();
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5, button: "none", buttons: 0 });
  await reset();

  // Keyboard row reveal: focus the first card, then ArrowRight through `desktopSpatialNav`.
  out.keyboard = await evaluate(`(async () => {
    document.documentElement.dataset.navActive = "true";
    const first = ${row}.querySelector("button, a, [tabindex]");
    first.focus();
    for (let i = 0; i < 10; i++) {
      nav.spatialNavigate("ArrowRight");
      await new Promise((done) => setTimeout(done, 120));
    }
    await new Promise((done) => setTimeout(done, 600));
    const focused = document.activeElement;
    const rowRect = ${row}.getBoundingClientRect();
    const rect = focused.getBoundingClientRect();
    document.documentElement.dataset.navActive = "false";
    return { scrollLeft: ${row}.scrollLeft, focusedInsideRow: ${row}.contains(focused),
      focusedVisible: rect.left >= rowRect.left - 1 && rect.right <= rowRect.right + 1 };
  })()`);

  if (screenshot) {
    await evaluate(`(document.documentElement.dataset.navActive = "false", 0)`);
    const shot = await send("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: 1260, height: 820, scale: 1 } });
    writeFileSync(screenshot, Buffer.from(shot.result.data, "base64"));
    out.screenshot = screenshot;
  }
  console.log(JSON.stringify(out, null, 2));
  ws.close();
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
