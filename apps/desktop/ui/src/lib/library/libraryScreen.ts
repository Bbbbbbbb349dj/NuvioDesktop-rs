// Pure helpers of the Library screen (`LibraryScreen.kt`, `LibrarySavedContent.kt`,
// `LibraryDisplaySettings.kt`, `LibraryDownloadsButton.kt` @ NuvioDesktop 9419c682c), kept out of
// `LibraryView.svelte` so they can be tested without mounting the screen.

/**
 * `ThemeColorPalette.accentGradient` from the theme variables: the stops of
 * `--nuvio-accent-gradient` (`linear-gradient(90deg, a, b, …)`), or the single accent colour.
 */
export function accentGradientStops(gradient: string, accent: string): string[] {
  const value = gradient.trim();
  const match = /^linear-gradient\((.*)\)$/i.exec(value);
  if (!match) {
    const single = value || accent.trim();
    return single ? [single] : [];
  }
  const parts: string[] = [];
  let depth = 0;
  let current = "";
  for (const char of match[1]) {
    if (char === "(") depth++;
    if (char === ")") depth--;
    if (char === "," && depth === 0) {
      parts.push(current.trim());
      current = "";
    } else {
      current += char;
    }
  }
  if (current.trim()) parts.push(current.trim());
  return parts.filter((part) => !/^(to\s|-?[\d.]+(deg|turn|rad|grad)$)/i.test(part));
}

/**
 * `FlowingDownloadIcon`: the accent gradient (or the accent and the accent at `overlayLight`
 * 0.35 with fewer than two stops) along the icon height, mirrored (`TileMode.Mirror`), as one
 * repeating period two icon heights tall.
 */
export function downloadsFlowGradient(stops: string[]): string {
  const colors =
    stops.length >= 2 ? stops : ["var(--nuvio-accent)", "color-mix(in srgb, var(--nuvio-accent) 35%, transparent)"];
  const last = colors.length - 1;
  const forward = colors.map((color, index) => `${color} ${((index / last) * 50).toFixed(3)}%`);
  const back = colors
    .slice(0, last)
    .reverse()
    .map((color, index) => `${color} ${(50 + ((index + 1) / last) * 50).toFixed(3)}%`);
  return `linear-gradient(to bottom, ${[...forward, ...back].join(", ")})`;
}

/** The Saved skeleton (`LibraryScreen.kt:473`): not loaded yet, or loading with no lists yet. */
export function showLibrarySkeleton(state: { isLoaded: boolean; isLoading: boolean; sectionCount: number }): boolean {
  return !state.isLoaded || (state.isLoading && state.sectionCount === 0);
}

/**
 * The back-online refresh (`LibraryScreen.kt:261-284`): returns the new "observed offline" flag
 * and whether to pull, given the previous flag, the network condition and whether the source is
 * remote.
 */
export function libraryNetworkTransition(
  observedOffline: boolean,
  condition: string,
  remoteSource: boolean,
): { observedOffline: boolean; pull: boolean } {
  if (condition === "NoInternet" || condition === "ServersUnreachable") return { observedOffline: true, pull: false };
  if (condition === "Online") {
    if (!observedOffline) return { observedOffline: false, pull: false };
    return { observedOffline: false, pull: remoteSource };
  }
  return { observedOffline, pull: false };
}

/**
 * `homeSectionHorizontalPaddingForWidth` → `desktopPageHorizontalPaddingForWidth`
 * (`PageLayout.kt:12-18`): the Servers shelves (`HomeCatalogRowSection` without a section
 * padding) measure their own width.
 */
export function homeSectionHorizontalPadding(width: number): number {
  if (width >= 1440) return 32;
  if (width >= 1024) return 28;
  if (width >= 768) return 24;
  return 16;
}

/**
 * The vertical Type facet of an item (`LibraryDisplaySettings.kt:231, 239, 268`): the provider's
 * media category (Simkl anime) or the meta type, trimmed and lower-cased.
 */
