// Regression tests for the hero stretch scope (review RHS-01, RHS-02, 2026-12-18) against
// NuvioDesktop 9419c682c `HeroStretchOverscroll.kt`. Upstream attaches the wheel handler and the
// nested-scroll connection to the Home/Details `LazyColumn` only: a dialog, sheet or panel drawn
// above it is a separate Compose layer whose wheel events never reach that list, and
// `onPostScroll` returns `Offset.Zero` unless `isAtTop()`. The port listens on `window`, so it must
// ignore wheel events of inactive screens, of dialogs and of nested scrollers. Real module, fake
// window and a minimal fake DOM; the Chromium checks are in `review-hero-dialog-wheel.mjs`.
import test from "node:test";
import assert from "node:assert/strict";
import {
  HeroStretchState,
  bindHeroStretchWheel,
  wheelScrollDistancePx,
  wheelTargetReachesHero,
} from "../apps/desktop/ui/src/lib/heroStretch.svelte.ts";

class FakeElement {
  constructor({ parent = null, dialog = false, overflowY = "visible", scrollTop = 0, scrollHeight = 0, clientHeight = 0 } = {}) {
    this.parentElement = parent;
    this.dialog = dialog;
    this.overflowY = overflowY;
    this.scrollTop = scrollTop;
    this.scrollHeight = scrollHeight;
    this.clientHeight = clientHeight;
    this.ownerDocument = fakeDocument;
  }

  closest() {
    for (let element = this; element; element = element.parentElement) if (element.dialog) return element;
    return null;
  }

  contains(other) {
    for (let element = other; element; element = element.parentElement) if (element === this) return true;
    return false;
  }
}

const fakeDocument = {};

function setup({ scrollY = 0, innerHeight = 900 } = {}) {
  const frames = [];
  const view = Object.assign(new EventTarget(), {
    scrollY,
    innerHeight,
    scrollBy(_x, y) {
      view.scrollY = Math.max(0, view.scrollY + y);
    },
  });
  globalThis.window = view;
  globalThis.Element = FakeElement;
  globalThis.getComputedStyle = (element) => ({ overflowY: element.overflowY });
  fakeDocument.body = new FakeElement();
  fakeDocument.documentElement = new FakeElement();
  fakeDocument.body.parentElement = fakeDocument.documentElement;
  globalThis.requestAnimationFrame = (callback) => {
    frames.push(callback);
    return frames.length;
  };
  globalThis.cancelAnimationFrame = () => {};
  const runFrames = (time) => {
    const pending = frames.splice(0);
    for (const callback of pending) callback(time);
  };
  return { view, runFrames, body: fakeDocument.body };
}

/** Dispatches a wheel event on the window as if it came from `target` (bubbled up). */
function wheel(view, deltaY, target = null) {
  const event = new Event("wheel", { cancelable: true });
  Object.defineProperty(event, "deltaY", { value: deltaY });
  Object.defineProperty(event, "deltaMode", { value: 0 });
  if (target) Object.defineProperty(event, "target", { value: target });
  view.dispatchEvent(event);
  return event;
}

const timers = { setTimer: () => 0, clearTimer: () => {} };

test("RHS-01: wheel up inside a scrollable dialog over Details at the top is not blocked", () => {
  const { view, body } = setup({ scrollY: 0 });
  const root = new FakeElement({ parent: body });
  const stretch = new HeroStretchState({ isEnabled: () => true, isAtTop: () => view.scrollY <= 0, ...timers });
  const unbind = bindHeroStretchWheel(stretch, view, { root: () => root });
  // A dialog drawn inside the page and one portaled to <body>, each with a list scrolled down.
  for (const parent of [root, body]) {
    const dialog = new FakeElement({ parent, dialog: true });
    const list = new FakeElement({ parent: dialog, overflowY: "auto", scrollTop: 300, scrollHeight: 2000, clientHeight: 500 });
    const row = new FakeElement({ parent: list });
    const events = [wheel(view, -100, row), wheel(view, -100, row), wheel(view, -100, row)];
    assert.deepEqual(
      events.map((event) => event.defaultPrevented),
      [false, false, false],
      "the hero handler must not cancel the dialog's own wheel scrolling",
    );
  }
  unbind();
  assert.equal(stretch.stretchPx, 0, "the hero behind the dialog does not stretch");
});

