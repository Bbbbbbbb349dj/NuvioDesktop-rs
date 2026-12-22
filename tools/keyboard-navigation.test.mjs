// Keyboard navigation regression tests against upstream NuvioDesktop 9419c682c
// (docs/audits/2026-12-17-keyboard-navigation.md). The fake DOM below is just enough of
// Element/Document/Window for desktopSpatialNav.ts and controller.svelte.ts.
import test from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

// ---------------------------------------------------------------------------------------------
// Module resolution: the UI sources use extensionless relative imports and Tauri/Svelte modules.
// ---------------------------------------------------------------------------------------------
const stub = (source) => `data:text/javascript,${encodeURIComponent(source)}`;
const STUBS = {
  "@tauri-apps/api/event": stub("export const listen = () => Promise.resolve(() => {});"),
  "@tauri-apps/api/core": stub(
    "export const invoke = (name, args) => { (globalThis.__invokes ??= []).push([name, args]);" +
      " return Promise.resolve(globalThis.__invokeResult?.(name, args) ?? null); };",
  ),
  "./i18n.svelte": stub("export const t = (key) => key;"),
  "./controllerSounds.svelte": stub(
    "export const ensureControllerSoundLoaded = async () => {};" +
      "export const playControllerBack = () => {};" +
      "export const playControllerNavigate = () => {};" +
      "export const playControllerSelect = () => {};",
  ),
};
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (STUBS[specifier]) return { url: STUBS[specifier], shortCircuit: true };
    try {
      return nextResolve(specifier, context);
    } catch (error) {
      if (specifier.startsWith(".")) return nextResolve(`${specifier}.ts`, context);
      throw error;
    }
  },
});

// ---------------------------------------------------------------------------------------------
// Minimal DOM: enough of Element/Document/Window for desktopSpatialNav.ts and controller.svelte.ts.
// ---------------------------------------------------------------------------------------------
function splitTop(selector, separator) {
  const parts = [];
  let depth = 0;
  let buffer = "";
  for (const ch of selector) {
    if (ch === "[" || ch === "(") depth += 1;
    if (ch === "]" || ch === ")") depth -= 1;
    if (depth === 0 && ch === separator) {
      parts.push(buffer.trim());
      buffer = "";
    } else buffer += ch;
  }
  if (buffer.trim()) parts.push(buffer.trim());
  return parts;
}

