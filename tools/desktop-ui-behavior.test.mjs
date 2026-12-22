import test from "node:test";
import assert from "node:assert/strict";
import {
  shelfDirections, shelfPageDelta, shelfWheelDelta, scrollbarThumb, scrollLeftFromThumbLeft,
  tooltipPlacement, nextDetailTooltip, detailTooltipVisible, DETAIL_TOOLTIP_DELAY_MS,
  HORIZONTAL_SCROLLBAR_TOP_PADDING, HORIZONTAL_SCROLLBAR_MIN_THUMB, SHELF_ARROW_SIZE,
} from "../apps/desktop/ui/src/lib/desktopUiBehavior.ts";

test("shelf arrows show only available directions in LTR and RTL", () => {
  const ltrStart = shelfDirections(0, 400, 1200, false);
  assert.equal(ltrStart.canScrollBackward, false);
  assert.equal(ltrStart.canScrollForward, true);
  const ltrMid = shelfDirections(300, 400, 1200, false);
  assert.equal(ltrMid.canScrollBackward, true);
  assert.equal(ltrMid.canScrollForward, true);
  const ltrEnd = shelfDirections(800, 400, 1200, false);
  assert.equal(ltrEnd.canScrollBackward, true);
  assert.equal(ltrEnd.canScrollForward, false);
  const rtlStart = shelfDirections(0, 400, 1200, true);
  assert.equal(rtlStart.canScrollBackward, false);
  assert.equal(rtlStart.canScrollForward, true);
  const rtlMid = shelfDirections(-300, 400, 1200, true);
  assert.equal(rtlMid.canScrollBackward, true);
  assert.equal(rtlMid.canScrollForward, true);
  const rtlEnd = shelfDirections(-800, 400, 1200, true);
  assert.equal(rtlEnd.canScrollBackward, true);
  assert.equal(rtlEnd.canScrollForward, false);
  assert.equal(SHELF_ARROW_SIZE, 40);
});

test("shelf paging moves 90% of the viewport and follows RTL", () => {
  assert.equal(shelfPageDelta(400, 0, true, false), 360);
  assert.equal(shelfPageDelta(400, 0, false, false), -360);
  assert.equal(shelfPageDelta(400, 0, true, true), -360);
  assert.equal(shelfPageDelta(400, 0, false, true), 360);
  assert.equal(shelfPageDelta(400, 20, true, false), 324);
  assert.equal(shelfWheelDelta(25, false), 25);
  assert.equal(shelfWheelDelta(25, true), -25);
});

test("scrollbar thumb and drag map LTR and RTL correctly", () => {
  assert.equal(HORIZONTAL_SCROLLBAR_TOP_PADDING, 8);
  const clear = scrollbarThumb(0, 400, 1200, 400, false);
  assert.equal(clear.left, 0);
  assert.ok(clear.width >= HORIZONTAL_SCROLLBAR_MIN_THUMB);
  const end = scrollbarThumb(800, 400, 1200, 400, false);
  assert.equal(end.left, 400 - end.width);
  const rtlStart = scrollbarThumb(0, 400, 1200, 400, true);
  assert.equal(rtlStart.left, 400 - rtlStart.width);
  const rtlEnd = scrollbarThumb(-800, 400, 1200, 400, true);
  assert.equal(rtlEnd.left, 0);
  assert.equal(scrollLeftFromThumbLeft(0, 400, 100, 400, 1200, false), 0);
  assert.equal(scrollLeftFromThumbLeft(300, 400, 100, 400, 1200, false), 800);
  assert.equal(scrollLeftFromThumbLeft(300, 400, 100, 400, 1200, true), 0);
  assert.equal(scrollLeftFromThumbLeft(0, 400, 100, 400, 1200, true), -800);
});

test("detail action tooltip is hover-only, one label, clamped inside the viewport", () => {
  assert.equal(DETAIL_TOOLTIP_DELAY_MS, 400);
  assert.equal(detailTooltipVisible(false), true);
  assert.equal(detailTooltipVisible(true), false);
  assert.equal(nextDetailTooltip(null, "More actions", false), "More actions");
  assert.equal(nextDetailTooltip("More actions", "Watched", false), "Watched");
  assert.equal(nextDetailTooltip("More actions", "Watched", true), null);
  const above = tooltipPlacement({ left: 100, right: 140, top: 200, bottom: 240, width: 40 }, { width: 80, height: 24 }, { width: 800, height: 600 });
  assert.equal(above.left, 80);
  assert.equal(above.top, 168);
  const clampedLeft = tooltipPlacement({ left: 0, right: 40, top: 200, bottom: 240, width: 40 }, { width: 100, height: 24 }, { width: 800, height: 600 });
  assert.equal(clampedLeft.left, 8);
  // Material3 Above: fall below only when there is not enough room above.
  const belowFallback = tooltipPlacement({ left: 100, right: 140, top: 20, bottom: 60, width: 40 }, { width: 80, height: 24 }, { width: 800, height: 600 });
  assert.equal(belowFallback.top, 68);
  const aboveWhenRoom = tooltipPlacement({ left: 100, right: 140, top: 120, bottom: 176, width: 40 }, { width: 80, height: 24 }, { width: 800, height: 600 });
  assert.equal(aboveWhenRoom.top, 88);
});
