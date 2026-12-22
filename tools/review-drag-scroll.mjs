// TST-10/11 (2026-12-19): synthetic pointer drags through CDP (real hit testing, pointer events,
// `touch-action` and native wheel scrolling) on a page that scrolls the window. Shared by
// `review-home-chromium.mjs` and `review-details-chromium.mjs`.
//
// Each drag moves the pointer up `distance` px in `steps` steps 16 ms apart and releases at once
// (a fling), then samples `window.scrollY` every frame for 2.5 s.

import { appendFileSync } from "node:fs";

// `DRAG_DEBUG=<file>` appends a progress log there (kept when the harness is killed).
const log = process.env.DRAG_DEBUG
  ? (...args) => appendFileSync(process.env.DRAG_DEBUG, `[drag] ${args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(" ")}\n`)
  : () => {};

async function evaluate(send, expression) {
  return (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.result?.value;
}

const SAMPLE_FRAMES = `new Promise((done) => { const out = []; const t0 = performance.now();
  const tick = () => { out.push([Math.round(performance.now() - t0), window.scrollY]); if (performance.now() - t0 < 2500) requestAnimationFrame(tick); else done(out); };
  requestAnimationFrame(tick); })`;

/** Decay summary of a fling: per-frame steps shrink and the scroll settles. */
function summarize(before, atRelease, frames) {
  const values = frames.map(([, y]) => y);
  const last = values.at(-1);
  const steps = values.slice(1).map((y, i) => Math.abs(y - values[i]));
  let lastMove = -1;
  steps.forEach((step, i) => { if (step !== 0) lastMove = i; });
  const firstSteps = steps.slice(0, 5);
  const lateSteps = steps.slice(Math.max(0, lastMove - 5), lastMove + 1);
  const average = (list) => (list.length ? list.reduce((a, b) => a + b, 0) / list.length : 0);
  return {
    before,
    atRelease,
    settled: last,
    dragged: atRelease - before,
    momentum: last - atRelease,
    settledAfterMs: lastMove >= 0 ? frames[lastMove + 1]?.[0] ?? null : 0,
    firstStepAvg: Math.round(average(firstSteps) * 10) / 10,
    lateStepAvg: Math.round(average(lateSteps) * 10) / 10,
    stableAtEnd: values.slice(-10).every((y) => y === last),
  };
}

// Input times like a 60 Hz mouse, released while it still moves (see `touchDrag`): upstream's
// estimator reads `uptimeMillis` and drops the fling when the release comes 40 ms or more after
// the last move (`ShelfComponents.kt:302`), and so does the port since TST-14.
export async function mouseDrag(send, sleep, from, distance, steps) {
  const start = Date.now() / 1000;
  const at = (i) => start + i * 0.016;
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: from.x, y: from.y, timestamp: at(0) });
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: from.x, y: from.y, button: "left", buttons: 1, clickCount: 1, timestamp: at(0) });
  for (let i = 1; i <= steps; i++) {
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: from.x, y: from.y - (distance * i) / steps, button: "left", buttons: 1, timestamp: at(i) });
    await sleep(16);
  }
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: from.x, y: from.y - distance, button: "left", buttons: 0, clickCount: 1, timestamp: at(steps + 1) });
}

// A touchscreen stamps its samples at the digitizer's rate. The trackers read `event.timeStamp`
// like Compose reads `uptimeMillis` (TST-14), so the drag carries a 60 Hz `timestamp`: without
// one, CDP stamps each event when it arrives (about 31 ms apart here, sometimes over the
// 40 ms Lsq2 gap), which no real touchscreen does.
export async function touchDrag(send, sleep, from, distance, steps, dx = 0) {
  const point = (x, y) => [{ x, y, id: 1, radiusX: 4, radiusY: 4, force: 1 }];
  const start = Date.now() / 1000;
  const at = (i) => start + i * 0.016;
  await send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: point(from.x, from.y), timestamp: at(0) });
  log("touchStart");
  for (let i = 1; i <= steps; i++) {
    await send("Input.dispatchTouchEvent", {
      type: "touchMove",
      touchPoints: point(from.x + (dx * i) / steps, from.y - (distance * i) / steps),
      timestamp: at(i),
    });
    log("touchMove", i);
    await sleep(16);
  }
  await send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [], timestamp: at(steps + 1) });
  log("touchEnd");
}

