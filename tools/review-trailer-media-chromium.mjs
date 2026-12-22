// Trailer media review (2026-12-18, calendar/notifications/trailers audit, CNT-06). The port
// plays trailers in the WebView (`TrailerVideoSurface.svelte`, `HeroTrailerPlayerSurface.svelte`:
// a `<video src>` without `crossorigin`, plus an `<audio>` for separate adaptive streams) where
// upstream desktop plays them in libmpv. This harness checks, in headless Edge with local media
// only (ffmpeg-generated, two local origins, no network, no account):
//   1. that pixels of a cross-origin `<video>` without `crossorigin` cannot be read (`SecurityError`;
//      the reason the letterbox sampler, which upstream desktop does not have, was removed);
//   2. whether an HLS master playlist (the source `build_playback_source` returns as "hls") plays;
//   3. whether a VP9 WebM video with a separate M4A audio plays (the Windows adaptive pair);
//   4. whether AV1 in MP4 and 10-bit VP9 play (the Windows extractor keeps every codec).
// Expected (Edge 159): `letterbox_as_port.read.ok` false with `SecurityError`, every other media
// `playing`. Needs ffmpeg with libx264, libvpx-vp9, libsvtav1 and aac on PATH (or FFMPEG).
//
// Usage (Windows, from the repo root): node tools/review-trailer-media-chromium.mjs [msedge]
import { execFileSync, spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync, statSync, writeFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, extname } from "node:path";

const browser = process.argv[2] ?? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const ffmpeg = process.env.FFMPEG ?? "ffmpeg";
const work = mkdtempSync(join(tmpdir(), "review-trailer-media-"));
const media = join(work, "media");
mkdirSync(media);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const run = (args) => execFileSync(ffmpeg, ["-hide_banner", "-loglevel", "error", "-y", ...args]);

// A 2.35:1 picture letterboxed in a 16:9 frame (black bars top and bottom), 8 s.
run(["-f", "lavfi", "-i", "testsrc2=size=1280x544:rate=25:duration=8", "-vf", "pad=1280:720:0:88:black",
  "-c:v", "libx264", "-pix_fmt", "yuv420p", "-movflags", "+faststart", join(media, "letterbox.mp4")]);
run(["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=8", "-an", "-c:v", "libvpx-vp9", "-b:v", "300k",
  "-deadline", "realtime", join(media, "video.webm")]);
run(["-f", "lavfi", "-i", "sine=frequency=440:duration=8", "-c:a", "aac", "-b:a", "96k", join(media, "audio.m4a")]);
run(["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=8", "-an", "-c:v", "libsvtav1", "-pix_fmt", "yuv420p",
  "-movflags", "+faststart", join(media, "av1.mp4")]);
run(["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=8", "-an", "-c:v", "libvpx-vp9", "-profile:v", "2",
  "-pix_fmt", "yuv420p10le", "-b:v", "300k", "-deadline", "realtime", join(media, "vp9p2.webm")]);
mkdirSync(join(media, "hls"));
run(["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=8", "-f", "lavfi", "-i", "sine=frequency=440:duration=8",
  "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-f", "hls", "-hls_time", "2", "-hls_playlist_type", "vod",
  join(media, "hls", "variant.m3u8")]);
writeFileSync(join(media, "hls", "master.m3u8"),
  "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS=\"avc1.64001e,mp4a.40.2\"\nvariant.m3u8\n");

const types = { ".mp4": "video/mp4", ".webm": "video/webm", ".m4a": "audio/mp4", ".m3u8": "application/vnd.apple.mpegurl", ".ts": "video/mp2t", ".html": "text/html" };
function serve(root, page) {
  return createServer((req, res) => {
    const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    if (page && path === "/") { res.writeHead(200, { "content-type": "text/html" }); res.end(page()); return; }
    const file = join(root, path);
    let size;
    try { size = statSync(file).size; } catch { res.writeHead(404); res.end(); return; }
    // googlevideo answers with CORS headers too; the point is the `<video>` has no crossorigin.
    const headers = { "content-type": types[extname(file)] ?? "application/octet-stream", "accept-ranges": "bytes", "access-control-allow-origin": "*" };
    const range = /bytes=(\d*)-(\d*)/.exec(req.headers.range ?? "");
    const body = readFileSync(file);
    if (range) {
      const start = range[1] ? Number(range[1]) : 0;
      const end = range[2] ? Math.min(Number(range[2]), size - 1) : size - 1;
      res.writeHead(206, { ...headers, "content-range": `bytes ${start}-${end}/${size}`, "content-length": end - start + 1 });
      res.end(body.subarray(start, end + 1));
    } else {
      res.writeHead(200, { ...headers, "content-length": size });
      res.end(body);
    }
  });
}
const listen = (server) => new Promise((done) => server.listen(0, "127.0.0.1", () => done(server.address().port)));
const mediaServer = serve(media);
const mediaPort = await listen(mediaServer);
const M = `http://127.0.0.1:${mediaPort}`;

