// Horizontal row scroll state kept by row key while a Home row is unmounted by the vertical
// LazyColumn-equivalent window. Upstream `NuvioShelfSection` uses `rememberLazyListState()`
// inside the keyed LazyColumn item, so Compose's saveable state holder retains it across
// off-screen disposal; this map is the WebView equivalent.

import { session } from "../session.svelte";

const scrollPositions = new Map<string, number>();
let positionsOwner: string | null = null;

/** The positions of the current profile and account: `RootTabHost` keys the tabs' saveable state by
 *  profile (`key(profileId)`, `RootTabHost.kt:43`), so another owner starts at 0 (RLIB-01). */
function ownedPositions(): Map<string, number> {
  const owner = `${session.status?.scope ?? ""}:${session.profile}`;
  if (positionsOwner !== owner) {
    positionsOwner = owner;
    scrollPositions.clear();
  }
  return scrollPositions;
}

export function getHomeRowScroll(key: string | undefined): number {
  return key ? (ownedPositions().get(key) ?? 0) : 0;
}

export function setHomeRowScroll(key: string | undefined, scrollLeft: number): void {
  if (!key) return;
  if (scrollLeft > 0) ownedPositions().set(key, scrollLeft);
  else ownedPositions().delete(key);
}
