import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { showsTabNavigation } from "../apps/desktop/ui/src/lib/appChrome.ts";

// MainAppContent.kt:1407-1413,1828-1834: Calendar is a pushed route outside MainTabsDestination,
// so the desktop sidebar/top navigation is not rendered; Home/Search/Library/Settings are tabs.
test("calendar_hides_tab_navigation_like_a_pushed_destination", () => {
  assert.equal(showsTabNavigation({ detailsSelected: false, catalogOpen: false, route: "home" }), true);
  assert.equal(showsTabNavigation({ detailsSelected: false, catalogOpen: false, route: "search" }), true);
  assert.equal(showsTabNavigation({ detailsSelected: false, catalogOpen: false, route: "library" }), true);
  assert.equal(showsTabNavigation({ detailsSelected: false, catalogOpen: false, route: "settings" }), true);
  assert.equal(showsTabNavigation({ detailsSelected: false, catalogOpen: false, route: "calendar" }), false);
  assert.equal(showsTabNavigation({ detailsSelected: true, catalogOpen: false, route: "home" }), false);
  assert.equal(showsTabNavigation({ detailsSelected: false, catalogOpen: true, route: "library" }), false);
});

test("app_shell_hides_sidebar_and_navbar_on_calendar_and_keeps_back", () => {
  const source = readFileSync(new URL("../apps/desktop/ui/src/App.svelte", import.meta.url), "utf8");
  assert.ok(source.includes('from "./lib/appChrome"'));
  assert.ok(source.includes("showsTabNavigation({"));
  // Sidebar/NavBar only render on tabs routes; Calendar keeps its back handler and content.
  const tabChrome = source.slice(source.indexOf("{#if !onTabsRoute}"), source.indexOf("{#if themeError}"));
  assert.ok(tabChrome.includes("{:else if useSidebar}"));
  assert.ok(tabChrome.includes("<Sidebar"));
  assert.ok(tabChrome.includes("<NavBar"));
  assert.ok(source.includes('if (route === "calendar")'));
  assert.ok(source.includes('navigate("library")'));
  // Content start padding follows onTabsRoute, so Calendar is full width.
  const start = source.slice(source.indexOf("const contentStart"), source.indexOf("const screenKey"));
  assert.ok(start.includes("onTabsRoute && useSidebar"));
});
