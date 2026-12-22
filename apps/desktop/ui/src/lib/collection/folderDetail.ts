// `FolderDetailRepository.kt` (9419c682c): the tabs of a collection folder and how they load.
import type {
  AddonCatalog,
  CollectionFolder,
  CollectionItem,
  CollectionSource,
  ManagedAddon,
  MetaPreview,
} from "../api";

/** `FolderViewMode.fromString`. */
export type FolderViewMode = "TABBED_GRID" | "ROWS" | "FOLLOW_LAYOUT";
export function folderViewMode(value: string | null | undefined): FolderViewMode {
  const upper = (value ?? "").toUpperCase();
  return upper === "FOLLOW_LAYOUT" || upper === "ROWS" ? upper : "TABBED_GRID";
}

export interface FolderTab {
  label: string;
  typeLabel: string;
  source: CollectionSource | null;
  sourceKey: string | null;
  manifestUrl: string | null;
  type: string;
  catalogId: string;
  genre: string | null;
  supportsPagination: boolean;
  items: MetaPreview[];
  isLoading: boolean;
  isLoadingMore: boolean;
  nextSkip: number | null;
  consecutiveDuplicatePages: number;
  error: string | null;
  isAllTab: boolean;
}

export function canLoadMore(tab: FolderTab): boolean {
  return tab.supportsPagination && tab.nextSkip !== null;
}

/** `CollectionSource.isTmdb`. */
export const isTmdb = (source: CollectionSource) => source.provider.toLowerCase() === "tmdb";
/** `CollectionSource.isTrakt`. */
export const isTrakt = (source: CollectionSource) => source.provider.toLowerCase() === "trakt";
/** A TMDB or Trakt source, resolved by `collectionSourcePage` instead of an addon. */
export const isDirectSource = (source: CollectionSource | null | undefined): source is CollectionSource =>
  !!source && (isTmdb(source) || isTrakt(source));

/** `TmdbCollectionMediaType.fromString`: `tv` / `series` (any case, trimmed) or a movie. */
export function tmdbMediaType(value: string | null | undefined): "MOVIE" | "TV" {
  const raw = (value ?? "").trim().toLowerCase();
  return raw === "tv" || raw === "series" ? "TV" : "MOVIE";
}

/** `TraktListSort` values, in declaration order. */
export const TRAKT_LIST_SORTS = [
  "rank",
  "added",
  "title",
  "released",
  "runtime",
  "popularity",
  "percentage",
  "votes",
] as const;

/** `TraktListSort.normalize`. */
export function normalizeTraktListSort(value: string | null | undefined): string {
  const raw = (value ?? "").trim().toLowerCase();
  return (TRAKT_LIST_SORTS as readonly string[]).includes(raw) ? raw : "rank";
}

/** `TraktSortHow.normalize`. */
export function normalizeTraktSortHow(value: string | null | undefined): string {
  return (value ?? "").trim().toLowerCase() === "desc" ? "desc" : "asc";
}

/** `String.hashCode()` on the JVM, in 32-bit integers. */
function stringHashCode(value: string): number {
  let hash = 0;
  for (let index = 0; index < value.length; index++) {
    hash = (Math.imul(hash, 31) + value.charCodeAt(index)) | 0;
  }
  return hash;
}

/** `Double.hashCode()`: the IEEE bits folded `bits xor (bits ushr 32)`. */
function doubleHashCode(value: number): number {
  const view = new DataView(new ArrayBuffer(8));
  // `doubleToLongBits` maps every NaN to the canonical one.
  view.setFloat64(0, Number.isNaN(value) ? NaN : value);
  return (view.getInt32(0) ^ view.getInt32(4)) | 0;
}

/** The `TmdbCollectionFilters` properties in declaration order, with their Kotlin types. */
const TMDB_FILTER_FIELDS: [keyof NonNullable<CollectionSource["filters"]>, "s" | "d" | "i"][] = [
  ["withGenres", "s"],
  ["withoutGenres", "s"],
  ["releaseDateGte", "s"],
  ["releaseDateLte", "s"],
  ["voteAverageGte", "d"],
  ["voteAverageLte", "d"],
  ["voteCountGte", "i"],
  ["withOriginalLanguage", "s"],
  ["withOriginCountry", "s"],
  ["withKeywords", "s"],
  ["withoutKeywords", "s"],
  ["withCompanies", "s"],
  ["withoutCompanies", "s"],
  ["withNetworks", "s"],
  ["year", "i"],
  ["watchRegion", "s"],
  ["withWatchProviders", "s"],
  ["withoutWatchProviders", "s"],
];

