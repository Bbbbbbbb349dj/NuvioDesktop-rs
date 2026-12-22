// Addons manager and Profiles UI audit (2026-12-18, APU-01..APU-10): regression tests.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { addonDisplayTitle } from "../apps/desktop/ui/src/lib/addonDisplayTitle.ts";

const read = (path) => readFileSync(new URL(`../apps/desktop/${path}`, import.meta.url), "utf8");
const addonsPage = read("ui/src/views/settings/AddonsPage.svelte");
const deepLinks = read("ui/src/lib/deepLinks.svelte.ts");
const app = read("ui/src/App.svelte");
const cloud = read("ui/src/lib/cloud.svelte.ts");
const api = read("src-tauri/src/api.rs");

const block = (source, start) => source.slice(source.indexOf(start), source.indexOf("\n  }\n", source.indexOf(start)));

test("APU-01: Refresh leaves the state and the failure to the card, never to the form message", () => {
  const refresh = block(addonsPage, "async function refreshAddon(");
  assert.doesNotMatch(refresh, /addonsError/);
  assert.match(addonsPage, /onCloudChange\(\["addons", "addonState"\]/);
  assert.match(cloud, /listen<\{ manifests: boolean \}>\("addons-state"/);
  // The shell lays `isRefreshing`/`errorMessage` over the stored list.
  assert.match(api, /pub fn addon_list\(state: ActiveApi\)[^}]*state\.addon_list\(\)/);
});

test("APU-02: the app content start runs AddonRepository.initialize (manifests fetched again)", () => {
  assert.match(app, /void addonInitialize\(\)/);
  assert.match(api, /pub fn addon_initialize\(/);
  assert.match(api, /if !state\.mark_addons_initialized\(\)/);
});

test("APU-03/APU-05: install checks come before any request and errors are i18n keys", () => {
  const inspect = api.slice(api.indexOf("pub async fn addon_inspect("), api.indexOf("Ok(AddonInspection"));
  const order = ["ensure_own_addons()", "ensure_not_installed(&url)", "fetch_manifest(&url"].map((part) => inspect.indexOf(part));
  assert.ok(order.every((index) => index >= 0), "all three steps present");
  assert.deepEqual([...order].sort((a, b) => a - b), order);
  assert.doesNotMatch(api, /This profile uses primary addons\./);
  assert.match(deepLinks, /"addon_already_installed", "profile_primary_addons_required"/);
  // List actions refused for a profile that uses the primary addons stay silent.
  assert.match(block(addonsPage, "async function runAddonAction("), /!== "profile_primary_addons_required"/);
});

test("APU-04: displayTitle", () => {
  const manifest = { name: "Example" };
  const url = "https://host.invalid/path/manifest.json?token=abc";
  assert.equal(addonDisplayTitle({ manifestUrl: url, userSetName: null, manifest: null }, "Addon"), "manifest.json");
  assert.equal(addonDisplayTitle({ manifestUrl: "https://host.invalid/", userSetName: null, manifest: null }, "Addon"), "Addon");
  assert.equal(addonDisplayTitle({ manifestUrl: url, userSetName: null, manifest }, "Addon"), "Example");
  assert.equal(addonDisplayTitle({ manifestUrl: url, userSetName: "Mine", manifest }, "Addon"), "Mine");
  assert.equal(addonDisplayTitle({ manifestUrl: url, userSetName: "  ", manifest }, "Addon"), "Example");
  assert.equal(addonDisplayTitle({ manifestUrl: url, userSetName: "Example", manifest }, "Addon"), "Example");
});

test("APU-06: deep-linked installs use toasts and leave the URL field alone", () => {
  const install = deepLinks.slice(deepLinks.indexOf("export async function installAddonFromDeepLink"));
  assert.match(install, /showToast\(t\("addons_modal_checking_title"\)\)/);
  assert.match(install, /showToast\(t\("addons_modal_success_message"/);
  assert.match(install, /showToast\(addonErrorText\(failure\)\)/);
  assert.match(install, /pendingTrackingConsent\.manifest = inspection\.manifest/);
  assert.doesNotMatch(addonsPage, /pendingAddonInstall/);
  assert.match(app, /void installAddonFromDeepLink\(link\.manifestUrl\)/);
});

test("APU-07: the consent checkbox has no 48 dp minimum target", () => {
  const rule = addonsPage.slice(addonsPage.indexOf(".consent-checkbox {"), addonsPage.indexOf("}", addonsPage.indexOf(".consent-checkbox {")));
  assert.match(rule, /margin: 3px;/);
});

const selection = read("ui/src/views/ProfileSelectionScreen.svelte");
const editor = read("ui/src/views/ProfileEditScreen.svelte");

test("APU-08: Manage Profiles fades in after 300 ms", () => {
  assert.match(selection, /animation: card-fade 500ms cubic-bezier\(0\.4, 0, 0\.2, 1\) 300ms both;/);
});

test("APU-09: member background picker follows ProfileBackgroundPicker", () => {
  // Three stops: lerp(surface, accent, 0.3), lerp(background, accent, 0.14), background.
  assert.match(editor, /color-mix\(in srgb, var\(--nuvio-surface\) 70%, \$\{accent\}\), color-mix\(in srgb, var\(--nuvio-bg\) 86%, \$\{accent\}\), var\(--nuvio-bg\)\)/);
  assert.doesNotMatch(editor, /Icon name="check" size=\{15\}/);
  const check = editor.slice(editor.indexOf(".background-check {"), editor.indexOf("}", editor.indexOf(".background-check {")));
  assert.match(check, /right: 0;\s+bottom: 0;/);
  const item = editor.slice(editor.indexOf(".background-item {"), editor.indexOf("}", editor.indexOf(".background-item {")));
  assert.match(item, /color: var\(--nuvio-text-muted\);/);
  assert.match(item, /font-size: calc\(15px \* var\(--nuvio-font-scale\)\);\s+line-height: calc\(22px \* var\(--nuvio-font-scale\)\);/);
});

test("Local addon mutations emit addons-state with manifests=true so Home and Search refresh live", () => {
  for (const fnName of [
    "pub async fn addon_install(",
    "pub fn addon_set_enabled(",
    "pub fn addon_rename(",
    "pub fn addon_remove(",
    "pub fn addon_reorder(",
  ]) {
    const start = api.indexOf(fnName);
    assert.ok(start >= 0, `${fnName} not found`);
    const end = api.indexOf("\n}\n", start);
    const body = api.slice(start, end);
    assert.match(body, /emit_addons_state\(&app, true\);/, `${fnName} must emit addons-state(manifests=true)`);
  }
  const notifyBlock = cloud.slice(cloud.indexOf("export function notifyLocalAddonsChange()"));
  assert.match(notifyBlock, /cloudRevision\.addons \+= 1;/);
});
