// TST-19: re-selecting the active root tab matches upstream `handleRootTabClick`
// (`MainAppContent.kt:450-465`, `HomeScreen.kt:202-208`, `SearchScreen.kt:147-152`,
// `LibraryScreen.kt:286-291`, `SettingsScreen.kt:409-417,1109-1113`).
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import {
  resolveRootTabClick,
  resolveSettingsRootAction,
} from "../apps/desktop/ui/src/lib/tabReselect.ts";

const root = resolve(import.meta.dirname, "..");
const ui = join(root, "apps/desktop/ui/src");

test("resolveRootTabClick matches upstream handleRootTabClick for every tab", () => {
  assert.equal(resolveRootTabClick("home", "home", true), "homeScrollToTop");
  assert.equal(resolveRootTabClick("search", "search", true), "searchReselect");
  assert.equal(resolveRootTabClick("library", "library", true), "libraryScrollToTop");
  assert.equal(resolveRootTabClick("settings", "settings", true), "settingsRootAction");

  // Switching to a different tab always switches rather than reselecting.
  assert.equal(resolveRootTabClick("home", "search", true), "switch");
  assert.equal(resolveRootTabClick("search", "home", true), "switch");
  assert.equal(resolveRootTabClick("library", "settings", true), "switch");
  assert.equal(resolveRootTabClick("settings", "home", true), "switch");

  // When tabs route is covered (Details/Catalog/Streams overlay), clicking switches instead of reselecting.
  assert.equal(resolveRootTabClick("home", "home", false), "switch");
  assert.equal(resolveRootTabClick("search", "search", false), "switch");
  assert.equal(resolveRootTabClick("library", "library", false), "switch");
  assert.equal(resolveRootTabClick("settings", "settings", false), "switch");
});

test("resolveSettingsRootAction navigates back on sub-pages or active search, else scrolls to top", () => {
  assert.equal(resolveSettingsRootAction("root", ""), "scrollToTop");
  assert.equal(resolveSettingsRootAction("root", "theme"), "back");
  assert.equal(resolveSettingsRootAction("root", " "), "back");
  assert.equal(resolveSettingsRootAction("appearance", ""), "back");
  assert.equal(resolveSettingsRootAction("addons", ""), "back");
  assert.equal(resolveSettingsRootAction("playbackVideo", "hdr"), "back");
});

test("App, SearchView, SettingsView, Sidebar and NavBar wire tab reselect 1:1", () => {
  const app = readFileSync(join(ui, "App.svelte"), "utf8");
  const search = readFileSync(join(ui, "views/SearchView.svelte"), "utf8");
  const settings = readFileSync(join(ui, "views/SettingsView.svelte"), "utf8");
  const sidebar = readFileSync(join(ui, "lib/Sidebar.svelte"), "utf8");
  const navBar = readFileSync(join(ui, "lib/NavBar.svelte"), "utf8");

  assert.match(app, /resolveRootTabClick\(route, next, tabsActive\)/);
  assert.match(app, /action === "homeScrollToTop" \|\| action === "libraryScrollToTop"/);
  assert.match(app, /action === "searchReselect"[\s\S]*requestSearchFocus\(\)[\s\S]*window\.scrollTo\(\{ top: 0, behavior: "smooth" \}\)/);
  assert.match(app, /action === "settingsRootAction"[\s\S]*settingsRootActionCount \+= 1/);
  assert.match(app, /rootActionCount=\{settingsRootActionCount\}/);

  assert.match(search, /inputElement\?\.focus\(\{ preventScroll: true \}\)/);
  assert.match(settings, /resolveSettingsRootAction\(page, searchQuery\)/);
  assert.match(settings, /paneElement\?\.scrollTo\(\{ top: 0, behavior: "smooth" \}\)/);

  // Both Sidebar and TopBar route all clicks (including active tab clicks) through onNavigate -> navigateTab.
  assert.match(app, /<Sidebar[^>]*onNavigate=\{navigateTab\}/);
  assert.match(app, /<NavBar[\s\S]*?onNavigate=\{navigateTab\}/);
  assert.match(sidebar, /onclick=\{\(\) => selectTab\(item\.route\)\}/);
  assert.match(navBar, /if \(route\) onItemClick\(route\);/);
});