function parseCompound(source) {
  const compound = { tag: null, classes: [], attrs: [], nots: [], disabled: false };
  let index = 0;
  const tag = /^[a-zA-Z][a-zA-Z0-9-]*/.exec(source);
  if (tag) {
    compound.tag = tag[0].toUpperCase();
    index = tag[0].length;
  }
  while (index < source.length) {
    const rest = source.slice(index);
    if (rest.startsWith(".")) {
      const match = /^\.([\w-]+)/.exec(rest);
      compound.classes.push(match[1]);
      index += match[0].length;
    } else if (rest.startsWith("[")) {
      const end = rest.indexOf("]");
      const body = rest.slice(1, end);
      const eq = body.indexOf("=");
      compound.attrs.push(
        eq < 0
          ? { name: body.trim() }
          : { name: body.slice(0, eq).trim(), value: body.slice(eq + 1).trim().replace(/^["']|["']$/g, "") },
      );
      index += end + 1;
    } else if (rest.startsWith(":not(")) {
      let depth = 0;
      let end = 4;
      for (; end < rest.length; end += 1) {
        if (rest[end] === "(") depth += 1;
        else if (rest[end] === ")") {
          depth -= 1;
          if (depth === 0) break;
        }
      }
      compound.nots.push(parseCompound(rest.slice(5, end)));
      index += end + 1;
    } else if (rest.startsWith(":disabled")) {
      compound.disabled = true;
      index += ":disabled".length;
    } else {
      throw new Error(`unsupported selector: ${source}`);
    }
  }
  return compound;
}

function parseComplex(selector) {
  const parts = [];
  let depth = 0;
  let buffer = "";
  let combinator = null;
  const flush = () => {
    if (!buffer) return;
    parts.push({ combinator: parts.length ? combinator ?? " " : null, compound: parseCompound(buffer) });
    buffer = "";
    combinator = null;
  };
  for (const ch of selector.trim()) {
    if (ch === "[" || ch === "(") depth += 1;
    if (ch === "]" || ch === ")") depth -= 1;
    if (depth === 0 && (ch === " " || ch === ">")) {
      flush();
      if (ch === ">") combinator = ">";
      continue;
    }
    buffer += ch;
  }
  flush();
  return parts;
}

function matchCompound(element, compound) {
  if (compound.tag && element.tagName !== compound.tag) return false;
  for (const name of compound.classes) if (!element.classList.contains(name)) return false;
  for (const attr of compound.attrs) {
    if (!element.hasAttribute(attr.name)) return false;
    if (attr.value !== undefined && element.getAttribute(attr.name) !== attr.value) return false;
  }
  if (compound.disabled && !element.hasAttribute("disabled")) return false;
  for (const not of compound.nots) if (matchCompound(element, not)) return false;
  return true;
}

function matchParts(element, parts, index) {
  if (!matchCompound(element, parts[index].compound)) return false;
  if (index === 0) return true;
  if (parts[index].combinator === ">") {
    return element.parentElement ? matchParts(element.parentElement, parts, index - 1) : false;
  }
  for (let ancestor = element.parentElement; ancestor; ancestor = ancestor.parentElement) {
    if (matchParts(ancestor, parts, index - 1)) return true;
  }
  return false;
}

function matchesSelector(element, selector) {
  return splitTop(selector, ",").some((part) => {
    const parts = parseComplex(part);
    return matchParts(element, parts, parts.length - 1);
  });
}

class FakeEvent {
  constructor(type, init = {}) {
    Object.assign(this, init);
    this.type = type;
    this.bubbles = Boolean(init.bubbles);
    this.defaultPrevented = false;
    this.stopped = false;
  }
  preventDefault() {
    this.defaultPrevented = true;
  }
  stopPropagation() {
    this.stopped = true;
  }
  stopImmediatePropagation() {
    this.stopped = true;
    this.immediateStopped = true;
  }
}
class FakeKeyboardEvent extends FakeEvent {
  constructor(type, init = {}) {
    super(type, { key: "", code: "", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, repeat: false, ...init });
  }
}
class FakeMouseEvent extends FakeEvent {
  constructor(type, init = {}) {
    super(type, { clientX: 0, clientY: 0, ...init });
  }
}
class FakePointerEvent extends FakeMouseEvent {}
class FakeCustomEvent extends FakeEvent {
  constructor(type, init = {}) {
    super(type, init);
    this.detail = init.detail;
  }
}

class FakeElement {
  constructor(tag, attributes = {}, rect = null) {
    this.tagName = tag.toUpperCase();
    this.attributes = new Map(Object.entries(attributes).map(([key, value]) => [key, String(value)]));
    this.children = [];
    this.parentElement = null;
    this.rect = rect;
    this.style = {};
    this.dataset = {};
    this.isContentEditable = false;
    this.clicks = 0;
    this.listeners = {};
  }
  get classList() {
    const names = (this.getAttribute("class") ?? "").split(/\s+/).filter(Boolean);
    return { contains: (name) => names.includes(name), add() {}, remove() {} };
  }
  getAttribute(name) {
    return this.attributes.has(name) ? this.attributes.get(name) : null;
  }
  hasAttribute(name) {
    return this.attributes.has(name);
  }
  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }
  removeAttribute(name) {
    this.attributes.delete(name);
  }
  append(...children) {
    for (const child of children) {
      child.parentElement = this;
      this.children.push(child);
    }
    return this;
  }
  appendChild(child) {
    this.append(child);
    return child;
  }
  remove() {
    if (!this.parentElement) return;
    this.parentElement.children = this.parentElement.children.filter((child) => child !== this);
    this.parentElement = null;
  }
  get isConnected() {
    let node = this;
    while (node.parentElement) node = node.parentElement;
    return node === globalThis.document?.documentElement;
  }
  contains(other) {
    for (let node = other; node; node = node.parentElement) if (node === this) return true;
    return false;
  }
  *descendants() {
    for (const child of this.children) {
      yield child;
      yield* child.descendants();
    }
  }
  querySelectorAll(selector) {
    return [...this.descendants()].filter((element) => matchesSelector(element, selector));
  }
  querySelector(selector) {
    return this.querySelectorAll(selector)[0] ?? null;
  }
  matches(selector) {
    return matchesSelector(this, selector);
  }
  closest(selector) {
    for (let node = this; node; node = node.parentElement) if (matchesSelector(node, selector)) return node;
    return null;
  }
  getBoundingClientRect() {
    const { left = 0, top = 0, width = 0, height = 0 } = this.rect ?? {};
    return { left, top, width, height, right: left + width, bottom: top + height, x: left, y: top };
  }
  focus() {
    globalThis.document.activeElement = this;
  }
  blur() {
    if (globalThis.document.activeElement === this) globalThis.document.activeElement = globalThis.document.body;
  }
  click() {
    this.clicks += 1;
  }
  addEventListener(type, listener) {
    (this.listeners[type] ??= []).push(listener);
  }
  removeEventListener(type, listener) {
    this.listeners[type] = (this.listeners[type] ?? []).filter((entry) => entry !== listener);
  }
  dispatchEvent(event) {
    event.target ??= this;
    for (let node = this; node; node = node.parentElement) {
      for (const listener of [...(node.listeners[event.type] ?? [])]) listener.call(node, event);
      if (!event.bubbles || event.stopped) break;
    }
    return !event.defaultPrevented;
  }
  scrollBy(options) {
    (this.scrolls ??= []).push(options);
  }
  scrollTo() {}
}

const windowListeners = {};
globalThis.HTMLElement = FakeElement;
globalThis.HTMLDivElement = FakeElement;
globalThis.KeyboardEvent = FakeKeyboardEvent;
globalThis.MouseEvent = FakeMouseEvent;
globalThis.PointerEvent = FakePointerEvent;
globalThis.CustomEvent = FakeCustomEvent;
globalThis.requestAnimationFrame = () => 0;
globalThis.cancelAnimationFrame = () => {};
globalThis.$state = (value) => value;
globalThis.window = {
  scrollY: 0,
  innerHeight: 1000,
  innerWidth: 1600,
  addEventListener(type, listener, options) {
    const capture = options === true || Boolean(options?.capture);
    (windowListeners[type] ??= []).push({ listener, capture });
  },
  removeEventListener(type, listener, options) {
    const capture = options === true || Boolean(options?.capture);
    windowListeners[type] = (windowListeners[type] ?? []).filter(
      (entry) => entry.listener !== listener || entry.capture !== capture,
    );
  },
  dispatchEvent(event) {
    event.target ??= globalThis.document.activeElement;
    const entries = windowListeners[event.type] ?? [];
    for (const entry of [...entries.filter((e) => e.capture), ...entries.filter((e) => !e.capture)]) {
      entry.listener(event);
      if (event.immediateStopped) break;
    }
    return !event.defaultPrevented;
  },
  getComputedStyle: (el) => ({
    visibility: "visible",
    display: "block",
    pointerEvents: "auto",
    borderRadius: "0px",
    ...(el?.computedStyle ?? {}),
    getPropertyValue: (name) => el?.cssVars?.[name] ?? "",
  }),
  scrollTo(_x, y) {
    this.scrollY = typeof y === "number" ? y : 0;
  },
  scrollBy() {},
};

function resetDom() {
  const documentElement = new FakeElement("html");
  const body = new FakeElement("body");
  documentElement.append(body);
  globalThis.document = {
    documentElement,
    body,
    activeElement: body,
    querySelector: (selector) => documentElement.querySelector(selector),
    querySelectorAll: (selector) => documentElement.querySelectorAll(selector),
    createElement: (tag) => new FakeElement(tag),
    addEventListener() {},
    removeEventListener() {},
  };
  return body;
}

/** `h(tag, attrs, rect, ...children)`; rect = [left, top, width, height]. */
function h(tag, attributes = {}, rect = null, ...children) {
  const element = new FakeElement(
    tag,
    attributes,
    rect ? { left: rect[0], top: rect[1], width: rect[2], height: rect[3] } : null,
  );
  element.append(...children);
  return element;
}

/** A home-like shelf: `section.shelf > .poster-row > button` cards 150 × 220, 20 px apart. */
function shelf(id, top, count = 3) {
  const cards = Array.from({ length: count }, (_, index) =>
    h("button", { id: `${id}${index + 1}`, class: "card" }, [100 + index * 170, top, 150, 220]),
  );
  return { section: h("section", { class: "shelf" }, [80, top - 40, 1400, 280], h("div", { class: "poster-row" }, [80, top, 1400, 220], ...cards)), cards };
}

function key(keyName, init = {}) {
  const event = new FakeKeyboardEvent("keydown", { key: keyName, bubbles: true, cancelable: true, ...init });
  window.dispatchEvent(event);
  return event;
}

const controller = await import("../apps/desktop/ui/src/lib/controller.svelte.ts");

const escape = await import("../apps/desktop/ui/src/lib/escapeShortcut.ts");
const spatial = await import("../apps/desktop/ui/src/lib/desktopSpatialNav.ts");
const modal = await import("../apps/desktop/ui/src/lib/modalFocus.ts");

function withController(run) {
  const stop = controller.startControllerNavigation();
  try {
    run();
  } finally {
    stop();
    controller.registerControllerShellHandlers({});
  }
}

async function withControllerAsync(run) {
  const stop = controller.startControllerNavigation();
  try {
    await run();
  } finally {
    stop();
    controller.registerControllerShellHandlers({});
  }
}

const nextTask = () => new Promise((resolve) => setTimeout(resolve, 0));

// ---------------------------------------------------------------------------------------------
// Escape and controller B (audit A01, A10)
// ---------------------------------------------------------------------------------------------

// `DesktopKeyboardShortcutHost.kt:12,28-41` + `DesktopEscapeShortcut.kt:23-24`: Escape runs the
// active back handler (the app-level navigateBack when no modal is open), once per 300 ms.
test("escape runs the app-level back once per 300 ms debounce window", async () => {
  resetDom();
  let backs = 0;
  const base = () => (backs += 1);
  escape.registerEscapeBase(base);
  try {
    await withControllerAsync(async () => {
      const first = key("Escape", { code: "Escape" });
      key("Escape", { code: "Escape" });
      await nextTask();
      assert.equal(first.defaultPrevented, true);
      assert.equal(backs, 1);
    });
  } finally {
    escape.unregisterEscapeBase(base);
  }
});

// Port of upstream `DesktopBackHandlerTest.controllerAndEscapeDismissTheTopLayerBeforeLeavingSettings`.
test("controller B and Escape dismiss the top layer before leaving settings", async () => {
  resetDom();
  const actions = [];
  const home = () => actions.push("home");
  const settingsPage = () => {
    actions.push("settings");
    escape.popEscapeHandler(settingsPage);
  };
  const sheet = () => {
    actions.push("sheet");
    escape.popEscapeHandler(sheet);
  };
  escape.registerEscapeBase(home);
  escape.pushEscapeHandler(settingsPage);
  escape.pushEscapeHandler(sheet);
  try {
    await withControllerAsync(async () => {
      controller.dispatchControllerEvent({ type: "buttonPressed", button: "b" });
      key("Escape", { code: "Escape" });
      await nextTask();
      controller.dispatchControllerEvent({ type: "buttonPressed", button: "b" });
      assert.deepEqual(actions, ["sheet", "settings", "home"]);
    });
  } finally {
    escape.unregisterEscapeBase(home);
  }
});

// `DesktopEscapeShortcut.kt:23-24`: only the most recently pushed handler runs, so Escape on a
// dialog opened over the streams panel closes the dialog, not both.
test("escape runs only the top-most back handler", async () => {
  resetDom();
  const actions = [];
  const panel = () => actions.push("panel");
  const dialog = () => actions.push("dialog");
  let windowListenerRan = false;
  const componentListener = () => (windowListenerRan = true);
  escape.pushEscapeHandler(panel);
  escape.pushEscapeHandler(dialog);
  try {
    await withControllerAsync(async () => {
      window.addEventListener("keydown", componentListener);
      key("Escape", { code: "Escape" });
      await nextTask();
      window.removeEventListener("keydown", componentListener);
      assert.deepEqual(actions, ["dialog"]);
      assert.equal(windowListenerRan, false, "Escape must not reach other window listeners");
    });
  } finally {
    escape.popEscapeHandler(dialog);
    escape.popEscapeHandler(panel);
  }
});

// ---------------------------------------------------------------------------------------------
// Edges and screen entry focus (audit A02, A03, A13)
// ---------------------------------------------------------------------------------------------

// `ControllerFocusEngine.kt:2228-2235` consumes horizontal input at the edge of a content row and
// `PlatformKeyboardNavigation.desktop.kt:356-361` never clears focus.
test("right at the end of a row keeps focus on the last card", () => {
  const body = resetDom();
  const row = shelf("a", 300);
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  withController(() => {
    row.cards[2].focus();
    const event = key("ArrowRight", { code: "ArrowRight" });
    assert.equal(event.defaultPrevented, true);
    assert.equal(document.activeElement, row.cards[2]);
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, row.cards[2]);
  });
});

// `PlatformKeyboardNavigation.desktop.kt:118-125`: with nothing focused the first arrow seeds the
// visible screen; Home stays mounted but hidden under the other tabs.
test("first arrow on a screen behind the hidden Home focuses the visible screen", () => {
  const body = resetDom();
  const hiddenHomeCard = h("button", { id: "home-card" });
  const settingsRow = h("button", { id: "settings-row" }, [400, 200, 600, 56]);
  body.append(
    h(
      "main",
      {},
      [80, 0, 1500, 1000],
      h("div", { class: "home-persist hidden", "data-home-screen": "" }, null, hiddenHomeCard),
      h("div", { class: "settings" }, [80, 0, 1500, 1000], settingsRow),
    ),
  );
  withController(() => {
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, settingsRow);
  });
});