test("RHS-01: an inactive Home (Continue Watching streams panel open) neither stretches nor cancels wheel events", () => {
  const { view, runFrames } = setup({ scrollY: 0 });
  // HomeView's `isEnabled` with screenActive = false (`continueWatching !== null`).
  const screenActive = false;
  const stretch = new HeroStretchState({ isEnabled: () => screenActive, isAtTop: () => view.scrollY <= 0, ...timers });
  const unbind = bindHeroStretchWheel(stretch);
  const first = wheel(view, -100);
  runFrames(globalThis.performance.now() + 16);
  const second = wheel(view, -100);
  runFrames(globalThis.performance.now() + 32);
  unbind();
  assert.equal(first.defaultPrevented, false);
  assert.equal(second.defaultPrevented, false, "the streams list must keep scrolling up");
  assert.equal(stretch.stretchPx, 0, "a hero whose screen is not shown must not stretch");
  // `onPostScroll` (upstream `!isAtTop()` guard): the virtual wheel model never feeds it either.
  assert.equal(stretch.onWheelScrollLeftover(40), 0);
});

test("RHS-01: the hero still stretches for wheel events of its own page", () => {
  const { view, body } = setup({ scrollY: 0 });
  const root = new FakeElement({ parent: body });
  const heroElement = new FakeElement({ parent: root });
  // A horizontal shelf computes overflow-y to auto but cannot scroll vertically.
  const shelf = new FakeElement({ parent: root, overflowY: "auto", scrollHeight: 300, clientHeight: 300 });
  const stretch = new HeroStretchState({ isEnabled: () => true, isAtTop: () => view.scrollY <= 0, ...timers });
  const unbind = bindHeroStretchWheel(stretch, view, { root: () => root });
  assert.equal(wheel(view, -100, heroElement).defaultPrevented, true);
  assert.equal(wheel(view, -100, new FakeElement({ parent: shelf })).defaultPrevented, true);
  assert.equal(wheel(view, -100).defaultPrevented, true, "a window-level event (no element) belongs to the page");
  unbind();
  assert.ok(stretch.stretchPx > 0);
});

test("RHS-01: a nested scroller keeps the wheel while it can scroll, and passes it on at its edge", () => {
  const { body } = setup();
  const root = new FakeElement({ parent: body });
  const pane = new FakeElement({ parent: root, overflowY: "auto", scrollTop: 120, scrollHeight: 1000, clientHeight: 400 });
  const row = new FakeElement({ parent: pane });
  assert.equal(wheelTargetReachesHero(row, root, -100), false);
  pane.scrollTop = 0;
  assert.equal(wheelTargetReachesHero(row, root, -100), true);
  assert.equal(wheelTargetReachesHero(row, root, 100), false);
  assert.equal(wheelTargetReachesHero(new FakeElement({ parent: body }), root, -100), false, "outside the screen root");
  assert.equal(wheelTargetReachesHero(body, root, -100), true, "the body belongs to the page");
});

test("RHS-02: wheel down right after a stretch scrolls the page by the wheel delta, not by the 48 px hero step", () => {
  const { view } = setup({ scrollY: 0 });
  const stretch = new HeroStretchState({ isAtTop: () => view.scrollY <= 0, ...timers });
  const unbind = bindHeroStretchWheel(stretch);
  wheel(view, -100); // stretch by one notch (48 * 0.55 = 26.4 px)
  const stretched = stretch.stretchPx;
  const down = wheel(view, 100); // one notch down
  unbind();
  assert.ok(stretched > 0);
  assert.equal(down.defaultPrevented, true);
  assert.ok(
    Math.abs(view.scrollY - (100 - stretched)) < 1e-6,
    `page moved ${view.scrollY.toFixed(1)} px after consuming ${stretched.toFixed(1)} px of stretch`,
  );
  assert.equal(stretch.stretchPx, 0);
});

test("RHS-02: the wheel scroll distance follows the event's delta mode", () => {
  assert.equal(wheelScrollDistancePx(-100, 0, 900), 100);
  assert.equal(wheelScrollDistancePx(3, 1, 900), 48);
  assert.equal(wheelScrollDistancePx(1, 2, 900), 900);
  assert.equal(wheelScrollDistancePx(Number.NaN, 0, 900), 0);
});
