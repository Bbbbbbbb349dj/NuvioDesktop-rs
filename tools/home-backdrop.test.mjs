import test from "node:test";
import assert from "node:assert/strict";
import {
  ARTWORK_FADE_START, DOMINANT_BLEND_FRACTION, BACKDROP_SCRIM, HERO_BACKGROUND_SCALE,
  modeUsesBackdrop, parseBackgroundMode, dominantBackdropBlendColor, homeBackdropColor, cinematicBackdropClipStyle,
  heroScrollFade, heroBackgroundScrollScale, heroDesktopBackgroundScrollTranslationY,
  artworkSampleSize, blurBackdropPixels, featherArtworkMask, desktopHeroHeight, hexToRgb,
  detailBackdropFrame, detailCinematicScroll, snapToDevicePixelsOnLinux,
} from "../apps/desktop/ui/src/lib/home/homeBackdrop.ts";
import { readFileSync } from "node:fs";

test("background mode persistence and backdrop enable rules match upstream", () => {
  assert.equal(parseBackgroundMode("normal"), "Normal");
  assert.equal(parseBackgroundMode("cinematic"), "Cinematic");
  assert.equal(parseBackgroundMode("dominant_color"), "DominantColor");
  assert.equal(parseBackgroundMode("unknown"), "Normal");
  assert.equal(modeUsesBackdrop("Normal"), false);
  assert.equal(modeUsesBackdrop("Cinematic"), true);
  assert.equal(modeUsesBackdrop("DominantColor"), true);
  assert.equal(DOMINANT_BLEND_FRACTION, 0.42);
  assert.equal(ARTWORK_FADE_START, 0.58);
  assert.equal(HERO_BACKGROUND_SCALE, 1.14);
  assert.match(BACKDROP_SCRIM, /0\.34/);
  assert.equal(cinematicBackdropClipStyle("Cinematic", true), "clip-path: inset(58% 0 0 0)");
  assert.equal(cinematicBackdropClipStyle("Cinematic", false), "clip-path: none");
  assert.equal(cinematicBackdropClipStyle("DominantColor", true), "clip-path: none");
});

test("dominant color blend uses 42% toward dominant and follows drag", () => {
  const bg = { r: 13, g: 13, b: 13 };
  assert.deepEqual(dominantBackdropBlendColor({ r: 198, g: 59, b: 48 }, bg), { r: 13 + (198 - 13) * 0.42, g: 13 + (59 - 13) * 0.42, b: 13 + (48 - 13) * 0.42 });
  const red = { r: 198, g: 59, b: 48 };
  const blue = { r: 34, g: 107, b: 194 };
  const start = homeBackdropColor("DominantColor", red, blue, 0, bg);
  const mid = homeBackdropColor("DominantColor", red, blue, 0.5, bg);
  const end = homeBackdropColor("DominantColor", red, blue, 1, bg);
  assert.ok(start.r > start.b + 50);
  assert.ok(mid.g > 20);
  assert.ok(end.b > end.r + 50);
  assert.deepEqual(homeBackdropColor("Normal", red, blue, 0, bg), bg);
  const cinematicStart = homeBackdropColor("Cinematic", red, blue, 0, bg);
  assert.ok(cinematicStart.r > cinematicStart.b + 50);
});

test("hero scroll fade/scale/parallax match HeroArtwork constants", () => {
  assert.equal(heroScrollFade(0, 700), 0);
  assert.equal(heroScrollFade(350, 700), 0.25);
  assert.equal(heroScrollFade(1400, 700), 1);
  assert.equal(heroBackgroundScrollScale(-100), 1.2);
  assert.equal(heroBackgroundScrollScale(100), 1.01);
  assert.equal(heroBackgroundScrollScale(100000), 1.3);
  assert.equal(heroDesktopBackgroundScrollTranslationY(100), 38);
});

