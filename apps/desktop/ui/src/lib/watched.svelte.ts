import { listen } from "@tauri-apps/api/event";
import { EVENT_WATCHED, watchedPosterKeys, type MetaPreview } from "./api";
import { session } from "./session.svelte";

/**
 * `WatchedRepository.uiState.watchedKeys` and `fullyWatchedSeriesKeys` of the active profile, as
 * the screens collect them to badge their posters. Reloaded on each `watched` event and profile
 * change.
 */
export const watchedPosters = $state<{ watchedKeys: Set<string>; fullyWatchedSeriesKeys: Set<string> }>({
  watchedKeys: new Set(),
  fullyWatchedSeriesKeys: new Set(),
});

let started = false;
let generation = 0;

async function reload() {
  const current = ++generation;
  try {
    const keys = await watchedPosterKeys();
    if (current !== generation) return;
    watchedPosters.watchedKeys = new Set(keys.watchedKeys);
    watchedPosters.fullyWatchedSeriesKeys = new Set(keys.fullyWatchedSeriesKeys);
  } catch (error) {
    // No active session or profile yet: no poster is watched.
    if (current !== generation) return;
    watchedPosters.watchedKeys = new Set();
    watchedPosters.fullyWatchedSeriesKeys = new Set();
    console.warn("Watched keys not readable", error);
  }
}

/** Starts following the watched history; call once from the main shell's script. */
export function startWatchedPosters() {
  $effect(() => {
    void session.profile;
    void reload();
  });
  if (started) return;
  started = true;
  void listen(EVENT_WATCHED, () => void reload());
}

/** `watchedItemTypeAliases`. */
function typeAliases(type: string): string[] {
  switch (type.trim().toLowerCase()) {
    case "movie":
    case "film":
      return ["movie", "film"];
    case "series":
    case "show":
    case "tv":
    case "tvshow":
    case "anime":
      return ["series", "show", "tv", "tvshow", "anime"];
    default:
      return [type.trim()];
  }
}

/** `isSeriesLikeWatchingContentType(includeAnime = true)`. */
function isSeriesLike(type: string): boolean {
  return ["series", "tv", "show", "tvshow", "anime"].includes(type.trim().toLowerCase());
}

/** `WatchingState.isPosterWatched`. */
export function isPosterWatched(item: Pick<MetaPreview, "type" | "id">): boolean {
  const keys = typeAliases(item.type).map((alias) => `${alias}:${item.id.trim()}:-1:-1`);
  if (keys.some((key) => watchedPosters.watchedKeys.has(key))) return true;
  return isSeriesLike(item.type) && keys.some((key) => watchedPosters.fullyWatchedSeriesKeys.has(key));
}
