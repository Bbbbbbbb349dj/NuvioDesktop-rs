import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { withDuplicateSafeKeys } from "../apps/desktop/ui/src/lib/search/duplicateSafeKeys.ts";

const view = readFileSync(new URL("../apps/desktop/ui/src/views/SearchView.svelte", import.meta.url), "utf8");
const chip = readFileSync(new URL("../apps/desktop/ui/src/lib/NuvioDropdownChip.svelte", import.meta.url), "utf8");

test("SRC-01: repeated keys get #occurrence, unique keys stay as they are", () => {
  const keys = withDuplicateSafeKeys(["a", "b", "a", "c", "a"], (entry) => entry).map((entry) => entry.key);
  assert.deepEqual(keys, ["a#0", "b", "a#1", "c", "a#2"]);
  assert.equal(new Set(keys).size, keys.length);
});

test("SRC-01: search sections and dropdown options are keyed without duplicates", () => {
  assert.match(view, /withDuplicateSafeKeys\(displaySections/);
  assert.doesNotMatch(view, /\{#each displaySections as section \(section\.key\)\}/);
  assert.match(chip, /\{#each options as option, index \(index\)\}/);
});

test("SRC-02: search and Discover state lives in the module script and is reused by request key", async () => {
  const { canReuseRequestState } = await import("../apps/desktop/ui/src/lib/search/searchState.ts");
  assert.equal(canReuseRequestState(false, "k", "k"), true);
  assert.equal(canReuseRequestState(true, "k", "k"), false);
  assert.equal(canReuseRequestState(false, "k", null), false);
  const moduleScript = view.slice(0, view.indexOf('<script lang="ts">'));
  for (const name of ["query", "lastRequestedQuery", "sections", "discoverItems", "selectedGenre", "nextSkip"]) {
    assert.match(moduleScript, new RegExp(`let ${name} = \\$state`), `${name} must outlive the component`);
  }
  // Leaving the screen must not cancel the running requests (`SearchRepository` jobs outlive it).
  const destroy = view.slice(view.indexOf("onDestroy(() => {"), view.indexOf("});", view.indexOf("onDestroy(() => {")));
  assert.doesNotMatch(destroy, /cancelSearchRequests|discoverGeneration/);
});

test("SRC-03: Discover loads more while at most three rows lie below the window, without scrolling", async () => {
  const { shouldLoadMoreDiscover } = await import("../apps/desktop/ui/src/lib/search/searchState.ts");
  const base = { viewportBottom: 900, canLoadMore: true, isLoading: false };
  // 2560×1440-like first page: every row visible.
  assert.equal(shouldLoadMoreDiscover({ ...base, rowTops: [284, 625] }), true);
  assert.equal(shouldLoadMoreDiscover({ ...base, rowTops: [284, 625, 966, 1307, 1648] }), true);
  assert.equal(shouldLoadMoreDiscover({ ...base, rowTops: [284, 625, 966, 1307, 1648, 1989] }), false);
  assert.equal(shouldLoadMoreDiscover({ ...base, rowTops: [284], isLoading: true }), false);
  assert.equal(shouldLoadMoreDiscover({ ...base, rowTops: [284], canLoadMore: false }), false);
  assert.doesNotMatch(view, /rowHeight \* 4/);
});

test("SRC-04: the no-sources state uses the upstream strings", () => {
  assert.doesNotMatch(view, /No active sources|Enable at least one addon with catalogs to search/);
  assert.equal(view.match(/t\("home_empty_no_sources_title"\)/g)?.length, 2);
  assert.equal(view.match(/t\("search_empty_no_sources_message"\)/g)?.length, 2);
});

test("SRC-05: server targets are loaders: failures and empty results are kept, not swallowed", () => {
  assert.match(view, /function serverResult\(section: ServerSearchSection\): SearchResult/);
  assert.match(view, /if \(section\.error\) return \{ error: serverFailureText\(section\.error\)/);
  assert.match(view, /t\("search_error_no_results_for_catalog", title\)/);
  assert.doesNotMatch(view, /return \[\] as ServerSearchSection\[\]/);
  const search = readFileSync(new URL("../apps/desktop/src-tauri/src/servers_search.rs", import.meta.url), "utf8");
  assert.match(search, /pub error: Option<String>/);
  assert.doesNotMatch(search, /if items\.is_empty\(\) \{\s*return Ok\(None\);/);
});

test("SRC-06: server search sections are not filtered for unreleased titles", () => {
  const server = view.slice(view.indexOf("function serverResult"), view.indexOf("/** `SearchRepository.search`"));
  assert.doesNotMatch(server, /releasedOnly/);
});

test("SRC-07: cloud addon/Home changes, the network coming back and pending manifests are followed", () => {
  assert.match(view, /onCloudChange\(\["addons", "home"\], \(\) => void reloadSources\(\)\)/);
  assert.match(view, /if \(normalizedQuery\) void search\(normalizedQuery, true\);\s*else void refreshDiscover\(true\);/);
  assert.match(view, /\(discoverLoading \|\| hasPendingManifests\(enabledAddons\(\)\)\) && discoverItems\.length === 0/);
});

test("SRC-08: the empty-catalog failure is translated", () => {
  assert.doesNotMatch(view, /`No search results returned for/);
  assert.match(view, /t\("search_error_no_results_for_catalog", catalog\.name\)/);
});

test("SRC-09: recent searches keep the upstream spacers", () => {
  assert.match(view, /\.recent \{[^}]*padding: 4px 16px 14px;/);
  assert.match(view, /\.recent-title \{\s*margin: 0 0 8px;/);
});

test("SRC-10: recent-search rows are not keyboard targets on desktop", () => {
  const recent = view.slice(view.indexOf('<div class="recent"'), view.indexOf("<!-- `discoverContent` -->"));
  assert.equal(recent.match(/tabindex="-1"/g)?.length, 2);
  assert.equal(recent.match(/data-nav-skip/g)?.length, 2);
});
