import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../apps/desktop/ui/src/${path}`, import.meta.url), "utf8");

// Destructive-ops audit DEL-01: CollectionManagementScreen.kt:139,207-226 asks before deleting a
// collection (NuvioStatusModal `collections_delete_title` / `collections_delete_message`,
// destructive Delete + Cancel); the row's delete action only opens it.
test("collection_delete_asks_for_confirmation", () => {
  const page = read("views/settings/CollectionsPage.svelte");
  assert.ok(page.includes('title={t("collections_delete_title")}'));
  assert.ok(page.includes('t("collections_delete_message", deleteCandidate.title)'));
  assert.ok(page.includes("onclick={() => (deleteCandidate = col)}"));
  assert.ok(!page.includes("deleteEditingCollection"));
});

// Destructive-ops audit DEL-04: the port-only "Import now" replaces the profile's addon list and
// settings, so it opens a destructive confirmation before `legacy_import(apply = true)`.
test("legacy_import_asks_before_replacing_addons_and_settings", () => {
  const page = read("views/settings/AdvancedPage.svelte");
  assert.ok(!/onclick=\{\(\) => scanLegacy\(true\)\}/.test(page));
  assert.ok(page.includes("onclick={() => (confirmImport = true)}"));
  const modal = page.slice(page.indexOf("{#if confirmImport}"));
  assert.ok(modal.includes("<NuvioStatusModal"));
  assert.ok(modal.includes("destructive"));
  assert.ok(modal.includes("void scanLegacy(true)"));
  assert.ok(modal.includes('dismissText={t("action_cancel")}'));
});
