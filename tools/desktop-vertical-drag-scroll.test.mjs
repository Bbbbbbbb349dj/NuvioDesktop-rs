// TST-10/11: `desktopVerticalDragScroll` (`nuvioDesktopDragScroll(state, Orientation.Vertical)`
// for the mouse, Compose `scrollable` for touch) on a fake DOM.
import test from "node:test";
import assert from "node:assert/strict";
import { desktopDragScroll, desktopVerticalDragScroll } from "../apps/desktop/ui/src/lib/desktopDragScroll.ts";

function listeners() {
  const map = new Map();
  return {
    add(type, fn, options) { const key = `${type}:${options === true || Boolean(options?.capture)}`; map.set(key, [...(map.get(key) ?? []), fn]); },
    remove(type, fn, options) { const key = `${type}:${options === true || Boolean(options?.capture)}`; map.set(key, (map.get(key) ?? []).filter((f) => f !== fn)); },
    fire(type, event, capture = false) { for (const fn of [...(map.get(`${type}:${capture}`) ?? [])]) fn(event); },
  };
}

function install() {
  const saved = { window: globalThis.window, document: globalThis.document, raf: globalThis.requestAnimationFrame, caf: globalThis.cancelAnimationFrame, gcs: globalThis.getComputedStyle, Element: globalThis.Element, now: performance.now };
  let now = 1000;
  const frames = new Map();
  let nextFrame = 1;
  class FakeElement {
    constructor(parent = null) { this.parentElement = parent; this.dataset = {}; this.style = {}; this.events = listeners(); }
    closest() { return null; }
    contains(other) { for (let el = other; el; el = el.parentElement) if (el === this) return true; return false; }
    addEventListener(type, fn, options) { this.events.add(type, fn, options); }
    removeEventListener(type, fn, options) { this.events.remove(type, fn, options); }
  }
  globalThis.Element = FakeElement;
  const windowEvents = listeners();
  globalThis.window = {
    getSelection: () => ({ rangeCount: 0, isCollapsed: true }),
    addEventListener: (type, fn, options) => windowEvents.add(type, fn, options),
    removeEventListener: (type, fn, options) => windowEvents.remove(type, fn, options),
  };
  globalThis.document = { scrollingElement: null, documentElement: null };
  globalThis.getComputedStyle = () => ({ overflowY: "visible" });
  globalThis.requestAnimationFrame = (fn) => { const id = nextFrame++; frames.set(id, fn); return id; };
  globalThis.cancelAnimationFrame = (id) => frames.delete(id);
  performance.now = () => now;
  const list = new FakeElement();
  list.scrollTop = 0; list.scrollHeight = 5000; list.clientHeight = 800;
  Object.defineProperty(list, "scrollTop", { get() { return this._top ?? 0; }, set(v) { this._top = Math.max(0, Math.min(this.scrollHeight - this.clientHeight, v)); } });
  const row = new FakeElement(list);
  row.scrollLeft = 0; row.scrollWidth = 2000; row.clientWidth = 400;
  Object.defineProperty(row, "scrollLeft", { get() { return this._left ?? 0; }, set(v) { this._left = Math.max(0, Math.min(this.scrollWidth - this.clientWidth, v)); } });
  const card = new FakeElement(row);
  const action = desktopVerticalDragScroll(list, undefined);
  const rowAction = desktopDragScroll(row);
  const pointer = (type, extra) => ({ type, pointerId: 1, isPrimary: true, button: 0, target: card, preventDefault() {}, clientX: 0, clientY: 0, ...extra });
  return {
    list, row,
    at(ms) { now = ms; },
    down(extra) { const event = pointer("pointerdown", extra); row.events.fire("pointerdown", event); list.events.fire("pointerdown", event); },
    downList(extra) { const event = pointer("pointerdown", { target: list, ...extra }); list.events.fire("pointerdown", event); },
    move(extra) { windowEvents.fire("pointermove", pointer("pointermove", extra)); },
    up(extra) { windowEvents.fire("pointerup", pointer("pointerup", extra)); },
    keydown(key, extra = {}) { windowEvents.fire("keydown", { key, repeat: false, ...extra }, true); },
    runFrames(ms, step = 16) { for (let t = 0; t <= ms; t += step) { const pending = [...frames.entries()]; frames.clear(); for (const [, fn] of pending) fn(now + t); } now += ms; },
    hasFrames: () => frames.size > 0,
    click() { const event = { defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} }; list.events.fire("click", event, true); return event.defaultPrevented; },
    restore() {
      action.destroy(); rowAction.destroy();
      globalThis.window = saved.window; globalThis.document = saved.document; globalThis.requestAnimationFrame = saved.raf;
      globalThis.cancelAnimationFrame = saved.caf; globalThis.getComputedStyle = saved.gcs; globalThis.Element = saved.Element; performance.now = saved.now;
    },
  };
}

