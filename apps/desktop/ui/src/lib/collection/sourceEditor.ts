// `CollectionEditorRepository.kt` / `CollectionEditorScreen.kt` (9419c682c): the TMDB and Trakt
// source pickers of the collection folder editor. Pure helpers; texts come from `t`.
import type { CollectionSource, TmdbCollectionFilters, TraktPublicListRaw } from "../api";

type Translate = (key: string, ...params: (string | number)[]) => string;
export type MediaType = "MOVIE" | "TV";

/** `TmdbBuilderMode`, in declaration order (the chip order). */
export const TMDB_BUILDER_MODES = [
  "PRESETS",
  "LIST",
  "PRODUCTION",
  "NETWORK",
  "COLLECTION",
  "PERSON",
  "DIRECTOR",
  "DISCOVER",
] as const;
export type TmdbBuilderMode = (typeof TMDB_BUILDER_MODES)[number];

/** `TmdbCollectionSort` values. */
export const TMDB_SORT = {
  ORIGINAL: "original",
  POPULAR_DESC: "popularity.desc",
  VOTE_AVERAGE_DESC: "vote_average.desc",
  VOTE_COUNT_DESC: "vote_count.desc",
  RELEASE_DATE_DESC: "primary_release_date.desc",
  FIRST_AIR_DATE_DESC: "first_air_date.desc",
} as const;

/** The TMDB picker's part of `CollectionEditorUiState`. */
export interface TmdbPickerState {
  mode: TmdbBuilderMode;
  input: string;
  titleInput: string;
  mediaType: MediaType;
  mediaBoth: boolean;
  sortBy: string;
  filters: TmdbCollectionFilters;
  companyResults: { id: number; name: string | null; originCountry: string | null }[];
  collectionResults: { id: number; name: string | null }[];
  searchError: string | null;
}

export function initialTmdbPickerState(): TmdbPickerState {
  return {
    mode: "PRESETS",
    input: "",
    titleInput: "",
    mediaType: "MOVIE",
    mediaBoth: false,
    sortBy: TMDB_SORT.POPULAR_DESC,
    filters: {},
    companyResults: [],
    collectionResults: [],
    searchError: null,
  };
}

/** A Trakt list row of the picker (`TraktPublicListSearchResult`). */
export interface TraktListResult {
  traktListId: number;
  title: string;
  subtitle: string;
  coverImageUrl: string | null;
}

/** The Trakt picker's part of `CollectionEditorUiState`. */
export interface TraktPickerState {
  editingIndex: number | null;
  input: string;
  titleInput: string;
  mediaType: MediaType;
  mediaBoth: boolean;
  sortBy: string;
  sortHow: string;
  searchResults: TraktListResult[];
  trendingResults: TraktListResult[];
  popularResults: TraktListResult[];
  searchError: string | null;
}

export function initialTraktPickerState(): TraktPickerState {
  return {
    editingIndex: null,
    input: "",
    titleInput: "",
    mediaType: "MOVIE",
    mediaBoth: true,
    sortBy: "rank",
    sortHow: "asc",
    searchResults: [],
    trendingResults: [],
    popularResults: [],
    searchError: null,
  };
}

/** `TmdbCollectionMediaType.fromString`. */
export function mediaTypeOf(value: string | null | undefined): MediaType {
  const raw = (value ?? "").trim().toLowerCase();
  return raw === "tv" || raw === "series" ? "TV" : "MOVIE";
}

/** The source type a builder mode adds (`PRESETS` builds a DISCOVER source). */
export function sourceTypeForMode(mode: TmdbBuilderMode): string {
  switch (mode) {
    case "LIST":
      return "LIST";
    case "COLLECTION":
      return "COLLECTION";
    case "PRODUCTION":
      return "COMPANY";
    case "NETWORK":
      return "NETWORK";
    case "PERSON":
      return "PERSON";
    case "DIRECTOR":
      return "DIRECTOR";
    default:
      return "DISCOVER";
  }
}

/** The `tmdbType()` of a stored source: its type, or DISCOVER when missing or unknown. */
export function tmdbTypeOf(source: CollectionSource): string {
  const raw = (source.tmdbSourceType ?? "").toUpperCase();
  return ["LIST", "COLLECTION", "COMPANY", "NETWORK", "DISCOVER", "PERSON", "DIRECTOR"].includes(raw)
    ? raw
    : "DISCOVER";
}