function homeWithHero() {
  const body = resetDom();
  const heroCopy = h("button", { class: "hero-copy" }, [120, 120, 700, 260]);
  const dot = h("button", { class: "hero-dot" }, [860, 360, 8, 8]);
  const fullscreen = h("button", { class: "fullscreen" }, [1400, 120, 48, 48]);
  const row = shelf("s", 600);
  body.append(
    h(
      "main",
      {},
      [80, 0, 1500, 1000],
      h(
        "div",
        { class: "home-persist", "data-home-screen": "" },
        [80, 0, 1500, 1000],
        h(
          "header",
          { class: "hero" },
          [80, 0, 1500, 500],
          heroCopy,
          h("span", { "data-nav-skip": "" }, [1400, 120, 48, 48], fullscreen),
          h("div", { class: "hero-dots", "data-nav-skip": "" }, [860, 360, 40, 8], dot),
        ),
        row.section,
      ),
    ),
  );
  return { heroCopy, dot, fullscreen, row };
}

// `ControllerFocusEngine.onRouteOrTabChanged` / `ensureValidFocus` (`:428-512`, `:724-764`): the
// incoming screen gets focus, and on Home a shelf item is preferred over the hero.
test("route change seeds Home focus on the first shelf card, not the hero", () => {
  const { row } = homeWithHero();
  assert.equal(spatial.seedRouteFocus(), true);
  assert.equal(document.activeElement, row.cards[0]);
  assert.equal(spatial.seedRouteFocus(), false, "focus already inside the screen is kept");
});

// `HomeHeroSection.kt:707-717`: View Details is the hero's only controller node, so the hero dots
// and the fullscreen button are not arrow targets.
test("hero dots and fullscreen button are not arrow targets", () => {
  const { heroCopy, row } = homeWithHero();
  withController(() => {
    heroCopy.focus();
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, heroCopy);
    // Down picks the card nearest the hero's centre X (`selectBestTargetNodeInRow`, `:1174-1196`).
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, row.cards[2]);
  });
});

// `ControllerFocusEngine.kt:2051-2120`: at the edge of a row that can still scroll, the row scrolls
// by one card instead of the key being lost.
test("right at the visible edge of a scrollable row scrolls the row and keeps focus", async () => {
  const body = resetDom();
  const row = shelf("v", 300);
  const rowElement = row.section.children[0];
  Object.assign(rowElement, { scrollLeft: 0, clientWidth: 1400, scrollWidth: 3000 });
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  const realRaf = globalThis.requestAnimationFrame;
  globalThis.requestAnimationFrame = (callback) => setTimeout(() => callback(performance.now()), 16);
  try {
    await withControllerAsync(async () => {
      row.cards[2].focus();
      const event = key("ArrowRight", { code: "ArrowRight" });
      assert.equal(event.defaultPrevented, true);
      await new Promise((resolve) => setTimeout(resolve, 260));
      assert.ok(rowElement.scrollLeft > 0, "the row scrolls");
      assert.equal(document.activeElement, row.cards[2]);
    });
  } finally {
    globalThis.requestAnimationFrame = realRaf;
  }
});

// ---------------------------------------------------------------------------------------------
// Dialogs, sheets and overlays own focus (audit A08, A09)
// ---------------------------------------------------------------------------------------------

// Upstream dialogs and sheets have their own focus owner (`ComposePopupFocus.kt`,
// `PlatformKeyboardNavigation.desktop.kt:196-197`), so Enter never reaches the screen behind.
test("enter with a dialog open never activates the opener behind it", () => {
  const body = resetDom();
  const opener = h("button", { id: "opener" }, [100, 300, 300, 56]);
  const confirm = h("button", { id: "confirm" }, [700, 520, 120, 40]);
  body.append(
    h("main", {}, [80, 0, 1500, 1000], opener),
    h("div", { role: "dialog", "aria-modal": "true" }, [570, 380, 460, 220], confirm),
  );
  withController(() => {
    opener.focus();
    controller.notifyNavigationInput();
    const event = key("Enter", { code: "Enter" });
    assert.ok(event.defaultPrevented || document.activeElement === confirm);
    assert.equal(opener.clicks, 0);
  });
});

// `PosterZoomActionOverlay.kt:573-579` + `ControllerFocusEngine.kt:518-531,596-633`: the action rows
// take focus while navigating, arrows stay inside, and closing hands focus back to the card.
test("poster action overlay takes focus, keeps arrows inside and returns focus to the card", () => {
  const body = resetDom();
  const row = shelf("p", 300, 2);
  const first = h("button", { class: "row" }, [700, 400, 240, 44]);
  const second = h("button", { class: "row" }, [700, 446, 240, 44]);
  const overlay = h("div", { class: "overlay", role: "dialog" }, [0, 0, 1600, 1000], h("div", { class: "menu" }, [700, 400, 240, 92], first, second));
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section), overlay);
  withController(() => {
    row.cards[0].focus();
    controller.notifyNavigationInput();
    const action = modal.modalFocus(overlay, { overlay: true });
    assert.equal(document.activeElement, first);
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, second);
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, second, "arrows never leave the overlay");
    action.destroy();
    overlay.remove();
    assert.equal(document.activeElement, row.cards[0]);
  });
});