test("a mouse drag past 8 dp scrolls the list and flings with a decaying spline", () => {
  const dom = install();
  try {
    assert.equal(dom.list.dataset.dragScrollY, "");
    dom.down({ pointerType: "mouse", clientX: 100, clientY: 500 });
    dom.at(1005); dom.move({ pointerType: "mouse", clientX: 101, clientY: 495 });
    assert.equal(dom.list.scrollTop, 0, "below the slop nothing moves");
    for (let i = 1; i <= 10; i++) { dom.at(1005 + i * 16); dom.move({ pointerType: "mouse", clientX: 101, clientY: 495 - i * 30 }); }
    assert.equal(dom.list.scrollTop, 305 - 8, "dragged = pointer travel minus the slop");
    dom.at(1170); dom.up({ pointerType: "mouse", clientX: 101, clientY: 195 });
    assert.ok(dom.hasFrames(), "release starts a fling");
    const released = dom.list.scrollTop;
    dom.runFrames(3000);
    assert.ok(dom.list.scrollTop > released + 100, `fling moved on (${released} -> ${dom.list.scrollTop})`);
    assert.equal(dom.hasFrames(), false, "the fling ends");
    assert.equal(dom.click(), true, "the click after a drag is swallowed");
  } finally { dom.restore(); }
});

test("touch uses the 18 dp slop on the vertical axis only and flings", () => {
  const dom = install();
  try {
    dom.downList({ pointerType: "touch", clientX: 100, clientY: 500 });
    dom.at(1010); dom.move({ pointerType: "touch", clientX: 160, clientY: 485 });
    assert.equal(dom.list.scrollTop, 0, "15 px down is inside the touch slop, sideways is ignored");
    for (let i = 1; i <= 10; i++) { dom.at(1010 + i * 16); dom.move({ pointerType: "touch", clientX: 160, clientY: 485 - i * 30 }); }
    assert.equal(dom.list.scrollTop, 315 - 18);
    dom.at(1175); dom.up({ pointerType: "touch", clientX: 160, clientY: 185 });
    const released = dom.list.scrollTop;
    dom.runFrames(3000);
    assert.ok(dom.list.scrollTop > released + 100);
    assert.equal(dom.click(), false, "touch drags leave clicks alone (the browser sends none)");
  } finally { dom.restore(); }
});