test("artwork sampling, box blur and opaque theme background", () => {
  assert.deepEqual(artworkSampleSize(160, 90), { width: 150, height: 84 });
  // scale = 112 / 1440 exactly; height = 1080 * scale = 84 exactly.
  assert.deepEqual(artworkSampleSize(1920, 1080), { width: 150, height: 84 });
  assert.deepEqual(artworkSampleSize(1920, 1081), { width: 150, height: 85 });
  assert.deepEqual(artworkSampleSize(100, 100), { width: 100, height: 100 });
  const width = 12, height = 8;
  const pixels = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    const x = i % width;
    pixels[i * 4] = x < width / 2 ? 198 : 34;
    pixels[i * 4 + 1] = x < width / 2 ? 59 : 107;
    pixels[i * 4 + 2] = x < width / 2 ? 48 : 194;
    pixels[i * 4 + 3] = 255;
  }
  assert.deepEqual(hexToRgb("#0d0d0dff"), { r: 13, g: 13, b: 13 });
  assert.deepEqual(hexToRgb("#000000"), { r: 0, g: 0, b: 0 });
  const original = pixels.slice();
  blurBackdropPixels(pixels, width, height);
  assert.notDeepEqual(pixels.slice(0, 4), original.slice(0, 4));
  assert.equal(pixels[3], 255);
});

test("feather mask has 17 quintic stops and desktop hero height formula", () => {
  const mask = featherArtworkMask();
  assert.equal((mask.match(/rgba\(/g) || []).length, 19); // 2 leading stops + 17 feather stops
  assert.match(mask, /rgba\(0,0,0,0\.0000\) 100\.0000%/);
  assert.equal(desktopHeroHeight(1280, 1200), 640);
  assert.equal(desktopHeroHeight(1280, 720), 640);
  assert.ok(Math.abs(desktopHeroHeight(900, 700) - 504) < 1e-6);
  assert.ok(Math.abs(desktopHeroHeight(900, 300) - 504) < 1e-6);
  assert.equal(desktopHeroHeight(2400, 600), 640);
});

test("detail backdrop frame and cinematic scroll follow DesktopDetailHero", () => {
  assert.deepEqual(detailBackdropFrame(1920, 1000, false), { width: 1778, fit: true });
  assert.deepEqual(detailBackdropFrame(1920, 1000, true), { width: 1920, fit: false });
  assert.deepEqual(detailBackdropFrame(2700, 1000, false), { width: 1811, fit: false });
  assert.deepEqual(detailBackdropFrame(1600, 1000, false), { width: 1600, fit: false });
  const tall = detailCinematicScroll(500, 1000, 1200, 1920);
  assert.equal(tall.offset, 500);
  assert.equal(tall.frameHeight, 1200);
  assert.ok(Math.abs(tall.frameOpacity - 0.75) < 1e-6);
  const wide = detailCinematicScroll(500, 1000, 800, 1920);
  assert.ok(Math.abs(wide.motion - 0.65) < 1e-6);
  assert.ok(Math.abs(wide.artworkTranslateY - 123.5) < 1e-6);
  assert.ok(Math.abs(wide.artworkScale - 1.0325) < 1e-6);
  assert.equal(wide.frameOpacity, 1);
});

// LXV-06: at window scale 2 times the desktop UI zoom (2.36 device px per CSS px) an 847 px frame
// ended at device row 1998.92, and WebKitGTK drew the backdrop's last row past the fades.
test("LXV-06: on Linux the hero frame ends on a device pixel and the bottom fade reaches past it", () => {
  const saved = { document: globalThis.document, window: globalThis.window };
  try {
    globalThis.document = { documentElement: { dataset: { platform: "linux" } } };
    globalThis.window = { devicePixelRatio: 2.36 };
    const snapped = snapToDevicePixelsOnLinux(847);
    const deviceRows = snapped * 2.36;
    assert.ok(Math.abs(deviceRows - Math.round(deviceRows)) < 1e-6, `${deviceRows} device rows`);
    assert.ok(snapped <= 847 && 847 - snapped < 1 / 2.36);
    globalThis.window = { devicePixelRatio: 1 };
    assert.equal(snapToDevicePixelsOnLinux(847), 847);
    globalThis.document.documentElement.dataset.platform = "windows";
    globalThis.window = { devicePixelRatio: 2.36 };
    assert.equal(snapToDevicePixelsOnLinux(847), 847);
  } finally {
    globalThis.document = saved.document;
    globalThis.window = saved.window;
  }
  const home = readFileSync(new URL("../apps/desktop/ui/src/views/HomeView.svelte", import.meta.url), "utf8");
  assert.ok(home.includes("`--hero-backdrop-height:${snapToDevicePixelsOnLinux(heroBackdropHeightPx)}px`"));
  const start = home.indexOf(':global(:root[data-platform="linux"]) .hero-bottom-fade {');
  assert.ok(start >= 0, "Linux bottom fade rule missing");
  const rule = home.slice(start, home.indexOf("}", start));
  assert.match(rule, /bottom: -4px;/);
  assert.match(rule, /transform: translateZ\(0\);/);
});

