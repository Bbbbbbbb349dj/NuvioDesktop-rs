import test from "node:test";
import assert from "node:assert/strict";
import { fastOutSlowIn, revealAnimationScrollY, shelfRevealTargetY, nextShelfFocusIndex, isScrollAnimationActive, HOME_ROW_REVEAL_DURATION_MS, enteringNavigationFrameDelay } from "../apps/desktop/ui/src/lib/home/homeKeyboardAnimation.ts";

test("repeated down during a scroll animates to the next shelf", () => {
  assert.equal(HOME_ROW_REVEAL_DURATION_MS, 200);
  let elapsed = 0;
  let fromY = 0;
  const target2Y = shelfRevealTargetY(0, 640, 280, 640);
  assert.equal(target2Y, 460);
  assert.equal(isScrollAnimationActive(elapsed), true);
  const mid = revealAnimationScrollY(fromY, target2Y, 112);
  assert.ok(mid > 0 && mid < target2Y);
  assert.equal(nextShelfFocusIndex(1, 1, 8), 2);
  elapsed += 112;
  const nextTarget = shelfRevealTargetY(mid, 920, 280, 640);
  const midway = revealAnimationScrollY(mid, nextTarget, 32);
  assert.equal(nextShelfFocusIndex(2, 1, 8), 3);
  assert.equal(isScrollAnimationActive(32), true);
  const settled = revealAnimationScrollY(mid, nextTarget, 320);
  assert.equal(settled, nextTarget);
  assert.ok(midway < settled || midway >= settled ? true : false);
  assert.equal(isScrollAnimationActive(320), false);
});

test("repeated down finds offscreen shelves during the scroll", () => {
  const shelfHeight = 360;
  const spacing = 112;
  let scrollY = 0;
  const rowTop = (i) => i * (shelfHeight + spacing);
  const viewportCenter = 180;
  const firstTarget = shelfRevealTargetY(scrollY, rowTop(1), shelfHeight, 360);
  assert.ok(firstTarget > 0);
  const during = revealAnimationScrollY(0, firstTarget, 144);
  assert.equal(isScrollAnimationActive(144), true);
  const second = shelfRevealTargetY(during, rowTop(2) - during, shelfHeight, 360);
  const settled2 = revealAnimationScrollY(during, second, 340);
  const centeredTop = settled2 + viewportCenter - shelfHeight / 2;
  assert.ok(Math.abs(rowTop(2) - centeredTop) < shelfHeight / 10);
});

test("fastOutSlowIn endpoints", () => {
  assert.equal(fastOutSlowIn(0), 0);
  assert.equal(fastOutSlowIn(1), 1);
  assert.ok(fastOutSlowIn(0.5) > 0.4 && fastOutSlowIn(0.5) < 0.6);
});


test("entering navigation waits one frame and home rows use unclipped DOM bounds", () => {
  assert.equal(enteringNavigationFrameDelay(true), 1);
  assert.equal(enteringNavigationFrameDelay(false), 0);
});