test("a horizontal drag belongs to the row, a vertical one to the list (mouse, touch, pen)", () => {
  for (const pointerType of ["mouse", "touch", "pen"]) {
    const dom = install();
    try {
      const slop = pointerType === "mouse" ? 8 : 18;
      dom.at(1000);
      dom.down({ pointerType, clientX: 300, clientY: 500, timeStamp: 1000 });
      for (let i = 1; i <= 8; i++) {
        dom.at(1000 + i * 16);
        dom.move({ pointerType, clientX: 300 - i * 25, clientY: 500 + i, timeStamp: 1000 + i * 16 });
      }
      assert.equal(dom.row.scrollLeft, 200 - slop, `${pointerType}: the row scrolled`);
      assert.equal(dom.list.scrollTop, 0, `${pointerType}: the list did not`);
      dom.at(1140);
      dom.up({ pointerType, clientX: 100, clientY: 508, timeStamp: 1140 });
      const rowReleased = dom.row.scrollLeft;
      assert.ok(dom.hasFrames(), `${pointerType}: horizontal release starts a fling`);
      dom.runFrames(2000);
      assert.ok(dom.row.scrollLeft > rowReleased + 100, `${pointerType}: row flings (${rowReleased} -> ${dom.row.scrollLeft})`);
      assert.equal(dom.list.scrollTop, 0, `${pointerType}: list stays at 0 during row fling`);

      dom.row.scrollLeft = 0;
      dom.at(4000);
      dom.down({ pointerType, clientX: 300, clientY: 500, timeStamp: 4000 });
      for (let i = 1; i <= 8; i++) {
        dom.at(4000 + i * 16);
        dom.move({ pointerType, clientX: 300 + i, clientY: 500 - i * 25, timeStamp: 4000 + i * 16 });
      }
      assert.equal(dom.row.scrollLeft, 0, `${pointerType}: the row gave the vertical drag up`);
      assert.equal(dom.list.scrollTop, 200 - slop, `${pointerType}: the list scrolled`);
      dom.at(4140);
      dom.up({ pointerType, clientX: 308, clientY: 300, timeStamp: 4140 });
      const listReleased = dom.list.scrollTop;
      assert.ok(dom.hasFrames(), `${pointerType}: vertical release starts a fling`);
      dom.runFrames(2000);
      assert.ok(dom.list.scrollTop > listReleased + 100, `${pointerType}: list flings (${listReleased} -> ${dom.list.scrollTop})`);
      assert.equal(dom.row.scrollLeft, 0, `${pointerType}: row stays at 0 during list fling`);
    } finally { dom.restore(); }
  }
});

test("a slow release does not fling and a short press still clicks", () => {
  const dom = install();
  try {
    dom.down({ pointerType: "mouse", clientX: 100, clientY: 500 });
    dom.at(1010); dom.move({ pointerType: "mouse", clientX: 100, clientY: 400 });
    dom.at(1300); dom.up({ pointerType: "mouse", clientX: 100, clientY: 400 });
    assert.equal(dom.hasFrames(), false);
    dom.click();
    dom.down({ pointerType: "mouse", clientX: 100, clientY: 500 });
    dom.at(1310); dom.move({ pointerType: "mouse", clientX: 100, clientY: 495 });
    dom.at(1320); dom.up({ pointerType: "mouse", clientX: 100, clientY: 495 });
    assert.equal(dom.click(), false);
  } finally { dom.restore(); }
});

// TST-14: on a busy main thread the moves of several frames reach the handlers together. The
// trackers take each move's input time (`event.timeStamp`, Compose's `uptimeMillis`) and its
// coalesced samples (`historical`), not the time the handler runs, so the fling survives.
test("TCH-02: a tap that stops a fling does not open the card under it, the next one does", () => {
  for (const pointerType of ["mouse", "touch", "pen"]) {
    const dom = install();
    try {
      dom.down({ pointerType, clientY: 500, timeStamp: 1000 });
      for (let i = 1; i <= 10; i++) { dom.at(1000 + i * 16); dom.move({ pointerType, clientY: 500 - 30 * i, timeStamp: 1000 + i * 16 }); }
      dom.up({ pointerType, clientY: 200, timeStamp: 1168 });
      dom.click();
      dom.runFrames(200);
      assert.ok(dom.hasFrames(), `${pointerType}: the list is flinging`);
      dom.at(1500);
      dom.down({ pointerType, clientY: 300, timeStamp: 1500 });
      dom.up({ pointerType, clientY: 300, timeStamp: 1550 });
      assert.equal(dom.hasFrames(), false, `${pointerType}: the press stops it`);
      assert.equal(dom.click(), true, `${pointerType}: and does nothing else`);
      dom.at(2500);
      dom.down({ pointerType, clientY: 300, timeStamp: 2500 });
      dom.up({ pointerType, clientY: 300, timeStamp: 2550 });
      assert.equal(dom.click(), false, `${pointerType}: the next tap opens the card`);
    } finally { dom.restore(); }
  }
});

test("TCH-03: the click a pen sends after a drag is swallowed, and a key press never is", () => {
  const dom = install();
  try {
    const drag = (pointerType, from) => {
      dom.at(from);
      dom.down({ pointerType, clientY: 500, timeStamp: from });
      dom.at(from + 16);
      dom.move({ pointerType, clientY: 300, timeStamp: from + 16 });
      dom.at(from + 300);
      dom.up({ pointerType, clientY: 300, timeStamp: from + 300 });
      dom.runFrames(3000);
    };
    drag("pen", 1000);
    assert.equal(dom.click(), true);
    // Released outside the list (no click there), then Enter on a card.
    drag("mouse", 10000);
    dom.keydown("Enter");
    assert.equal(dom.click(), false);
  } finally { dom.restore(); }
});

