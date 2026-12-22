import test from "node:test";
import assert from "node:assert/strict";
import {
  HOME_CATALOG_FETCH_BATCH_SIZE,
  forEachWithSlots,
  prioritizeHomeDefinitions,
} from "../apps/desktop/ui/src/lib/home/homeCatalogLoad.ts";

const pref = (order, enabled = true, heroSourceEnabled = false) => ({ order, enabled, heroSourceEnabled });

test("HOME-01: every definition is kept, in stored order, rows and hero sources first", () => {
  const definitions = ["a", "b", "c", "d", "e"].map((key) => ({ key }));
  const preferences = new Map([
    ["a", pref(3)],
    ["b", pref(0, false)],
    ["c", pref(1, false, true)],
    ["d", pref(2)],
  ]);
  const keys = (heroEnabled) =>
    prioritizeHomeDefinitions(definitions, preferences, heroEnabled).map((d) => d.key);
  // `e` has no preference: kept as a priority definition, after the stored orders.
  assert.deepEqual(keys(true), ["c", "d", "a", "e", "b"]);
  assert.deepEqual(keys(false), ["d", "a", "e", "b", "c"]);
});

test("HOME-01: more than ten catalogs all load, four at a time", async () => {
  assert.equal(HOME_CATALOG_FETCH_BATCH_SIZE, 4);
  const items = Array.from({ length: 14 }, (_, index) => index);
  let running = 0;
  let peak = 0;
  const done = [];
  await forEachWithSlots(items, HOME_CATALOG_FETCH_BATCH_SIZE, async (item) => {
    running += 1;
    peak = Math.max(peak, running);
    await new Promise((resolve) => setTimeout(resolve, item === 0 ? 30 : 5));
    running -= 1;
    done.push(item);
  });
  assert.equal(done.length, 14);
  assert.equal(peak, 4);
  // The slow first catalog does not hold back the others.
  assert.notEqual(done[0], 0);
});

test("HOME-02: first rows together, then every eight, then once for the hero sources", async () => {
  const { shouldPublishHomeRows } = await import("../apps/desktop/ui/src/lib/home/homeCatalogLoad.ts");
  const base = { firstRowsReady: false, firstRowsPublished: false, finishedSincePublish: 1, heroSourcesResolved: false, heroSourcesPublished: false };
  assert.equal(shouldPublishHomeRows(base), false);
  assert.equal(shouldPublishHomeRows({ ...base, firstRowsReady: true }), true);
  const after = { ...base, firstRowsReady: true, firstRowsPublished: true };
  assert.equal(shouldPublishHomeRows({ ...after, finishedSincePublish: 7 }), false);
  assert.equal(shouldPublishHomeRows({ ...after, finishedSincePublish: 8 }), true);
  assert.equal(shouldPublishHomeRows({ ...after, heroSourcesResolved: true }), true);
  assert.equal(shouldPublishHomeRows({ ...after, heroSourcesResolved: true, heroSourcesPublished: true }), false);
});

test("HOME-03: cache keys follow the catalog descriptor, not its order", async () => {
  const { homeCatalogDescriptorSignature, homeCatalogRequestKey, homeCatalogCacheKey } = await import(
    "../apps/desktop/ui/src/lib/home/homeCatalogLoad.ts"
  );
  const manifest = {
    id: "a", name: "A", version: "1.0.0", description: "", logoUrl: null, transportUrl: "http://x/manifest.json",
    types: ["movie"], idPrefixes: ["tt"], resources: [{ name: "catalog", types: ["movie"], idPrefixes: [] }],
    behaviorHints: { configurable: false, configurationRequired: false, adult: false, p2p: false },
  };
  const catalog = { type: "movie", id: "top", name: "Top", extra: [{ name: "skip", isRequired: false, options: [], optionsLimit: 1 }] };
  const one = homeCatalogDescriptorSignature("http://x/manifest.json", manifest, catalog);
  assert.match(one, /^[0-9a-f]{1,16}$/);
  assert.equal(one, homeCatalogDescriptorSignature("http://x/manifest.json", manifest, catalog));
  assert.notEqual(one, homeCatalogDescriptorSignature("http://x/manifest.json", { ...manifest, version: "1.0.1" }, catalog));
  // The user-set addon name is not part of the signature (a rename keeps the rows).
  assert.equal(homeCatalogCacheKey("k", one), `k|${one}`);
  assert.equal(homeCatalogRequestKey(["b|1", "a|2"]), homeCatalogRequestKey(["a|2", "b|1"]));
});

import {
  DESKTOP_HOME_ROW_ITEM_LIMIT,
  desktopRowContinuation,
  extendedRowSection,
  fetchDesktopRowRest,
  rowContinuesWith,
} from "../apps/desktop/ui/src/lib/home/homeCatalogLoad.ts";

const rowItems = (prefix, count) => Array.from({ length: count }, (_, index) => ({ type: "movie", id: `${prefix}${index}` }));

test("HOME-09: a paged first page continues; a full or unpaged one does not", () => {
  assert.equal(DESKTOP_HOME_ROW_ITEM_LIMIT, 64);
  assert.deepEqual(desktopRowContinuation(true, { rawItemCount: 20, nextSkip: 20 }, 20), {
    nextSkip: 20,
    rawItemCount: 20,
    pagesFetched: 1,
  });
  assert.equal(desktopRowContinuation(false, { rawItemCount: 20, nextSkip: 20 }, 20), null);
  assert.equal(desktopRowContinuation(true, { rawItemCount: 0, nextSkip: null }, 0), null);
  assert.equal(desktopRowContinuation(true, { rawItemCount: 100, nextSkip: 100 }, 64), null);
});

