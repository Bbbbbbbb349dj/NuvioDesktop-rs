import test from "node:test";
import assert from "node:assert/strict";
import {
  Lsq2AxisVelocityTracker,
  desktopDragScroll,
  flingPosition,
  splineFlingInfo,
} from "../apps/desktop/ui/src/lib/desktopDragScroll.ts";

test("Compose spline fling math matches FlingCalculator for a 1000 px/s fling", () => {
  const info = splineFlingInfo(1000, 1);
  const rate = Math.log(0.78) / Math.log(0.9);
  const magic = 386.0878 * 1 * 160 * 0.84;
  const decel = Math.log((0.35 * 1000) / (0.015 * magic));
  assert.equal(info.duration, Math.trunc(1000 * Math.exp(decel / (rate - 1))));
  assert.ok(Math.abs(info.distance - 0.015 * magic * Math.exp((decel * rate) / (rate - 1))) < 1e-3);
  assert.ok(Math.abs(info.position(0)) < 0.01);
  assert.ok(Math.abs(info.position(info.duration) - info.distance) < 1e-3);
  const half = flingPosition(0.5);
  assert.ok(half.distanceCoefficient > 0.8 && half.distanceCoefficient < 0.9);
  const scaled = splineFlingInfo(1000, 1.25);
  assert.ok(scaled.duration < info.duration);
  assert.ok(scaled.distance < info.distance);
});

test("Lsq2 velocity tracker uses least-squares velocity and Compose sample limits", () => {
  const tracker = new Lsq2AxisVelocityTracker();
  tracker.addPosition(1000, 0);
  tracker.addPosition(1010, 10);
  tracker.addPosition(1020, 20);
  const velocity = tracker.calculateVelocity(8000);
  assert.ok(Math.abs(velocity - 1000) < 1e-6);
  assert.equal(tracker.calculateVelocity(500), 500);

  const sparse = new Lsq2AxisVelocityTracker();
  sparse.addPosition(1000, 0);
  sparse.addPosition(1050, 50);
  assert.equal(sparse.calculateVelocity(8000), 0);
});

function installDragDom() {
  const previousWindow = globalThis.window;
  const previousRaf = globalThis.requestAnimationFrame;
  const previousCancelRaf = globalThis.cancelAnimationFrame;
  const previousNow = performance.now;
  const windowListeners = new Map();
  const nodeListeners = new Map();
  const rafQueue = new Map();
  let nextRaf = 1;
  let now = 1000;
  const selection = { rangeCount: 0, isCollapsed: true, anchorNode: null, focusNode: null, cleared: 0,
    containsNode: () => false, removeAllRanges() { this.rangeCount = 0; this.isCollapsed = true; this.cleared++; } };
  const node = {
    scrollLeft: 0,
    scrollWidth: 2000,
    clientWidth: 400,
    style: { userSelect: "", cursor: "" },
    dataset: {},
    contains: (other) => other === "text-in-node",
    addEventListener(type, listener, options) {
      const capture = options === true || Boolean(options?.capture);
      const key = `${type}:${capture}`;
      if (!nodeListeners.has(key)) nodeListeners.set(key, []);
      nodeListeners.get(key).push(listener);
    },
    removeEventListener(type, listener, options) {
      const capture = options === true || Boolean(options?.capture);
      const key = `${type}:${capture}`;
      const list = nodeListeners.get(key) ?? [];
      const index = list.indexOf(listener);
      if (index >= 0) list.splice(index, 1);
    },
  };
  Object.defineProperty(node, "scrollLeft", {
    get() {
      return this._left ?? 0;
    },
    set(v) {
      this._left = Math.max(0, Math.min(this.scrollWidth - this.clientWidth, v));
    },
  });
  globalThis.window = {
    devicePixelRatio: 1,
    getSelection: () => selection,
    addEventListener(type, listener, options) {
      const capture = options === true || Boolean(options?.capture);
      const key = `${type}:${capture}`;
      if (!windowListeners.has(key)) windowListeners.set(key, []);
      windowListeners.get(key).push(listener);
    },
    removeEventListener(type, listener, options) {
      const capture = options === true || Boolean(options?.capture);
      const key = `${type}:${capture}`;
      const list = windowListeners.get(key) ?? [];
      const index = list.indexOf(listener);
      if (index >= 0) list.splice(index, 1);
    },
  };
  globalThis.requestAnimationFrame = (callback) => {
    const id = nextRaf++;
    rafQueue.set(id, callback);
    return id;
  };
  globalThis.cancelAnimationFrame = (id) => {
    rafQueue.delete(id);
  };
  performance.now = () => now;
  const action = desktopDragScroll(node);
  return {
    node,
    selection,
    setNow(value) {
      now = value;
    },
    dispatchNode(type, event, capture = false) {
      if (type.startsWith("pointer") && event.clientY === undefined) event.clientY = 0;
      for (const listener of [...(nodeListeners.get(`${type}:${capture}`) ?? [])]) {
        listener(event);
      }
    },
    dispatchWindow(type, event, capture = false) {
      if (type.startsWith("pointer") && event.clientY === undefined) event.clientY = 0;
      for (const listener of [...(windowListeners.get(`${type}:${capture}`) ?? [])]) listener(event);
    },
    runFrames(ms, step = 16) {
      for (let t = 0; t <= ms; t += step) {
        const pending = [...rafQueue.entries()];
        rafQueue.clear();
        for (const [, fn] of pending) fn(now + t);
      }
      now += ms;
    },
    hasMomentum() {
      return rafQueue.size > 0;
    },
    restore() {
      action.destroy();
      performance.now = previousNow;
      if (previousWindow === undefined) delete globalThis.window;
      else globalThis.window = previousWindow;
      if (previousRaf === undefined) delete globalThis.requestAnimationFrame;
      else globalThis.requestAnimationFrame = previousRaf;
      if (previousCancelRaf === undefined) delete globalThis.cancelAnimationFrame;
      else globalThis.cancelAnimationFrame = previousCancelRaf;
    },
  };
}

