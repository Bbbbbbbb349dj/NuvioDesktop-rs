// `DisintegrationEffect.kt` frames in a real Chromium (Edge/Chrome headless): the real Svelte
// components (poster zoom overlay, Library shelf and grid, Continue Watching row) are bundled with
// the app's Vite and driven on a virtual `requestAnimationFrame` clock, then screenshots taken at
// ash progress 0, 0.25, 0.5, 0.75 and 1 are measured. Upstream draws only the intact part of the
// captured poster, clipped by the moving front, once the ash field exists (`drawAsh`), so the solid
// poster colour must shrink as the front moves and be gone at progress 1.
//
// The test is skipped when no Chromium-based browser is found (set CHROMIUM_PATH to choose one).
// Set DISINTEGRATION_FRAMES_DIR to keep the captured frames as PNG files.
import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const vite = join(desktop, "node_modules/vite/bin/vite.js");
const framesDir = process.env.DISINTEGRATION_FRAMES_DIR ?? null;

function findBrowser() {
  const candidates = [
    process.env.CHROMIUM_PATH,
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/usr/bin/microsoft-edge",
  ];
  return candidates.find((candidate) => candidate && existsSync(candidate)) ?? null;
}

const browser = findBrowser();
const canBuild = existsSync(vite);

const HARNESS = String.raw`<script lang="ts">
  import HomeCatalogRowSection from "../../ui/src/lib/home/HomeCatalogRowSection.svelte";
  import PosterGrid from "../../ui/src/lib/home/PosterGrid.svelte";
  import HomeContinueWatchingSection from "../../ui/src/lib/home/HomeContinueWatchingSection.svelte";
  import NuvioPosterZoomActionOverlay, {
    type PosterZoomAnchor,
  } from "../../ui/src/lib/NuvioPosterZoomActionOverlay.svelte";
  import { ScopedDisintegrationTracker } from "../../ui/src/lib/scopedDisintegrationTracker";
  import {
    DisintegrationRequestController,
    type DisintegrationRequest,
  } from "../../ui/src/lib/disintegrationRequest";
  import { continueWatchingItemKey } from "../../ui/src/lib/disintegrationControllers";
  import type { ContinueWatchingItem, MetaPreview } from "../../ui/src/lib/api";

  let { scenario, api, green, blue }: {
    scenario: "overlay" | "shelf" | "grid" | "cw";
    api: Record<string, unknown>;
    green: string;
    blue: string;
  } = $props();

  const preview = (index: number): MetaPreview => ({
    id: "tt" + index, type: "movie", name: "Title " + index, poster: index === 1 ? green : blue,
    banner: null, logo: null, posterShape: "poster", description: null, releaseInfo: null,
    rawReleaseDate: null, imdbRating: null, genres: [], landscapePoster: null, runtime: null,
    status: null, ageRating: null, language: null, popularity: null,
  });
  const keyOf = (item: MetaPreview) => "library|" + item.type + "|" + item.id;

  // LibraryView: the tracker keeps the armed removal at its index while it disintegrates.
  let items = $state<MetaPreview[]>([1, 2, 3, 4, 5, 6].map(preview));
  const requests = new DisintegrationRequestController<string>();
  let request = $state<DisintegrationRequest<string> | null>(null);
  requests.subscribe((next) => (request = next));
  const tracker = new ScopedDisintegrationTracker<string, string, MetaPreview>(keyOf);
  let version = $state(0);
  const entries = $derived.by(() => {
    void version;
    return tracker.sync("library", items, request);
  });
  const shown = $derived(entries.map((entry) => entry.item));
  function itemState(item: MetaPreview) {
    const entry = entries.find((candidate) => candidate.key === keyOf(item));
    return entry ? { exiting: entry.exiting, key: entry.key } : null;
  }
  function onDisintegrated(key: string) {
    tracker.onDisintegrated(key);
    version++;
  }
  function remove(id: string) {
    const item = items.find((candidate) => candidate.id === id);
    if (!item) return;
    requests.arm(keyOf(item));
    items = items.filter((candidate) => candidate.id !== id);
  }

  let overlay = $state<{ item: MetaPreview; anchor: PosterZoomAnchor } | null>(null);

  const cwItem = (index: number): ContinueWatchingItem => ({
    parentMetaId: "tt" + index, parentMetaType: "movie", videoId: "tt" + index, title: "Title " + index,
    subtitle: "", imageUrl: null, logo: null, poster: index === 1 ? green : blue,
    background: index === 1 ? green : blue, seasonNumber: null, episodeNumber: null, episodeTitle: null,
    episodeThumbnail: null, pauseDescription: null, released: null, isNextUp: false,
    isReleaseAlert: false, isNewSeasonRelease: false, resumePositionMs: 600000,
    resumeProgressFraction: 0.3, durationMs: 6000000, progressFraction: 0.3, shufflePlayback: false,
    isWatched: false,
  });
  let cwItems = $state<ContinueWatchingItem[]>([1, 2, 3, 4].map(cwItem));
  const cwRequests = new DisintegrationRequestController<string>();
  let cwRequest = $state<DisintegrationRequest<string> | null>(null);
  cwRequests.subscribe((next) => (cwRequest = next));

  api.removeTarget = () => {
    if (scenario === "cw") {
      cwRequests.arm(continueWatchingItemKey(cwItems[0]));
      cwItems = cwItems.filter((item) => item.parentMetaId !== "tt1");
    } else {
      remove("tt1");
    }
  };
  api.overlayOpen = () => overlay !== null;
</script>

<div class="stage">
  {#if scenario === "grid"}
    <PosterGrid
      items={shown}
      columns={5}
      posterStyle={null}
      inLibraryView
      {itemState}
      {onDisintegrated}
      onOpen={() => {}}
    />
  {:else if scenario === "cw"}
    <HomeContinueWatchingSection
      items={cwItems}
      posterStyle={null}
      padX={16}
      viewportWidth={1400}
      onItemClick={() => {}}
      onItemLongPress={() => {}}
      disintegrationRequest={cwRequest}
    />
  {:else}
    <HomeCatalogRowSection
      title="Library"
      items={shown}
      posterStyle={null}
      padX={16}
      bottomPadding={0}
      {itemState}
      {onDisintegrated}
      onOpen={() => {}}
      onLongPress={scenario === "overlay" ? (item, anchor) => (overlay = { item, anchor }) : null}
    />
  {/if}
</div>

{#if overlay}
  {@const target = overlay.item}
  <NuvioPosterZoomActionOverlay
    title={target.name}
    anchor={overlay.anchor}
    actions={[{ icon: "deleteOutline", label: "Remove", isDestructive: true, onSelected: () => remove(target.id) }]}
    onDismissed={() => (overlay = null)}
  />
{/if}

<style>
  .stage {
    padding: 24px 0;
  }
</style>
`;