test("HOME-09: the rest of a row stops at 64 items or four pages", async () => {
  const asked = [];
  const fetchPage = async (skip, maxItems) => {
    asked.push([skip, maxItems]);
    const items = rowItems(`s${skip}-`, 20).slice(0, maxItems);
    return { items, rawItemCount: 20, nextSkip: skip + 20 };
  };
  const rest = await fetchDesktopRowRest({ nextSkip: 20, rawItemCount: 20, pagesFetched: 1 }, 20, fetchPage);
  assert.deepEqual(asked, [[20, 44], [40, 24], [60, 4]]);
  assert.equal(rest.items.length, 44);
  assert.equal(rest.rawItemCount, 60);
  assert.equal(rest.nextSkip, 80);
  const section = { items: rowItems("s0-", 20), availableItemCount: 20, hasMore: true };
  const extended = extendedRowSection(section, rest, { nextSkip: 20, rawItemCount: 20, pagesFetched: 1 });
  assert.equal(extended.items.length, 64);
  assert.deepEqual(extended.items.slice(0, 20), section.items);
  assert.equal(extended.availableItemCount, 80);
  assert.equal(extended.hasMore, true);
  // Short pages: four pages at most.
  asked.length = 0;
  await fetchDesktopRowRest({ nextSkip: 6, rawItemCount: 6, pagesFetched: 1 }, 6, async (skip) => {
    asked.push(skip);
    return { items: rowItems(`t${skip}-`, 6), rawItemCount: 6, nextSkip: skip + 6 };
  });
  assert.deepEqual(asked, [6, 12, 18]);
});

test("HOME-09: a completed row is kept when its first page loads again", () => {
  const completed = { items: rowItems("a", 64), availableItemCount: 80, hasMore: true };
  const fresh = { items: rowItems("a", 20), availableItemCount: 20, hasMore: true };
  assert.equal(rowContinuesWith(completed, fresh), true);
  assert.equal(rowContinuesWith(completed, { ...fresh, items: rowItems("b", 20) }), false);
  assert.equal(rowContinuesWith(fresh, fresh), false);
  assert.equal(rowContinuesWith(completed, { ...fresh, items: [] }), false);
});

import { canOpenHomeCatalog, homeCatalogPreviewLimitForWidth } from "../apps/desktop/ui/src/lib/home/homeCatalogLoad.ts";

test("HOME-10: View all only past the posters that fit (at least 18) or with more pages", () => {
  assert.equal(homeCatalogPreviewLimitForWidth(1600, 32, 126, false), 18);
  // 3936 px of row: ceil((3936 + 10) / (176 + 10)) = 22 posters.
  assert.equal(homeCatalogPreviewLimitForWidth(4000, 32, 126, false), 22);
  // Landscape cards are 288 wide: 14 fit, so the floor of 18 holds.
  assert.equal(homeCatalogPreviewLimitForWidth(4000, 32, 126, true), 18);
  assert.equal(canOpenHomeCatalog(18, false, 18), false);
  assert.equal(canOpenHomeCatalog(19, false, 18), true);
  assert.equal(canOpenHomeCatalog(5, true, 18), true);
});

import { readFileSync } from "node:fs";

// RHOME-02: `HomeRepository.refresh` cancels `activeJob` before a new load. A forced reload with the
// same request key (network back Online during a slow load) must stop the running load, or the two
// cancel each other's `home:<key>` requests and the Home ends empty. Behaviour proof: the
// `reconnect-during-load` scenario of `tools/review-home-chromium.mjs`.
test("RHOME-02: a newer Home load stops the running one, its pages included", () => {
  const view = readFileSync(new URL("../apps/desktop/ui/src/views/HomeView.svelte", import.meta.url), "utf8");
  assert.match(view, /const loadToken = \+\+activeLoad;/);
  const stale = view.match(/activeLoad !== loadToken \|\| activeRequestKey !== requestKey \|\| destroyed/g) ?? [];
  assert.equal(stale.length, 3);
  assert.match(view, /void completeDesktopRows\(prioritized, desktopContinuations, requestKey, loadToken\)/);
  const pages = view.match(/activeLoad !== loadToken \|\| currentRequestKey !== requestKey \|\| destroyed/g) ?? [];
  assert.equal(pages.length, 2);
});

test("Home logs whether it kept its rows or fetched its catalogs, and why (TST-28)", async () => {
  const { readFileSync } = await import("node:fs");
  const view = readFileSync(new URL("../apps/desktop/ui/src/views/HomeView.svelte", import.meta.url), "utf8");
  const load = view.slice(view.indexOf("  async function load(force = false) {"));
  assert.match(load, /createUiTiming\("home catalogs"\)/);
  for (const step of [
    "same catalogs already loading",
    "rows reused for the same catalogs",
    "fetching on refresh",
    "fetching on first load",
    "fetching for changed catalogs",
    "first rows shown",
    "catalogs done",
  ]) {
    assert.ok(load.includes(`"${step}"`), step);
    // `streams_ui_timing` keeps letters, digits, spaces and `_ - : .` only.
    assert.match(step, /^[A-Za-z0-9 _:.-]+$/);
  }
});
