// List management parity against upstream NuvioDesktop 9419c682c (`TrackingListPickerDialog.kt`,
// `Dialog.kt`, `LibraryListManagementButton.kt`, `LibraryListManagementDialog.kt`,
// `LibraryListEditor.kt`, `LibraryListRows.kt`, `LibraryListManagementController.kt`;
// audit docs/audits/2026-12-18-list-management.md, LST-01..LST-13). Measured in headless Edge by
// tools/review-lists-chromium.mjs.
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ui = path.join(root, "apps/desktop/ui/src");
const read = (file) => fs.readFileSync(path.join(ui, file), "utf8");
const manager = () => read("lib/LibraryListManagementDialog.svelte");
const picker = () => read("lib/TrackingListPickerDialog.svelte");

/** The CSS block of `selector` (first match). */
function rule(source, selector) {
  const from = source.indexOf(`${selector} {`);
  assert.notEqual(from, -1, `missing ${selector}`);
  return source.slice(from, source.indexOf("}", from));
}

test("LST-01: Manage Lists is a NuvioModalBottomSheet with the sheet content column", () => {
  const source = manager();
  assert.match(source, /<NuvioModalBottomSheet label=\{titleLabel\(\)\} onDismissRequest=\{onClose\}>/);
  assert.doesNotMatch(source, /DialogSurface/);
  const content = rule(source, ".sheet-content");
  assert.match(content, /gap: 12px;/);
  assert.match(content, /max-height: 640px;/);
  assert.match(content, /padding: 0 20px 20px;/);
});

test("LST-02: the picker list and loading box are a fixed 280 dp", () => {
  const source = picker();
  assert.match(rule(source, "  .options"), /height: 280px;/);
  assert.doesNotMatch(rule(source, "  .options"), /max-height/);
  assert.match(rule(source, "  .loading"), /\n    height: 280px;/);
});

test("LST-03: the editor has an outlined name field and icon privacy options", () => {
  const source = manager();
  assert.match(source, /<label for=\{nameFieldId\}>\{t\("library_list_name"\)\}<\/label>/);
  assert.match(rule(source, "  .field input"), /height: 56px;/);
  assert.match(rule(source, "  .field input"), /border-radius: 12px;/);
  assert.match(rule(source, "  .field input"), /background: var\(--nuvio-surface-card\);/);
  assert.match(source, /<Icon name=\{PRIVACY_ICONS\[privacy\]\} size=\{20\} \/>/);
  assert.match(source, /PRIVATE: "lock", PUBLIC: "public"/);
  const option = rule(source, "  .privacy-option");
  assert.match(option, /justify-content: flex-start;/);
  assert.match(option, /gap: 10px;/);
  assert.match(option, /color: var\(--nuvio-text-muted\);/);
  assert.match(rule(source, "  .editor"), /gap: 20px;/);
  assert.match(rule(source, "  .privacy-field"), /gap: 10px;/);
});

test("LST-04: list rows and the empty state draw the ListAlt icon", () => {
  const source = manager();
  assert.match(source, /<Icon name="listAlt" size=\{24\} className="list-icon" \/>/);
  assert.match(source, /<Icon name="listAlt" size=\{36\} \/>/);
  const row = rule(source, "  .list-row");
  assert.match(row, /padding: 16px;/);
  assert.match(row, /gap: 14px;/);
  assert.match(row, /background: var\(--nuvio-surface-card\);/);
  assert.match(rule(source, "  .list-title"), /font-size: calc\(16px \* var\(--nuvio-font-scale\)\);/);
  assert.match(rule(source, "  .list-privacy"), /color: var\(--nuvio-text-muted\);/);
  assert.match(rule(source, "  .empty-lists"), /color: var\(--nuvio-text-muted\);/);
});

test("LST-07: picker titles use the upstream resources for the local statuses, Trakt watchlist and Simkl", () => {
  const helper = read("lib/library/trackingMembership.ts");
  for (const [key, resource] of [
    ['"local:status:watching"', "library_status_watching"],
    ['"local:status:plantowatch"', "library_status_plan_to_watch"],
    ['"local:status:hold"', "library_status_on_hold"],
    ['"local:status:completed"', "library_status_completed"],
    ['"local:status:dropped"', "library_status_dropped"],
    ['"trakt:watchlist"', "trakt_watchlist"],
    ['"simkl:status:watching"', "library_status_watching"],
    ['"simkl:status:plantowatch"', "library_status_plan_to_watch"],
    ['"simkl:status:hold"', "library_status_on_hold"],
    ['"simkl:status:completed"', "library_status_completed"],
    ['"simkl:status:dropped"', "library_status_dropped"],
  ]) {
    assert.ok(helper.includes(`${key}: "${resource}"`), `${key} -> ${resource}`);
  }
  // Upstream PR #3021: sources are titled, the tabs are not prefixed.
  assert.match(picker(), /text=\{trackingTabTitle\(tab\)\}/);
  assert.match(picker(), /providerName \?\? t\("library_title"\)/);
  const en = JSON.parse(fs.readFileSync(path.join(root, "apps/desktop/ui/public/i18n/en.json"), "utf8"));
  for (const resource of ["library_title", "trakt_watchlist", "tracking_list_status_rewritten"]) {
    assert.ok(en[resource], `missing ${resource}`);
  }
});

test("LST-08: MDBList list errors are i18n keys shown with t()", () => {
  const rust = fs.readFileSync(path.join(root, "apps/desktop/src-tauri/src/mdblist_library.rs"), "utf8");
  assert.equal((rust.match(/map_err\(list_failure\)/g) ?? []).length, 3);
  assert.match(rust, /error\.message_resource\(\)\.to_string\(\)/);
  assert.match(manager(), /if \(message !== ""\) return t\(message\);/);
});