/**
 * `pointSelector`: where drags start (a card inside the list). `rowSelector`: a horizontal
 * `desktopDragScroll` row. `clickSelector`: an element whose click calls back (`window.__opened`).
 */
export async function measureDragScroll(send, sleep, { pointSelector, rowSelector, clickSelector, stretchSelector, wheel = true }) {
  const out = {};
  // A fresh Edge profile can open extension welcome tabs over the page; a hidden page draws no
  // frames and CDP input then waits for ever.
  const point = async () => {
    await send("Page.bringToFront");
    await evaluate(send, "window.scrollTo(0, 0)");
    log("point: scrolled to top");
    await sleep(300);
    return evaluate(send, `(() => { const el = document.querySelector(${JSON.stringify(pointSelector)}); if (!el) return null;
      const r = el.getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(Math.min(innerHeight - 40, r.top + r.height / 2)) }; })()`);
  };
  const scrollY = () => evaluate(send, "window.scrollY");

  for (const [label, drag] of [
    ["mouse", (from) => mouseDrag(send, sleep, from, 300, 10)],
    ["touch", (from) => touchDrag(send, sleep, from, 300, 10)],
  ]) {
    const from = await point();
    log(label, "from", from);
    if (!from) return { error: `no ${pointSelector}` };
    const before = await scrollY();
    await evaluate(send, `(() => { window.__ptr = []; if (!window.__ptrInstalled) { window.__ptrInstalled = true; for (const type of ["pointerdown", "pointermove", "pointerup", "pointercancel"])
      window.addEventListener(type, (e) => window.__ptr.push([type[7] ?? type[0], e.pointerType[0], Math.round(e.timeStamp), Math.round(e.clientY)]), true); } return true; })()`);
    await drag(from);
    log(label, "events", JSON.stringify(await evaluate(send, "window.__ptr")));
    log(label, "dragged");
    const atRelease = await scrollY();
    const frames = await evaluate(send, SAMPLE_FRAMES);
    out[label] = summarize(before, atRelease, frames);
  }

  log("flings", JSON.stringify(out));
  // A slow drag (released after a pause) moves the list without a fling.
  {
    const from = await point();
    const before = await scrollY();
    await send("Input.dispatchMouseEvent", { type: "mousePressed", x: from.x, y: from.y, button: "left", buttons: 1, clickCount: 1 });
    for (let i = 1; i <= 10; i++) {
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: from.x, y: from.y - 15 * i, button: "left", buttons: 1 });
      await sleep(16);
    }
    await sleep(120);
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: from.x, y: from.y - 150, button: "left", buttons: 0, clickCount: 1 });
    const atRelease = await scrollY();
    await sleep(800);
    out.slowMouse = { dragged: atRelease - before, afterRelease: (await scrollY()) - atRelease };
  }

  log("slow", JSON.stringify(out.slowMouse));
  // Clicks: a press that moves less than the 8 dp slop still clicks; one after a drag does not.
  {
    const target = await point();
    await evaluate(send, `document.querySelector(${JSON.stringify(clickSelector)})?.scrollIntoView({ block: "center" })`);
    await sleep(800);
    const card = await evaluate(send, `(() => { const el = document.querySelector(${JSON.stringify(clickSelector)}); if (!el) return null;
      const r = el.getBoundingClientRect(); const x = Math.round(r.left + r.width / 2), y = Math.round(r.top + r.height / 2);
      return el.contains(document.elementFromPoint(x, y)) ? { x, y } : null; })()`);
    out.clickTargetHit = card !== null;
    if (card && target) {
      await evaluate(send, `(() => { window.__opened = 0; window.__clickLog = [];
        if (!window.__clickInstalled) { window.__clickInstalled = true;
          window.addEventListener("click", (e) => window.__clickLog.push(["cap", e.target.tagName + "." + e.target.className]), true);
          document.addEventListener("click", (e) => window.__clickLog.push(["bub", e.target.tagName + "." + e.target.className, e.defaultPrevented]), false);
          for (const t of ["pointerdown", "pointerup"]) window.addEventListener(t, (e) => window.__clickLog.push([t, Math.round(e.timeStamp)]), true); }
        const card = document.querySelector(${JSON.stringify(clickSelector)});
        const nodes = { root: card.closest("[data-drag-scroll-y]"), row: card.closest(".shelf-scroll"), card };
        for (const [name, el] of Object.entries(nodes)) if (el && !el.__clickProbe) { el.__clickProbe = true; el.addEventListener("click", (e) => window.__clickLog.push(["at-" + name, e.defaultPrevented]), true); }
        return true; })()`);
      // A press held past 500 ms is a long press (`posterLongPress`), whose click is swallowed:
      // when headless Edge stalls between the CDP press and release, try again.
      for (let attempt = 0; attempt < 4; attempt++) {
        await evaluate(send, "window.__opened = 0; window.__clickLog = []");
        await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: card.x, y: card.y });
        await send("Input.dispatchMouseEvent", { type: "mousePressed", x: card.x, y: card.y, button: "left", buttons: 1, clickCount: 1 });
        await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: card.x, y: card.y - 5, button: "left", buttons: 1 });
        await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: card.x, y: card.y - 5, button: "left", buttons: 0, clickCount: 1 });
        await sleep(300);
        const log = await evaluate(send, "window.__clickLog");
        const down = log.find(([type]) => type === "pointerdown")?.[1];
        const up = log.find(([type]) => type === "pointerup")?.[1];
        out.shortDragClicks = await evaluate(send, "window.__opened ?? 0");
        out.shortPressMs = down !== undefined && up !== undefined ? up - down : null;
        if (out.shortPressMs !== null && out.shortPressMs < 400) break;
        await sleep(700);
      }
      await evaluate(send, "window.__opened = 0");
      await mouseDrag(send, sleep, card, 120, 6);
      await sleep(1500);
      out.longDragClicks = await evaluate(send, "window.__opened ?? 0");
    }
  }

  log("clicks", out.shortDragClicks, out.longDragClicks);
  // The horizontal row still drags sideways and does not move the page.
  if (rowSelector) {
    const row = await evaluate(send, `(() => { window.scrollTo(0, 0); const el = document.querySelector(${JSON.stringify(rowSelector)}); if (!el) return null;
      el.scrollIntoView({ block: "center" }); el.scrollLeft = 0; const r = el.getBoundingClientRect(); return { x: Math.round(r.left + r.width * 0.7), y: Math.round(r.top + r.height / 2) }; })()`);
    log("row", row, await evaluate(send, `(() => { const el = document.querySelector(${JSON.stringify(rowSelector)}); const hit = document.elementFromPoint(${row?.x}, ${row?.y});
      return { scrollWidth: el.scrollWidth, clientWidth: el.clientWidth, hitInRow: el.contains(hit), hit: hit && (hit.tagName + "." + hit.className), scrollY: window.scrollY }; })()`));
    if (row) {
      await sleep(300);
      const pageBefore = await scrollY();
      await sleep(100);
      log("page moving before row press", (await scrollY()) - pageBefore);
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: row.x, y: row.y });
      await send("Input.dispatchMouseEvent", { type: "mousePressed", x: row.x, y: row.y, button: "left", buttons: 1, clickCount: 1 });
      for (let i = 1; i <= 10; i++) {
        await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: row.x - 30 * i, y: row.y + i, button: "left", buttons: 1 });
        await sleep(16);
      }
      await sleep(100);
      await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: row.x - 300, y: row.y + 10, button: "left", buttons: 0, clickCount: 1 });
      await sleep(600);
      out.row = {
        scrollLeft: await evaluate(send, `document.querySelector(${JSON.stringify(rowSelector)}).scrollLeft`),
        pageMoved: (await scrollY()) - pageBefore,
      };
      log("row drag", JSON.stringify(out.row));
      // A vertical drag that starts on the row scrolls the page, not the row.
      await evaluate(send, `document.querySelector(${JSON.stringify(rowSelector)}).scrollLeft = 0`);
      const before = await scrollY();
      await send("Input.dispatchMouseEvent", { type: "mousePressed", x: row.x, y: row.y, button: "left", buttons: 1, clickCount: 1 });
      for (let i = 1; i <= 10; i++) {
        await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: row.x + i, y: row.y - 15 * i, button: "left", buttons: 1 });
        await sleep(16);
      }
      await sleep(100);
      await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: row.x + 10, y: row.y - 150, button: "left", buttons: 0, clickCount: 1 });
      await sleep(600);
      out.verticalOverRow = {
        pageMoved: (await scrollY()) - before,
        rowScrollLeft: await evaluate(send, `document.querySelector(${JSON.stringify(rowSelector)}).scrollLeft`),
      };
      log("vertical over row", JSON.stringify(out.verticalOverRow));
      // TST-33: a horizontal touch drag on a row scrolls and flings it without moving the page.
      const touchRow = await evaluate(send, `(() => { const el = document.querySelector(${JSON.stringify(rowSelector)}); if (!el) return null;
        el.scrollIntoView({ block: "center" }); el.scrollLeft = 0; const r = el.getBoundingClientRect();
        return { x: Math.round(r.left + r.width * 0.7), y: Math.round(r.top + r.height / 2) }; })()`);
      await sleep(100);
      const touchPageBefore = await scrollY();
      const rowBefore = await evaluate(send, `document.querySelector(${JSON.stringify(rowSelector)}).scrollLeft`);
      await touchDrag(send, sleep, touchRow, 0, 10, -300);
      const rowAtRelease = await evaluate(send, `document.querySelector(${JSON.stringify(rowSelector)}).scrollLeft`);
      const rowFrames = await evaluate(
        send,
        `new Promise((done) => { const el = document.querySelector(${JSON.stringify(rowSelector)}); const out = []; const t0 = performance.now();
          const tick = () => { out.push([Math.round(performance.now() - t0), el ? el.scrollLeft : 0]); if (performance.now() - t0 < 2500) requestAnimationFrame(tick); else done(out); };
          requestAnimationFrame(tick); })`,
      );
      out.rowTouch = {
        ...summarize(rowBefore, rowAtRelease, rowFrames),
        pageMoved: (await scrollY()) - touchPageBefore,
      };
      log("row touch fling", JSON.stringify(out.rowTouch));
      // TST-33: a vertical touch drag over a row scrolls and flings the page, not the row.
      await evaluate(send, `document.querySelector(${JSON.stringify(rowSelector)}).scrollLeft = 0`);
      await sleep(100);
      const vTouchBefore = await scrollY();
      await touchDrag(send, sleep, touchRow, 240, 10, 8);
      const vTouchAtRelease = await scrollY();
      const vTouchFrames = await evaluate(send, SAMPLE_FRAMES);
      out.verticalTouchOverRow = {
        ...summarize(vTouchBefore, vTouchAtRelease, vTouchFrames),
        rowScrollLeft: await evaluate(send, `document.querySelector(${JSON.stringify(rowSelector)}).scrollLeft`),
      };
      log("vertical touch over row", JSON.stringify(out.verticalTouchOverRow));
    }
  }

  // The wheel still scrolls natively (one notch).
  log("wheel");
  if (wheel) {
    const from = await point();
    log("wheel from", from);
    const before = await scrollY();
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: from.x, y: from.y });
    await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: from.x, y: from.y, deltaX: 0, deltaY: 100 });
    log("wheel sent");
    await sleep(600);
    out.wheel = (await scrollY()) - before;
    log("wheel moved", out.wheel);
  }
  // At the top, pulling down stretches the hero through the nested scroll connection
  // (`HeroStretchOverscroll.onPostScroll`, UserInput) and it springs back; the page stays at 0.
  if (stretchSelector) {
    log("pull at top");
    await evaluate(send, "window.scrollTo(0, 0)");
    await sleep(400);
    const height = () => evaluate(send, `Math.round(document.querySelector(${JSON.stringify(stretchSelector)})?.getBoundingClientRect().height ?? -1)`);
    const base = await height();
    const at = await evaluate(send, `(() => { const r = document.querySelector(${JSON.stringify(stretchSelector)}).getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height * 0.3) }; })()`);
    log("pull from", JSON.stringify(at), base, await evaluate(send, `(() => { const el = document.elementFromPoint(${at?.x}, ${at?.y}); return el ? el.tagName + "." + el.className : null; })()`));
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x, y: at.y });
    await send("Input.dispatchMouseEvent", { type: "mousePressed", x: at.x, y: at.y, button: "left", buttons: 1, clickCount: 1 });
    log("pressed");
    for (let i = 1; i <= 10; i++) {
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x, y: at.y + 20 * i, button: "left", buttons: 1 });
      log("pull move", i);
      await sleep(16);
    }
    const during = await height();
    const scrollDuring = await scrollY();
    log("pull during", during, scrollDuring);
    await sleep(60);
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: at.x, y: at.y + 200, button: "left", buttons: 0, clickCount: 1 });
    log("pull released");
    // The release spring settles in well under a second; headless Edge can stall for seconds.
    let after = await height();
    const releasedAt = Date.now();
    while (after !== base && Date.now() - releasedAt < 5000) {
      await sleep(250);
      after = await height();
    }
    out.pullAtTop = { base, during, after, settledWithinMs: Date.now() - releasedAt, scrollDuring, scrollAfter: await scrollY() };
  }

  await evaluate(send, "window.scrollTo(0, 0)");
  return out;
}