// Compose popups keep Tab in their own focus order; the main window keeps the opener focused.
test("dialogs take focus, keep Tab inside and return focus to the opener", () => {
  const body = resetDom();
  const opener = h("button", { id: "opener" }, [100, 300, 300, 56]);
  const cancel = h("button", { id: "cancel" }, [600, 520, 120, 40]);
  const ok = h("button", { id: "ok" }, [740, 520, 120, 40]);
  const dialog = h("div", { role: "dialog" }, [570, 380, 460, 220], cancel, ok);
  body.append(h("main", {}, [80, 0, 1500, 1000], opener), dialog);
  opener.focus();
  const action = modal.modalFocus(dialog);
  assert.equal(document.activeElement, dialog, "the dialog owns focus as soon as it opens");
  const tab = (shiftKey = false) =>
    document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", shiftKey, bubbles: true, cancelable: true }));
  tab();
  assert.equal(document.activeElement, cancel);
  tab();
  assert.equal(document.activeElement, ok);
  tab();
  assert.equal(document.activeElement, cancel, "Tab wraps inside the dialog");
  tab(true);
  assert.equal(document.activeElement, ok, "Shift+Tab wraps backwards");
  action.destroy();
  dialog.remove();
  assert.equal(document.activeElement, opener);
});

// ---------------------------------------------------------------------------------------------
// Text fields and controls (audit A04)
// ---------------------------------------------------------------------------------------------

function searchScreen() {
  const body = resetDom();
  const input = h("input", { id: "q", type: "text" }, [100, 100, 700, 48]);
  const row = shelf("r", 300);
  body.append(h("main", {}, [80, 0, 1500, 1000], h("div", { class: "header" }, [80, 80, 1400, 90], input), row.section));
  return { input, row };
}

// The search field is a controller node (`SearchScreen.kt:303-316`), so Up from the results lands on it.
test("up from the results reaches the search field", () => {
  const { input, row } = searchScreen();
  withController(() => {
    row.cards[0].focus();
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, input);
  });
});

// `PlatformKeyboardNavigation.desktop.kt:326-351`: plain Up/Down leave a text field.
test("down from the search field moves to the results", () => {
  const { input, row } = searchScreen();
  withController(() => {
    input.focus();
    const event = key("ArrowDown", { code: "ArrowDown" });
    assert.equal(event.defaultPrevented, true);
    // The card nearest the field's centre X (`selectBestTargetNodeInRow`, `:1174-1196`).
    assert.equal(document.activeElement, row.cards[2]);
  });
});

// `PlatformKeyboardNavigation.desktop.kt:326-329`: horizontal and modified arrows stay in the field.
test("left, right and shifted arrows stay in a text field", () => {
  const { input } = searchScreen();
  withController(() => {
    input.focus();
    for (const init of [{ key: "ArrowLeft" }, { key: "ArrowRight" }, { key: "ArrowDown", shiftKey: true }]) {
      const event = key(init.key, { code: init.key, shiftKey: Boolean(init.shiftKey) });
      assert.equal(event.defaultPrevented, false);
      assert.equal(document.activeElement, input);
    }
  });
});

// Only text fields keep arrows upstream; a slider is left with Up/Down like any other control.
test("up and down move focus away from a slider", () => {
  const body = resetDom();
  const above = h("button", { id: "above" }, [100, 100, 600, 56]);
  const slider = h("input", { type: "range" }, [100, 200, 600, 44]);
  const below = h("button", { id: "below" }, [100, 300, 600, 56]);
  body.append(h("main", {}, [80, 0, 1500, 1000], above, slider, below));
  withController(() => {
    slider.focus();
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, below);
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, slider, "the slider is itself a focus target");
  });
});

// ---------------------------------------------------------------------------------------------
// Rows: memory, chevrons, reveal (audit A05, A06, A17)
// ---------------------------------------------------------------------------------------------

async function withFrames(run) {
  const realRaf = globalThis.requestAnimationFrame;
  globalThis.requestAnimationFrame = (callback) => setTimeout(() => callback(performance.now()), 16);
  try {
    await run();
  } finally {
    globalThis.requestAnimationFrame = realRaf;
  }
}

// `selectBestTargetNodeInRow` (`ControllerFocusEngine.kt:1174-1196`): the row's remembered card first.
test("up returns to the card last focused in the row above", () => {
  const body = resetDom();
  const rowA = shelf("a", 300);
  const rowB = shelf("b", 640);
  body.append(h("main", {}, [80, 0, 1500, 1000], rowA.section, rowB.section));
  withController(() => {
    rowA.cards[0].focus();
    key("ArrowRight", { code: "ArrowRight" });
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, rowA.cards[2]);
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, rowB.cards[2]);
    key("ArrowLeft", { code: "ArrowLeft" });
    key("ArrowLeft", { code: "ArrowLeft" });
    assert.equal(document.activeElement, rowB.cards[0]);
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, rowA.cards[2]);
  });
});

// `selectBestTargetNodeInRow` (`:1188-1191`): without memory, the same `rowItemIndex` beats the
// nearest centre X when two rows are scrolled differently.
test("down into a new row keeps the row index before the nearest position", () => {
  const body = resetDom();
  const cardsA = [5, 6, 7].map((index, i) => h("button", { "data-row-index": index }, [100 + i * 170, 300, 150, 220]));
  // Row B is scrolled: index 6 is its third rendered card, far from the current centre X.
  const cardsB = [4, 5, 6].map((index, i) => h("button", { "data-row-index": index }, [270 + i * 170, 640, 150, 220]));
  body.append(
    h(
      "main",
      {},
      [80, 0, 1500, 1000],
      h("section", { class: "shelf" }, [80, 260, 1400, 280], h("div", { "data-focus-row": "" }, [80, 300, 1400, 220], ...cardsA)),
      h("section", { class: "shelf" }, [80, 600, 1400, 280], h("div", { "data-focus-row": "" }, [80, 640, 1400, 220], ...cardsB)),
    ),
  );
  withController(() => {
    cardsA[1].focus();
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, cardsB[2], "index 6 in the row below");
  });
});

// `ControllerFocusEngine.onRouteOrTabChanged` (`:416-512`): returning to a route restores its item.
test("returning to a route restores the item that had focus there", async () => {
  const body = resetDom();
  const row = shelf("h", 300);
  const home = h("div", { class: "home" }, [80, 0, 1500, 1000], row.section);
  const back = h("button", { id: "details-back" }, [100, 40, 48, 48]);
  const details = h("div", { class: "details" }, null, back);
  body.append(h("main", {}, [80, 0, 1500, 1000], home, details));
  spatial.onRouteChanged("home");
  row.cards[1].focus();
  spatial.noteFocusIn(row.cards[1]);
  // Open details: Home is hidden, the details screen is shown and gets its entry focus.
  home.rect = null;
  for (const card of row.cards) card.rect = { ...card.rect, width: 0, height: 0 };
  row.section.rect = null;
  details.rect = { left: 80, top: 0, width: 1500, height: 1000 };
  document.activeElement = document.body;
  spatial.onRouteChanged("details");
  await new Promise((resolve) => setTimeout(resolve, 200));
  assert.equal(document.activeElement, back);
  // Back to Home.
  details.rect = null;
  back.rect = { left: 100, top: 40, width: 0, height: 0 };
  row.cards.forEach((card, i) => (card.rect = { left: 100 + i * 170, top: 300, width: 150, height: 220 }));
  document.activeElement = document.body;
  spatial.onRouteChanged("home");
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.equal(document.activeElement, row.cards[1]);
});

