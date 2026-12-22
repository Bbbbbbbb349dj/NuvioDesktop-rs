// TST-34: `startPointerReorder` (upstream `NuvioReorderableList` / `NuvioReorderSession`)
// interaction with `desktopVerticalDragScroll`, touch/pen/mouse, compact-mode anchoring + tail
// spacer, variable-height rows, pinned targets, edge auto-scroll, and all four settings pages.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { startPointerReorder } from "../apps/desktop/ui/src/lib/pointerReorder.ts";
import { desktopVerticalDragScroll } from "../apps/desktop/ui/src/lib/desktopDragScroll.ts";

function makeListeners() {
  const map = new Map();
  return {
    add(type, fn, options) {
      const key = `${type}:${options === true || Boolean(options?.capture)}`;
      map.set(key, [...(map.get(key) ?? []), fn]);
    },
    remove(type, fn, options) {
      const key = `${type}:${options === true || Boolean(options?.capture)}`;
      map.set(key, (map.get(key) ?? []).filter((f) => f !== fn));
    },
    fire(type, event, capture = false) {
      for (const fn of [...(map.get(`${type}:${capture}`) ?? [])]) fn(event);
    },
  };
}

function createHarness({ heights, gap = 18, viewportHeight = 600, initialScrollTop = 0, compactHeights = null }) {
  const saved = {
    window: globalThis.window,
    document: globalThis.document,
    raf: globalThis.requestAnimationFrame,
    caf: globalThis.cancelAnimationFrame,
    gcs: globalThis.getComputedStyle,
    Element: globalThis.Element,
    now: performance.now,
  };

  let now = 1000;
  let nextRaf = 1;
  const rafs = new Map();
  const windowEvents = makeListeners();
  let currentHeights = [...heights];
  let tailSpacerHeight = 0;
  let tailSpacerEl = null;

  class FakeElement {
    constructor(tag = "div", parent = null) {
      this.tagName = tag.toUpperCase();
      this.parentElement = parent;
      this.dataset = {};
      this.attributes = new Map();
      this.style = {
        userSelect: "",
        cursor: "",
        position: "",
        zIndex: "",
        transition: "",
        transform: "",
        boxShadow: "",
        willChange: "",
        height: "",
      };
      this.events = makeListeners();
      this.captured = new Set();
      this.removed = false;
    }
    setAttribute(name, value) {
      this.attributes.set(name, String(value));
    }
    getAttribute(name) {
      return this.attributes.get(name) ?? null;
    }
    hasAttribute(name) {
      return this.attributes.has(name);
    }
    matches(selector) {
      if (selector.includes("[data-drag-scroll-ignore]") && this.hasAttribute("data-drag-scroll-ignore")) return true;
      return false;
    }
    closest(selector) {
      for (let el = this; el; el = el.parentElement) {
        if (el.matches(selector)) return el;
      }
      return null;
    }
    contains(other) {
      for (let el = other; el; el = el.parentElement) {
        if (el === this) return true;
      }
      return false;
    }
    addEventListener(type, fn, options) {
      this.events.add(type, fn, options);
    }
    removeEventListener(type, fn, options) {
      this.events.remove(type, fn, options);
    }
    setPointerCapture(id) {
      this.captured.add(id);
    }
    releasePointerCapture(id) {
      this.captured.delete(id);
    }
    hasPointerCapture(id) {
      return this.captured.has(id);
    }
    remove() {
      this.removed = true;
      if (this === tailSpacerEl) {
        tailSpacerEl = null;
        tailSpacerHeight = 0;
        clampScroll();
      }
    }
  }

  const headerHeight = 200;
  const bottomPadding = 40;
  const pane = new FakeElement("section");
  pane.clientHeight = viewportHeight;
  let scrollTop = initialScrollTop;

  function totalContentHeight() {
    let sum = headerHeight;
    for (let i = 0; i < currentHeights.length; i++) {
      if (i > 0) sum += gap;
      sum += currentHeights[i];
    }
    return sum + bottomPadding + tailSpacerHeight;
  }

  function clampScroll() {
    const max = Math.max(0, totalContentHeight() - pane.clientHeight);
    scrollTop = Math.max(0, Math.min(max, scrollTop));
  }

  Object.defineProperty(pane, "scrollHeight", {
    get() {
      return totalContentHeight();
    },
  });
  Object.defineProperty(pane, "scrollTop", {
    get() {
      return scrollTop;
    },
    set(v) {
      const max = Math.max(0, totalContentHeight() - pane.clientHeight);
      scrollTop = Math.max(0, Math.min(max, v));
    },
  });
  pane.getBoundingClientRect = () => ({ top: 0, bottom: viewportHeight, height: viewportHeight, left: 0, right: 800, width: 800 });

  const inner = new FakeElement("div", pane);
  const list = new FakeElement("div", inner);
  list.getBoundingClientRect = () => {
    let h = 0;
    for (let i = 0; i < currentHeights.length; i++) {
      if (i > 0) h += gap;
      h += currentHeights[i];
    }
    const top = headerHeight - scrollTop;
    return { top, bottom: top + h, height: h, left: 0, right: 800, width: 800 };
  };
  list.insertAdjacentElement = (position, element) => {
    if (position === "afterend") {
      tailSpacerEl = element;
      tailSpacerHeight = parseFloat(element.style.height) || 0;
      element.parentElement = inner;
    }
    return element;
  };

  function makeRow(idx) {
    const row = new FakeElement("div", list);
    row.index = idx;
    const handle = new FakeElement("button", row);
    handle.setAttribute("data-drag-scroll-ignore", "");
    row.handle = handle;
    row.getBoundingClientRect = () => {
      const idxNow = rows.indexOf(row);
      let docTop = headerHeight;
      for (let i = 0; i < idxNow; i++) {
        docTop += currentHeights[i] + gap;
      }
      const h = currentHeights[idxNow] ?? 0;
      const translateMatch = /translate3d\([^,]+,\s*([-\d.]+)px/.exec(row.style.transform || "");
      const ty = translateMatch ? parseFloat(translateMatch[1]) : 0;
      const top = docTop - scrollTop + ty;
      return { top, bottom: top + h, height: h, left: 0, right: 800, width: 800 };
    };
    return row;
  }

  let rows = currentHeights.map((_, idx) => makeRow(idx));
  list.querySelectorAll = () => rows;

  const body = new FakeElement("body");
  globalThis.Element = FakeElement;
  globalThis.document = {
    body,
    documentElement: body,
    scrollingElement: null,
    createElement(tag) {
      return new FakeElement(tag);
    },
  };
  globalThis.window = {
    innerHeight: viewportHeight,
    scrollY: 0,
    scrollBy: () => {},
    getSelection: () => ({ rangeCount: 0, isCollapsed: true }),
    getComputedStyle: (el) => ({ overflowY: el === pane ? "auto" : "visible" }),
    addEventListener: (type, fn, options) => windowEvents.add(type, fn, options),
    removeEventListener: (type, fn, options) => windowEvents.remove(type, fn, options),
  };
  globalThis.getComputedStyle = globalThis.window.getComputedStyle;
  globalThis.requestAnimationFrame = (fn) => {
    const id = nextRaf++;
    rafs.set(id, fn);
    return id;
  };
  globalThis.cancelAnimationFrame = (id) => rafs.delete(id);
  performance.now = () => now;
  clampScroll();

  const verticalDrag = desktopVerticalDragScroll(pane, undefined);

  return {
    pane,
    list,
    get rows() {
      return rows;
    },
    get tailSpacerHeight() {
      return tailSpacerHeight;
    },
    get tailSpacerRemoved() {
      return tailSpacerEl === null;
    },
    setCompact(active) {
      if (!compactHeights) return;
      currentHeights = active ? [...compactHeights] : [...heights];
      clampScroll();
    },
    reorderModel(from, to) {
      const [movedRow] = rows.splice(from, 1);
      rows.splice(to, 0, movedRow);
      const [movedH] = heights.splice(from, 1);
      heights.splice(to, 0, movedH);
      if (compactHeights) {
        const [movedC] = compactHeights.splice(from, 1);
        compactHeights.splice(to, 0, movedC);
      }
      const [movedCur] = currentHeights.splice(from, 1);
      currentHeights.splice(to, 0, movedCur);
    },
    at(ms) {
      now = ms;
    },
    flushMicrotasks() {
      return new Promise((r) => queueMicrotask(() => queueMicrotask(r)));
    },
    stepFrames(count, dt = 16) {
      for (let i = 0; i < count; i++) {
        now += dt;
        const batch = [...rafs.entries()];
        rafs.clear();
        for (const [, fn] of batch) fn(now);
      }
    },
    fireWindow(type, event) {
      windowEvents.fire(type, event);
    },
    makePointerEvent(type, extra = {}) {
      return {
        type,
        pointerId: 1,
        pointerType: "touch",
        isPrimary: true,
        button: 0,
        clientX: 700,
        clientY: 0,
        timeStamp: now,
        preventDefault() {},
        stopPropagation() {},
        ...extra,
      };
    },
    restore() {
      verticalDrag.destroy();
      globalThis.window = saved.window;
      globalThis.document = saved.document;
      globalThis.requestAnimationFrame = saved.raf;
      globalThis.cancelAnimationFrame = saved.caf;
      globalThis.getComputedStyle = saved.gcs;
      globalThis.Element = saved.Element;
      performance.now = saved.now;
    },
  };
}

test("TST-34: drag handle inside desktopVerticalDragScroll pane reorders cleanly with mouse, touch, and pen", async () => {
  for (const pointerType of ["mouse", "touch", "pen"]) {
    const h = createHarness({ heights: [140, 140, 140, 140, 140, 140], gap: 18, viewportHeight: 600 });
    try {
      const commits = [];
      const row0 = h.rows[0];
      const startY = row0.getBoundingClientRect().top + 100;
      const downEv = h.makePointerEvent("pointerdown", {
        pointerType,
        target: row0.handle,
        currentTarget: row0.handle,
        clientY: startY,
      });

      // Svelte 5 delegates onpointerdown to document, so .settings-pane sees pointerdown FIRST.
      h.pane.events.fire("pointerdown", downEv);
      startPointerReorder({
        event: downEv,
        listEl: h.list,
        itemSelector: ".addon-card",
        startIndex: 0,
        onCommit: (from, to) => {
          commits.push([from, to]);
          h.reorderModel(from, to);
        },
        onEnd: () => {},
      });
      await h.flushMicrotasks();
      h.stepFrames(1);

      // Drag down across 2 rows (2 * 158 = 316 px).
      for (let i = 1; i <= 10; i++) {
        h.at(1000 + i * 16);
        h.fireWindow("pointermove", h.makePointerEvent("pointermove", { pointerType, clientY: startY + i * 32 }));
      }
      assert.equal(h.pane.scrollTop, 0, `${pointerType}: parent vertical drag scroll must not steal drag-handle drag`);
      assert.equal(row0.style.transform, "translate3d(0, 320px, 0)", `${pointerType}: lifted row tracks pointer without scale clipping`);
      assert.equal(h.rows[1].style.transform, "translate3d(0, -158px, 0)", `${pointerType}: sibling 1 shifted up by stride`);
      assert.equal(h.rows[2].style.transform, "translate3d(0, -158px, 0)", `${pointerType}: sibling 2 shifted up by stride`);

      h.at(1200);
      h.fireWindow("pointerup", h.makePointerEvent("pointerup", { pointerType, clientY: startY + 320 }));
      assert.deepEqual(commits, [[0, 2]], `${pointerType}: committed once to slot 2`);
      assert.equal(row0.style.transform, "", `${pointerType}: transform cleaned up`);
    } finally {
      h.restore();
    }
  }
});

test("TST-34: grabbing a drag handle while the settings pane is flinging stops the fling and still reorders", async () => {
  const h = createHarness({ heights: Array(15).fill(140), gap: 18, viewportHeight: 600 });
  try {
    // Start a vertical touch fling on the pane body (outside drag handle).
    const bodyTarget = h.rows[0];
    h.at(1000);
    h.pane.events.fire("pointerdown", h.makePointerEvent("pointerdown", { pointerId: 1, target: bodyTarget, clientY: 500 }));
    for (let i = 1; i <= 8; i++) {
      h.at(1000 + i * 16);
      h.fireWindow("pointermove", h.makePointerEvent("pointermove", { pointerId: 1, target: bodyTarget, clientY: 500 - i * 30 }));
    }
    h.at(1135);
    h.fireWindow("pointerup", h.makePointerEvent("pointerup", { pointerId: 1, target: bodyTarget, clientY: 260 }));
    h.stepFrames(2);
    const scrollBeforeGrab = h.pane.scrollTop;
    assert.ok(scrollBeforeGrab > 200, "pane is scrolling from fling");

    // Now grab row 2's handle mid-fling.
    const commits = [];
    const targetRow = h.rows[2];
    const grabY = targetRow.getBoundingClientRect().top + 100;
    const downEv = h.makePointerEvent("pointerdown", { pointerId: 2, target: targetRow.handle, currentTarget: targetRow.handle, clientY: grabY });
    h.pane.events.fire("pointerdown", downEv);
    startPointerReorder({
      event: downEv,
      listEl: h.list,
      itemSelector: ".addon-card",
      startIndex: 2,
      onCommit: (from, to) => commits.push([from, to]),
      onEnd: () => {},
    });
    await h.flushMicrotasks();
    h.stepFrames(2);
    assert.equal(h.pane.scrollTop, scrollBeforeGrab, "grabbing handle cancels active fling without further drift");

    h.at(1300);
    h.fireWindow("pointermove", h.makePointerEvent("pointermove", { pointerId: 2, clientY: grabY + 170 }));
    h.at(1320);
    h.fireWindow("pointerup", h.makePointerEvent("pointerup", { pointerId: 2, clientY: grabY + 170 }));
    assert.deepEqual(commits, [[2, 3]], "reorder commits cleanly after stopping fling");
  } finally {
    h.restore();
  }
});

test("TST-34: compact-mode collapse anchors the grabbed card under the finger with tail spacer and anchors on drop (NuvioReorderSession)", async () => {
  const expanded = Array(15).fill(240);
  const compact = Array(15).fill(120);
  // Scroll to bottom: totalHeight = 200 + 15*240 + 14*18 + 40 = 4092, maxScroll = 3492.
  // docTop(14) = 200 + 14 * 258 = 3812 -> viewport top = 3812 - 3492 = 320.
  const h = createHarness({ heights: expanded, compactHeights: compact, gap: 18, viewportHeight: 600, initialScrollTop: 3492 });
  try {
    const draggedRow = h.rows[14];
    const preTop = draggedRow.getBoundingClientRect().top;
    assert.equal(preTop, 320, "item #14 starts at y=320 before drag");

    const commits = [];
    const downEv = h.makePointerEvent("pointerdown", { target: draggedRow.handle, currentTarget: draggedRow.handle, clientY: preTop + 80 });
    startPointerReorder({
      event: downEv,
      listEl: h.list,
      itemSelector: ".addon-card",
      startIndex: 14,
      onStart: () => h.setCompact(true),
      onCommit: (from, to) => {
        commits.push([from, to]);
        h.reorderModel(from, to);
      },
      onEnd: () => h.setCompact(false),
    });
    await h.flushMicrotasks();
    h.stepFrames(1);

    assert.ok(h.tailSpacerHeight >= 280, `tail spacer holds room below item #14 (${h.tailSpacerHeight})`);
    assert.ok(
      Math.abs(draggedRow.getBoundingClientRect().top - preTop) <= 1,
      `grabbed card stayed anchored at y=${preTop} after compact collapse (actual=${draggedRow.getBoundingClientRect().top})`,
    );

    // Drag up by 2 compact slots (2 * 138 = 276 px) -> moves from index 14 to index 12.
    const moveY = preTop + 80 - 276;
    h.fireWindow("pointermove", h.makePointerEvent("pointermove", { clientY: moveY }));
    const dropVisualTop = draggedRow.getBoundingClientRect().top;
    h.fireWindow("pointerup", h.makePointerEvent("pointerup", { clientY: moveY }));
    await h.flushMicrotasks();

    assert.deepEqual(commits, [[14, 12]], "item #14 committed to slot #12");
    assert.equal(h.tailSpacerRemoved, true, "tail spacer removed after drop");
    const postDropTop = h.rows[12].getBoundingClientRect().top;
    assert.ok(
      Math.abs(postDropTop - dropVisualTop) <= 1,
      `dropped card stayed anchored at drop y=${dropVisualTop} after expanding back (actual=${postDropTop})`,
    );
  } finally {
    h.restore();
  }
});

test("TST-34: variable-height last row shifts siblings by dragged height plus gap", async () => {
  const h = createHarness({ heights: [100, 100, 160], gap: 18, viewportHeight: 800 });
  try {
    const lastRow = h.rows[2];
    const startY = lastRow.getBoundingClientRect().top + 80;
    startPointerReorder({
      event: h.makePointerEvent("pointerdown", { target: lastRow.handle, currentTarget: lastRow.handle, clientY: startY }),
      listEl: h.list,
      itemSelector: ".row",
      startIndex: 2,
      onCommit: () => {},
      onEnd: () => {},
    });
    await h.flushMicrotasks();
    h.stepFrames(1);
    h.fireWindow("pointermove", h.makePointerEvent("pointermove", { clientY: startY - 250 }));
    // Displaced siblings must shift by draggedHeight(160) + gap(18) = 178 px, not 160 px.
    assert.equal(h.rows[0].style.transform, "translate3d(0, 178px, 0)");
    assert.equal(h.rows[1].style.transform, "translate3d(0, 178px, 0)");
    h.fireWindow("pointercancel", h.makePointerEvent("pointercancel", { clientY: startY - 250 }));
  } finally {
    h.restore();
  }
});

test("TST-34: canTarget prevents dragging onto pinned rows and pointercancel aborts without commit", async () => {
  const h = createHarness({ heights: [120, 120, 120, 120], gap: 12, viewportHeight: 800 });
  try {
    const commits = [];
    const row3 = h.rows[3];
    const startY = row3.getBoundingClientRect().top + 60;
    startPointerReorder({
      event: h.makePointerEvent("pointerdown", { target: row3.handle, currentTarget: row3.handle, clientY: startY }),
      listEl: h.list,
      itemSelector: ".home-row",
      startIndex: 3,
      canTarget: (index) => index !== 0,
      onCommit: (from, to) => commits.push([from, to]),
      onEnd: () => {},
    });
    await h.flushMicrotasks();
    h.stepFrames(1);

    // Drag all the way above index 0 (pinned).
    h.fireWindow("pointermove", h.makePointerEvent("pointermove", { clientY: startY - 450 }));
    assert.equal(h.rows[0].style.transform, "", "pinned row 0 never shifts");
    assert.equal(h.rows[1].style.transform, "translate3d(0, 132px, 0)", "movable row 1 shifts down");
    h.fireWindow("pointerup", h.makePointerEvent("pointerup", { clientY: startY - 450 }));
    assert.deepEqual(commits, [[3, 1]], "drops cleanly below pinned row 0");

    // pointercancel must not commit.
    const row2 = h.rows[2];
    const startY2 = row2.getBoundingClientRect().top + 60;
    startPointerReorder({
      event: h.makePointerEvent("pointerdown", { pointerId: 2, target: row2.handle, currentTarget: row2.handle, clientY: startY2 }),
      listEl: h.list,
      itemSelector: ".home-row",
      startIndex: 2,
      onCommit: (from, to) => commits.push([from, to]),
      onEnd: () => {},
    });
    await h.flushMicrotasks();
    h.stepFrames(1);
    h.fireWindow("pointermove", h.makePointerEvent("pointermove", { pointerId: 2, clientY: startY2 - 180 }));
    h.fireWindow("pointercancel", h.makePointerEvent("pointercancel", { pointerId: 2, clientY: startY2 - 180 }));
    assert.deepEqual(commits, [[3, 1]], "pointercancel never commits");
  } finally {
    h.restore();
  }
});

test("TST-34: edge auto-scroll waits for pointer motion, then scrolls and advances target slot", async () => {
  const h = createHarness({ heights: Array(15).fill(140), gap: 18, viewportHeight: 600 });
  try {
    const commits = [];
    const row2 = h.rows[2]; // docTop = 200 + 316 = 516 -> near bottom edge (viewport = 600)!
    const startY = 580; // inside bottom 64 px edge zone on press!
    startPointerReorder({
      event: h.makePointerEvent("pointerdown", { target: row2.handle, currentTarget: row2.handle, clientY: startY }),
      listEl: h.list,
      itemSelector: ".addon-card",
      startIndex: 2,
      onCommit: (from, to) => commits.push([from, to]),
      onEnd: () => {},
    });
    await h.flushMicrotasks();
    h.stepFrames(5);
    assert.equal(h.pane.scrollTop, 0, "pressing near bottom edge without moving does not auto-scroll");

    // Move slightly downward inside bottom edge zone -> auto-scroll engages.
    h.fireWindow("pointermove", h.makePointerEvent("pointermove", { clientY: 590 }));
    h.stepFrames(30);
    assert.ok(h.pane.scrollTop > 250, `auto-scroll scrolled pane down (scrollTop=${h.pane.scrollTop})`);
    h.fireWindow("pointerup", h.makePointerEvent("pointerup", { clientY: 590 }));
    assert.equal(commits.length, 1, "committed once");
    assert.ok(commits[0][1] > 2, `dropped into a lower slot after auto-scroll (${JSON.stringify(commits[0])})`);
  } finally {
    h.restore();
  }
});

test("TST-34: all settings reorder handles declare data-drag-scroll-ignore and touch-action: none", () => {
  const ui = join(process.cwd(), "apps", "desktop", "ui", "src");
  const addons = readFileSync(join(ui, "views", "settings", "AddonsPage.svelte"), "utf8");
  const home = readFileSync(join(ui, "views", "settings", "HomeLayoutPage.svelte"), "utf8");
  const meta = readFileSync(join(ui, "views", "settings", "MetaScreenSettingsPage.svelte"), "utf8");
  const collections = readFileSync(join(ui, "views", "settings", "CollectionsPage.svelte"), "utf8");
  const settingsView = readFileSync(join(ui, "views", "SettingsView.svelte"), "utf8");

  // Every drag handle button must carry data-drag-scroll-ignore.
  assert.equal((addons.match(/startAddonDrag/g) ?? []).length, 3, "AddonsPage has fn + 2 handles");
  assert.equal((addons.match(/data-drag-scroll-ignore/g) ?? []).length, 2, "AddonsPage marks both drag handles with data-drag-scroll-ignore");
  assert.match(addons, /\.drag-handle\s*\{[^}]*touch-action:\s*none;/s, "AddonsPage .drag-handle sets touch-action: none");

  assert.ok(home.includes("data-drag-scroll-ignore"), "HomeLayoutPage marks drag handle with data-drag-scroll-ignore");
  assert.ok(meta.includes("data-drag-scroll-ignore"), "MetaScreenSettingsPage marks drag handle with data-drag-scroll-ignore");
  assert.match(settingsView, /\.drag\s*\{[^}]*touch-action:\s*none;/s, "SettingsView shared .drag sets touch-action: none");

  assert.equal((collections.match(/data-drag-scroll-ignore/g) ?? []).length, 2, "CollectionsPage marks both drag handles with data-drag-scroll-ignore");
  assert.match(collections, /\.drag-handle\s*\{[^}]*touch-action:\s*none;/s, "CollectionsPage .drag-handle sets touch-action: none");
});