test("pressing a moving shelf stops the fling and suppresses the click", () => {
  const dom = installDragDom();
  try {
    dom.dispatchNode("pointerdown", {
      pointerType: "mouse",
      button: 0,
      pointerId: 1,
      clientX: 300,
    });
    dom.setNow(1010);
    const move = (clientX) => ({
      pointerId: 1,
      clientX,
      preventDefault() {},
    });
    dom.dispatchWindow("pointermove", move(220));
    dom.setNow(1020);
    dom.dispatchWindow("pointermove", move(140));
    dom.setNow(1024);
    dom.dispatchWindow("pointerup", { pointerId: 1, clientX: 140 });
    assert.ok(dom.hasMomentum(), "dragging fast should start a fling");

    dom.setNow(1030);
    dom.dispatchNode("pointerdown", {
      pointerType: "mouse",
      button: 0,
      pointerId: 2,
      clientX: 100,
    });
    assert.equal(dom.hasMomentum(), false, "press should stop the active fling");
    dom.setNow(1035);
    dom.dispatchWindow("pointerup", { pointerId: 2, clientX: 100 });

    const click = {
      defaultPrevented: false,
      stopped: false,
      preventDefault() {
        this.defaultPrevented = true;
      },
      stopPropagation() {
        this.stopped = true;
      },
    };
    dom.dispatchNode("click", click, true);
    assert.equal(click.defaultPrevented, true);
    assert.equal(click.stopped, true);
  } finally {
    dom.restore();
  }
});

test("a plain click without drag or active fling is not suppressed", () => {
  const dom = installDragDom();
  try {
    dom.dispatchNode("pointerdown", {
      pointerType: "mouse",
      button: 0,
      pointerId: 1,
      clientX: 100,
    });
    dom.setNow(1010);
    dom.dispatchWindow("pointerup", { pointerId: 1, clientX: 100 });
    const click = {
      defaultPrevented: false,
      preventDefault() {
        this.defaultPrevented = true;
      },
      stopPropagation() {},
    };
    dom.dispatchNode("click", click, true);
    assert.equal(click.defaultPrevented, false);
  } finally {
    dom.restore();
  }
});

