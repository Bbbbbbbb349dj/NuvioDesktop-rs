import test from "node:test";
import assert from "node:assert/strict";
import { homePrefetchWindowRows, sliceHomePrefetch, HOME_CACHE_WINDOW_AHEAD_PX, HOME_CACHE_WINDOW_BEHIND_PX, HOME_PREFETCH_BUDGET_MS, HOME_PREFETCH_MAX_DEFERRED_FRAMES } from "../apps/desktop/ui/src/lib/home/homeRowPrefetch.ts";

test("cache window keeps 360px ahead and 100px behind viewport rows", () => {
  assert.equal(HOME_CACHE_WINDOW_AHEAD_PX, 360);
  assert.equal(HOME_CACHE_WINDOW_BEHIND_PX, 100);
  assert.equal(HOME_PREFETCH_BUDGET_MS, 4);
  assert.equal(HOME_PREFETCH_MAX_DEFERRED_FRAMES, 24);
  const rows = Array.from({ length: 8 }, (_, i) => ({ key: `r${i}`, top: i * 350, height: 350 }));
  const top = homePrefetchWindowRows(rows, 0, 0, 500);
  assert.deepEqual(top.windowKeys, ["r0", "r1", "r2"]);
  assert.deepEqual(top.orderedKeys, ["r0", "r1", "r2"]);
  const scrolled = homePrefetchWindowRows(rows, 700, 0, 500);
  assert.deepEqual(scrolled.windowKeys, ["r1", "r2", "r3", "r4"]);
});

test("prefetch queue runs within frame budget and defers the rest", () => {
  let t = 0;
  const ran = [];
  const remaining = sliceHomePrefetch([1, 2, 3, 4, 5], (item) => { ran.push(item); t += 1.5; }, () => t, 4);
  assert.deepEqual(ran, [1, 2, 3]);
  assert.deepEqual(remaining, [4, 5]);
  let t2 = 0;
  const all = sliceHomePrefetch(["a"], (item) => { t2 += 1000; }, () => t2, 4);
  assert.deepEqual(all, []);
});
