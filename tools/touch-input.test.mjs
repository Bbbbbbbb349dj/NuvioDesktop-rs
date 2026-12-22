// TCH-04/05 (2026-12-21 audit): touch input outside the drag actions.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { blockBrowserContextMenu } from "../apps/desktop/ui/src/lib/browserContextMenu.ts";

const source = (path) => readFileSync(new URL(`../apps/desktop/ui/src/${path}`, import.meta.url), "utf8");

test("TCH-04: the browser's own menu never opens, except in text fields", () => {
  const previous = globalThis.Element;
  class FakeElement {
    constructor(textField) { this.textField = textField; }
    closest(selector) { return this.textField && selector.includes("input, textarea") ? this : null; }
  }
  globalThis.Element = FakeElement;
  try {
    let listener;
    blockBrowserContextMenu({ addEventListener: (type, fn) => { assert.equal(type, "contextmenu"); listener = fn; } });
    const prevented = (init) => {
      const event = { isTrusted: true, defaultPrevented: false, target: new FakeElement(false), preventDefault() { this.defaultPrevented = true; }, ...init };
      listener(event);
      return event.defaultPrevented;
    };
    assert.equal(prevented({}), true, "a secondary click, the Menu key or a held touch");
    assert.equal(prevented({ target: {} }), true, "the document itself");
    assert.equal(prevented({ target: new FakeElement(true) }), false, "a text field keeps cut, copy and paste");
    // The controller reads `defaultPrevented` to know whether the item has a menu of its own.
    assert.equal(prevented({ isTrusted: false }), false, "the controller's own event");
  } finally {
    globalThis.Element = previous;
  }
  assert.match(source("main.ts"), /if \(import\.meta\.env\.PROD\) blockBrowserContextMenu\(window\);/);
});

test("TCH-05: a drag collapses the Calendar month before the list moves and opens it after", async () => {
  globalThis.$state = (value) => value;
  const { CalendarMonthCollapse } = await import("../apps/desktop/ui/src/lib/calendar/CalendarMonthCollapse.svelte.ts");
  const collapse = new CalendarMonthCollapse();
  collapse.range = 200;
  const { connection } = collapse;

  // Finger up 50 px: the month takes it all.
  assert.equal(connection.onPreScroll(-50, "user"), -50);
  assert.equal(collapse.fraction, 0.25);
  assert.equal(connection.onPreFling(-900), -900, "released halfway: no fling, the month settles");
  // 200 px more: the month takes what it has left, the list gets the rest.
  assert.equal(connection.onPreScroll(-200, "user"), -150);
  assert.equal(collapse.fraction, 1);
  assert.equal(connection.onPreFling(-900), 0, "collapsed: the list flings");
  // Finger down: the list goes first and the month opens with what is left.
  assert.equal(connection.onPreScroll(80, "user"), 0);
  assert.equal(connection.onPostScroll(80, "user"), 80);
  assert.equal(collapse.fraction, 0.6);

  const layout = source("lib/calendar/CalendarPhoneLayout.svelte");
  assert.match(layout, /use:desktopVerticalDragScroll=\{\{\s*connection: \(\) => \(showMonth \? collapse\.connection : null\),/);
  assert.doesNotMatch(layout, /ontouch(start|move|end)/, "Svelte's touch listeners are passive: they cannot take the drag");
});