const ENTRY = `import { mount } from "svelte";
import Harness from "./Harness.svelte";
import { fastOutSlowInEasing } from "../../ui/src/lib/easing";
(window as any).harness = {
  mount(scenario: string, green: string, blue: string) {
    const api: Record<string, unknown> = {};
    mount(Harness, { target: document.getElementById("app")!, props: { scenario, api, green, blue } });
    return api;
  },
  fastOutSlowInEasing,
};
`;

const CONFIG = `import { svelte, vitePreprocess } from "@sveltejs/vite-plugin-svelte";
export default {
  logLevel: "warn",
  plugins: [svelte({ configFile: false, preprocess: vitePreprocess(), compilerOptions: { runes: true, css: "injected" } })],
  build: { outDir: "dist", emptyOutDir: true, minify: false, target: "es2022",
    lib: { entry: "entry.ts", formats: ["iife"], name: "H", fileName: () => "h.js" } },
};
`;

// A virtual rAF clock: frames run only when the test advances time.
const CLOCK = `<script>
(() => {
  let now = 1000;
  let next = 0;
  const queue = new Map();
  window.requestAnimationFrame = (callback) => { next += 1; queue.set(next, callback); return next; };
  window.cancelAnimationFrame = (handle) => { queue.delete(handle); };
  window.clock = {
    advance(ms) {
      now += ms;
      const callbacks = [...queue.values()];
      queue.clear();
      for (const callback of callbacks) callback(now);
    },
    pending: () => queue.size,
  };
})();
</script>`;

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.nextId = 0;
    this.pending = new Map();
    this.ws.onmessage = (event) => {
      const message = JSON.parse(event.data);
      const waiter = message.id ? this.pending.get(message.id) : null;
      if (!waiter) return;
      this.pending.delete(message.id);
      if (message.error) waiter.reject(new Error(message.error.message));
      else waiter.resolve(message.result);
    };
  }

  open() {
    return new Promise((resolveOpen, rejectOpen) => {
      this.ws.onopen = resolveOpen;
      this.ws.onerror = rejectOpen;
    });
  }

  send(method, params = {}) {
    const id = ++this.nextId;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolveSend, rejectSend) => this.pending.set(id, { resolve: resolveSend, reject: rejectSend }));
  }

  async evaluate(expression) {
    const result = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) {
      throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
    }
    return result.result.value;
  }

  close() {
    this.ws.close();
  }
}

