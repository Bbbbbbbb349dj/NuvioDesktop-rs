// HVP: physical window size at SC-02 zoom, with SC-01 applied by the real app.css.
import { crc32, deflateSync } from "node:zlib";
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { join } from "node:path";

export const heroWindow = { width: 1917, height: 1020, zoom: 1.18 };
export const heroUrl = "https://image.tmdb.org/t/p/w1280/local-chart.png";

export function visualStyle(desktop, sidebar = 0) {
  // The harness loads app.css via file://, where /fonts/ would resolve to the drive root.
  const fontBase = pathToFileURL(join(desktop, "ui/public/fonts")).href;
  const css = readFileSync(join(desktop, "ui/src/app.css"), "utf8").replaceAll("/fonts/", fontBase + "/");
  return `<style>${css}
    #app { --content-start: ${sidebar}px; padding-left: var(--content-start); }
  </style>`;
}

// Small dependency-free PNG chart. The amber background quantizes to RGB555 (32,24,8).
// The vertical white marker and 2-source-pixel bars test crop and resolution independently.
function chart(width) {
  const height = Math.round(width * 9 / 16);
  const bytes = Buffer.alloc((1 + width * 3) * height);
  for (let y = 0; y < height; ++y) {
    let at = y * (1 + width * 3) + 1;
    for (let x = 0; x < width; ++x) {
      const col = Math.floor(x * 3840 / width);
      const marker = Math.abs(col - 1920) < 8 || (col > 2320 && col < 2480 && Math.abs(y / height - 0.25) < 0.004);
      // Box average the two-pixel bars for the 1280 control instead of aliasing the pattern.
      let level = marker ? 1 : 0;
      if (col > 2560 && col < 3520) {
        const samples = Math.max(1, Math.round(3840 / width));
        for (let i = 0; i < samples; i++) if ((col + i) % 4 < 2) level += 1 / samples;
      }
      bytes[at++] = Math.round(35 + level * 220);
      bytes[at++] = Math.round(27 + level * 228);
      bytes[at++] = col === 2111 ? 200 : Math.round(11 + level * 244);
    }
  }
  const int = (n) => { const b = Buffer.alloc(4); b.writeUInt32BE(n); return b; };
  const chunk = (name, data) => {
    const payload = Buffer.concat([Buffer.from(name), data]);
    return Buffer.concat([int(data.length), payload, int(crc32(payload))]);
  };
  return Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", Buffer.concat([int(width), int(height), Buffer.from([8, 2, 0, 0, 0])])),
    chunk("IDAT", deflateSync(bytes)), chunk("IEND", Buffer.alloc(0)),
  ]).toString("base64");
}

// The chart contains amber, white and a one-pixel blue line at the left of the
// sample boundary for column 82. The Rust palette test checks the actual quantizer.
export const mockSwatch = `
    case "artwork_dominant_swatch": {
      const index = 82 * 4;
      w.__swatchSample = [args.length, ...args.slice(0, 3), ...args.slice(index, index + 3)];
      return (0xff000000 | (args[0] & 248) << 16 | (args[1] & 248) << 8 | (args[2] & 248)) >>> 0;
    }`;

export function tintChecks(visual) {
  return [
    ["HVP-01 unscaled source and nearest RGBA sample", visual?.sample?.join() === "50400,35,27,11,35,27,200"],
    ["HVP-01 amber RGB555 swatch blended over the theme", visual?.left?.every((v,i) => Math.abs(v - [21,18,11][i]) <= 1)],
  ];
}

export async function setupHeroWindow(ws, send, scenario) {
  const { width, height, zoom = 1 } = scenario;
  await send("Emulation.setDeviceMetricsOverride", {
    width: Math.round(width / zoom), height: Math.round(height / zoom), deviceScaleFactor: zoom, mobile: false,
  });
  if (!scenario.zoom) return;
  await send("Emulation.setScrollbarsHidden", { hidden: true });
  const sizes = new Map();
  ws.addEventListener("message", ({ data }) => {
    const { method, params } = JSON.parse(data);
    if (method !== "Fetch.requestPaused") return;
    const url = new URL(params.request.url);
    const original = decodeURIComponent(url.pathname).includes("/original/");
    const edge = Number(url.searchParams.get("w")) || (original ? 3840 : 1280);
    if (!sizes.has(edge)) sizes.set(edge, chart(edge));
    void send("Fetch.fulfillRequest", {
      requestId: params.requestId, responseCode: 200, body: sizes.get(edge),
      responseHeaders: [
        { name: "Content-Type", value: "image/png" },
        { name: "Access-Control-Allow-Origin", value: "*" },
      ],
    });
  });
  await send("Fetch.enable", { patterns: [{ urlPattern: "*://nuvio-img.localhost/*" }] });
}

export async function measureHeroWindow(send) {
  const shot = await send("Page.captureScreenshot", { format: "png" });
  const read = await send("Runtime.evaluate", {
    expression: `(async () => {
      await document.fonts.ready;
      const q = s => document.querySelector(s);
      const z = devicePixelRatio;
      const box = s => {
        const r = q(s)?.getBoundingClientRect();
        return r && [r.x, r.y, r.width, r.height].map(n => Math.round(n * z));
      };
      const img = q(".hero-backdrop, .backdrop-art.backdrop-image");
      const desc = q(".hero-copy.active .hero-description");
      const snap = new Image();
      snap.src = "data:image/png;base64,${shot.result.data}";
      await snap.decode();
      const c = document.createElement("canvas");
      c.width = snap.width; c.height = 1;
      const ctx = c.getContext("2d");
      ctx.drawImage(snap, 0, -235);
      const data = ctx.getImageData(0, 0, c.width, 1).data;
      const rgb = x => [...data.slice(x * 4, x * 4 + 3)];
      const line = Array.from({length: 300}, (_, i) => rgb(1360+i)[0]);
      const marker = Array.from({length: 200}, (_, i) => 860+i).filter(x => rgb(x)[0] > 170);
      c.width = 1; c.height = snap.height;
      ctx.drawImage(snap, -1200, 0);
      const vertical = ctx.getImageData(0, 0, 1, c.height).data;
      const stripe = Array.from({length: 200}, (_, i) => 150+i).filter(y => vertical[y*4] > 170);
      return {
        zoom: z, window: [snap.width, snap.height], image: [img.naturalWidth, img.naturalHeight],
        source: decodeURIComponent(img.src), art: box(".hero-art"), hero: box(".hero"),
        copy: box(".hero-copy.active"), logo: box(".hero-copy.active .hero-logo-slot"),
        meta: box(".hero-copy.active .hero-meta-rows"), description: box(".hero-copy.active .hero-description"),
        lines: desc && Math.round(desc.getBoundingClientRect().height/parseFloat(getComputedStyle(desc).lineHeight)),
        button: box(".view-details"), cw: box(".home > .shelf .shelf-title"), card: box(".home > .shelf .card"),
        rail: q(".sidebar") && getComputedStyle(q(".sidebar")).backgroundColor,
        left: rgb(10), middle: rgb(700), sample: window.__swatchSample,
        centerX: (marker[0]+marker.at(-1)+1)/2,
        markerY: (stripe[0]+stripe.at(-1)+1)/2,
        contrast: Math.round(line.slice(1).reduce((sum, v, i) => sum + Math.abs(v-line[i]), 0)/(line.length-1))
      };
    })()`, awaitPromise: true, returnByValue: true,
  });
  if (read.result.exceptionDetails) throw new Error(read.result.exceptionDetails.exception.description);
  return read.result.result.value;
}