export function libraryItemCategory(item: { type: string; mediaCategory?: string | null }): string {
  return (item.mediaCategory ?? item.type).trim().toLowerCase();
}

/**
 * `orderListKeys` (`LibraryScreen.kt:191-196`): the lists whose provider order is observed —
 * every shelf in the horizontal layout, the selected list (or the first) in the vertical one, and
 * none outside Saved.
 */
export function libraryProviderOrderListKeys(
  view: LibraryViewMode,
  layout: "HORIZONTAL" | "VERTICAL",
  sectionTypes: string[],
  selectedSectionKey: string | null,
): string[] {
  if (view !== "Saved") return [];
  if (layout === "HORIZONTAL") return sectionTypes;
  const selected = sectionTypes.find((type) => type === selectedSectionKey) ?? sectionTypes[0];
  return selected === undefined ? [] : [selected];
}

/** `LibrarySourceMode`. */
export type LibrarySource = "LOCAL" | "TRAKT" | "SIMKL" | "MDBLIST";
/** `LibraryViewMode` (the Saved / Cloud / Servers chips). */
export type LibraryViewMode = "Saved" | "Cloud" | "Servers";
/** `LibrarySortOption`, in declaration order. */
export const LIBRARY_SORT_OPTIONS = [
  "DEFAULT",
  "ADDED_DESC",
  "ADDED_ASC",
  "RELEASED_DESC",
  "RELEASED_ASC",
  "TITLE_ASC",
  "TITLE_DESC",
] as const;
export type LibrarySortOption = (typeof LIBRARY_SORT_OPTIONS)[number];

/** `librarySortOptionLabel` (`LibrarySavedContent.kt:251-261`). */
export const LIBRARY_SORT_LABEL_KEYS: Record<LibrarySortOption, string> = {
  DEFAULT: "library_sort_provider_order",
  ADDED_DESC: "library_sort_added_desc",
  ADDED_ASC: "library_sort_added_asc",
  RELEASED_DESC: "library_sort_released_desc",
  RELEASED_ASC: "library_sort_released_asc",
  TITLE_ASC: "library_sort_title_asc",
  TITLE_DESC: "library_sort_title_desc",
};

export function isLibrarySortOption(value: unknown): value is LibrarySortOption {
  return typeof value === "string" && (LIBRARY_SORT_OPTIONS as readonly string[]).includes(value);
}

const RELEASE_SORTS: readonly LibrarySortOption[] = ["RELEASED_DESC", "RELEASED_ASC"];

/** `availableLibrarySortOptions` (`LibraryDisplaySettings.kt:125-130`). */
export function availableLibrarySortOptions(source: LibrarySource): LibrarySortOption[] {
  if (source === "MDBLIST") return [...LIBRARY_SORT_OPTIONS];
  if (source !== "LOCAL") return LIBRARY_SORT_OPTIONS.filter((option) => !RELEASE_SORTS.includes(option));
  return LIBRARY_SORT_OPTIONS.filter((option) => option !== "DEFAULT" && !RELEASE_SORTS.includes(option));
}

/** `effectiveLibrarySortOption`: an option the source does not offer falls back to its default. */
export function effectiveLibrarySortOption(selected: LibrarySortOption, source: LibrarySource): LibrarySortOption {
  if (availableLibrarySortOptions(source).includes(selected)) return selected;
  return source !== "LOCAL" ? "DEFAULT" : "ADDED_DESC";
}

/** The header title (`LibraryScreen.kt:356-365`): per source on Saved, `library_title` otherwise. */
export function libraryHeaderTitleKey(view: LibraryViewMode, source: LibrarySource): string {
  if (view !== "Saved") return "library_title";
  return {
    LOCAL: "library_title",
    TRAKT: "library_trakt_title",
    SIMKL: "library_simkl_title",
    MDBLIST: "library_mdblist_title",
  }[source];
}