test("drag slop is 8 CSS px (8 dp) whatever devicePixelRatio the zoom and Windows scale give", () => {
  // SC-02: CSS px are upstream dp, so 1.5 (Windows) x 1.18 (desktopUiScale) must not grow the
  // slop to 14 px.
  for (const ratio of [1, 1.5, 1.5 * 1.18]) {
    const dom = installDragDom();
    try {
      globalThis.window.devicePixelRatio = ratio;
      dom.dispatchNode("pointerdown", { pointerType: "mouse", button: 0, pointerId: 1, clientX: 300 });
      dom.setNow(1010);
      dom.dispatchWindow("pointermove", { pointerId: 1, clientX: 292, preventDefault() {} });
      dom.setNow(1020);
      dom.dispatchWindow("pointermove", { pointerId: 1, clientX: 282, preventDefault() {} });
      assert.equal(dom.node.scrollLeft, 10, `ratio ${ratio}: 18 px drag minus the 8 px slop`);
      dom.dispatchWindow("pointerup", { pointerId: 1, clientX: 282 });
    } finally {
      dom.restore();
    }
  }
});

test("TST-03: a row never starts a text selection and a drag clears one that reached into it", () => {
  const dom = installDragDom();
  try {
    let prevented = 0;
    dom.dispatchNode("selectstart", { target: { closest: () => null }, preventDefault: () => prevented++ });
    assert.equal(prevented, 1, "selectstart inside the row is cancelled");
    dom.dispatchNode("selectstart", { target: { closest: () => ({}) }, preventDefault: () => prevented++ });
    assert.equal(prevented, 1, "a text field inside keeps its selection");
    Object.assign(dom.selection, { rangeCount: 1, isCollapsed: false, anchorNode: "text-in-node", focusNode: "outside" });
    dom.dispatchNode("pointerdown", { pointerType: "mouse", button: 0, pointerId: 1, clientX: 300 });
    dom.setNow(1010);
    dom.dispatchWindow("pointermove", { pointerId: 1, clientX: 296, preventDefault() {} });
    assert.equal(dom.selection.cleared, 0, "below the slop nothing is cleared");
    dom.dispatchWindow("pointermove", { pointerId: 1, clientX: 280, preventDefault() {} });
    assert.equal(dom.selection.cleared, 1, "the drag clears the selection");
    dom.dispatchWindow("pointerup", { pointerId: 1, clientX: 280 });
  } finally {
    dom.restore();
  }
});

test("TST-33: horizontal rail tags data-drag-scroll-x and touch/pen drags past 18 dp slop scroll and fling", () => {
  for (const pointerType of ["touch", "pen"]) {
    const dom = installDragDom();
    try {
      assert.equal(dom.node.dataset.dragScrollX, "", "action marks horizontal rail with data-drag-scroll-x");
      dom.setNow(1000);
      dom.dispatchNode("pointerdown", { pointerType, button: 0, isPrimary: true, pointerId: 1, clientX: 500, timeStamp: 1000 });
      dom.setNow(1016);
      dom.dispatchWindow("pointermove", { pointerType, pointerId: 1, clientX: 485, timeStamp: 1016, preventDefault() {} });
      assert.equal(dom.node.scrollLeft, 0, `${pointerType}: 15 px is below the 18 dp touch slop`);
      for (let i = 1; i <= 10; i++) {
        dom.setNow(1016 + i * 16);
        dom.dispatchWindow("pointermove", {
          pointerType,
          pointerId: 1,
          clientX: 485 - i * 30,
          timeStamp: 1016 + i * 16,
          preventDefault() {},
        });
      }
      assert.equal(dom.node.scrollLeft, 315 - 18, `${pointerType}: dragged = travel minus 18 dp slop`);
      dom.setNow(1184);
      dom.dispatchWindow("pointerup", { pointerType, pointerId: 1, clientX: 185, timeStamp: 1184 });
      const released = dom.node.scrollLeft;
      assert.ok(dom.hasMomentum(), `${pointerType}: release starts a fling`);
      dom.runFrames(3000);
      assert.ok(dom.node.scrollLeft > released + 100, `${pointerType}: fling carries forward (${released} -> ${dom.node.scrollLeft})`);
      assert.equal(dom.hasMomentum(), false, `${pointerType}: fling settles`);

      // pointercancel must stop tracking without starting a fling.
      dom.node.scrollLeft = 0;
      dom.setNow(5000);
      dom.dispatchNode("pointerdown", { pointerType, button: 0, isPrimary: true, pointerId: 2, clientX: 500, timeStamp: 5000 });
      for (let i = 1; i <= 5; i++) {
        dom.setNow(5000 + i * 16);
        dom.dispatchWindow("pointermove", { pointerType, pointerId: 2, clientX: 500 - i * 30, timeStamp: 5000 + i * 16, preventDefault() {} });
      }
      dom.setNow(5090);
      dom.dispatchWindow("pointercancel", { pointerType, pointerId: 2, clientX: 350, timeStamp: 5090 });
      assert.equal(dom.hasMomentum(), false, `${pointerType}: pointercancel does not fling`);
    } finally {
      dom.restore();
    }
    assert.equal(dom.node.dataset.dragScrollX, undefined, "destroy removes data-drag-scroll-x");
  }
});