/**
 * `filters.hashCode()`: the data class hash of `TmdbCollectionFilters` (`result * 31 + hash` over
 * its properties, 0 for null), and 0 for no filters (`Any?.hashCode()`).
 */
export function tmdbFiltersHashCode(filters: CollectionSource["filters"]): number {
  if (!filters || typeof filters !== "object") return 0;
  let result = 0;
  TMDB_FILTER_FIELDS.forEach(([key, kind], index) => {
    const value = filters[key];
    let hash = 0;
    if (value !== null && value !== undefined) {
      if (kind === "s") hash = stringHashCode(String(value));
      else if (kind === "d") hash = doubleHashCode(Number(value));
      else hash = Number(value) | 0;
    }
    result = index === 0 ? hash : (Math.imul(result, 31) + hash) | 0;
  });
  return result;
}

/** `normalizedOptionalGenre`. */
function normalizedOptionalGenre(genre: string | null | undefined): string | null {
  const value = genre?.trim();
  return value && value.toLowerCase() !== "none" ? value : null;
}

/** `CollectionFolder.resolvedSources`: the sources, or the legacy catalog sources. */
export function resolvedSources(folder: CollectionFolder): CollectionSource[] {
  if (folder.sources.length > 0) return folder.sources;
  return folder.catalogSources.map((source) => ({
    provider: "addon",
    addonId: source.addonId,
    type: source.type,
    catalogId: source.catalogId,
    genre: normalizedOptionalGenre(source.genre),
  }));
}

/** `CollectionSource.addonCatalogSource`. */
export function addonCatalogSource(
  source: CollectionSource,
): { addonId: string; type: string; catalogId: string; genre: string | null } | null {
  if (isTmdb(source) || isTrakt(source)) return null;
  const addonId = source.addonId?.trim() ? source.addonId : null;
  const type = source.type?.trim() ? source.type : null;
  const catalogId = source.catalogId?.trim() ? source.catalogId : null;
  if (!addonId || !type || !catalogId) return null;
  return { addonId, type, catalogId, genre: normalizedOptionalGenre(source.genre) };
}

/** `CollectionCatalogResolver.findCollectionCatalog`: the declared addon first, then any addon. */
export function findCollectionCatalog(
  addons: ManagedAddon[],
  source: { addonId: string; type: string; catalogId: string },
): { addon: ManagedAddon; catalog: AddonCatalog } | null {
  const active = addons.filter((addon) => addon.enabled && addon.manifest);
  const findSourceCatalog = (catalogs: AddonCatalog[]) =>
    catalogs.find((catalog) => catalog.id === source.catalogId && catalog.type === source.type) ??
    catalogs.find(
      (catalog) => catalog.id === source.catalogId.split(",")[0] && catalog.type === source.type,
    );
  const declared = active.find((addon) => addon.manifest?.id === source.addonId);
  const declaredCatalog = declared ? findSourceCatalog(declared.manifest!.catalogs) : undefined;
  if (declared && declaredCatalog) return { addon: declared, catalog: declaredCatalog };
  for (const addon of active) {
    const catalog = addon.manifest!.catalogs.find(
      (entry) => entry.id === source.catalogId && entry.type === source.type,
    );
    if (catalog) return { addon, catalog };
  }
  return null;
}

/** `folderCatalogTabLabel`: catalog name and genre, then the type with "Show catalog type". */
export function folderCatalogTabLabel(
  catalogName: string,
  typeLabel: string,
  genre: string | null,
  showCatalogType: boolean,
  withType: (name: string, type: string) => string,
): string {
  const name = genre !== null ? `${catalogName} · ${genre}` : catalogName;
  return showCatalogType && typeLabel.trim() ? withType(name, typeLabel) : name;
}