/** `mouseDrag`/`touchDrag` sideways, with `pointerType` mouse, pen or touch. */
async function swipe(send, sleep, pointerType, from, dx, dy = 0, steps = 10) {
  if (pointerType === "touch") return touchDrag(send, sleep, from, -dy, steps, dx);
  const start = Date.now() / 1000;
  const at = (i) => start + i * 0.016;
  const event = (type, i, rest) => send("Input.dispatchMouseEvent", {
    type, x: from.x + (dx * Math.min(i, steps)) / steps, y: from.y + (dy * Math.min(i, steps)) / steps, pointerType, timestamp: at(i), ...rest });
  if (pointerType === "mouse") await event("mouseMoved", 0);
  await event("mousePressed", 0, { button: "left", buttons: 1, clickCount: 1 });
  for (let i = 1; i <= steps; i++) {
    await event("mouseMoved", i, { button: "left", buttons: 1 });
    await sleep(16);
  }
  await event("mouseReleased", steps + 1, { button: "left", buttons: 0, clickCount: 1 });
}

/** TCH-01: the Home hero turns with every pointer, and only sideways. */
export async function measureHeroSwipe(send, sleep) {
  await send("Page.bringToFront");
  const state = () => evaluate(send, `(() => { const dots = [...document.querySelectorAll(".hero-dot")];
    return { page: dots.findIndex((dot) => dot.classList.contains("active")), pages: dots.length, opened: window.__opened ?? 0, cancels: window.__cancels ?? 0, scrollY: Math.round(window.scrollY) }; })()`);
  await evaluate(send, `window.__opened = 0; window.__cancels = 0; window.addEventListener("pointercancel", () => window.__cancels++, true)`);
  const from = await evaluate(send, `(() => { const r = document.querySelector(".hero-copy.active").getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }; })()`);
  const out = {};
  for (const pointerType of ["mouse", "touch", "pen"]) {
    const run = { };
    for (const [label, dx, dy] of [["next", -320, 6], ["previous", 320, 6], ["vertical", 10, -200]]) {
      const before = await state();
      await swipe(send, sleep, pointerType, from, dx, dy);
      await sleep(label === "vertical" ? 1500 : 700);
      const after = await state();
      run[label] = { turned: (after.page - before.page + after.pages) % after.pages, opened: after.opened - before.opened, cancels: after.cancels - before.cancels, scrolled: after.scrollY - before.scrollY };
      await evaluate(send, "window.scrollTo(0, 0)");
      await sleep(300);
    }
    // A press without a drag opens the title (a touch one is a real tap after the drags above).
    const before = await state();
    await swipe(send, sleep, pointerType, from, 0, 0, 1);
    await sleep(400);
    run.tapOpened = (await state()).opened - before.opened;
    run.pages = before.pages;
    out[pointerType] = run;
  }
  return out;
}