function headedShelf(id, top) {
  const row = shelf(id, top);
  // `NuvioShelfSectionHeader` (`ShelfComponents.kt:783-822`): title (weight 1) then the pill.
  const title = h("button", { class: "shelf-title", "data-nav-skip": "" }, [100, top - 40, 1300, 32]);
  const viewAll = h("button", { class: "view-all", "data-nav-skip": "" }, [1408, top - 40, 32, 32]);
  const head = h("div", { class: "shelf-head" }, [80, top - 40, 1400, 32], title, viewAll);
  head.parentElement = row.section;
  row.section.children.unshift(head);
  return { ...row, title, viewAll };
}

// No `view_all_pill_*` node is registered upstream at 9419c682c, so neither the shelf title nor the
// "See all" pill is an arrow target: Up from any card goes to the row above
// (`ControllerFocusEngine.kt:1838-1845`) and Right at the end of a shelf is consumed (`:2228-2235`).
test("shelf title and See all are not arrow targets", () => {
  const body = resetDom();
  const rowA = headedShelf("a", 300);
  const rowB = headedShelf("b", 640);
  body.append(h("main", {}, [80, 0, 1500, 1000], rowA.section, rowB.section));
  withController(() => {
    rowB.cards[1].focus();
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, rowA.cards[1], "Up from a middle card reaches the row above");
    rowB.cards[2].focus();
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, rowA.cards[1], "Up from the last card reaches the row above (its remembered card)");
    key("ArrowRight", { code: "ArrowRight" });
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, rowA.cards[2], "Right at the end of the shelf is consumed");
  });
});

// Every shelf is a LazyRow upstream (`scrollHorizontalContainerToNode`, `ControllerFocusEngine.kt:
// 1005-1105`); Home collection rows and the details trailers row are rows too (`[data-focus-row]`).
test("a collection row scrolls the newly focused folder into view", async () => {
  const body = resetDom();
  const folders = [0, 1, 2].map((index) => h("button", { class: "folder-card" }, [100 + index * 700, 300, 680, 220]));
  const rail = h("div", { class: "folder-rail", "data-focus-row": "" }, [80, 300, 1400, 220], ...folders);
  Object.assign(rail, { scrollLeft: 0, clientWidth: 1400, scrollWidth: 3000 });
  body.append(h("main", {}, [80, 0, 1500, 1000], h("section", { class: "collection-section" }, [80, 260, 1400, 280], rail)));
  await withFrames(async () => {
    await withControllerAsync(async () => {
      folders[1].focus();
      key("ArrowRight", { code: "ArrowRight" });
      assert.equal(document.activeElement, folders[2]);
      await new Promise((resolve) => setTimeout(resolve, 220));
      assert.ok(rail.scrollLeft > 0, "the rail scrolls the folder into its safe zone");
    });
  });
});

// ---------------------------------------------------------------------------------------------
// Navigation rail: sidebar and top bar (audit A07)
// ---------------------------------------------------------------------------------------------

function topBarScreen() {
  const body = resetDom();
  const home = h("button", { id: "tab-home", "aria-current": "page" }, [600, 20, 56, 56]);
  const search = h("button", { id: "tab-search" }, [670, 20, 56, 56]);
  const row = shelf("c", 300);
  body.append(
    h("nav", { "aria-label": "Main navigation", "data-nav-zone": "topbar" }, [560, 10, 400, 76], home, search),
    h("main", {}, [0, 0, 1600, 1000], row.section),
  );
  return { home, search, row };
}

// `ControllerFocusEngine.kt:2125-2143` (Left at the content edge) and `:1898-1907` (Up at the top)
// focus the selected rail item, which is the top bar in that layout (`AppShellComponents.kt:664-671`).
test("top bar layout: Left and Up from the content reach the selected tab", () => {
  const { home, row } = topBarScreen();
  withController(() => {
    row.cards[0].focus();
    key("ArrowLeft", { code: "ArrowLeft" });
    assert.equal(document.activeElement, home);
    row.cards[1].focus();
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, home);
  });
});

// `ControllerFocusEngine.kt:2202-2226`: the top bar moves sideways, Down returns to the content,
// Up and the bar's ends are consumed.
test("top bar layout: arrows inside the bar and Down back to the content", () => {
  const { home, search, row } = topBarScreen();
  withController(() => {
    row.cards[0].focus();
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, row.cards[1]);
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, home);
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, search);
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, search, "the end of the bar is consumed");
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, search, "Up in the bar is consumed");
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, row.cards[1], "Down returns to the remembered content item");
  });
});

// `MainAppContent.kt:1469-1480` (`onOpenNavigation`): Ctrl+B / Menu focuses the selected tab in
// whichever rail is on screen.
test("ctrl+b focuses the selected tab of the top bar", () => {
  const { home, row } = topBarScreen();
  withController(() => {
    controller.registerControllerShellHandlers({ onMenuButton: () => spatial.focusNavigationZone() });
    row.cards[0].focus();
    key("b", { code: "KeyB", ctrlKey: true });
    assert.equal(document.activeElement, home);
  });
});

// ---------------------------------------------------------------------------------------------
// Shortcuts and Tab (audit A11, A12)
// ---------------------------------------------------------------------------------------------

// `PlatformKeyboardNavigation.desktop.kt:179-185`: AltGr/Alt never form a shortcut and Ctrl+K /
// Ctrl+B require no Shift.
test("altgr or shifted ctrl+k is not the search shortcut", () => {
  resetDom();
  let searches = 0;
  withController(() => {
    controller.registerControllerShellHandlers({ onActionY: () => ((searches += 1), true) });
    const altGr = key("k", { code: "KeyK", ctrlKey: true, altKey: true });
    const shifted = key("K", { code: "KeyK", ctrlKey: true, shiftKey: true });
    const plain = key("k", { code: "KeyK", ctrlKey: true });
    assert.equal(searches, 1, "only the plain Ctrl+K searches");
    assert.equal(altGr.defaultPrevented || shifted.defaultPrevented, false);
    assert.equal(plain.defaultPrevented, true);
  });
});

// `PlatformKeyboardNavigation.desktop.kt:186-189`: the Menu key and Shift+F10 are X, the focused
// item's secondary action (the poster long press, `PosterLift.kt:238`).
test("shift+f10 and the menu key reach the focused item's actions", () => {
  const body = resetDom();
  const row = shelf("p", 300, 1);
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  const menus = [];
  row.cards[0].addEventListener("contextmenu", (event) => {
    event.preventDefault();
    menus.push([event.clientX, event.clientY]);
  });
  withController(() => {
    row.cards[0].focus();
    const shiftF10 = key("F10", { code: "F10", shiftKey: true });
    const menuKey = key("ContextMenu", { code: "ContextMenu" });
    assert.equal(menus.length, 2);
    assert.deepEqual(menus[0], [175, 410], "the menu opens at the item, not at the window corner");
    assert.equal(shiftF10.defaultPrevented && menuKey.defaultPrevented, true);
  });
});

// `PlatformKeyboardNavigation.desktop.kt:187`: not inside a text field.
test("the menu key in a text field is not a shortcut", () => {
  const body = resetDom();
  const input = h("input", { type: "text" }, [100, 100, 600, 48]);
  body.append(h("main", {}, [80, 0, 1500, 1000], input));
  let menus = 0;
  input.addEventListener("contextmenu", () => (menus += 1));
  withController(() => {
    input.focus();
    const event = key("ContextMenu", { code: "ContextMenu" });
    assert.equal(menus, 0);
    assert.equal(event.defaultPrevented, false);
  });
});