/** `CollectionSource.catalogRouteKey`. */
export function catalogRouteKey(source: CollectionSource): string {
  if (isTmdb(source)) {
    return `tmdb_${source.tmdbSourceType ?? "null"}_${source.tmdbId ?? "null"}_${source.mediaType ?? "null"}_${source.sortBy ?? "null"}_${tmdbFiltersHashCode(source.filters)}`;
  }
  if (isTrakt(source)) {
    return `trakt_${source.traktListId ?? "null"}_${source.mediaType ?? "null"}_${normalizeTraktListSort(source.sortBy)}_${normalizeTraktSortHow(source.sortHow)}`;
  }
  return `addon_${source.addonId ?? "null"}_${source.type ?? "null"}_${source.catalogId ?? "null"}_${source.genre ?? ""}`;
}

/** `tmdbCatalogId`. */
function tmdbCatalogId(source: CollectionSource): string {
  const id = source.tmdbId != null ? `_${source.tmdbId}` : "";
  return `tmdb_${(source.tmdbSourceType ?? "").toLowerCase()}${id}_${(source.mediaType ?? "").toLowerCase()}`;
}

/** `traktCatalogId`. */
function traktCatalogId(source: CollectionSource): string {
  return [
    "trakt",
    "list",
    source.traktListId != null ? String(source.traktListId) : "",
    (source.mediaType ?? "").toLowerCase(),
    normalizeTraktListSort(source.sortBy),
    normalizeTraktSortHow(source.sortHow),
  ].join("_");
}

function emptyTab(partial: Partial<FolderTab> & Pick<FolderTab, "label">): FolderTab {
  return {
    typeLabel: "",
    source: null,
    sourceKey: null,
    manifestUrl: null,
    type: "",
    catalogId: "",
    genre: null,
    supportsPagination: false,
    items: [],
    isLoading: true,
    isLoadingMore: false,
    nextSkip: null,
    consecutiveDuplicatePages: 0,
    error: null,
    isAllTab: false,
    ...partial,
  };
}

export interface FolderTabStrings {
  all: string;
  traktMovieList: string;
  traktSeriesList: string;
  addonNotFound: (addonId: string) => string;
  typeLabel: (type: string) => string;
  withType: (name: string, type: string) => string;
}

export interface FolderInitialState {
  folder: CollectionFolder | null;
  collectionTitle: string;
  viewMode: FolderViewMode;
  tabs: FolderTab[];
  showAllTab: boolean;
}

/**
 * `FolderDetailRepository.initialize`: an "All" tab when the collection shows it and the folder
 * has more than one source, then one tab per source. A missing addon catalog is a failed tab.
 */
export function initialFolderState(
  collections: CollectionItem[],
  collectionId: string,
  folderId: string,
  addons: ManagedAddon[],
  showCatalogType: boolean,
  strings: FolderTabStrings,
): FolderInitialState {
  const collection = collections.find((entry) => entry.id === collectionId);
  const folder = collection?.folders.find((entry) => entry.id === folderId) ?? null;
  if (!collection || !folder) {
    return { folder: null, collectionTitle: "", viewMode: "TABBED_GRID", tabs: [], showAllTab: false };
  }
  const sources = resolvedSources(folder);
  const showAll = collection.showAllTab && sources.length > 1;
  const tabs: FolderTab[] = [];
  if (showAll) tabs.push(emptyTab({ label: strings.all, isAllTab: true }));
  for (const source of sources) {
    const mediaIsTv = tmdbMediaType(source.mediaType) === "TV";
    const type = mediaIsTv ? "series" : "movie";
    if (isTmdb(source)) {
      const sourceType = source.tmdbSourceType ?? "";
      tabs.push(
        emptyTab({
          label: source.title?.trim() ? source.title : "TMDB",
          typeLabel: "TMDB",
          source,
          sourceKey: catalogRouteKey(source),
          type,
          catalogId: tmdbCatalogId(source),
          supportsPagination: !["COLLECTION", "PERSON", "DIRECTOR"].includes(sourceType),
        }),
      );
    } else if (isTrakt(source)) {
      tabs.push(
        emptyTab({
          label: source.title?.trim() ? source.title : "Trakt",
          typeLabel: mediaIsTv ? strings.traktSeriesList : strings.traktMovieList,
          source,
          sourceKey: catalogRouteKey(source),
          type,
          catalogId: traktCatalogId(source),
          supportsPagination: true,
        }),
      );
    } else {
      const catalogSource = addonCatalogSource(source);
      if (!catalogSource) continue;
      const resolved = findCollectionCatalog(addons, catalogSource);
      const typeLabel = strings.typeLabel(catalogSource.type);
      tabs.push(
        emptyTab({
          label: folderCatalogTabLabel(
            resolved?.catalog.name ?? catalogSource.catalogId,
            typeLabel,
            catalogSource.genre,
            showCatalogType,
            strings.withType,
          ),
          typeLabel,
          source,
          sourceKey: catalogRouteKey(source),
          manifestUrl: resolved?.addon.manifestUrl ?? null,
          type: catalogSource.type,
          catalogId: catalogSource.catalogId,
          genre: catalogSource.genre,
          supportsPagination:
            resolved?.catalog.extra.some((extra) => extra.name.toLowerCase() === "skip") ?? false,
          isLoading: resolved !== null,
          error: resolved === null ? strings.addonNotFound(catalogSource.addonId) : null,
        }),
      );
    }
  }
  return {
    folder,
    collectionTitle: collection.title,
    viewMode: folderViewMode(collection.viewMode),
    tabs,
    showAllTab: showAll,
  };
}

