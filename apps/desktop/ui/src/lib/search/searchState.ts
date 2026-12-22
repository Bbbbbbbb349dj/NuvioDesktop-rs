// Pure parts of `SearchRepository` and `SearchScreen` that the Search view shares with tests.

/** `canReuseRequestState` (`SearchRepository.kt:43-47`). */
export function canReuseRequestState<T>(forceRefresh: boolean, requestKey: T, cachedRequestKey: T | null): boolean {
  return !forceRefresh && requestKey === cachedRequestKey;
}

/**
 * The Discover load-more rule (`SearchScreen.kt:180-193`): load the next page while the last
 * visible list item is within four items of the end (`lastVisible >= totalItemsCount - 4`). The
 * items after the last visible one are grid rows, so at most three rows may lie wholly below the
 * viewport. Upstream re-checks whenever `canLoadMore` or `isLoading` change, so a first page that
 * does not fill the window keeps loading without any scroll.
 */
export function shouldLoadMoreDiscover(options: {
  rowTops: readonly number[];
  viewportBottom: number;
  canLoadMore: boolean;
  isLoading: boolean;
}): boolean {
  if (!options.canLoadMore || options.isLoading || options.rowTops.length === 0) return false;
  const rowsBelow = options.rowTops.filter((top) => top >= options.viewportBottom).length;
  return rowsBelow <= 3;
}