test("TST-33: horizontal touch/pen fling handles 50 ms cadence, bursts, Shift repeats, Arrow cancel, and paused stop", () => {
  for (const pointerType of ["touch", "pen"]) {
    const dom = installDragDom();
    try {
      // 50 ms cadence (windows-touch-simulator / slow frame).
      dom.setNow(1000);
      dom.dispatchNode("pointerdown", { pointerType, button: 0, isPrimary: true, pointerId: 1, clientX: 600, timeStamp: 1000 });
      for (let i = 1; i <= 6; i++) {
        dom.setNow(1000 + i * 50);
        dom.dispatchWindow("pointermove", { pointerType, pointerId: 1, clientX: 600 - i * 60, timeStamp: 1000 + i * 50, preventDefault() {} });
      }
      dom.setNow(1350);
      dom.dispatchWindow("pointerup", { pointerType, pointerId: 1, clientX: 240, timeStamp: 1350 });
      const released = dom.node.scrollLeft;
      assert.ok(dom.hasMomentum(), `${pointerType}: 50 ms cadence starts a fling`);
      // Modifier auto-repeats (Right Shift from touch simulator) must never cancel momentum.
      dom.dispatchWindow("keydown", { key: "Shift", code: "ShiftRight", repeat: true }, true);
      dom.dispatchWindow("keydown", { key: "Control", code: "ControlLeft", repeat: true }, true);
      assert.ok(dom.hasMomentum(), `${pointerType}: modifier repeats keep fling alive`);
      dom.runFrames(3000);
      assert.ok(dom.node.scrollLeft > released + 150, `${pointerType}: 50 ms fling moved (${released} -> ${dom.node.scrollLeft})`);

      // ArrowRight cancels an active horizontal fling.
      dom.node.scrollLeft = 0;
      dom.setNow(5000);
      dom.dispatchNode("pointerdown", { pointerType, button: 0, isPrimary: true, pointerId: 2, clientX: 600, timeStamp: 5000 });
      dom.setNow(5016);
      dom.dispatchWindow("pointermove", { pointerType, pointerId: 2, clientX: 540, timeStamp: 5016, preventDefault() {} });
      dom.setNow(5032);
      dom.dispatchWindow("pointerup", { pointerType, pointerId: 2, clientX: 540, timeStamp: 5032 });
      assert.ok(dom.hasMomentum(), `${pointerType}: 2-sample flick starts a fling`);
      dom.dispatchWindow("keydown", { key: "ArrowRight", repeat: false }, true);
      assert.equal(dom.hasMomentum(), false, `${pointerType}: ArrowRight cancels momentum`);

      // Burst delivery on a slow main thread with coalesced input timestamps.
      dom.node.scrollLeft = 0;
      dom.setNow(7000);
      dom.dispatchNode("pointerdown", { pointerType, button: 0, isPrimary: true, pointerId: 3, clientX: 700, timeStamp: 7000 });
      let x = 700;
      for (let frame = 1; frame <= 4; frame++) {
        const coalesced = [];
        for (let k = 1; k <= 6; k++) {
          x -= 15;
          coalesced.push({ clientX: x, clientY: 0, timeStamp: 7000 + ((frame - 1) * 6 + k) * 8 });
        }
        dom.setNow(7000 + frame * 48 + 2);
        dom.dispatchWindow("pointermove", {
          pointerType,
          pointerId: 3,
          clientX: x,
          timeStamp: coalesced[5].timeStamp,
          getCoalescedEvents: () => coalesced,
          preventDefault() {},
        });
      }
      dom.setNow(7200);
      dom.dispatchWindow("pointerup", { pointerType, pointerId: 3, clientX: x, timeStamp: 7000 + 24 * 8 + 2 });
      const burstReleased = dom.node.scrollLeft;
      assert.ok(dom.hasMomentum(), `${pointerType}: coalesced slow-frame drag flings`);
      dom.runFrames(3000);
      assert.ok(dom.node.scrollLeft > burstReleased + 200, `${pointerType}: coalesced fling distance`);

      // Paused drag (stationary keep-alive >= 100 ms before lift) does not fling.
      dom.node.scrollLeft = 0;
      dom.setNow(11000);
      dom.dispatchNode("pointerdown", { pointerType, button: 0, isPrimary: true, pointerId: 4, clientX: 600, timeStamp: 11000 });
      for (let i = 1; i <= 6; i++) {
        dom.setNow(11000 + i * 16);
        dom.dispatchWindow("pointermove", { pointerType, pointerId: 4, clientX: 600 - i * 30, timeStamp: 11000 + i * 16, preventDefault() {} });
      }
      dom.setNow(11200);
      dom.dispatchWindow("pointermove", { pointerType, pointerId: 4, clientX: 420, timeStamp: 11200, preventDefault() {} });
      dom.setNow(11250);
      dom.dispatchWindow("pointerup", { pointerType, pointerId: 4, clientX: 420, timeStamp: 11250 });
      assert.equal(dom.hasMomentum(), false, `${pointerType}: paused drag must not fling`);
    } finally {
      dom.restore();
    }
  }
});

