// TST-29: the Streams list draws only the rows near the viewport, like upstream's `LazyColumn`.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  ESTIMATED_ROW_HEIGHT,
  anchorFor,
  anchoredScrollTop,
  layoutRows,
  visibleRange,
} from "../apps/desktop/ui/src/lib/streams/streamListWindow.ts";

const cards = (prefix, n) => Array.from({ length: n }, (_, i) => ({ key: `c:${prefix}:${i}`, kind: "card" }));
const group = (prefix, n) => [{ key: `h:${prefix}`, kind: "header" }, ...cards(prefix, n)];

test("TST-29: rows sit at their measured heights, estimates until measured", () => {
  const rows = group("a", 3);
  const layout = layoutRows(rows, new Map([["c:a:0", 150]]));
  assert.deepEqual(layout.tops, [0, 40, 190, 190 + ESTIMATED_ROW_HEIGHT.card]);
  assert.equal(layout.total, 40 + 150 + 2 * ESTIMATED_ROW_HEIGHT.card);
  assert.equal(layout.indexOf.get("c:a:2"), 3);
});

test("TST-29: 600 streams draw only the rows near the viewport", () => {
  const rows = group("a", 600);
  const layout = layoutRows(rows, new Map());
  const [start, end] = visibleRange(layout, 30_000, 900, 600);
  assert.ok(end - start < 60, `${end - start} rows drawn`);
  assert.ok(layout.tops[start] <= 30_000 - 600 && layout.tops[end - 1] + 120 >= 30_000 + 900 + 600 - 120);
  assert.deepEqual(visibleRange(layoutRows([], new Map()), 0, 900, 600), [0, 0]);
  const [first] = visibleRange(layout, 0, 900, 600);
  assert.equal(first, 0);
});

test("TST-29: a group arriving above keeps the first visible row in place, as LazyListState does", () => {
  const before = group("b", 300);
  const heights = new Map();
  const layout = layoutRows(before, heights);
  const scrollTop = 5_000;
  const anchor = anchorFor(before, layout, scrollTop);
  assert.ok(anchor);
  // A late group sorted before it, then a row above it measured taller than its estimate.
  const after = [...group("a", 100), ...before];
  heights.set("c:b:2", 400);
  const next = layoutRows(after, heights);
  const target = anchoredScrollTop(anchor, next);
  const index = next.indexOf.get(anchor.key);
  assert.equal(next.tops[index] - target, anchor.delta);
  // A row that left the list gives no anchor.
  assert.equal(anchoredScrollTop({ key: "c:gone:1", delta: 0 }, next), null);
});

test("TST-29: the panel draws the window in list order and keeps the focused row and its neighbours", () => {
  const panel = readFileSync(new URL("../apps/desktop/ui/src/views/StreamsPanel.svelte", import.meta.url), "utf8");
  assert.match(panel, /\{#each renderedRows as \{ row, top \} \(row\.key\)\}/);
  assert.match(panel, /const FOCUS_NEIGHBOURS = 3;/);
  assert.match(panel, /return indices\.map\(\(index\) => \(\{ row: listRows\[index\], top: listLayout\.tops\[index\] \}\)\);/);
  assert.doesNotMatch(panel, /\{#each sections as section/);
  assert.match(panel, /onfocusin=\{onListFocusIn\}/);
});