// `ControllerFocusEngine.kt:1485-1495`: Y focuses only a controller text input (the search field);
// other fields leave Y to the app (`onSearch`).
test("ctrl+k ignores ordinary text fields and runs the search action", () => {
  const body = resetDom();
  const field = h("input", { type: "text" }, [100, 100, 600, 48]);
  const button = h("button", {}, [100, 200, 200, 48]);
  body.append(h("main", {}, [80, 0, 1500, 1000], field, button));
  let searches = 0;
  withController(() => {
    controller.registerControllerShellHandlers({ onActionY: () => ((searches += 1), true) });
    button.focus();
    key("k", { code: "KeyK", ctrlKey: true });
    assert.equal(searches, 1);
    assert.equal(document.activeElement, button);
    field.setAttribute("data-controller-text-input", "");
    key("k", { code: "KeyK", ctrlKey: true });
    assert.equal(document.activeElement, field, "the search field is focused directly");
    assert.equal(searches, 1);
  });
});

// `PlatformKeyboardNavigation.desktop.kt:312-316`: Tab never clears the focused element.
test("tab keeps the focused element for the native focus order", () => {
  const body = resetDom();
  const row = shelf("t", 300, 2);
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  withController(() => {
    row.cards[0].focus();
    const event = key("Tab", { code: "Tab" });
    assert.equal(document.activeElement, row.cards[0]);
    assert.equal(event.defaultPrevented, false);
    assert.equal(controller.controllerState.isNavigationActive, true);
  });
});

// ---------------------------------------------------------------------------------------------
// Settings column, page scroll and Compose-route reveal (audit A15, A16, A18)
// ---------------------------------------------------------------------------------------------

// `SettingsScreen.kt:1043-1060`: Up on the first / Down on the last category are cancelled and
// Right enters the page content (`ContentEntry`).
test("settings categories: edges are cancelled and right enters the page", () => {
  const body = resetDom();
  const categories = [0, 1, 2].map((i) => h("button", { class: "category" }, [20, 120 + i * 60, 240, 52]));
  const back = h("button", { class: "back" }, [340, 60, 40, 40]);
  const firstRow = h("button", { class: "row" }, [340, 140, 900, 64]);
  body.append(
    h(
      "main",
      {},
      [80, 0, 1500, 1000],
      h(
        "div",
        { class: "settings-screen" },
        [80, 0, 1500, 1000],
        h("aside", { "data-focus-column": "" }, [0, 0, 280, 1000], ...categories),
        h("section", { "data-focus-entry": "" }, [300, 0, 1200, 1000], back, firstRow),
      ),
    ),
  );
  withController(() => {
    categories[0].focus();
    key("ArrowUp", { code: "ArrowUp" });
    assert.equal(document.activeElement, categories[0]);
    categories[2].focus();
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, categories[2], "Down on the last category is cancelled");
    categories[1].focus();
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, back, "Right goes to the first focusable of the page");
  });
});

// `scrollActivePage` (`ControllerFocusEngine.kt:635-652`): 70 % of the viewport, no animation.
test("an arrow with no target scrolls the page by 70 percent at once", () => {
  const body = resetDom();
  const only = h("button", {}, [100, 100, 300, 56]);
  body.append(h("main", {}, [80, 0, 1500, 1000], only));
  const scrolls = [];
  const realScrollBy = window.scrollBy;
  window.scrollBy = (options) => scrolls.push(options);
  try {
    withController(() => {
      only.focus();
      key("ArrowDown", { code: "ArrowDown" });
      key("ArrowUp", { code: "ArrowUp" });
    });
  } finally {
    window.scrollBy = realScrollBy;
  }
  assert.deepEqual(scrolls, [
    { top: 700, behavior: "instant" },
    { top: -700, behavior: "instant" },
  ]);
});

// `ControllerFocusEngine.kt:1508-1521,1566-1610`: LT pages up by 520 px and then focuses the
// top-most visible item.
test("controller LT pages up and focuses the top-most visible item", async () => {
  const body = resetDom();
  const top = h("button", { id: "top" }, [100, 100, 300, 56]);
  const lower = h("button", { id: "lower" }, [100, 600, 300, 56]);
  body.append(h("main", {}, [80, 0, 1500, 1000], top, lower));
  window.scrollY = 1000;
  await withFrames(async () => {
    await withControllerAsync(async () => {
      lower.focus();
      controller.dispatchControllerEvent({ type: "buttonPressed", button: "lt" });
      await new Promise((resolve) => setTimeout(resolve, 300));
      assert.ok(Math.abs(window.scrollY - 480) < 1, `scrolled up 520 px (scrollY ${window.scrollY})`);
      assert.equal(document.activeElement, top);
    });
  });
  window.scrollY = 0;
});

// `EdgeMarginBringIntoViewSpec` (`NuvioFocusable.kt:69-82`, `App.kt:146`): on Compose-driven
// screens focus scrolls just enough to keep 48 px from the edge instead of centring the item.
test("details reveal the next item with the 48 px edge margin, not centred", async () => {
  const body = resetDom();
  const play = h("button", { id: "play" }, [100, 100, 300, 56]);
  const below = h("button", { id: "below" }, [100, 1100, 300, 56]);
  body.append(h("main", {}, [80, 0, 1500, 2000], h("article", { "data-compose-route": "" }, [80, 0, 1500, 2000], play, below)));
  window.scrollY = 0;
  await withFrames(async () => {
    await withControllerAsync(async () => {
      play.focus();
      key("ArrowDown", { code: "ArrowDown" });
      assert.equal(document.activeElement, below);
      await new Promise((resolve) => setTimeout(resolve, 280));
      assert.ok(Math.abs(window.scrollY - 204) < 1, `scrollY ${window.scrollY}`);
    });
  });
  window.scrollY = 0;
});

// ---------------------------------------------------------------------------------------------
// Focus ring and player keys (audit A14, A21)
// ---------------------------------------------------------------------------------------------

// `NuvioFocusable.kt:35-65` + `ThemeAccent.kt:15-17`: the ring is the element's own border, drawn
// inside its bounds with a top-left to bottom-right gradient, and clipped like the element.
test("the focus ring is drawn inside the element, clipped by its row, with a diagonal gradient", async () => {
  const body = resetDom();
  document.documentElement.cssVars = { "--nuvio-focus-ring-gradient": "linear-gradient(90deg, #111111, #222222)" };
  const row = shelf("f", 300, 2);
  const rowElement = row.section.children[0];
  rowElement.rect = { left: 80, top: 300, width: 330, height: 220 };
  rowElement.computedStyle = { overflowX: "auto", overflowY: "hidden" };
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  await withFrames(async () => {
    await withControllerAsync(async () => {
      row.cards[1].focus();
      controller.notifyNavigationInput();
      await new Promise((resolve) => setTimeout(resolve, 40));
      const ring = body.children.find((child) => child.className === "nuvio-navigation-focus-ring");
      assert.ok(ring, "ring element");
      assert.equal(ring.style.display, "block");
      assert.equal(ring.style.left, "270px");
      assert.equal(ring.style.top, "300px");
      assert.equal(ring.style.width, "150px");
      assert.equal(ring.style.height, "220px");
      // Card 270..420 inside a row that ends at 410: 10 px clipped on the right.
      assert.equal(ring.style.clipPath, "inset(0px 10px 0px 0px)");
      const angle = 180 - (Math.atan2(150, 220) * 180) / Math.PI;
      assert.equal(ring.style.backgroundImage, `linear-gradient(${angle}deg, #111111, #222222)`);
    });
  });
  document.documentElement.cssVars = undefined;
});

