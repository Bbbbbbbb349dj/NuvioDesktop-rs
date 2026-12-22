// Close to the Windows system tray (UPS-01, NuvioDesktop `1e3982b6a`, PR #1221): the row, the
// search entry and the menu texts. The rule that hides the window is tested in `tray.rs`.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const english = JSON.parse(read("apps/desktop/ui/public/i18n/en.json"));

globalThis.$state = (value) => value;
globalThis.trayTest = { strings: english, calls: [], answer: null };
const stubs = {
  "./i18n.svelte": "export const t = (key) => globalThis.trayTest.strings[key] ?? key;",
  "./api":
    "const call = (...args) => { globalThis.trayTest.calls.push(args); return Promise.resolve(globalThis.trayTest.answer); };" +
    "export const desktopTraySetCloseToTray = (enabled) => call('set', enabled);" +
    "export const desktopTraySetLabels = (open, quit) => call('labels', open, quit);",
};
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier in stubs) {
      return { url: `data:text/javascript,${encodeURIComponent(stubs[specifier])}`, shortCircuit: true };
    }
    try {
      return nextResolve(specifier, context);
    } catch (error) {
      if (specifier.startsWith(".")) return nextResolve(`${specifier}.ts`, context);
      throw error;
    }
  },
});
const { settingsSearchEntries } = await import("../apps/desktop/ui/src/lib/settingsSearch.ts");
const { desktopTray, setCloseToTray, syncDesktopTrayLabels } = await import(
  "../apps/desktop/ui/src/lib/desktopTray.svelte.ts"
);

const search = (closeToTraySupported) =>
  settingsSearchEntries({
    switchProfileAvailable: true,
    usenetSupported: true,
    closeToTraySupported,
    signOutAvailable: true,
  });

test("the texts are upstream's", () => {
  assert.equal(english.settings_advanced_section_window_behavior, "WINDOW BEHAVIOR");
  assert.equal(english.settings_advanced_close_to_tray, "Close to system tray");
  assert.equal(
    english.settings_advanced_close_to_tray_description,
    "Keep Nuvio running in the Windows system tray when you close its window.",
  );
  assert.equal(english.desktop_tray_open, "Open Nuvio");
  assert.equal(english.desktop_tray_quit, "Quit Nuvio");
});

test("settings search finds the switch only where there is a tray, after Remember Last Profile", () => {
  const keys = search(true).map((entry) => entry.key);
  assert.equal(keys.indexOf("desktop-close-to-tray"), keys.indexOf("remember-last-profile") + 1);
  const entry = search(true).find(({ key }) => key === "desktop-close-to-tray");
  assert.equal(entry.title, "Close to system tray");
  assert.equal(entry.section, "WINDOW BEHAVIOR");
  assert.ok(!search(false).some(({ key }) => key === "desktop-close-to-tray"));
});

test("Window behavior is the first section of Advanced and needs a tray", () => {
  const page = read("apps/desktop/ui/src/views/settings/AdvancedPage.svelte");
  const markup = page.slice(page.indexOf("</script>"));
  const sections = [...markup.matchAll(/section-label">\{t\("([a-z_]+)"\)/g)].map((match) => match[1]);
  assert.deepEqual(sections.slice(0, 2), [
    "settings_advanced_section_window_behavior",
    "settings_advanced_section_startup",
  ]);
  assert.match(markup, /\{#if desktopTray\.supported\}\s*<section class="settings-section">\s*<h3 class="section-label">\{t\("settings_advanced_section_window_behavior"\)/);
});

test("the switch shows what the shell answers, so an icon that cannot be shown leaves it off", async () => {
  trayTest.answer = { supported: true, closeToTray: true };
  await syncDesktopTrayLabels(english.desktop_tray_open, english.desktop_tray_quit);
  assert.deepEqual(trayTest.calls.at(-1), ["labels", "Open Nuvio", "Quit Nuvio"]);
  assert.deepEqual({ ...desktopTray }, { supported: true, closeToTray: true });

  trayTest.answer = { supported: true, closeToTray: false };
  await setCloseToTray(true);
  assert.deepEqual(trayTest.calls.at(-1), ["set", true]);
  assert.equal(desktopTray.closeToTray, false);
});
