/**
 * `BuiltInUsenetOrder.kt` (mirrored in `crates/nuvio-engines/src/usenet/order.rs`): where built-in
 * Usenet sits among the installed addons. Its place is kept with the device-local Usenet sources as
 * the addons placed above it, never in the synced addon order: it follows the lowest of those still
 * installed.
 */

function key(url: string): string {
  return url.trim().replace(/\/+$/, "").toLowerCase();
}

/** `index`: where in `addonUrls` built-in Usenet is listed; after them all when never moved. */
export function usenetIndex(addonUrls: string[], addonsAbove: string[] | null): number {
  if (addonsAbove == null) return addonUrls.length;
  const above = new Set(addonsAbove.map(key));
  for (let index = addonUrls.length - 1; index >= 0; index -= 1) {
    if (above.has(key(addonUrls[index]))) return index + 1;
  }
  return 0;
}

/** `Move`: the addon order, and the addons now above built-in Usenet. */
export interface UsenetMove {
  addonUrls: string[];
  addonsAbove: string[];
}

/**
 * `move`: moves the addon `url`, or built-in Usenet when `url` is null, one place up (-1) or down
 * (+1) in the list of `addonUrls` with built-in Usenet at `index`; null when it is at that end.
 */
export function moveUsenetRow(addonUrls: string[], index: number, url: string | null, direction: number): UsenetMove | null {
  const combined: (string | null)[] = [...addonUrls];
  combined.splice(Math.min(Math.max(index, 0), combined.length), 0, null);
  const from = combined.indexOf(url);
  const to = from + direction;
  if (from < 0 || to < 0 || to >= combined.length) return null;
  const [moved] = combined.splice(from, 1);
  combined.splice(to, 0, moved);
  const usenetAt = combined.indexOf(null);
  return {
    addonUrls: combined.filter((item): item is string => item !== null),
    addonsAbove: combined.slice(0, usenetAt).filter((item): item is string => item !== null),
  };
}
