import { libraryMembershipContainsMany, EVENT_LIBRARY } from "./api";

// Port of LocalLibraryMembershipLookup: library item keys loaded once and refreshed on changes.
// `isInLibrary` is a read during composition upstream (`LibraryRepository.membershipLookup`,
// `HomePosterCard.kt:73` @9419c682c), and here it runs inside `$derived` and template expressions,
// where writing `$state` throws `state_unsafe_mutation`. Only the resolved keys are reactive; the
// lookup queue, its frame and the started flag are plain module state.
const membership = $state<{ keys: Map<string, boolean> }>({ keys: new Map() });
let pending = new Map<string, { id: string; kind: string }>();
let frame = 0;
let started = false;

function key(id: string, type: string): string {
  return `${type}|${id}`.toLowerCase();
}

export async function refreshLibraryMembership(): Promise<void> {
  membership.keys = new Map();
  pending = new Map();
  if (frame) cancelAnimationFrame(frame);
  frame = 0;
}

function flushMembershipLookups() {
  frame = 0;
  const entries = [...pending.entries()];
  pending = new Map();
  if (entries.length === 0) return;
  void libraryMembershipContainsMany(entries.map(([, query]) => ({ id: query.id, kind: query.kind })))
    .then((results) => {
      const next = new Map(membership.keys);
      for (const [key] of entries) {
        const value = results[key.toLowerCase()];
        if (value !== undefined) next.set(key, value);
      }
      membership.keys = next;
    })
    .catch(() => undefined);
}

export async function ensureLibraryMembershipLoaded(): Promise<void> {
  if (started) return;
  started = true;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    void listen(EVENT_LIBRARY, () => void refreshLibraryMembership());
  } catch {}
}

export const libraryBadgeSettings = $state({ showBadge: true });

export function syncLibraryBadgeSetting(enabled: boolean): void {
  libraryBadgeSettings.showBadge = enabled;
}

export function isInLibrary(itemId: string, itemType: string): boolean {
  if (!started) void ensureLibraryMembershipLoaded();
  if (!libraryBadgeSettings.showBadge) return false;
  const lookupKey = key(itemId, itemType);
  const cached = membership.keys.get(lookupKey);
  if (cached !== undefined) return cached;
  if (!pending.has(lookupKey)) {
    pending.set(lookupKey, { id: itemId, kind: itemType });
    if (!frame) frame = requestAnimationFrame(flushMembershipLookups);
  }
  return false;
}
