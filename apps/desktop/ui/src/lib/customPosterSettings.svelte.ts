import { settingsGet, settingsSet } from "./api";
import type { ContinueWatchingItem, LibraryItem, MetaDetails, MetaPreview } from "./api";
import {
  ALL_CUSTOM_POSTER_SCREENS,
  CUSTOM_POSTER_SCREENS,
  withCustomPosterContinueWatching,
  withCustomPosterDetails,
  withCustomPosterLibraryItem,
  withCustomPosterUrl,
  withCustomPosterUrls,
  type CustomPosterScreen,
} from "./customPoster";

// `CustomPosterUrlRepository`: profile-scoped pattern and enabled screens, synced through the
// profile settings blob (`custom_poster_url_pattern` / `custom_poster_enabled_screens`).

const PATTERN_KEY = "custom_poster_url_pattern";
const SCREENS_KEY = "custom_poster_enabled_screens";
const validScreens = new Set(CUSTOM_POSTER_SCREENS.map((screen) => screen.key));

let pattern = $state("");
let enabledScreens = $state<CustomPosterScreen[]>([...ALL_CUSTOM_POSTER_SCREENS]);
let loaded = false;
let loading: Promise<void> | null = null;

function parseScreens(raw: string | null | undefined): CustomPosterScreen[] {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) return [...ALL_CUSTOM_POSTER_SCREENS];
  const keys = new Set(
    trimmed
      .split(",")
      .map((key) => key.trim())
      .filter((key): key is CustomPosterScreen => validScreens.has(key as CustomPosterScreen)),
  );
  return ALL_CUSTOM_POSTER_SCREENS.filter((key) => keys.has(key));
}

export function ensureCustomPosterLoaded(): Promise<void> {
  if (loaded) return Promise.resolve();
  if (loading) return loading;
  loading = (async () => {
    try {
      const [nextPattern, nextScreens] = await Promise.all([
        settingsGet(PATTERN_KEY),
        settingsGet(SCREENS_KEY),
      ]);
      pattern = (nextPattern ?? "").trim();
      enabledScreens = parseScreens(nextScreens);
    } catch (failure) {
      console.warn("custom poster settings failed", failure);
    } finally {
      loaded = true;
      loading = null;
    }
  })();
  return loading;
}

export async function reloadCustomPosterSettings(): Promise<void> {
  loaded = false;
  await ensureCustomPosterLoaded();
}

export function customPosterPattern(): string {
  return pattern;
}

export function customPosterEnabledScreens(): CustomPosterScreen[] {
  return enabledScreens;
}

export function customPosterPatternFor(screen: CustomPosterScreen): string {
  return enabledScreens.includes(screen) ? pattern : "";
}

export function customPosterMeta(item: MetaPreview, screen: CustomPosterScreen): MetaPreview {
  return withCustomPosterUrl(item, customPosterPatternFor(screen));
}

export function customPosterMetas(items: MetaPreview[], screen: CustomPosterScreen): MetaPreview[] {
  return withCustomPosterUrls(items, customPosterPatternFor(screen));
}

export function customPosterLibraryItem(
  item: LibraryItem,
  screen: CustomPosterScreen,
): LibraryItem {
  return withCustomPosterLibraryItem(item, customPosterPatternFor(screen));
}

export function customPosterContinueWatchingItem(
  item: ContinueWatchingItem,
  screen: CustomPosterScreen,
): ContinueWatchingItem {
  return withCustomPosterContinueWatching(item, customPosterPatternFor(screen));
}

export function customPosterContinueWatchingItems(
  items: ContinueWatchingItem[],
  screen: CustomPosterScreen,
): ContinueWatchingItem[] {
  const nextPattern = customPosterPatternFor(screen);
  if (!nextPattern.trim()) return items;
  return items.map((item) => withCustomPosterContinueWatching(item, nextPattern));
}

export function customPosterDetails(details: MetaDetails, screen: CustomPosterScreen): MetaDetails {
  return withCustomPosterDetails(details, customPosterPatternFor(screen));
}

export async function setCustomPosterPattern(value: string): Promise<void> {
  await ensureCustomPosterLoaded();
  const trimmed = value.trim();
  if (trimmed === pattern) return;
  const previous = pattern;
  pattern = trimmed;
  try {
    await settingsSet(PATTERN_KEY, trimmed);
  } catch (failure) {
    pattern = previous;
    throw failure;
  }
}

export async function clearCustomPosterPattern(): Promise<void> {
  await setCustomPosterPattern("");
}

export async function setCustomPosterScreenEnabled(
  screen: CustomPosterScreen,
  enabled: boolean,
): Promise<void> {
  await ensureCustomPosterLoaded();
  if (enabledScreens.includes(screen) === enabled) return;
  const previous = enabledScreens;
  const next = new Set(enabledScreens);
  if (enabled) next.add(screen);
  else next.delete(screen);
  const ordered = ALL_CUSTOM_POSTER_SCREENS.filter((key) => next.has(key));
  enabledScreens = ordered;
  try {
    await settingsSet(SCREENS_KEY, ordered.join(","));
  } catch (failure) {
    enabledScreens = previous;
    throw failure;
  }
}
