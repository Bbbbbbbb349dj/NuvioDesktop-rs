import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  heroBackdropScrollMotion,
  heroBackgroundScrollScale,
  heroScrollFade,
} from "../apps/desktop/ui/src/lib/home/heroScrollMotion.ts";

test("HOME-08: the backdrop moves 0.38 × the scroll, grows 0.0001 per px and fades squared", () => {
  const motion = heroBackdropScrollMotion(320, 640, 900, 0);
  assert.ok(Math.abs(motion.translateY - 121.6) < 1e-9);
  assert.ok(Math.abs(motion.scale - 1.032) < 1e-9);
  assert.equal(motion.fade, 0.25);
  // Past the hero the offset stays at the hero height: full fade.
  assert.equal(heroScrollFade(640, 640), 1);
  assert.equal(heroBackgroundScrollScale(10_000), 1.3);
  // Overscroll above the top grows faster.
  assert.ok(Math.abs(heroBackgroundScrollScale(-50) - 1.1) < 1e-9);
});

test("HOME-08: ultrawide windows damp the motion; no fade when the backdrop is the hero", () => {
  const ultrawide = heroBackdropScrollMotion(320, 787, 1080, 1);
  assert.equal(ultrawide.translateY, 0);
  assert.equal(ultrawide.scale, 1);
  assert.equal(heroBackdropScrollMotion(320, 640, 640, 0).fade, 0);
  const half = heroBackdropScrollMotion(100, 640, 900, 0.5);
  assert.ok(Math.abs(half.translateY - 19) < 1e-9);
  assert.ok(Math.abs(half.scale - 1.005) < 1e-9);
});

// RHOME-01: like `DesktopHomeHeroFrame`, the backdrop frame is the backdrop height and clips there,
// with the 300 px bottom fade at its bottom; the hero slot does not clip, and the rows below the hero
// paint over the frame (the `LazyColumn` draws later items over the hero item).
test("RHOME-01: the backdrop frame clips at its own bottom and the rows paint over it", () => {
  const source = readFileSync(
    new URL("../apps/desktop/ui/src/views/HomeView.svelte", import.meta.url),
    "utf8",
  );
  const rule = (selector) => {
    const start = source.indexOf(`  ${selector} {`);
    assert.ok(start >= 0, `${selector} rule missing`);
    const end = source.indexOf("\n  }", start);
    assert.ok(end > start, `${selector} rule is not closed`);
    return source.slice(start, end);
  };
  const hero = rule(".hero");
  const art = rule(".hero-art");
  const content = rule(".hero-content");
  const bottomFade = rule(".hero-bottom-fade");
  assert.match(hero, /height: calc\(var\(--hero-height\) \+ var\(--hero-stretch, 0px\)\)/);
  assert.match(hero, /overflow: visible/);
  assert.match(art, /height: calc\(var\(--hero-backdrop-height, var\(--hero-height\)\) \+ var\(--hero-stretch, 0px\)\)/);
  assert.match(art, /overflow: hidden/);
  assert.ok(art.includes("left: calc(-1 * var(--content-start, 0px))"));
  assert.match(content, /overflow: hidden/);
  assert.match(bottomFade, /height: 300px/);
  assert.match(bottomFade, /inset: auto 0 0;/);
  assert.match(source, /section\.home > :global\(:not\(\.hero-slot\)\) \{\s*position: relative;\s*z-index: 1;/);
});