test("LST-09: the picker and toggleSaved show the status rewrite toast", () => {
  assert.match(picker(), /showTrackingMembershipRewriteFeedback\(rewrites\);/);
  const api = read("lib/api.ts");
  assert.match(api, /invoke<LibraryAddResult>\("library_add"/);
  assert.match(api, /invoke<MembershipResolution\[\]>\("library_apply_membership"/);
  const helper = read("lib/library/trackingMembership.ts");
  assert.match(helper, /"tracking_list_status_rewritten",\s*providerName,\s*statusTitle\(rewrite\.resolvedListKey\),\s*statusTitle\(rewrite\.requestedListKey\)/);
});

test("LST-13: Manage Lists reloads its tabs and follows the management context", () => {
  const source = manager();
  assert.match(source, /for \(const event of \["library-changed", "cloud-sync", "mdblist-auth-changed"\]\)/);
  assert.match(source, /result\.context === null \|\| \(context !== undefined && result\.context !== context\)/);
  assert.match(source, /String\(failure\) === LIBRARY_LIST_CONTEXT_CHANGED/);
  const rust = fs.readFileSync(path.join(root, "apps/desktop/src-tauri/src/mdblist_library.rs"), "utf8");
  assert.equal((rust.match(/check_context\(app, api, context\)\?;/g) ?? []).length, 3);
  assert.match(rust, /if error\.is_cancelled\(\) \{\s*return LIST_CONTEXT_CHANGED\.to_string\(\);/);
});

test("LST-05: Manage Lists buttons and header follow LibraryListManagementDialog", () => {
  const source = manager();
  assert.doesNotMatch(source, /DialogButton/);
  assert.equal((source.match(/<NuvioPrimaryButton/g) ?? []).length, 2);
  assert.match(source, /<Icon name="arrowBack" size=\{24\} \/>/);
  assert.match(source, /<Icon name="roundedClose" size=\{24\} \/>/);
  assert.match(source, /<Icon name="roundedDeleteOutline" size=\{24\} \/>/);
  assert.match(rule(source, "  .icon-button"), /width: 48px;/);
  assert.match(rule(source, "  .icon-button.close"), /color: var\(--nuvio-text-muted\);/);
  assert.match(rule(source, "  .text-button"), /color: var\(--nuvio-accent\);/);
  assert.match(rule(source, "  .danger-button"), /min-height: 52px;/);
  assert.match(rule(source, "  .delete-actions"), /align-items: flex-start;/);
  assert.match(rule(source, "  .delete-message"), /font-size: calc\(15px \* var\(--nuvio-font-scale\)\);/);
  assert.match(rule(source, "  .error-message"), /font-size: calc\(14px \* var\(--nuvio-font-scale\)\);/);
  const primary = read("lib/NuvioPrimaryButton.svelte");
  assert.match(primary, /height: 52px;/);
  assert.match(primary, /font-size: calc\(16px \* var\(--nuvio-font-scale\)\);/);
  assert.doesNotMatch(primary, /LoadingIndicator/);
});

test("LST-06: picker options are DialogOptions; subtitle, error and loading texts", () => {
  const source = picker();
  // Upstream PR #3021: a list of one selection group is a radio button.
  assert.match(source, /<DialogOption\s+text=\{trackingTabTitle\(tab\)\}[\s\S]*?enabled=\{!busy\}\s+role=\{tab\.selectionGroup !== null \? "radio" : "checkbox"\}/);
  assert.doesNotMatch(source, /message=\{t\("compose_tracking_list_picker_subtitle"\)\}/);
  assert.match(rule(source, "  .subtitle"), /color: var\(--nuvio-text-muted\);/);
  assert.match(rule(source, "  .error"), /font-size: calc\(12px \* var\(--nuvio-font-scale\)\);/);
  assert.match(rule(source, "  .loading"), /color: var\(--nuvio-text-muted\);/);
  const option = read("lib/dialog/DialogOption.svelte");
  assert.match(option, /disabled=\{!enabled\}/);
  assert.match(option, /\.option:disabled \.option-label \{\s*color: rgb\(150 156 163 \/ 38%\);/);
});

test("LST-10: the picker stays under the removal confirmation, not pending", () => {
  const source = picker();
  assert.match(source, /\{#if request\}/);
  assert.doesNotMatch(source, /\{#if request && !removalConfirmation\.pending\}/);
  assert.match(source, /const busy = \$derived\(pending && removalConfirmation\.pending === null\);/);
  const app = read("App.svelte");
  assert.ok(
    app.indexOf("<TrackingListPickerDialog />") < app.indexOf("<TrackingMembershipRemovalConfirmationHost />"),
    "the confirmation must draw over the picker",
  );
});

test("LST-11: the picker opens on the destinations taken before it shows", () => {
  const opener = read("lib/listPicker.svelte.ts");
  assert.match(opener, /tabs = await libraryListTabs\(item\);/);
  assert.match(opener, /libraryListPicker\.request = \{ item, tabs, onSaved \};/);
  assert.match(picker(), /const openingTabs = current\.tabs \?\? \[\];/);
  // "Manage Lists" on a poster (upstream PR #3021).
  assert.match(read("lib/PosterActionsHost.svelte"), /void openListPickerForItem\(target\.libraryItem \?\? item\)/);
});

test("LST-12: the hover preview Save button has no long press", () => {
  const source = read("lib/home/HomePosterHoverPreview.svelte");
  assert.doesNotMatch(source, /posterLongPress|openListPicker|chooseList/);
});