const sleep = (ms) => new Promise((resolveSleep) => setTimeout(resolveSleep, ms));

async function waitFor(cdp, expression, timeoutMs = 10_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await cdp.evaluate(expression)) return;
    await sleep(25);
  }
  throw new Error(`timed out waiting for ${expression}`);
}

let work = null;
let child = null;
let cdp = null;
let pageUrl = null;

async function setUp() {
  mkdirSync(join(desktop, ".vite"), { recursive: true });
  work = mkdtempSync(join(desktop, ".vite", "disintegration-"));
  writeFileSync(join(work, "Harness.svelte"), HARNESS);
  writeFileSync(join(work, "entry.ts"), ENTRY);
  writeFileSync(join(work, "vite.config.mjs"), CONFIG);
  execFileSync(process.execPath, [vite, "build", "--config", "vite.config.mjs"], { cwd: work, stdio: "pipe" });
  writeFileSync(
    join(work, "page.html"),
    `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(desktop, "ui/src/app.css"))}">
<style>html,body{margin:0;background:#101014;color:#eee}</style>
${CLOCK}
<script src="dist/h.js"></script></head><body><div id="app"></div></body></html>`,
  );
  pageUrl = pathToFileURL(join(work, "page.html")).href;
  const profile = join(work, "profile");
  child = spawn(
    browser,
    ["--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check",
      // The page is the local harness only; Linux CI runners cannot start the sandbox.
      ...(process.platform === "linux" ? ["--no-sandbox"] : []),
      `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--allow-file-access-from-files",
      "--force-device-scale-factor=1", "--hide-scrollbars", "--window-size=1400,900", "about:blank"],
    { stdio: "ignore" },
  );
  const portFile = join(profile, "DevToolsActivePort");
  const deadline = Date.now() + 20_000;
  while (!existsSync(portFile) || readFileSync(portFile, "utf8").split("\n").length < 2) {
    if (Date.now() > deadline) throw new Error("browser did not expose a DevTools port");
    await sleep(50);
  }
  const port = readFileSync(portFile, "utf8").split("\n")[0].trim();
  let page = null;
  while (!page) {
    if (Date.now() > deadline) throw new Error("browser did not list a page target");
    const targets = await fetch(`http://127.0.0.1:${port}/json/list`)
      .then((response) => response.json())
      .catch(() => []);
    page = targets.find((target) => target.type === "page");
    if (!page) await sleep(50);
  }
  cdp = new Cdp(page.webSocketDebuggerUrl);
  await cdp.open();
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
}

async function tearDown() {
  cdp?.close();
  child?.kill();
  await sleep(300);
  if (work) rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}

/** Loads a fresh page and mounts `scenario` with a solid green target poster. */
async function mountScenario(scenario) {
  await cdp.send("Page.navigate", { url: pageUrl });
  await waitFor(cdp, "document.readyState === 'complete' && !!window.harness");
  await cdp.evaluate(`(() => {
    const solid = (color) => {
      const canvas = document.createElement("canvas");
      canvas.width = 300; canvas.height = 450;
      const context = canvas.getContext("2d");
      context.fillStyle = color; context.fillRect(0, 0, 300, 450);
      return canvas.toDataURL("image/png");
    };
    window.api = window.harness.mount(${JSON.stringify(scenario)}, solid("rgb(0, 210, 0)"), solid("rgb(40, 60, 220)"));
    return true;
  })()`);
  await waitFor(cdp, "[...document.images].length > 0 && [...document.images].every((image) => image.complete && image.naturalWidth > 0)");
  // Mount and layout effects, the shelf's settle timer and the menu's 60 ms delay run in real time.
  await sleep(300);
  await cdp.evaluate("(() => { for (let i = 0; i < 40; i += 1) window.clock.advance(16); return true; })()");
}

async function screenshot() {
  const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
  return shot.data;
}

/** Solid target-poster pixels inside `rect` and in a 40 px band around it. */
async function measure(png, rect) {
  return cdp.evaluate(`(async () => {
    const image = new Image();
    image.src = "data:image/png;base64,${png}";
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.width; canvas.height = image.height;
    const context = canvas.getContext("2d");
    context.drawImage(image, 0, 0);
    const data = context.getImageData(0, 0, canvas.width, canvas.height).data;
    const rect = ${JSON.stringify(rect)};
    const solid = (x, y) => {
      const offset = (y * canvas.width + x) * 4;
      return data[offset + 1] >= 140 && data[offset] <= 90 && data[offset + 2] <= 90;
    };
    let inside = 0, insideTotal = 0, band = 0;
    const left = Math.round(rect.left), top = Math.round(rect.top);
    const right = Math.round(rect.left + rect.width), bottom = Math.round(rect.top + rect.height);
    for (let y = Math.max(0, top - 40); y < Math.min(canvas.height, bottom + 40); y += 1) {
      for (let x = Math.max(0, left - 40); x < Math.min(canvas.width, right + 40); x += 1) {
        const within = x >= left && x < right && y >= top && y < bottom;
        if (within) { insideTotal += 1; if (solid(x, y)) inside += 1; }
        else if (solid(x, y)) band += 1;
      }
    }
    return { inside: inside / Math.max(1, insideTotal), band };
  })()`);
}

/** Advances the virtual clock so a 1500 ms FastOutSlowIn tween started at 0 reaches `progress`. */
function frameTime(progress) {
  if (progress >= 1) return 1500;
  return cdp.evaluate(`(() => {
    let low = 0, high = 1;
    for (let i = 0; i < 60; i += 1) {
      const mid = (low + high) / 2;
      if (window.harness.fastOutSlowInEasing(mid) < ${progress}) low = mid; else high = mid;
    }
    return ((low + high) / 2) * 1500;
  })()`);
}

const PROGRESS = [0, 0.25, 0.5, 0.75, 1];

/** Steps the ash animation through `PROGRESS` and measures each frame inside `rect`. */
async function captureFrames(name, rect) {
  const frames = [];
  let elapsed = 0;
  for (const progress of PROGRESS) {
    const target = progress === 0 ? 0 : await frameTime(progress);
    await cdp.evaluate(`(() => { window.clock.advance(${target - elapsed}); return true; })()`);
    elapsed = target;
    const png = await screenshot();
    if (framesDir) {
      mkdirSync(framesDir, { recursive: true });
      writeFileSync(join(framesDir, `${name}-p${String(progress).replace(".", "_")}.png`), Buffer.from(png, "base64"));
    }
    frames.push({ progress, ...(await measure(png, rect)) });
  }
  return frames;
}

function assertUpstreamFrames(frames, baseline, rect) {
  const ratio = (frame) => frame.inside / Math.max(1e-6, baseline);
  const at = (progress) => frames.find((frame) => frame.progress === progress);
  const report = JSON.stringify(frames.map((frame) => ({ ...frame, ratio: +ratio(frame).toFixed(3) })));
  // The ash field starts exactly over the card: the whole poster is still intact, in place.
  assert.ok(ratio(at(0)) >= 0.9, `intact poster at progress 0: ${report}`);
  // At most a one-pixel ring from sub-pixel card edges may spill out of the measured rect.
  const ring = 2 * (rect.width + rect.height);
  assert.ok(at(0).band <= ring, `ash canvas aligned with the card at progress 0: ${report}`);
  // The intact part shrinks behind the moving front while the grains fly off.
  assert.ok(ratio(at(0.5)) <= 0.6, `poster consumed behind the front at progress 0.5: ${report}`);
  assert.ok(ratio(at(0.75)) <= 0.4, `poster consumed behind the front at progress 0.75: ${report}`);
  // Every grain has faded out: nothing of the poster is left whole at the end.
  assert.ok(ratio(at(1)) <= 0.02, `no poster left at progress 1: ${report}`);
  for (let index = 1; index < frames.length; index += 1) {
    assert.ok(frames[index].inside <= frames[index - 1].inside + 0.02, `poster never grows back: ${report}`);
  }
}

const skip = !browser ? "no Chromium-based browser found" : !canBuild ? "UI dependencies not installed" : false;

test("disintegration frames match upstream in a real Chromium", { skip, timeout: 180_000 }, async (t) => {
  try {
    await setUp();
    await t.test("poster zoom overlay Remove burns the centred poster away", async () => {
      await mountScenario("overlay");
      await cdp.evaluate(`(() => {
        const card = document.querySelector(".poster-row .card .art");
        card.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }));
        return true;
      })()`);
      await waitFor(cdp, "window.api.overlayOpen() && !!document.querySelector('.overlay .slot')");
      await sleep(150);
      await cdp.evaluate("(() => { for (let i = 0; i < 80; i += 1) window.clock.advance(16); return true; })()");
      const rect = await cdp.evaluate(`(() => {
        const r = document.querySelector(".overlay .slot").getBoundingClientRect();
        return { left: r.left, top: r.top, width: r.width, height: r.height };
      })()`);
      const baseline = (await measure(await screenshot(), rect)).inside;
      assert.ok(baseline >= 0.9, `zoomed poster drawn in the slot before Remove: ${baseline}`);
      await cdp.evaluate(`(() => { document.querySelector(".overlay .row.destructive").click(); return true; })()`);
      await waitFor(cdp, "!!document.querySelector('.overlay canvas.ash:not(.hidden)')");
      const frames = await captureFrames("overlay", rect);
      assertUpstreamFrames(frames, baseline, rect);
    });

    for (const [scenario, label, selector] of [
      ["shelf", "Library shelf", ".poster-row .card .art"],
      ["grid", "Library grid", ".grid .tile .poster"],
      ["cw", "Continue Watching row", ".row .card"],
    ]) {
      await t.test(`${label} disintegrates in place`, async () => {
        await mountScenario(scenario);
        const rect = await cdp.evaluate(`(() => {
          const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
          return { left: r.left, top: r.top, width: r.width, height: r.height };
        })()`);
        const baseline = (await measure(await screenshot(), rect)).inside;
        assert.ok(baseline >= 0.5, `${label}: target card drawn before removal: ${baseline}`);
        await cdp.evaluate("(() => { window.api.removeTarget(); return true; })()");
        await waitFor(cdp, "!!document.querySelector('canvas.ash:not(.hidden)')");
        const frames = await captureFrames(scenario, rect);
        assertUpstreamFrames(frames, baseline, rect);
      });
    }
  } finally {
    await tearDown();
  }
});
