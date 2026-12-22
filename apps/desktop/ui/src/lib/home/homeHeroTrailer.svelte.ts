import { trailerResolveForMeta, type MetaPreview } from "../api";
import type { TrailerPlaybackSource } from "../trailer/trailerPlayback.svelte";

/** `HERO_TRAILER_START_DELAY_MS`. */
export const HERO_TRAILER_START_DELAY_MS = 800;
/** `HERO_TRAILER_VISIBLE_SCROLL_FRACTION`. */
export const HERO_TRAILER_VISIBLE_SCROLL_FRACTION = 0.35;

/**
 * `heroTrailerMuted` (`rememberSaveable`, starts muted): kept for the session so the choice
 * survives leaving Home and coming back, as the saved tab state does.
 */
export const homeHeroTrailerState = $state({ muted: true });

/** `HomeHeroTrailerSources.MAX_AGE_MS`. */
const MAX_AGE_MS = 30 * 60 * 1000;
const entries = new Map<string, { storedAt: number; source: TrailerPlaybackSource }>();

const key = (item: MetaPreview) => `${item.type}:${item.id}`;

/**
 * `HomeHeroTrailerSources`: trailer lookups for banner titles, kept for a while so a title that
 * comes round again starts at once.
 */
export const homeHeroTrailerSources = {
  cached(item: MetaPreview): TrailerPlaybackSource | null {
    const entry = entries.get(key(item));
    if (!entry) return null;
    if (performance.now() - entry.storedAt > MAX_AGE_MS) {
      entries.delete(key(item));
      return null;
    }
    return entry.source;
  },

  /**
   * `resolve`: `resolveHomePosterHoverTrailerPlaybackSource` (the title's hero trailer, resolved
   * in the app; failures are null). `isCancelled` stands in for the coroutine's cancellation: a
   * lookup whose effect ended is not stored.
   */
  async resolve(item: MetaPreview, isCancelled: () => boolean): Promise<TrailerPlaybackSource | null> {
    const cached = this.cached(item);
    if (cached) return cached;
    let resolved: TrailerPlaybackSource | null;
    try {
      resolved = await trailerResolveForMeta(item.type, item.id);
    } catch {
      resolved = null;
    }
    if (!resolved || isCancelled()) return null;
    entries.set(key(item), { storedAt: performance.now(), source: resolved });
    return resolved;
  },
};