/** The failed card title (`LibraryScreen.kt:496-501`). */
export function libraryLoadFailedKey(source: LibrarySource): string {
  return {
    LOCAL: "library_load_failed",
    TRAKT: "library_trakt_load_failed",
    SIMKL: "library_simkl_load_failed",
    MDBLIST: "library_mdblist_load_failed",
  }[source];
}

/** The empty card title and message (`LibraryScreen.kt:514-525`). */
export function libraryEmptyKeys(source: LibrarySource): { title: string; message: string } {
  return {
    LOCAL: { title: "library_empty_title", message: "library_empty_message" },
    TRAKT: { title: "library_trakt_empty_title", message: "library_trakt_empty_message" },
    SIMKL: { title: "library_simkl_empty_title", message: "library_simkl_empty_message" },
    MDBLIST: { title: "library_mdblist_empty_title", message: "library_mdblist_empty_message" },
  }[source];
}

/** `librarySectionSubtitle` of the View All catalog (`MainAppContent.kt:1200-1205`). */
export function librarySectionSubtitleKey(source: LibrarySource): string {
  return {
    LOCAL: "compose_catalog_subtitle_library",
    TRAKT: "compose_catalog_subtitle_trakt_library",
    SIMKL: "compose_catalog_subtitle_simkl_library",
    MDBLIST: "library_mdblist_title",
  }[source];
}

/** `TrackingListStatus` in declaration order: the stored name and the wire value. */
export const LIBRARY_STATUSES = [
  { status: "WATCHING", wire: "watching", titleKey: "library_status_watching" },
  { status: "PLAN_TO_WATCH", wire: "plantowatch", titleKey: "library_status_plan_to_watch" },
  { status: "ON_HOLD", wire: "hold", titleKey: "library_status_on_hold" },
  { status: "COMPLETED", wire: "completed", titleKey: "library_status_completed" },
  { status: "DROPPED", wire: "dropped", titleKey: "library_status_dropped" },
] as const;

/** `LOCAL_LIBRARY_ALL_KEY`: every saved title, in the vertical layout. */
export const LOCAL_LIBRARY_ALL_KEY = "local:all";

/** `localLibraryStatusKey`. */
export function localLibraryStatusKey(wire: string): string {
  return `local:status:${wire}`;
}

/**
 * `localLibraryStatusSections` (upstream PR #3021): one section per status that has titles, in
 * the status order; a title without a status is planned. Items keep their order.
 */
export function localLibraryStatusSections<T extends { status?: string | null }>(
  items: readonly T[],
): { type: string; titleKey: string; items: T[] }[] {
  return LIBRARY_STATUSES.flatMap(({ status, wire, titleKey }) => {
    const matching = items.filter((item) => (item.status ?? "PLAN_TO_WATCH") === status);
    return matching.length > 0 ? [{ type: localLibraryStatusKey(wire), titleKey, items: matching }] : [];
  });
}

/** `librarySectionTitleResources` (`LibrarySectionTitles.kt:17-32`). */
const LIBRARY_SECTION_TITLE_KEYS: Record<string, string> = {
  movie: "media_movies",
  series: "media_series",
  anime: "media_anime",
  channel: "media_channels",
  tv: "media_tv",
  "simkl:status:watching": "library_status_watching",
  "simkl:status:plantowatch": "library_status_plan_to_watch",
  "simkl:status:hold": "library_status_on_hold",
  "simkl:status:completed": "library_status_completed",
  "simkl:status:dropped": "library_status_dropped",
  [LOCAL_LIBRARY_ALL_KEY]: "library_type_all",
  ...Object.fromEntries(LIBRARY_STATUSES.map(({ wire, titleKey }) => [localLibraryStatusKey(wire), titleKey])),
};

/** `localizedLibrarySectionTitle`: the resource key for a section type, if it has one. */
export function librarySectionTitleKey(type: string): string | null {
  return LIBRARY_SECTION_TITLE_KEYS[type] ?? null;
}