/** `coverMetadataSourceTypes`: the sources whose TMDB artwork can become the folder cover. */
export const COVER_METADATA_SOURCE_TYPES = ["COLLECTION", "COMPANY", "NETWORK", "PERSON", "DIRECTOR"];

/** The picker controls each mode shows (`showMediaControls` / `showSortControls` / filters). */
export function tmdbModeControls(mode: TmdbBuilderMode): {
  requiresId: boolean;
  media: boolean;
  sort: boolean;
  filters: boolean;
} {
  return {
    requiresId: sourceTypeForMode(mode) !== "DISCOVER",
    media: ["PRODUCTION", "PERSON", "DIRECTOR", "DISCOVER"].includes(mode),
    sort: ["PRODUCTION", "NETWORK", "PERSON", "DIRECTOR", "DISCOVER"].includes(mode),
    filters: mode === "DISCOVER",
  };
}

/** `setTmdbBuilderMode`. */
export function withTmdbBuilderMode(state: TmdbPickerState, mode: TmdbBuilderMode): TmdbPickerState {
  return {
    ...state,
    mode,
    mediaType: mode === "NETWORK" ? "TV" : state.mediaType,
    sortBy: mode === "LIST" || mode === "COLLECTION" ? TMDB_SORT.ORIGINAL : TMDB_SORT.POPULAR_DESC,
    mediaBoth: mode === "NETWORK" || mode === "LIST" || mode === "COLLECTION" ? false : state.mediaBoth,
    companyResults: [],
    collectionResults: [],
    searchError: null,
  };
}

/** `tmdbSelectedMediaTypes` (the result rows) / `selectedTraktMediaTypes`. */
export function selectedMediaTypes(mediaBoth: boolean, mediaType: MediaType): MediaType[] {
  return mediaBoth ? ["MOVIE", "TV"] : [mediaType];
}

/** `selectedMediaTypes(state, sourceType)`: what an input-built source covers. */
export function inputMediaTypes(state: TmdbPickerState, sourceType: string): MediaType[] {
  if (sourceType === "NETWORK") return ["TV"];
  if (sourceType === "COLLECTION" || sourceType === "LIST") return ["MOVIE"];
  return selectedMediaTypes(state.mediaBoth, state.mediaType);
}

/** `titleForMedia` / `tmdbTitleForMedia`: the title, with the media suffix when both are added. */
export function titleForMedia(
  title: string,
  mediaType: MediaType,
  addSuffix: boolean,
  moviesSuffix: string,
  seriesSuffix: string,
): string {
  if (!addSuffix) return title;
  return `${title} ${mediaType === "MOVIE" ? moviesSuffix : seriesSuffix}`;
}

/** `parseTmdbId`: a number, or the id after `list/`, `collection/`, … or in `id=`. */
export function parseTmdbId(input: string): number | null {
  const trimmed = input.trim();
  const asInt = (text: string | undefined) => {
    if (text === undefined || !/^[+-]?\d+$/.test(text)) return null;
    const value = Number(text);
    return value >= -2147483648 && value <= 2147483647 ? value : null;
  };
  const whole = asInt(trimmed);
  if (whole !== null) return whole;
  const inPath = /(?:list|collection|company|network|person)\/(\d+)/.exec(trimmed);
  const fromPath = asInt(inPath?.[1]);
  if (fromPath !== null) return fromPath;
  return asInt(/[?&]id=(\d+)/.exec(trimmed)?.[1]);
}

