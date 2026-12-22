// TCH-01 (2026-12-21 audit): the Home hero turns with a mouse, a finger or a pen, as
// `homeHeroPagerGesture` does (`HomeHeroSection.kt:1389-1487`).
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { claimPointer, desktopDragSwipe, releasePointer } from "../apps/desktop/ui/src/lib/desktopDragScroll.ts";
import { resolveHeroTargetPage } from "../apps/desktop/ui/src/lib/home/homeHeroPager.ts";

const WIDTH = 1500;

function installBanner(options = {}) {
  const previous = { window: globalThis.window, now: performance.now };
  const listeners = () => {
    const map = new Map();
    return {
      addEventListener: (type, listener) => map.set(type, [...(map.get(type) ?? []), listener]),
      removeEventListener: (type, listener) => map.set(type, (map.get(type) ?? []).filter((item) => item !== listener)),
      send: (type, event) => [...(map.get(type) ?? [])].forEach((listener) => listener(event)),
      count: (type) => (map.get(type) ?? []).length,
    };
  };
  const windowTarget = listeners();
  const nodeTarget = listeners();
  let now = 1000;
  performance.now = () => now;
  globalThis.window = { ...windowTarget, getSelection: () => null };
  const node = { ...nodeTarget, style: {}, dataset: {}, clientWidth: WIDTH };
  const moves = [];
  const ends = [];
  const action = desktopDragSwipe(node, {
    onDragMove: (dx) => moves.push(dx),
    onDragEnd: (dx, velocity) => ends.push({ dx, velocity }),
    ...options,
  });
  const event = (pointerType, x, y, extra = {}) => ({
    pointerType, pointerId: 7, isPrimary: true, button: 0, clientX: x, clientY: y, timeStamp: now, preventDefault() {}, stopPropagation() {}, ...extra,
  });
  return {
    node, moves, ends, event, windowTarget,
    /** Moves by (`dx`, `dy`) in `steps` steps of 16 ms; releases `pauseMs` after the last one. */
    drag(pointerType, dx, dy = 0, { steps = 8, pauseMs = 8, end = "pointerup", down = {} } = {}) {
      moves.length = ends.length = 0;
      node.send("pointerdown", event(pointerType, 700, 300, down));
      for (let i = 1; i <= steps; i++) {
        now += 16;
        windowTarget.send("pointermove", event(pointerType, 700 + (dx * i) / steps, 300 + (dy * i) / steps));
      }
      now += pauseMs;
      windowTarget.send(end, end === "pointercancel" ? event(pointerType, 0, 0) : event(pointerType, 700 + dx, 300 + dy));
    },
    /** Whether a click on the banner reaches it. */
    click() {
      let stopped = false;
      node.send("click", { preventDefault() {}, stopPropagation: () => (stopped = true) });
      return !stopped;
    },
    restore() {
      action.destroy();
      performance.now = previous.now;
      globalThis.window = previous.window;
    },
  };
}

test("a horizontal drag of the mouse, a finger or a pen moves the pages and reports its release", () => {
  for (const pointerType of ["mouse", "touch", "pen"]) {
    const banner = installBanner();
    try {
      banner.drag(pointerType, -400);
      assert.ok(banner.moves.length > 0, `${pointerType}: the pages follow the drag`);
      assert.deepEqual(banner.ends.map((end) => end.dx), [-400], pointerType);
      assert.equal(resolveHeroTargetPage(3, banner.ends[0].dx, banner.ends[0].velocity, WIDTH), 4, pointerType);
      assert.equal(banner.windowTarget.count("pointermove"), 0, `${pointerType}: nothing listens after the release`);
    } finally {
      banner.restore();
    }
  }
});

