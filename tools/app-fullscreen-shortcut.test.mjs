import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  installDesktopAppFullscreenShortcut,
  isDesktopAppFullscreenShortcut,
} from "../apps/desktop/ui/src/lib/appFullscreenShortcut.ts";

const key = (code, extra = {}) => ({ type: "keydown", code, metaKey: false, ctrlKey: false, altKey: false, defaultPrevented: false, ...extra });

test("TST-05: F11 and Cmd+Ctrl+F are the app fullscreen shortcut (`isDesktopAppFullscreenShortcut`)", () => {
  assert.equal(isDesktopAppFullscreenShortcut(key("F11")), true);
  assert.equal(isDesktopAppFullscreenShortcut(key("F11", { ctrlKey: true })), true);
  assert.equal(isDesktopAppFullscreenShortcut(key("KeyF", { metaKey: true, ctrlKey: true })), true);
  assert.equal(isDesktopAppFullscreenShortcut(key("KeyF", { metaKey: true, ctrlKey: true, altKey: true })), false);
  assert.equal(isDesktopAppFullscreenShortcut(key("KeyF")), false, "plain F is the player's, not the app's");
  assert.equal(isDesktopAppFullscreenShortcut(key("F11", { type: "keyup" })), false);
});

test("TST-05: the main window listener toggles once and leaves F11 a surface already handled", () => {
  const listeners = [];
  const previous = globalThis.window;
  globalThis.window = {
    addEventListener: (type, listener) => listeners.push([type, listener]),
    removeEventListener: (type, listener) => listeners.splice(listeners.findIndex(([t, l]) => t === type && l === listener), 1),
  };
  try {
    let toggles = 0;
    const uninstall = installDesktopAppFullscreenShortcut(() => toggles++);
    const fire = (event) => { let prevented = false; listeners.forEach(([, l]) => l({ ...event, preventDefault: () => (prevented = true) })); return prevented; };
    assert.equal(fire(key("F11")), true);
    assert.equal(toggles, 1);
    fire(key("F11", { defaultPrevented: true }));
    assert.equal(toggles, 1, "the trailer player handled it first");
    fire(key("KeyA"));
    assert.equal(toggles, 1);
    uninstall();
    assert.equal(listeners.length, 0);
  } finally {
    globalThis.window = previous;
  }
});

test("TST-05: SessionRoot installs the shortcut for the whole app", () => {
  const root = readFileSync(new URL("../apps/desktop/ui/src/SessionRoot.svelte", import.meta.url), "utf8");
  assert.match(root, /installDesktopAppFullscreenShortcut\(\(\) => void playerToggleFullscreen\(\)\)/);
});