const probe = `
(async () => {
  const wait = (el, ok, bad, ms) => new Promise((done) => {
    const t = setTimeout(() => done("timeout"), ms);
    el.addEventListener(ok, () => { clearTimeout(t); done(ok); }, { once: true });
    el.addEventListener(bad, () => { clearTimeout(t); done(bad + ":" + (el.error?.code ?? "")); }, { once: true });
  });
  const out = {};
  // 1. Reading pixels of a cross-origin <video> without crossorigin (the trailer surfaces).
  for (const cors of [false, true]) {
    const v = document.createElement("video");
    v.muted = true; v.playsInline = true; v.preload = "auto";
    if (cors) v.crossOrigin = "anonymous";
    v.src = "${M}/letterbox.mp4";
    document.body.append(v);
    const started = await Promise.race([v.play().then(() => "play"), new Promise((d) => setTimeout(() => d("timeout"), 8000))]).catch((e) => "reject:" + e.name);
    await new Promise((d) => setTimeout(d, 600));
    const c = document.createElement("canvas"); c.width = 64; c.height = 120;
    const ctx = c.getContext("2d", { willReadFrequently: true });
    let read;
    try {
      ctx.drawImage(v, 0, 0, 64, 120);
      const d = ctx.getImageData(0, 0, 64, 120).data;
      const topRowLuma = d[0] + d[1] + d[2], midLuma = d[(60 * 64 + 32) * 4] + d[(60 * 64 + 32) * 4 + 1] + d[(60 * 64 + 32) * 4 + 2];
      read = { ok: true, topRowLuma, midLuma };
    } catch (e) { read = { ok: false, error: e.name }; }
    out[cors ? "letterbox_crossorigin_anonymous" : "letterbox_as_port"] = { started, read };
    v.remove();
  }
  // 2. HLS master playlist in a plain <video>.
  {
    const v = document.createElement("video");
    v.muted = true; v.src = "${M}/hls/master.m3u8"; document.body.append(v);
    out.hls_canPlayType = v.canPlayType("application/vnd.apple.mpegurl") || "(empty)";
    v.play().catch(() => {});
    out.hls_result = await wait(v, "playing", "error", 8000);
    v.remove();
  }
  // 3. Separate VP9 video + AAC audio (Windows adaptive pair).
  {
    const v = document.createElement("video"); const a = document.createElement("audio");
    v.muted = true; v.src = "${M}/video.webm"; a.src = "${M}/audio.m4a"; a.muted = true;
    document.body.append(v, a);
    const vp = wait(v, "playing", "error", 8000), ap = wait(a, "playing", "error", 8000);
    v.play().catch(() => {}); a.play().catch(() => {});
    out.separate = { video: await vp, audio: await ap };
    await new Promise((d) => setTimeout(d, 1500));
    out.separate.drift = Math.abs(v.currentTime - a.currentTime).toFixed(3);
  }
  // 4. Codecs the Windows extractor can pick (no codec filter): AV1 in MP4, 10-bit VP9 (profile 2).
  for (const [name, file, type] of [["av1_mp4", "av1.mp4", 'video/mp4; codecs="av01.0.05M.08"'], ["vp9_profile2", "vp9p2.webm", 'video/webm; codecs="vp09.02.30.10"']]) {
    const v = document.createElement("video");
    v.muted = true; v.src = "${M}/" + file; document.body.append(v);
    const p = wait(v, "playing", "error", 8000);
    v.play().catch(() => {});
    out[name] = { canPlayType: v.canPlayType(type) || "(empty)", result: await p };
    v.remove();
  }
  out.ua = navigator.userAgent;
  return out;
})()`;

const pageServer = serve(media, () => "<!doctype html><meta charset=utf-8><title>t</title><body></body>");
const pagePort = await listen(pageServer);
let child;
try {
  const port = 9300 + Math.floor(Math.random() * 500);
  child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile")}`,
    "--autoplay-policy=no-user-gesture-required", `--remote-debugging-port=${port}`, `http://127.0.0.1:${pagePort}/`], { stdio: "ignore" });
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((entry) => entry.type === "page" && entry.url.startsWith("http://127.0.0.1"));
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
  const send = (method, params = {}) => new Promise((done) => { const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params })); });
  await sleep(800);
  const reply = await send("Runtime.evaluate", { expression: probe, returnByValue: true, awaitPromise: true });
  console.log(JSON.stringify(reply.result.exceptionDetails ?? reply.result.result.value, null, 1));
  ws.close();
} finally {
  child?.kill();
  mediaServer.close();
  pageServer.close();
  await sleep(500);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