test("a short flick turns the page and a short slow drag does not", () => {
  for (const pointerType of ["mouse", "touch", "pen"]) {
    const banner = installBanner();
    try {
      banner.drag(pointerType, 40, 0, { steps: 4 });
      assert.ok(banner.ends[0].velocity > 300, `${pointerType}: ${banner.ends[0].velocity} px/s`);
      assert.equal(resolveHeroTargetPage(3, banner.ends[0].dx, banner.ends[0].velocity, WIDTH), 2, pointerType);

      banner.drag(pointerType, 40, 0, { steps: 4, pauseMs: 200 });
      assert.equal(banner.ends[0].velocity, 0, `${pointerType}: held before the release`);
      assert.equal(resolveHeroTargetPage(3, banner.ends[0].dx, banner.ends[0].velocity, WIDTH), 3, pointerType);
    } finally {
      banner.restore();
    }
  }
});

test("the drag starts past the 18 dp slop and the slop does not move the pages", () => {
  const banner = installBanner();
  try {
    banner.drag("mouse", 18, 0, { steps: 1 });
    assert.deepEqual([banner.moves, banner.ends], [[], []], "18 px is not past the slop");
    assert.equal(banner.click(), true, "a press that is no drag still clicks");
    banner.drag("mouse", 60, 0, { steps: 6 });
    assert.deepEqual(banner.moves, [10, 20, 30, 40, 50], "only the moves from the one past the slop on");
    assert.equal(banner.ends[0].dx, 60, "the release counts the whole movement");
  } finally {
    banner.restore();
  }
});

test("a vertical drag and one the list around owns stay out of the pager", () => {
  for (const pointerType of ["mouse", "touch", "pen"]) {
    const banner = installBanner();
    const list = {};
    try {
      banner.drag(pointerType, -60, 200);
      assert.deepEqual([banner.moves, banner.ends], [[], []], `${pointerType}: vertical`);
      claimPointer(7, list);
      banner.drag(pointerType, -400);
      assert.deepEqual([banner.moves, banner.ends], [[], []], `${pointerType}: owned by the list`);
    } finally {
      releasePointer(7, list);
      banner.restore();
    }
  }
});

test("a drag swallows the click it sends, and never a later tap or key press", () => {
  const banner = installBanner();
  try {
    banner.drag("mouse", -400);
    assert.equal(banner.click(), false);
    assert.equal(banner.click(), true);
    banner.drag("pen", -400);
    assert.equal(banner.click(), false);
    // A touch drag sends no click: the next one is a real tap.
    banner.drag("touch", -400);
    assert.equal(banner.click(), true);
    // Released outside the banner (no click there), then Enter on its button.
    banner.drag("mouse", -400);
    banner.windowTarget.send("keydown", { key: "Enter" });
    assert.equal(banner.click(), true);
  } finally {
    banner.restore();
  }
});

test("a cancelled gesture, a second finger, another button and a single slide turn nothing", () => {
  const banner = installBanner();
  try {
    banner.drag("touch", -400, 0, { end: "pointercancel" });
    assert.deepEqual(banner.ends, [{ dx: 0, velocity: 0 }], "back to the page it started from");
    banner.drag("touch", -400, 0, { down: { isPrimary: false } });
    assert.deepEqual(banner.ends, []);
    banner.drag("mouse", -400, 0, { down: { button: 2 } });
    assert.deepEqual(banner.ends, []);
  } finally {
    banner.restore();
  }
  const single = installBanner({ enabled: false });
  try {
    single.drag("touch", -400);
    assert.deepEqual([single.moves, single.ends], [[], []]);
  } finally {
    single.restore();
  }
});

test("the browser leaves horizontal touch drags on the banner to the action", () => {
  const css = readFileSync(new URL("../apps/desktop/ui/src/app.css", import.meta.url), "utf8");
  assert.match(css, /\[data-drag-scroll-y\] :is\(\[data-drag-scroll-x\], \[data-drag-swipe\]\) \*\s*\) \{\s*touch-action: pinch-zoom;/);
  const banner = installBanner();
  assert.equal(banner.node.dataset.dragSwipe, "");
  banner.restore();
  assert.equal(banner.node.dataset.dragSwipe, undefined);
});