/** `String.isTraktListIdentifierInput`: a number, a Trakt URL or an `id=` parameter. */
export function isTraktListIdentifierInput(input: string): boolean {
  const trimmed = input.trim();
  if (!trimmed) return false;
  if (/^[+-]?\d+$/.test(trimmed) && Number.isSafeInteger(Number(trimmed))) return true;
  if (trimmed.toLowerCase().includes("trakt.tv/")) return true;
  return /[?&]id=([^&#/]+)/.test(trimmed);
}

/** The base title of an input-built TMDB source (`addTmdbSourceFromInput`). */
export function tmdbInputBaseTitle(t: Translate, titleInput: string, sourceType: string, id: number | null): string {
  if (titleInput.trim()) return titleInput;
  const idText = id === null ? "" : String(id);
  const format: Record<string, string> = {
    LIST: "collections_editor_tmdb_list_title_format",
    COLLECTION: "collections_editor_tmdb_collection_title_format",
    COMPANY: "collections_editor_tmdb_production_title_format",
    NETWORK: "collections_editor_tmdb_network_title_format",
    PERSON: "collections_editor_tmdb_person_title_format",
    DIRECTOR: "collections_editor_tmdb_director_title_format",
  };
  return format[sourceType] ? t(format[sourceType], idText).trim() : t("collections_editor_tmdb_discover");
}

/** `Double.toString()` of a filter value: a whole number keeps `.0`. */
export function kotlinDoubleText(value: number): string {
  if (!Number.isFinite(value)) return Number.isNaN(value) ? "NaN" : value > 0 ? "Infinity" : "-Infinity";
  const abs = Math.abs(value);
  if (abs >= 1e7 || (abs > 0 && abs < 1e-3)) {
    const [mantissa, exponent] = value.toExponential().split("e");
    return `${mantissa.includes(".") ? mantissa : `${mantissa}.0`}E${Number(exponent)}`;
  }
  return Number.isInteger(value) ? value.toFixed(1) : String(value);
}

/** `String.toDoubleOrNull()`. */
export function kotlinToDoubleOrNull(text: string): number | null {
  if (!/^[\x00-\x20]*[+-]?(NaN|Infinity|((\d+\.?\d*|\.\d+)([eE][+-]?\d+)?)[fFdD]?)[\x00-\x20]*$/.test(text)) {
    return null;
  }
  return Number.parseFloat(text.trim().replace(/[fFdD]$/, ""));
}

/** `String.toIntOrNull()`. */
export function kotlinToIntOrNull(text: string): number | null {
  if (!/^[+-]?\d+$/.test(text)) return null;
  const value = Number(text);
  return value >= -2147483648 && value <= 2147483647 ? value : null;
}

/** `tmdbSortLabel`. */
export function tmdbSortLabel(t: Translate, sort: string): string {
  switch (sort) {
    case TMDB_SORT.ORIGINAL:
      return t("collections_editor_tmdb_sort_original");
    case TMDB_SORT.VOTE_AVERAGE_DESC:
      return t("collections_editor_tmdb_sort_top_rated");
    case TMDB_SORT.VOTE_COUNT_DESC:
      return t("collections_editor_tmdb_sort_vote_count");
    case TMDB_SORT.RELEASE_DATE_DESC:
    case TMDB_SORT.FIRST_AIR_DATE_DESC:
      return t("collections_editor_tmdb_sort_recent");
    default:
      return t("collections_editor_tmdb_sort_popular");
  }
}

/** The sort chips: popular, top rated, most voted, then the recent sort of the media type. */
export function tmdbSortChips(state: TmdbPickerState): string[] {
  return [
    TMDB_SORT.POPULAR_DESC,
    TMDB_SORT.VOTE_AVERAGE_DESC,
    TMDB_SORT.VOTE_COUNT_DESC,
    state.mediaType === "TV" && !state.mediaBoth ? TMDB_SORT.FIRST_AIR_DATE_DESC : TMDB_SORT.RELEASE_DATE_DESC,
  ];
}

/** `tmdbSourceSubtitle`. */
export function tmdbSourceSubtitle(t: Translate, source: CollectionSource): string {
  const media =
    mediaTypeOf(source.mediaType) === "MOVIE" ? t("collections_editor_tmdb_movies") : t("collections_editor_tmdb_series");
  const known = Object.values(TMDB_SORT) as string[];
  const sort =
    source.sortBy != null && known.includes(source.sortBy)
      ? tmdbSortLabel(t, source.sortBy)
      : t("collections_editor_tmdb_sort_popular");
  // `TmdbCollectionSourceType.valueOf(tmdbSourceType.orEmpty())`: exact names only.
  const type = ["LIST", "COLLECTION", "COMPANY", "NETWORK", "DISCOVER", "PERSON", "DIRECTOR"].includes(
    source.tmdbSourceType ?? "",
  )
    ? source.tmdbSourceType
    : "DISCOVER";
  switch (type) {
    case "LIST":
      return t("collections_editor_tmdb_subtitle_list");
    case "COLLECTION":
      return t("collections_editor_tmdb_subtitle_movie_collection");
    case "COMPANY":
      return [t("collections_editor_tmdb_subtitle_production"), media, sort].join(" • ");
    case "NETWORK":
      return [t("collections_editor_tmdb_subtitle_network"), t("collections_editor_tmdb_series"), sort].join(" • ");
    case "PERSON":
      return [t("collections_editor_tmdb_subtitle_person"), media, sort].join(" • ");
    case "DIRECTOR":
      return [t("collections_editor_tmdb_subtitle_director"), media, sort].join(" • ");
    default:
      return [t("collections_editor_tmdb_subtitle_discover"), media, sort].join(" • ");
  }
}

/** `traktSortOptions`: value and label of each list sort, in `TraktListSort` order. */
export function traktSortOptions(t: Translate): [string, string][] {
  return [
    ["rank", t("collections_editor_trakt_sort_list_order")],
    ["added", t("collections_editor_trakt_sort_recently_added")],
    ["title", t("collections_editor_trakt_sort_title")],
    ["released", t("collections_editor_trakt_sort_released")],
    ["runtime", t("collections_editor_trakt_sort_runtime")],
    ["popularity", t("collections_editor_trakt_sort_popular")],
    ["percentage", t("collections_editor_trakt_sort_percentage")],
    ["votes", t("collections_editor_trakt_sort_votes")],
  ];
}

/** `traktSourceSubtitle`: media • sort • direction • list id. */
export function traktSourceSubtitle(
  t: Translate,
  source: CollectionSource,
  normalizeSort: (value: string | null | undefined) => string,
  normalizeHow: (value: string | null | undefined) => string,
): string {
  const media =
    mediaTypeOf(source.mediaType) === "MOVIE" ? t("collections_editor_tmdb_movies") : t("collections_editor_tmdb_series");
  const sort = traktSortOptions(t).find(([value]) => value === normalizeSort(source.sortBy))?.[1] ?? "";
  const how =
    normalizeHow(source.sortHow) === "desc"
      ? t("collections_editor_trakt_descending")
      : t("collections_editor_trakt_ascending");
  const id = t("collections_editor_trakt_list_id_format", source.traktListId != null ? String(source.traktListId) : "");
  return [media, sort, how, id].join(" • ");
}

/** `toPublicListResult`'s texts: title (or the fallback), owner and counts (or "public list"). */
export function traktListResult(t: Translate, raw: TraktPublicListRaw): TraktListResult {
  const stats: string[] = [];
  if (raw.itemCount != null) stats.push(t("collections_trakt_list_items_count", raw.itemCount));
  if (raw.likeCount != null) stats.push(t("collections_trakt_list_likes_count", raw.likeCount));
  const subtitle = [...(raw.owner ? [raw.owner] : []), ...stats].join(" • ");
  return {
    traktListId: raw.traktListId,
    title: raw.name ?? t("collections_editor_trakt_fallback_title", raw.traktListId),
    subtitle: subtitle.trim() ? subtitle : t("collections_trakt_public_list"),
    coverImageUrl: raw.coverImageUrl,
  };
}

/**
 * `addTmdbSources` / `addTraktSourcesToFolder`: the folder's sources with the new ones whose
 * `catalogRouteKey` is not there yet, or `null` when nothing is new. A Trakt edit leaves the
 * edited source's key out (`excludeIndex`) and, when that source is a Trakt list, puts the new
 * sources in its place (`replace`).
 */
export function mergeNewSources(
  existing: CollectionSource[],
  incoming: CollectionSource[],
  keyOf: (source: CollectionSource) => string,
  excludeIndex: number | null = null,
  replace = false,
): { sources: CollectionSource[]; added: CollectionSource[] } | null {
  const keys = new Set(existing.flatMap((source, index) => (index === excludeIndex ? [] : [keyOf(source)])));
  const added = incoming.filter((source) => {
    const key = keyOf(source);
    if (keys.has(key)) return false;
    keys.add(key);
    return true;
  });
  if (added.length === 0) return null;
  if (replace && excludeIndex !== null && excludeIndex >= 0 && excludeIndex < existing.length) {
    const sources = [...existing];
    sources.splice(excludeIndex, 1, ...added);
    return { sources, added };
  }
  return { sources: [...existing, ...added], added };
}