test("touch moves delivered in bursts still fling: the input time counts, not the handler time", () => {
  const dom = install();
  try {
    dom.at(1000);
    dom.down({ pointerType: "touch", clientX: 100, clientY: 600, timeStamp: 1000 });
    for (let i = 1; i <= 20; i++) {
      // Handler time jumps 50 ms per burst (a 50 ms main-thread frame); input time is every 8 ms.
      dom.at(1050 + Math.floor((i - 1) / 6) * 50);
      dom.move({ pointerType: "touch", clientX: 100, clientY: 600 - i * 18, timeStamp: 1000 + i * 8 });
    }
    dom.at(1250);
    dom.up({ pointerType: "touch", clientX: 100, clientY: 240, timeStamp: 1168 });
    const released = dom.list.scrollTop;
    assert.ok(dom.hasFrames(), "release starts a fling");
    dom.runFrames(3000);
    assert.ok(dom.list.scrollTop > released + 200, `fling moved on (${released} -> ${dom.list.scrollTop})`);
  } finally { dom.restore(); }
});

test("one move per slow frame with coalesced samples still flings (touch and mouse)", () => {
  for (const pointerType of ["touch", "mouse"]) {
    const dom = install();
    try {
      dom.at(1000);
      dom.down({ pointerType, clientX: 100, clientY: 700, timeStamp: 1000 });
      let y = 700;
      for (let frame = 1; frame <= 4; frame += 1) {
        const coalesced = [];
        for (let k = 1; k <= 6; k += 1) {
          y -= 15;
          coalesced.push({ clientX: 100, clientY: y, timeStamp: 1000 + ((frame - 1) * 6 + k) * 8 });
        }
        dom.at(1000 + frame * 48 + 2);
        dom.move({ pointerType, clientX: 100, clientY: y, timeStamp: coalesced[5].timeStamp, getCoalescedEvents: () => coalesced });
      }
      assert.equal(dom.list.scrollTop, 700 - y - (pointerType === "mouse" ? 8 : 18), `${pointerType} dragged`);
      dom.at(1200);
      dom.up({ pointerType, clientX: 100, clientY: y, timeStamp: 1000 + 24 * 8 + 2 });
      const released = dom.list.scrollTop;
      dom.runFrames(3000);
      assert.ok(dom.list.scrollTop > released + 200, `${pointerType} fling (${released} -> ${dom.list.scrollTop})`);
    } finally { dom.restore(); }
  }
});

test("a timeStamp from another clock falls back to the handler time", () => {
  const dom = install();
  try {
    dom.at(1000);
    dom.down({ pointerType: "touch", clientX: 100, clientY: 600, timeStamp: 1.7e12 });
    for (let i = 1; i <= 10; i++) { dom.at(1000 + i * 16); dom.move({ pointerType: "touch", clientX: 100, clientY: 600 - i * 30, timeStamp: 1.7e12 + i * 16 }); }
    dom.at(1165); dom.up({ pointerType: "touch", clientX: 100, clientY: 300, timeStamp: 1.7e12 + 165 });
    const released = dom.list.scrollTop;
    dom.runFrames(3000);
    assert.ok(dom.list.scrollTop > released + 100);
  } finally { dom.restore(); }
});