// `PlatformKeyboardNavigation.desktop.kt:286-293,331-343`: with the player open and the app window
// focused, Space / Enter toggle playback and the arrows seek 10 s or change the volume.
test("player keys in the app window drive the player", async () => {
  resetDom();
  globalThis.__invokes = [];
  globalThis.__invokeResult = (name, args) => (args?.command?.type === "snapshot" ? { paused: true } : null);
  try {
    await withControllerAsync(async () => {
      controller.updateControllerScreenContext({ screenType: "Player" });
      const right = key("ArrowRight", { code: "ArrowRight" });
      key("ArrowUp", { code: "ArrowUp" });
      key(" ", { code: "Space" });
      await nextTask();
      assert.equal(right.defaultPrevented, true);
      assert.deepEqual(
        globalThis.__invokes.filter(([name]) => name === "player_command").map(([, args]) => args.command),
        [
          { type: "seekBy", offsetMs: 10000 },
          { type: "adjustVolume", delta: 5 },
          { type: "snapshot" },
          { type: "setPaused", paused: false },
        ],
      );
    });
  } finally {
    controller.updateControllerScreenContext({ screenType: "Home" });
    globalThis.__invokeResult = undefined;
  }
});

// ---------------------------------------------------------------------------------------------
// Harness controls: behaviours the port already shares with upstream. They must PASS; if they
// fail, the fake DOM above (not the port) is wrong.
// ---------------------------------------------------------------------------------------------
test("control_right_and_down_move_between_cards_and_rows", () => {
  const body = resetDom();
  const rowA = shelf("a", 300);
  const rowB = shelf("b", 640);
  body.append(h("main", {}, [80, 0, 1500, 1000], rowA.section, rowB.section));
  withController(() => {
    rowA.cards[0].focus();
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, rowA.cards[1]);
    key("ArrowDown", { code: "ArrowDown" });
    assert.equal(document.activeElement, rowB.cards[1]);
  });
});

test("control_sidebar_left_from_content_and_right_back", () => {
  const body = resetDom();
  const homeItem = h("button", { "aria-current": "page" }, [10, 200, 56, 56]);
  const searchItem = h("button", {}, [10, 270, 56, 56]);
  const row = shelf("c", 300);
  body.append(h("nav", { "aria-label": "Main", "data-nav-zone": "sidebar" }, [0, 0, 80, 1000], homeItem, searchItem), h("main", {}, [80, 0, 1500, 1000], row.section));
  withController(() => {
    row.cards[1].focus();
    key("ArrowLeft", { code: "ArrowLeft" });
    assert.equal(document.activeElement, row.cards[0]);
    key("ArrowLeft", { code: "ArrowLeft" });
    assert.equal(document.activeElement, homeItem);
    key("ArrowRight", { code: "ArrowRight" });
    assert.equal(document.activeElement, row.cards[0]);
  });
});

test("control_enter_activates_the_focused_card_in_navigation_mode", () => {
  const body = resetDom();
  const row = shelf("e", 300, 1);
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  withController(() => {
    row.cards[0].focus();
    key("ArrowLeft", { code: "ArrowLeft" }); // enters navigation mode (no sidebar: edge)
    row.cards[0].focus();
    controller.notifyNavigationInput();
    const event = key("Enter", { code: "Enter" });
    assert.equal(event.defaultPrevented, true);
    assert.equal(row.cards[0].clicks, 1);
  });
});

// ---------------------------------------------------------------------------------------------
// Fix review KBR-01 (2026-12-17): navigation mode releases hover without disabling pointer
// events. Upstream only sends MOUSE_EXITED (`PlatformKeyboardNavigation.desktop.kt:158-168,
// 212-233`); `html[data-nav-active="true"] body { pointer-events: none }` made every candidate
// inherit `none` and broke arrows/controller/click hit-testing.
// ---------------------------------------------------------------------------------------------
import { readFileSync as readKbrFile, readdirSync as readKbrDir } from "node:fs";
import { join as joinKbrPath } from "node:path";
import { fileURLToPath as kbr01FileUrlToPath } from "node:url";

const KBR01_APP_CSS = readKbrFile(new URL("../apps/desktop/ui/src/app.css", import.meta.url), "utf8");
const KBR01_NAV_BODY_POINTER_EVENTS_NONE =
  /html\[data-nav-active="true"\]\s+body\s*\{[^}]*pointer-events:\s*none/.test(KBR01_APP_CSS);
const KBR01_HOVER_PREFIX = ':root:not([data-nav-active="true"]) ';

/** Computed pointer-events as Chromium resolves the old app.css rule: inherited from <body>. */
function withKbr01NavModeCss(run) {
  const original = window.getComputedStyle;
  window.getComputedStyle = (el) => {
    const style = original(el);
    let underBody = false;
    for (let node = el; node; node = node.parentElement) if (node === document.body) underBody = true;
    if (
      KBR01_NAV_BODY_POINTER_EVENTS_NONE &&
      underBody &&
      document.documentElement.dataset.navActive === "true"
    ) {
      return { ...style, pointerEvents: el?.computedStyle?.pointerEvents ?? "none" };
    }
    return style;
  };
  try {
    return run();
  } finally {
    window.getComputedStyle = original;
  }
}

function kbr01CssFiles(dir, out = []) {
  for (const entry of readKbrDir(dir, { withFileTypes: true })) {
    if (["node_modules", "dist", "target"].includes(entry.name)) continue;
    const path = joinKbrPath(dir, entry.name);
    if (entry.isDirectory()) kbr01CssFiles(path, out);
    else if (/\.(css|svelte)$/.test(entry.name)) out.push(path);
  }
  return out;
}

test("kbr01_navigation_mode_keeps_pointer_events_and_guards_hover_rules", () => {
  assert.equal(KBR01_NAV_BODY_POINTER_EVENTS_NONE, false, "body must not inherit pointer-events: none");
  const sourceRoot = kbr01FileUrlToPath(new URL("../apps/desktop/ui/src/", import.meta.url));
  const unprefixed = [];
  let hoverSelectors = 0;
  for (const file of kbr01CssFiles(sourceRoot)) {
    const source = readKbrFile(file, "utf8");
    const blocks = file.endsWith(".css")
      ? [source]
      : [...source.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((match) => match[1]);
    for (const block of blocks) {
      for (const match of block.matchAll(/([^{}]+)\{/g)) {
        const prelude = match[1];
        if (prelude.trimStart().startsWith("@") || !prelude.includes(":hover")) continue;
        for (const part of prelude.trim().replace(/^(\/\*[\s\S]*?\*\/\s*)+/, "").split(",")) {
          if (!part.includes(":hover")) continue;
          hoverSelectors += 1;
          if (!part.includes(KBR01_HOVER_PREFIX.trim())) unprefixed.push(`${file}: ${part.trim()}`);
        }
      }
    }
  }
  assert.ok(hoverSelectors > 0, "expected :hover rules to guard");
  assert.deepEqual(unprefixed, [], "hover rules must be guarded by :root:not([data-nav-active=\"true\"])");

  const body = resetDom();
  const card = h("button", { id: "kbr01-card", class: "card" }, [100, 300, 150, 220]);
  body.append(h("main", {}, [80, 0, 1500, 1000], card));
  withKbr01NavModeCss(() => {
    document.documentElement.dataset.navActive = "true";
    assert.equal(window.getComputedStyle(card).pointerEvents, "auto");
    document.documentElement.dataset.navActive = "false";
  });
});

test("kbr01_arrows_keep_moving_after_navigation_mode_starts", () => {
  const body = resetDom();
  const row = shelf("r", 300, 4);
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  withKbr01NavModeCss(() =>
    withController(() => {
      row.cards[0].focus();
      key("ArrowRight", { code: "ArrowRight" });
      key("ArrowRight", { code: "ArrowRight" });
      key("ArrowRight", { code: "ArrowRight" });
      assert.equal(document.activeElement, row.cards[3], "keyboard arrows stop after the first press");
    }),
  );
});

test("kbr01_controller_dpad_and_a_work_in_navigation_mode", () => {
  const body = resetDom();
  const row = shelf("g", 300, 3);
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section));
  withKbr01NavModeCss(() =>
    withController(() => {
      controller.dispatchControllerEvent({ type: "navigate", direction: "right" });
      controller.dispatchControllerEvent({ type: "navigate", direction: "right" });
      assert.notEqual(document.activeElement, document.body, "the d-pad seeds nothing");
      controller.dispatchControllerEvent({ type: "buttonPressed", button: "a" });
      assert.equal(
        row.cards.reduce((sum, card) => sum + card.clicks, 0),
        1,
        "controller A activates nothing",
      );
    }),
  );
});

