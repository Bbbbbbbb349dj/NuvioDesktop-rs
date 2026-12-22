// CNT-06 (2026-12-18 calendar, notifications and trailers audit): the desktop trailer surfaces
// follow the upstream mpv surface, which has no letterbox detection (`LetterboxDetector` is used
// on mobile only). The port's sampler read pixels of a cross-origin `<video>`, which the WebView
// refuses (`SecurityError`, measured in `tools/review-trailer-media-chromium.mjs`), so it never
// zoomed; `crossorigin` must not be added either, as trailer hosts send no CORS headers.
import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const trailer = join(resolve(import.meta.dirname, ".."), "apps/desktop/ui/src/lib/trailer");
const read = (name) => readFileSync(join(trailer, name), "utf8");

test("CNT-06: the hero trailer surface has no letterbox sampling or zoom", () => {
  const surface = read("HeroTrailerPlayerSurface.svelte");
  for (const banned of ["getImageData", "drawImage", "LetterboxTracker", "letterboxZoom", "transform: scale"]) {
    assert.ok(!surface.includes(banned), `${banned} is back in HeroTrailerPlayerSurface.svelte`);
  }
  assert.ok(!existsSync(join(trailer, "letterboxDetector.ts")));
  // `fillFrame` only crops, as `panscan = 1.0`.
  assert.match(surface, /\.surface\.fill \{\s*object-fit: cover;/);
});

test("CNT-06: trailer media elements stay without crossorigin", () => {
  for (const name of ["HeroTrailerPlayerSurface.svelte", "TrailerVideoSurface.svelte"]) {
    assert.ok(!/crossorigin/i.test(read(name)), `${name} sets crossorigin`);
  }
});