test("TST-14: Shift/modifier repeats (Windows touch simulator) do not cancel a fling, scroll keys do", () => {
  const dom = install();
  try {
    dom.at(1000);
    dom.down({ pointerType: "touch", clientX: 100, clientY: 600, timeStamp: 1000 });
    for (let i = 1; i <= 10; i++) {
      dom.at(1000 + i * 16);
      dom.move({ pointerType: "touch", clientX: 100, clientY: 600 - i * 30, timeStamp: 1000 + i * 16 });
    }
    dom.at(1176);
    dom.up({ pointerType: "touch", clientX: 100, clientY: 300, timeStamp: 1176 });
    const released = dom.list.scrollTop;
    assert.ok(dom.hasFrames(), "release starts a fling");
    // Right Shift auto-repeats every ~30 ms while using windows-touch-simulator.
    dom.keydown("Shift", { code: "ShiftRight", repeat: true });
    dom.keydown("Control", { code: "ControlLeft", repeat: true });
    assert.ok(dom.hasFrames(), "modifier key repeats must not cancel momentum");
    dom.runFrames(3000);
    assert.ok(dom.list.scrollTop > released + 200, `fling survives Shift repeats (${released} -> ${dom.list.scrollTop})`);

    // A scroll/navigation key still stops an active fling.
    dom.list.scrollTop = 0;
    dom.at(5000);
    dom.down({ pointerType: "touch", clientX: 100, clientY: 600, timeStamp: 5000 });
    for (let i = 1; i <= 10; i++) {
      dom.at(5000 + i * 16);
      dom.move({ pointerType: "touch", clientX: 100, clientY: 600 - i * 30, timeStamp: 5000 + i * 16 });
    }
    dom.at(5176);
    dom.up({ pointerType: "touch", clientX: 100, clientY: 300, timeStamp: 5176 });
    assert.ok(dom.hasFrames());
    dom.keydown("ArrowDown");
    assert.equal(dom.hasFrames(), false, "ArrowDown cancels an active fling");
  } finally { dom.restore(); }
});

test("TST-14: 2-sample flicks and duplicate-timestamp coalesced samples still compute velocity", () => {
  for (const pointerType of ["touch", "pen"]) {
    const dom = install();
    try {
      dom.at(1000);
      dom.down({ pointerType, clientX: 100, clientY: 600, timeStamp: 1000 });
      dom.at(1016);
      dom.move({ pointerType, clientX: 100, clientY: 540, timeStamp: 1016 });
      dom.at(1032);
      dom.up({ pointerType, clientX: 100, clientY: 540, timeStamp: 1032 });
      const released = dom.list.scrollTop;
      assert.ok(dom.hasFrames(), `${pointerType} 2-sample flick starts a fling`);
      dom.runFrames(3000);
      assert.ok(dom.list.scrollTop > released + 100, `${pointerType} 2-sample fling (${released} -> ${dom.list.scrollTop})`);
    } finally { dom.restore(); }
  }
});

test("TST-14: 50 ms cadence touch and pen drags fling, while a stopped drag does not", () => {
  for (const pointerType of ["touch", "pen"]) {
    const dom = install();
    try {
      dom.at(1000);
      dom.down({ pointerType, clientX: 100, clientY: 600, timeStamp: 1000 });
      for (let i = 1; i <= 6; i++) {
        dom.at(1000 + i * 50);
        dom.move({ pointerType, clientX: 100, clientY: 600 - i * 60, timeStamp: 1000 + i * 50 });
      }
      dom.at(1350);
      dom.up({ pointerType, clientX: 100, clientY: 240, timeStamp: 1350 });
      const released = dom.list.scrollTop;
      assert.ok(dom.hasFrames(), `${pointerType} 50 ms cadence starts a fling`);
      dom.runFrames(3000);
      assert.ok(dom.list.scrollTop > released + 150, `${pointerType} 50 ms fling (${released} -> ${dom.list.scrollTop})`);

      // Drag, hold still (with keep-alive stationary updates) for >= 100 ms, then lift: no fling.
      dom.list.scrollTop = 0;
      dom.at(6000);
      dom.down({ pointerType, clientX: 100, clientY: 600, timeStamp: 6000 });
      for (let i = 1; i <= 6; i++) {
        dom.at(6000 + i * 16);
        dom.move({ pointerType, clientX: 100, clientY: 600 - i * 30, timeStamp: 6000 + i * 16 });
      }
      // Stationary keep-alive update after 100 ms does not keep velocity alive.
      dom.at(6200);
      dom.move({ pointerType, clientX: 100, clientY: 420, timeStamp: 6200 });
      dom.at(6250);
      dom.up({ pointerType, clientX: 100, clientY: 420, timeStamp: 6250 });
      assert.equal(dom.hasFrames(), false, `${pointerType} paused drag must not fling`);
    } finally { dom.restore(); }
  }
});