const stableKey = (item: MetaPreview) => `${item.type}:${item.id}`;

/** `rebuildAllTab`: a round-robin merge of the source tabs, without duplicates. */
export function rebuildAllTab(tabs: FolderTab[]): FolderTab[] {
  const allIndex = tabs.findIndex((tab) => tab.isAllTab);
  if (allIndex < 0) return tabs;
  const sourceTabs = tabs.filter((tab) => !tab.isAllTab);
  const merged: MetaPreview[] = [];
  const seen = new Set<string>();
  const longest = Math.max(0, ...sourceTabs.map((tab) => tab.items.length));
  for (let index = 0; index < longest; index++) {
    for (const tab of sourceTabs) {
      const item = tab.items[index];
      if (item && !seen.has(stableKey(item))) {
        seen.add(stableKey(item));
        merged.push(item);
      }
    }
  }
  const error = sourceTabs.find((tab) => tab.error !== null)?.error ?? null;
  const next = [...tabs];
  next[allIndex] = {
    ...next[allIndex],
    items: merged,
    isLoading: sourceTabs.some((tab) => tab.isLoading),
    isLoadingMore: sourceTabs.some((tab) => tab.isLoadingMore),
    error: merged.length === 0 ? error : null,
  };
  return next;
}

/**
 * `getCatalogSectionsForRows`: one row per source tab with items, keyed `folder_<id>_<label>`
 * (`withDuplicateSafeLazyKeys`). A TMDB/Trakt tab needs its source key, an addon tab its addon.
 */
export function folderRowSections(
  tabs: FolderTab[],
  folderId: string,
): { tab: FolderTab; key: string }[] {
  const seen = new Map<string, number>();
  return tabs
    .filter((tab) => !tab.isAllTab && tab.items.length > 0)
    .filter((tab) => {
      const direct = tab.source !== null && (isTmdb(tab.source) || isTrakt(tab.source));
      return direct ? tab.sourceKey !== null : tab.manifestUrl !== null;
    })
    .map((tab) => {
      const base = `folder_${folderId}_${tab.label}`;
      const count = seen.get(base) ?? 0;
      seen.set(base, count + 1);
      return { tab, key: count === 0 ? base : `${base}#${count}` };
    });
}

/** `selectedTabCanLoadMore`. */
export function selectedTabCanLoadMore(tabs: FolderTab[], index: number): boolean {
  const tab = tabs[index];
  if (!tab) return false;
  return tab.isAllTab ? tabs.some((entry) => !entry.isAllTab && canLoadMore(entry)) : canLoadMore(tab);
}

/** `selectedTabIsLoadingMore`. */
export function selectedTabIsLoadingMore(tabs: FolderTab[], index: number): boolean {
  const tab = tabs[index];
  if (!tab) return false;
  return tab.isAllTab ? tabs.some((entry) => !entry.isAllTab && entry.isLoadingMore) : tab.isLoadingMore;
}
