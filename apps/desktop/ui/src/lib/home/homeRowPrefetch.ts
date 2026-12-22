// 5ed939b6a / HomePrefetch.desktop.kt: LazyLayoutCacheWindow(ahead = 360.dp, behind = 100.dp, isNonScrollCachingEnabled = true)
// and RowPrefetchScheduler (PrefetchBudgetNanos 4_000_000, MaxDeferredFrames 24). In the web port the
// row list is DOM-based, so the observable behaviour is mounting rows within the cache window via
// requestAnimationFrame slices with a ~4 ms budget, high-priority rows first.
export const HOME_CACHE_WINDOW_AHEAD_PX = 360;
export const HOME_CACHE_WINDOW_BEHIND_PX = 100;
export const HOME_PREFETCH_BUDGET_MS = 4;
export const HOME_PREFETCH_MAX_DEFERRED_FRAMES = 24;

export interface HomePrefetchRowLayout {
  key: string;
  top: number;
  height: number;
}

export function homePrefetchWindowRows(
  rows: HomePrefetchRowLayout[],
  scrollY: number,
  rowsTop: number,
  viewportHeight: number,
): { windowKeys: string[]; orderedKeys: string[] } {
  const viewTop = scrollY - rowsTop;
  const viewBottom = viewTop + viewportHeight;
  const windowRows = rows.filter(
    (row) =>
      row.top + row.height >= viewTop - HOME_CACHE_WINDOW_BEHIND_PX &&
      row.top <= viewBottom + HOME_CACHE_WINDOW_AHEAD_PX,
  );
  const distance = (row: HomePrefetchRowLayout) => {
    if (row.top + row.height >= viewTop && row.top <= viewBottom) return 0;
    if (row.top > viewBottom) return row.top - viewBottom;
    return viewTop - (row.top + row.height);
  };
  const orderedKeys = [...windowRows]
    .sort((a, b) => distance(a) - distance(b) || a.top - b.top)
    .map((row) => row.key);
  return { windowKeys: windowRows.map((row) => row.key), orderedKeys };
}

export function sliceHomePrefetch<T>(
  queue: T[],
  run: (item: T) => void,
  now: () => number,
  budgetMs = HOME_PREFETCH_BUDGET_MS,
): T[] {
  const remaining = [...queue];
  const deadline = now() + budgetMs;
  while (remaining.length > 0) {
    const item = remaining.shift()!;
    run(item);
    if (now() >= deadline) break;
  }
  return remaining;
}