/** Regression checks for `measureHeroSwipe`. */
export function heroSwipeChecks(r) {
  return ["mouse", "touch", "pen"].flatMap((pointerType) => {
    const run = r?.[pointerType];
    const label = `TCH-01 ${pointerType}`;
    return [
      [`${label}: a swipe to the left shows the next title ${JSON.stringify(run?.next)}`, run?.next.turned === 1 && run.next.opened === 0 && run.next.scrolled === 0 && run.next.cancels === 0],
      [`${label}: a swipe to the right shows the previous title ${JSON.stringify(run?.previous)}`, run?.previous.turned === run?.pages - 1 && run.previous.opened === 0 && run.previous.scrolled === 0 && run.previous.cancels === 0],
      [`${label}: a vertical drag over the hero scrolls the page ${JSON.stringify(run?.vertical)}`, run?.vertical.turned === 0 && run.vertical.opened === 0 && run.vertical.scrolled > 100],
      [`${label}: a press opens the title`, run?.tapOpened === 1],
    ];
  });
}

/** Regression checks for `measureDragScroll`. */
export function dragScrollChecks(label, r) {
  const fling = (k) => r?.[k] && r[k].dragged > 200 && r[k].momentum > 100 && r[k].lateStepAvg < r[k].firstStepAvg && r[k].stableAtEnd;
  return [
    [`${label} TST-10 mouse drag scrolls and flings with a decaying momentum ${JSON.stringify(r?.mouse)}`, fling("mouse")],
    [`${label} TST-11 touch drag scrolls and flings with a decaying momentum ${JSON.stringify(r?.touch)}`, fling("touch")],
    [`${label} TST-10 a slow drag stops where it is released ${JSON.stringify(r?.slowMouse)}`, r?.slowMouse?.dragged > 100 && r.slowMouse.afterRelease === 0],
    [`${label} TST-10 a press that moves less than the slop still clicks`, r?.shortDragClicks === 1],
    [`${label} TST-10 the click after a drag is swallowed`, r?.longDragClicks === 0],
    [`${label} TST-10 rows still drag sideways without moving the page ${JSON.stringify(r?.row)}`, !r?.row || (r.row.scrollLeft > 150 && r.row.pageMoved === 0)],
    [`${label} TST-10 a vertical drag over a row scrolls the page ${JSON.stringify(r?.verticalOverRow)}`, !r?.verticalOverRow || (r.verticalOverRow.pageMoved > 100 && r.verticalOverRow.rowScrollLeft === 0)],
    [`${label} TST-33 horizontal touch drag on a row scrolls and flings without moving the page ${JSON.stringify(r?.rowTouch)}`, !r?.rowTouch || (fling("rowTouch") && r.rowTouch.pageMoved === 0)],
    [`${label} TST-33 vertical touch drag over a row scrolls and flings the page without moving the row ${JSON.stringify(r?.verticalTouchOverRow)}`, !r?.verticalTouchOverRow || (r.verticalTouchOverRow.dragged > 150 && r.verticalTouchOverRow.momentum > 100 && r.verticalTouchOverRow.rowScrollLeft === 0)],
    [`${label} TST-10 the wheel still scrolls`, r?.wheel === undefined || r.wheel > 0],
    [`${label} TST-10 pulling down at the top stretches the hero and it springs back ${JSON.stringify(r?.pullAtTop)}`,
      !r?.pullAtTop || (r.pullAtTop.during > r.pullAtTop.base && r.pullAtTop.after === r.pullAtTop.base && r.pullAtTop.scrollDuring === 0 && r.pullAtTop.scrollAfter === 0)],
  ];
}
