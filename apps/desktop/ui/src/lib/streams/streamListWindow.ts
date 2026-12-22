// TST-29: the Streams list draws only the rows near the viewport, like upstream's `LazyColumn`
// (`StreamsScreen.kt` `StreamList`), instead of every stream card at once. Rows sit at offsets taken
// from their measured heights (an estimate until a row has been on screen), and the list keeps its
// first visible row in place by key when rows arrive, move or change height above it, as
// `LazyListState` does.

export interface StreamListRow {
  key: string;
  kind: "header" | "source" | "card";
}

export interface StreamListLayout {
  /** Top of each row, in list order. */
  tops: number[];
  /** Height of the rows together. */
  total: number;
  /** Row index by key. */
  indexOf: Map<string, number>;
}

/** Estimated heights before a row of that kind has been measured. */
export const ESTIMATED_ROW_HEIGHT: Record<StreamListRow["kind"], number> = {
  header: 40,
  source: 30,
  card: 120,
};

export function layoutRows(
  rows: readonly StreamListRow[],
  heights: ReadonlyMap<string, number>,
  estimate: (row: StreamListRow) => number = (row) => ESTIMATED_ROW_HEIGHT[row.kind],
): StreamListLayout {
  const tops = new Array<number>(rows.length);
  const indexOf = new Map<string, number>();
  let top = 0;
  rows.forEach((row, index) => {
    tops[index] = top;
    indexOf.set(row.key, index);
    top += heights.get(row.key) ?? estimate(row);
  });
  return { tops, total: top, indexOf };
}

/** The first row whose bottom is below `offset` (binary search over the tops). */
export function rowAt(layout: StreamListLayout, offset: number): number {
  const { tops, total } = layout;
  if (tops.length === 0) return 0;
  if (offset >= total) return tops.length - 1;
  let low = 0;
  let high = tops.length - 1;
  while (low < high) {
    const mid = (low + high + 1) >> 1;
    if (tops[mid] <= offset) low = mid;
    else high = mid - 1;
  }
  return low;
}

/** Rows `[start, end)` that overlap the viewport widened by `overscan` on each side. */
export function visibleRange(
  layout: StreamListLayout,
  scrollTop: number,
  viewportHeight: number,
  overscan: number,
): [number, number] {
  const count = layout.tops.length;
  if (count === 0) return [0, 0];
  const start = rowAt(layout, Math.max(0, scrollTop - overscan));
  const end = rowAt(layout, scrollTop + viewportHeight + overscan) + 1;
  return [start, Math.min(count, end)];
}

/** The row the list keeps in place: the first one visible, and how far it sits from the top. */
export interface ScrollAnchor {
  key: string;
  /** Row top minus scroll offset (zero or negative while the row is partly scrolled past). */
  delta: number;
}

export function anchorFor(
  rows: readonly StreamListRow[],
  layout: StreamListLayout,
  scrollTop: number,
): ScrollAnchor | null {
  if (rows.length === 0) return null;
  const index = rowAt(layout, scrollTop);
  return { key: rows[index].key, delta: layout.tops[index] - scrollTop };
}

/** Where to scroll so `anchor` keeps its place in the new layout; `null` when it is gone. */
export function anchoredScrollTop(anchor: ScrollAnchor | null, layout: StreamListLayout): number | null {
  if (!anchor) return null;
  const index = layout.indexOf.get(anchor.key);
  if (index === undefined) return null;
  return Math.max(0, layout.tops[index] - anchor.delta);
}