test("TST-33: pressing a flinging horizontal rail with touch catches the fling and suppresses the tap click", () => {
  const dom = installDragDom();
  try {
    dom.setNow(1000);
    dom.dispatchNode("pointerdown", { pointerType: "touch", button: 0, isPrimary: true, pointerId: 1, clientX: 500, timeStamp: 1000 });
    for (let i = 1; i <= 6; i++) {
      dom.setNow(1000 + i * 16);
      dom.dispatchWindow("pointermove", { pointerType: "touch", pointerId: 1, clientX: 500 - i * 40, timeStamp: 1000 + i * 16, preventDefault() {} });
    }
    dom.setNow(1100);
    dom.dispatchWindow("pointerup", { pointerType: "touch", pointerId: 1, clientX: 260, timeStamp: 1100 });
    assert.ok(dom.hasMomentum(), "touch drag starts a fling");

    dom.setNow(1120);
    dom.dispatchNode("pointerdown", { pointerType: "touch", button: 0, isPrimary: true, pointerId: 2, clientX: 200, timeStamp: 1120 });
    assert.equal(dom.hasMomentum(), false, "touch press catches and stops the fling");
    dom.setNow(1140);
    dom.dispatchWindow("pointerup", { pointerType: "touch", pointerId: 2, clientX: 200, timeStamp: 1140 });
    const catchClick = {
      defaultPrevented: false,
      stopped: false,
      preventDefault() { this.defaultPrevented = true; },
      stopPropagation() { this.stopped = true; },
    };
    dom.dispatchNode("click", catchClick, true);
    assert.equal(catchClick.defaultPrevented, true, "click from catching a fling is suppressed");
    assert.equal(catchClick.stopped, true);

    // Subsequent plain touch tap is not suppressed.
    dom.setNow(1300);
    dom.dispatchNode("pointerdown", { pointerType: "touch", button: 0, isPrimary: true, pointerId: 3, clientX: 200, timeStamp: 1300 });
    dom.setNow(1320);
    dom.dispatchWindow("pointerup", { pointerType: "touch", pointerId: 3, clientX: 200, timeStamp: 1320 });
    const tapClick = {
      defaultPrevented: false,
      preventDefault() { this.defaultPrevented = true; },
      stopPropagation() {},
    };
    dom.dispatchNode("click", tapClick, true);
    assert.equal(tapClick.defaultPrevented, false, "plain tap after fling settles still clicks");
  } finally {
    dom.restore();
  }
});
