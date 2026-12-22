// TST-15 review (2026-12-20): mounts the real `HeroTrailerPlayerSurface` (the hover preview's,
// the Home banner's and the details hero's trailer) in headless Edge with a separate video-only
// and audio-only stream, as YouTube adaptive trailers are. A local HTTP server sends the video
// slower than it plays, so it buffers before the first frame and stalls during playback, and
// sends the audio at full speed. It then counts what the `<audio>` did while the video was not
// playing frames. Upstream plays both streams in one libmpv instance, so the sound never plays
// or repeats while the picture buffers (`NativeMpvSurfacePlayer.kt:131-150`).
//
// Usage (Windows, from the repo root; needs ffmpeg on PATH):
//   node tools/review-trailer-audio-chromium.mjs [path-to-msedge]
// Exits with code 1 when the audio played, or was moved, while the video was buffering.

import { execFileSync, spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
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
const posix = (path) => path.replaceAll("\\", "/");
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const work = mkdtempSync(join(desktop, ".review-trailer-audio-"));

/** Video bytes per second: about half the stream's bitrate, so it buffers and stalls. */
const VIDEO_RATE = 90_000;
/** The first bytes (the `moov` box) go out at once, so metadata loads like a real trailer. */
const VIDEO_HEAD = 48_000;

let child;
let server;
try {
  // 20 s of 720p video (about 1.5 Mbit/s) and a 440 Hz tone, as two separate files.
  const video = join(work, "video.mp4");
  const audio = join(work, "audio.m4a");
  execFileSync("ffmpeg", ["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=24",
    "-t", "20", "-c:v", "libx264", "-preset", "veryfast", "-b:v", "1500k", "-maxrate", "1500k", "-bufsize", "1500k",
    "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-an", video]);
  execFileSync("ffmpeg", ["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
    "-t", "20", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart", audio]);

  server = createServer((request, response) => {
    const file = request.url.startsWith("/video") ? video : request.url.startsWith("/audio") ? audio : null;
    if (!file) {
      response.writeHead(404).end();
      return;
    }
    const data = readFileSync(file);
    const size = statSync(file).size;
    const match = /bytes=(\d+)-(\d*)/.exec(request.headers.range ?? "");
    const start = match ? Number(match[1]) : 0;
    const end = match && match[2] ? Math.min(Number(match[2]), size - 1) : size - 1;
    response.writeHead(match ? 206 : 200, {
      "Content-Type": file === video ? "video/mp4" : "audio/mp4",
      "Content-Length": end - start + 1,
      "Accept-Ranges": "bytes",
      "Access-Control-Allow-Origin": "*",
      ...(match ? { "Content-Range": `bytes ${start}-${end}/${size}` } : {}),
    });
    if (file === audio) {
      response.end(data.subarray(start, end + 1));
      return;
    }
    let offset = start;
    const head = Math.max(0, Math.min(end + 1, VIDEO_HEAD) - start);
    if (head > 0) {
      response.write(data.subarray(offset, offset + head));
      offset += head;
    }
    const chunk = Math.round(VIDEO_RATE / 10);
    const timer = setInterval(() => {
      if (offset > end || response.destroyed) {
        clearInterval(timer);
        response.end();
        return;
      }
      response.write(data.subarray(offset, Math.min(end + 1, offset + chunk)));
      offset += chunk;
    }, 100);
    request.on("close", () => clearInterval(timer));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const base = `http://127.0.0.1:${server.address().port}`;

  writeFileSync(
    join(work, "entry.svelte.ts"),
    `import { mount } from "svelte";
import HeroTrailerPlayerSurface from ${JSON.stringify(posix(join(ui, "lib/trailer/HeroTrailerPlayerSurface.svelte")))};
// Every play() and currentTime write of the media elements, with the video's state at that moment.
const log: any[] = [];
const t0 = performance.now();
const videoState = () => { const v = document.querySelector("video"); return v ? { rs: v.readyState, t: v.currentTime, paused: v.paused, seeking: v.seeking } : null; };
const play = HTMLMediaElement.prototype.play;
HTMLMediaElement.prototype.play = function () { log.push({ at: performance.now() - t0, el: this.tagName, what: "play", video: videoState() }); return play.apply(this, arguments as any); };
const time = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "currentTime")!;
Object.defineProperty(HTMLMediaElement.prototype, "currentTime", { configurable: true, get() { return time.get!.call(this); },
  set(value) { log.push({ at: performance.now() - t0, el: this.tagName, what: "seek", to: value, video: videoState() }); time.set!.call(this, value); } });
for (const type of ["playing", "waiting", "seeking", "seeked", "pause", "ended"]) document.addEventListener(type, (event) => log.push({ at: performance.now() - t0, el: (event.target as Element).tagName, what: "ev:" + type, video: videoState() }), true);
let ready = -1;
(window as any).review = { log, ready: () => ready, audio: () => { const a = document.querySelector("audio"); return a ? { paused: a.paused, t: a.currentTime } : null; } };
mount(HeroTrailerPlayerSurface, { target: document.getElementById("frame")!, props: {
  videoUrl: ${JSON.stringify(`${base}/video.mp4`)}, audioUrl: ${JSON.stringify(`${base}/audio.m4a`)},
  playWhenReady: true, muted: false, startPositionMs: 0, fillFrame: true,
  onReady: () => { ready = performance.now() - t0; } } });
`,
  );
  writeFileSync(
    join(work, "vite.config.mjs"),
    `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.svelte.ts", formats: ["iife"], name: "H", fileName: () => "h.js", cssFileName: "h" } } };\n`,
  );
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  writeFileSync(
    join(work, "page.html"),
    `<!doctype html><html><head><meta charset="utf-8"><link rel="stylesheet" href="dist/h.css">
<style>body{margin:0;background:#000}#frame{position:relative;width:640px;height:360px;overflow:hidden}</style></head>
<body><div id="frame"></div><script src="dist/h.js"></script></body></html>`,
  );

  const port = 9300 + Math.floor(Math.random() * 500);
  child = spawn(browser, [
    "--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions", "--disable-sync", "--no-default-browser-check",
    `--user-data-dir=${join(work, "profile")}`, "--allow-file-access-from-files", "--autoplay-policy=no-user-gesture-required",
    "--window-size=800,600", `--remote-debugging-port=${port}`, pathToFileURL(join(work, "page.html")).href,
  ], { stdio: "ignore" });
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page");
    } catch {}
  }
  if (!target) throw new Error("no browser page");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => { ws.onopen = done; ws.onerror = fail; });
  let id = 0;
  const pending = new Map();
  ws.onmessage = (message) => { const data = JSON.parse(message.data); pending.get(data.id)?.(data.result); pending.delete(data.id); };
  const evaluate = (expression) => new Promise((done) => {
    const next = ++id;
    pending.set(next, (result) => done(result?.result?.value));
    ws.send(JSON.stringify({ id: next, method: "Runtime.evaluate", params: { expression, returnByValue: true } }));
  });

  await sleep(16_000);
  const { log, ready } = JSON.parse(await evaluate(`JSON.stringify({ log: review.log, ready: review.ready() })`));
  ws.close();

  // The video advances between its `playing` event and the next `waiting`/`seeking`/`pause`.
  const windows = [];
  let open = null;
  for (const entry of log.filter((e) => e.el === "VIDEO" && e.what.startsWith("ev:"))) {
    if (entry.what === "ev:playing" && open === null) open = entry.at;
    else if (/ev:(waiting|seeking|pause|ended)/.test(entry.what) && open !== null) { windows.push([open, entry.at]); open = null; }
  }
  if (open !== null) windows.push([open, Infinity]);
  const advancing = (at) => windows.some(([from, to]) => at >= from && at <= to + 20);
  const audioActions = log.filter((e) => e.el === "AUDIO" && (e.what === "play" || e.what === "seek"));
  const whileBuffering = audioActions.filter((e) => !advancing(e.at));
  const firstPlaying = windows[0]?.[0] ?? null;
  const stalls = log.filter((e) => e.el === "VIDEO" && e.what === "ev:waiting").length;
  console.log(`first video frame (onReady) at ${Math.round(ready)} ms; video "playing" at ${firstPlaying === null ? "never" : Math.round(firstPlaying) + " ms"}; ${stalls} waiting events`);
  console.log(`audio play()/seek while the video was buffering, seeking or paused: ${whileBuffering.length}`);
  for (const e of whileBuffering.slice(0, 12)) console.log(`  ${Math.round(e.at)} ms ${e.what}${e.to !== undefined ? " -> " + e.to.toFixed(2) : ""} (video readyState ${e.video?.rs}, t ${e.video?.t?.toFixed(2)})`);
  const failures = [];
  if (firstPlaying === null) failures.push("the video never played");
  if (stalls === 0) failures.push("the server did not make the video stall; the check proves nothing");
  // One write is allowed: `onLoadedMetadata` moves the audio to the start position.
  if (whileBuffering.length > 1) failures.push("the audio played or was moved while the video was not playing");
  if (failures.length) {
    console.error("FAIL: " + failures.join("; "));
    process.exitCode = 1;
  } else {
    console.log("PASS: the audio waits for the picture");
  }
} finally {
  child?.kill();
  server?.close();
  await sleep(300);
  try { rmSync(work, { recursive: true, force: true }); } catch {}
}