// KBR-03: the Downloads actions sheet must let keydown reach the window navigation listener.
test("kbr03_downloads_actions_sheet_does_not_stop_keydown", () => {
  const source = readKbrFile(
    new URL("../apps/desktop/ui/src/views/DownloadsView.svelte", import.meta.url),
    "utf8",
  );
  // UIX-03: the sheet is the shared `NuvioModalBottomSheet` (modalFocus + useBackHandler).
  assert.ok(source.includes("<NuvioModalBottomSheet label={item.title}"));
  assert.ok(!source.includes("onkeydown={(event) => event.stopPropagation()}"));
  const sheet = readKbrFile(new URL("../apps/desktop/ui/src/lib/NuvioModalBottomSheet.svelte", import.meta.url), "utf8");
  assert.ok(sheet.includes("use:modalFocus"));
  assert.ok(!sheet.includes("event.stopPropagation()"));
});

// KBR-04: Supporters/Contributors dialogs use DialogSurface (modalFocus + useBackHandler), so
// Escape closes the dialog first and only then leaves the Settings page
// (`SupportersContributorsPage.kt:899-938`).
test("kbr04_supporters_dialog_closes_before_leaving_the_settings_page", async () => {
  const source = readKbrFile(
    new URL("../apps/desktop/ui/src/views/settings/SupportersContributorsPage.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(source.includes('import DialogSurface from "../../lib/dialog/DialogSurface.svelte"'));
  assert.ok(source.includes('import DialogButtons from "../../lib/dialog/DialogButtons.svelte"'));
  assert.ok(source.includes('import DialogButton from "../../lib/dialog/DialogButton.svelte"'));
  assert.ok(source.includes("<DialogSurface"));
  assert.ok(source.includes('onDismissRequest={() => (selectedContributor = null)}'));
  assert.ok(source.includes('onDismissRequest={() => (selectedSupporter = null)}'));
  assert.ok(source.includes('message={supporter.supporterSince ? formatDonationDate(supporter.supporterSince) : undefined}'));
  assert.ok(!source.includes("dialog-backdrop"));
  assert.ok(!source.includes('event.key === "Escape"'));
  const dialogSurface = readKbrFile(
    new URL("../apps/desktop/ui/src/lib/dialog/DialogSurface.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(dialogSurface.includes("useBackHandler(() => true, () => onDismissRequest())"));
  assert.ok(dialogSurface.includes("use:modalFocus"));

  resetDom();
  const actions = [];
  const page = () => {
    actions.push("page");
    escape.popEscapeHandler(page);
  };
  const dialog = () => {
    actions.push("dialog");
    escape.popEscapeHandler(dialog);
  };
  escape.pushEscapeHandler(page);
  escape.pushEscapeHandler(dialog);
  try {
    await withControllerAsync(async () => {
      key("Escape", { code: "Escape" });
      await nextTask();
      assert.deepEqual(actions, ["dialog"], "Escape must close the dialog and keep the page");
      await new Promise((resolve) => setTimeout(resolve, 350));
      key("Escape", { code: "Escape" });
      await nextTask();
      assert.deepEqual(actions, ["dialog", "page"], "the next Escape leaves the page");
    });
  } finally {
    escape.popEscapeHandler(dialog);
    escape.popEscapeHandler(page);
  }
});

// KBR-06: Back/Escape with the native player open exits the player before popping app routes.
test("kbr06_controller_back_exits_the_native_player_first", () => {
  const source = readKbrFile(new URL("../apps/desktop/ui/src/App.svelte", import.meta.url), "utf8");
  const back = source.slice(source.indexOf("function controllerBack()"), source.indexOf("const routeIdentities"));
  const guard = back.indexOf("nativePlayerOpen");
  assert.ok(guard >= 0);
  assert.ok(back.slice(guard, guard + 80).includes("playerClose()"));
  assert.ok(back.indexOf("if (downloadsOpen)") > guard);
});

// KBR-02: the resume prompt (`NuvioFloatingPrompt`) is a non-modal dialog, not a focus owner.
test("kbr02_enter_on_a_card_is_not_swallowed_by_the_resume_prompt", () => {
  const body = resetDom();
  const row = shelf("f", 300, 2);
  const resume = h("button", { class: "action" }, [1300, 880, 42, 42]);
  const prompt = h("div", { class: "prompt", role: "dialog", tabindex: "-1" }, [1000, 860, 520, 100], resume);
  body.append(h("main", {}, [80, 0, 1500, 1000], row.section), h("div", { class: "prompt-host" }, null, prompt));
  withController(() => {
    row.cards[0].focus();
    const event = key("Enter", { code: "Enter" });
    assert.equal(event.defaultPrevented, false, "native Enter on the focused card is cancelled");
  });
});

// KBR-05: upstream route focus memory keeps node ids, not DOM nodes. Leaving a Details route
// must let its unmounted screen be garbage-collected (WeakRef + optional data-focus-key).
import v8Kbr from "node:v8";
import vmKbr from "node:vm";

test("kbr05_route_memory_does_not_retain_detached_screens", async () => {
  v8Kbr.setFlagsFromString("--expose-gc");
  const gc = vmKbr.runInNewContext("gc");
  const body = resetDom();
  const main = h("main", {}, [80, 0, 1500, 1000]);
  body.append(main);
  let ref;
  (() => {
    const card = h("button", { class: "card" }, [100, 300, 150, 220]);
    const details = h("div", { class: "details" }, [80, 0, 1500, 1000], card);
    main.append(details);
    spatial.onRouteChanged("kbr05:details:1");
    spatial.noteFocusIn(card);
    const other = h("button", { class: "other" }, [100, 40, 48, 48]);
    main.append(other);
    spatial.onRouteChanged("kbr05:home");
    details.remove();
    spatial.noteFocusIn(other);
    document.activeElement = other;
    ref = new WeakRef(card);
  })();
  await new Promise((resolve) => setTimeout(resolve, 250));
  for (let i = 0; i < 5; i += 1) {
    gc();
    await new Promise((resolve) => setTimeout(resolve, 0));
  }
  assert.equal(ref.deref(), undefined, "the unmounted Details card is still retained by the route memory");
});

// KBR-07: controller X runs a node's secondary action instead of opening its context menu.
test("kbr07_controller_x_clears_search_through_secondary_action", () => {
  const body = resetDom();
  const input = h(
    "input",
    { "data-controller-text-input": "", "data-controller-secondary-action": "true" },
    [100, 100, 300, 40],
  );
  body.append(input);
  let secondary = 0;
  let context = 0;
  input.addEventListener("nuvio-secondary-action", (event) => {
    event.preventDefault();
    secondary += 1;
  });
  input.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    context += 1;
  });
  input.focus();
  withController(() => {
    controller.dispatchControllerEvent({ type: "buttonPressed", button: "x" });
    assert.equal(secondary, 1);
    assert.equal(context, 0);
  });
});
