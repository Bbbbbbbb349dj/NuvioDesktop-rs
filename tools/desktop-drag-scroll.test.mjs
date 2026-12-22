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
    clientWidth: 400,
    style: { userSelect: "", cursor: "" },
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
  globalThis.window = {
    devicePixelRatio: 1,
    getSelection: () => selection,
    addEventListener(type, listener) {
      if (!windowListeners.has(type)) windowListeners.set(type, []);
      windowListeners.get(type).push(listener);
    },
    removeEventListener(type, listener) {
      const list = windowListeners.get(type) ?? [];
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
      for (const listener of [...(nodeListeners.get(`${type}:${capture}`) ?? [])]) {
        listener(event);
      }
    },
    dispatchWindow(type, event) {
      for (const listener of [...(windowListeners.get(type) ?? [])]) listener(event);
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
