import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  CONTINUE_WATCHING_WARM_CAP_MS,
  shouldShowContinueWatching,
  takeWarmContinueWatching,
  warmContinueWatching,
} from "../apps/desktop/ui/src/lib/home/continueWatchingWarm.ts";

const ui = (path) => readFileSync(new URL(`../apps/desktop/ui/src/${path}`, import.meta.url), "utf8");
const rows = (...ids) => ({ items: ids.map((id) => ({ parentMetaId: id })), upcoming: [], preferences: {} });

// TST-31: `warmProfileBoundRepositories` → `ContinueWatchingEnrichmentCache.warm` before Main
// (`AppGate.kt:82-101`); Home's first composition reads the cached cards (`HomeScreen.kt:374-510`).
test("TST-31: the gate's rows are Home's first rows, for that profile, once", async () => {
  const visits = [];
  const warmed = await warmContinueWatching(
    2,
    async (visit) => {
      visits.push(visit);
      return rows("tt1", "tt2");
    },
    () => new Promise(() => {}),
    CONTINUE_WATCHING_WARM_CAP_MS,
    () => 1234,
  );
  assert.equal(warmed, true);
  assert.deepEqual(visits, [1234]);
  assert.equal(takeWarmContinueWatching(1), null, "another profile's Home does not take them");
  await warmContinueWatching(2, async () => rows("tt1"), () => new Promise(() => {}));
  const taken = takeWarmContinueWatching(2);
  assert.deepEqual(taken.rows.items.map((item) => item.parentMetaId), ["tt1"]);
  assert.equal(takeWarmContinueWatching(2), null, "taken once");
});

test("TST-31: a warm-up that does not answer releases the gate after the cap and is dropped", async () => {
  assert.equal(CONTINUE_WATCHING_WARM_CAP_MS, 1500);
  let answer;
  let capWaited = null;
  const warmed = await warmContinueWatching(
    1,
    () => new Promise((resolve) => (answer = resolve)),
    async (ms) => {
      capWaited = ms;
    },
  );
  assert.equal(warmed, false);
  assert.equal(capWaited, CONTINUE_WATCHING_WARM_CAP_MS);
  answer(rows("late"));
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(takeWarmContinueWatching(1), null, "Home loads the rows itself");
  // A failed load releases the gate at once.
  assert.equal(await warmContinueWatching(1, () => Promise.reject(new Error("x")), () => new Promise(() => {})), false);
});

test("TST-31: until rows are on screen any answer shows, then only the newest load", () => {
  // Measured on a real account: 13 loads started in Home's first 5 s and each dropped the one
  // before, so the row stayed empty until the events calmed down.
  assert.equal(shouldShowContinueWatching(1, 13, 0), true);
  assert.equal(shouldShowContinueWatching(4, 13, 0), true);
  // The answer of load 4 is on screen: an older one never comes back, the newest one applies.
  assert.equal(shouldShowContinueWatching(3, 13, 4), false);
  assert.equal(shouldShowContinueWatching(12, 13, 4), false);
  assert.equal(shouldShowContinueWatching(13, 13, 4), true);
  // The gate's rows are on screen (-1): only the newest load replaces them.
  assert.equal(shouldShowContinueWatching(1, 2, -1), false);
  assert.equal(shouldShowContinueWatching(2, 2, -1), true);
});

test("TST-31: the gate warms the rows before Main and Home's first render takes them", () => {
  const root = ui("SessionRoot.svelte");
  const select = root.slice(root.indexOf("async function selectProfile("));
  const warm = select.indexOf("await warmContinueWatching(profile.profile_index");
  assert.ok(warm > select.indexOf("await switchProfile(profile.profile_index)"), "after the profile switch");
  assert.ok(warm < select.indexOf('gate = "main"'), "before Main");
  const home = ui("views/HomeView.svelte");
  assert.match(home, /const warmContinueWatching = takeWarmContinueWatching<ContinueWatchingRows>\(session\.profile\);/);
  assert.match(home, /let continueWatching = \$state<ContinueWatchingItem\[\]>\(warmContinueWatching\?\.rows\.items \?\? \[\]\);/);
  assert.match(home, /let upcoming = \$state<ContinueWatchingItem\[\]>\(warmContinueWatching\?\.rows\.upcoming \?\? \[\]\);/);
  assert.match(home, /warmContinueWatching\?\.rows\.preferences \?\? null/);
  assert.match(home, /shouldShowContinueWatching\(current, latest, continueWatchingShown\)/);
});
