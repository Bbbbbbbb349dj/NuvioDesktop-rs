import { Channel, invoke } from "@tauri-apps/api/core";
import { localizeMessage, t } from "./i18n.svelte";
import { withRemovalConfirmation } from "./removalConfirmation.svelte";
import {
  showTrackingMembershipRewriteFeedback,
  type LibraryAddResult,
  type MembershipResolution,
} from "./library/trackingMembership";
import { isReleaseAired } from "./release";
import { streamInfoLabels } from "./streamInfoLabels";
import { targetImageEdge, type ImageSurface } from "./imagePolicy";
import { currentPlayerControlsTheme } from "./playerControlsTheme";
import { imageProtocolUrl } from "./desktopPlatform";

/** Mirrors of the serde shapes exposed by `apps/desktop/src-tauri/src/api.rs`. */

export interface AddonExtra {
  name: string;
  isRequired: boolean;
  options: string[];
  optionsLimit: number | null;
  /** The manifest's `default` value for this extra, if any. */
  defaultValue?: string | null;
}

export interface AddonCatalog {
  type: string;
  id: string;
  name: string;
  extra: AddonExtra[];
  /** Short-form `extraRequired` names. */
  extraRequired?: string[];
  /** The manifest's `showInHome`, or null when it declares none. */
  showInHome?: boolean | null;
}

export interface AddonManifest {
  id: string;
  name: string;
  description: string;
  version: string;
  logoUrl: string | null;
  resources: { name: string; types: string[]; idPrefixes: string[] }[];
  types: string[];
  idPrefixes: string[];
  catalogs: AddonCatalog[];
  behaviorHints: {
    configurable: boolean;
    configurationRequired: boolean;
    adult: boolean;
    p2p: boolean;
  };
  transportUrl: string;
}

export interface ManagedAddon {
  manifestUrl: string;
  manifest: AddonManifest | null;
  userSetName: string | null;
  enabled: boolean;
  isRefreshing: boolean;
  errorMessage: string | null;
}

export interface MetaPreview {
  id: string;
  type: string;
  name: string;
  poster: string | null;
  banner: string | null;
  logo: string | null;
  posterShape: "poster" | "square" | "landscape";
  description: string | null;
  releaseInfo: string | null;
  rawReleaseDate: string | null;
  imdbRating: string | null;
  genres: string[];
  landscapePoster: string | null;
  runtime: string | null;
  status: string | null;
  ageRating: string | null;
  language: string | null;
  popularity: number | null;
  /** Original poster before a custom poster overlay (`CustomPosterOverlay.kt`). */
  rawPosterUrl?: string | null;
  rawLandscapePosterUrl?: string | null;
}

export interface CatalogPage {
  items: MetaPreview[];
  rawItemCount: number;
  nextSkip?: number | null;
  hasMore?: boolean | null;
}

export interface MetaVideo {
  id: string;
  title: string;
  released: string | null;
  available: boolean;
  thumbnail: string | null;
  seasonPoster: string | null;
  season: number | null;
  episode: number | null;
  overview: string | null;
  runtime: number | null;
  rating: number | null;
}

export interface MetaDetails {
  id: string;
  type: string;
  name: string;
  imdbId: string | null;
  poster: string | null;
  background: string | null;
  logo: string | null;
  description: string | null;
  releaseInfo: string | null;
  status: string | null;
  imdbRating: string | null;
  /** `externalRatings` (MDBList). */
  externalRatings?: MetaExternalRating[];
  ageRating: string | null;
  runtime: string | null;
  genres: string[];
  director: string[];
  writer: string[];
  country: string | null;
  language: string | null;
  awards: string | null;
  website: string | null;
  cast: { name: string; role: string | null; photo: string | null; tmdbId: number | null }[];
  productionCompanies: MetaCompany[];
  networks: MetaCompany[];
  lastAirDate: string | null;
  hasScheduledVideos: boolean;
  defaultVideoId: string | null;
  moreLikeThis: MetaPreview[];
  moreLikeThisSource: "TMDB" | "TRAKT" | "SIMKL" | null;
  collectionName: string | null;
  collectionItems: MetaPreview[];
  trailers: MetaTrailer[];
  links: { name: string; category: string; url: string }[];
  /** Season number → poster URL, serialised as `[season, url]` pairs. */
  seasonPosters: [number, string][];
  videos: MetaVideo[];
}

export interface MetaTrailer {
  id: string;
  key: string;
  name: string;
  site: string;
  size: number | null;
  type: string;
  official: boolean;
  publishedAt: string | null;
  seasonNumber: number | null;
  displayName: string | null;
  iso6391: string | null;
  url: string | null;
  thumbnail: string | null;
  fromTmdb: boolean;
}

export interface MetaCompany {
  name: string;
  logo: string | null;
  tmdbId: number | null;
}

/** `StreamBadgeRules` / `StreamBadgeImport` / `StreamBadgeFilter` / `StreamBadgeGroup`. */
export interface StreamBadgeFilter {
  id: string;
  groupId: string;
  name: string;
  pattern: string;
  imageURL: string;
  isEnabled: boolean;
  tagColor: string;
  tagStyle: string;
  textColor: string;
  borderColor: string;
}

export interface StreamBadgeGroup {
  id: string;
  name: string;
  color: string;
  isExpanded: boolean;
}

export interface StreamBadgeImport {
  sourceUrl: string;
  filters: StreamBadgeFilter[];
  groups: StreamBadgeGroup[];
  isActive: boolean;
}

export interface StreamBadgeRules {
  imports: StreamBadgeImport[];
}

export type StreamBadgePlacement = "TOP" | "BOTTOM";
export type StreamBackgroundMode = "Normal" | "Cinematic";

/** `StreamBadgeSettingsUiState`. */
export interface StreamBadgeSettings {
  rules: StreamBadgeRules;
  showFileSizeBadges: boolean;
  showAddonLogo: boolean;
  showInPlayer: boolean;
  playerBadgeSource: string;
  badgePlacement: StreamBadgePlacement;
  backgroundMode: StreamBackgroundMode;
}

export type StreamBadgePreferences = Omit<StreamBadgeSettings, "rules">;

export const streamBadgeSettingsGet = () => invoke<StreamBadgeSettings>("stream_badge_settings_get");
export const streamBadgeSettingsSet = (preferences: StreamBadgePreferences) =>
  invoke<StreamBadgeSettings>("stream_badge_settings_set", { preferences });
export const streamBadgeRulesImport = (url: string) =>
  invoke<StreamBadgeRules>("stream_badge_rules_import", { url });
export const streamBadgeRulesSetActive = (sourceUrl: string) =>
  invoke<StreamBadgeRules>("stream_badge_rules_set_active", { sourceUrl });
export const streamBadgeRulesDelete = (sourceUrl: string) =>
  invoke<StreamBadgeRules>("stream_badge_rules_delete", { sourceUrl });

export interface StreamBadge {
  name: string;
  imageURL: string;
  tagColor: string;
  tagStyle: string;
  textColor: string;
  borderColor: string;
}

export interface StreamItem {
  name: string | null;
  title: string | null;
  description: string | null;
  url: string | null;
  infoHash: string | null;
  fileIdx: number | null;
  sources?: string[];
  externalUrl: string | null;
  /** `clientResolve` (debrid / torrent resolve hints). */
  clientResolve?: StreamClientResolve | null;
  nzbUrl?: string | null;
  /** The NNTP servers the engine reads `nzbUrl`'s articles from (`nzbServers`). */
  nzbServers?: string[];
  fileMustInclude?: string | null;
  /** When a built-in Usenet release was posted, in epoch ms (`publishedAt`). */
  publishedAt?: number | null;
  usenetSeason?: number | null;
  usenetEpisode?: number | null;
  sourceName: string | null;
  addonName: string;
  addonId: string;
  addonLogo: string | null;
  streamType?: string | null;
  badges: StreamBadge[];
  externalSubtitles: { url: string; language: string; name: string | null; headers?: Record<string, string> | null }[];
  serverTarget?: { item: { connectionId: string; itemId: string }; mediaSourceId: string | null } | null;
  behaviorHints: {
    videoHash: string | null;
    bingeGroup: string | null;
    notWebReady: boolean;
    filename: string | null;
    videoSize: number | null;
    clearKeys?: string | null;
    proxyHeaders: {
      request: Record<string, string> | null;
      response: Record<string, string> | null;
    } | null;
  };
}

export interface StreamGroup {
  addonId: string;
  addonName: string;
  addonLogo: string | null;
  streams: StreamItem[];
}

export interface LibraryItem {
  id: string;
  type: string;
  name: string;
  poster: string | null;
  banner: string | null;
  logo: string | null;
  description: string | null;
  releaseInfo: string | null;
  imdbRating: string | null;
  genres: string[];
  posterShape: "poster" | "square" | "landscape";
  addonBaseUrl: string | null;
  landscapePoster: string | null;
  /** Provider lists and ranks (`listKeys`, `traktRank`, `listRanks`); absent for local items. */
  listKeys?: string[];
  traktRank?: number;
  listRanks?: Record<string, number>;
  imdbId?: string;
  tmdbId?: number;
  traktId?: number;
  /** The provider's media category (e.g. "anime") while `type` stays movie/series. */
  mediaCategory?: string;
  savedAtEpochMs: number;
  rawPosterUrl?: string | null;
  /** The Nuvio library status (upstream PR #3021); absent on provider items. */
  status?: "WATCHING" | "PLAN_TO_WATCH" | "ON_HOLD" | "COMPLETED" | "DROPPED" | null;
  statusUpdatedAt?: number;
}

/** A saved title as a catalog preview, so Details can open it like any other card. */
export function libraryToPreview(item: LibraryItem): MetaPreview {
  return {
    id: item.id,
    type: item.type,
    name: item.name,
    poster: item.poster,
    banner: item.banner,
    logo: item.logo,
    posterShape: item.posterShape,
    description: item.description,
    releaseInfo: item.releaseInfo,
    rawReleaseDate: null,
    imdbRating: item.imdbRating,
    genres: item.genres,
    landscapePoster: item.landscapePoster,
    runtime: null,
    status: null,
    ageRating: null,
    language: null,
    popularity: null,
  };
}

export interface StorageDiagnostics {
  addons: number;
  libraryItems: number;
  imageCacheBytes: number;
  imageCacheEntries: number;
  imageCacheDir: string;
}

export interface AddonInspection {
  manifest: AddonManifest;
  tracking: boolean;
}

export const addonInspect = (url: string) =>
  invoke<AddonInspection>("addon_inspect", { url });

export interface PlayerSettings {
  showLoadingOverlay: boolean;
  showPlayerLoadingStatus: boolean;
  pauseOverlayEnabled: boolean;
  showParentalGuide: boolean;
  /** `PlayerResizeMode` serde values: "fit" | "fill" | "zoom" | "stretch". */
  resizeMode: "fit" | "fill" | "zoom" | "stretch";
  holdToSpeedEnabled: boolean;
  holdToSpeedValue: number;
  androidExoChaptersEnabled: boolean;
  chapterTitleEnabled: boolean;
  externalPlayerEnabled: boolean;
  externalPlayerForwardSubtitles: boolean;
  externalPlayerSendSkipSegments: boolean;
  externalPlayerId: string | null;
  decoderPriority: "hardwareOnly" | "auto" | "software";
  nvidiaRtxSuperResolutionEnabled: boolean;
  nvidiaRtxHdrEnabled: boolean;
}

export const playerSettingsGet = () =>
  invoke<PlayerSettings>("player_settings_get");
export const playerSettingsSet = (settings: PlayerSettings) =>
  invoke<PlayerSettings>("player_settings_set", { settings });
export const openExternalUrl = (url: string) =>
  invoke<void>("open_external_url", { url });
export const controllerInputGet = () => invoke<boolean>("controller_input_get");
export const controllerInputSet = (enabled: boolean) =>
  invoke<boolean>("controller_input_set", { enabled });

export const addonList = () => invoke<ManagedAddon[]>("addon_list");
/** `AddonRepository.initialize`: refreshes the enabled addons' manifests once per profile. */
export const addonInitialize = () => invoke<void>("addon_initialize");
export const addonInstall = (url: string, enabled = true) =>
  invoke<ManagedAddon>("addon_install", { url, enabled });
/** Resolves when the refresh ends; a failure stays on the addon (`errorMessage`). */
export const addonRefresh = (manifestUrl: string) =>
  invoke<void>("addon_refresh", { manifestUrl });
export const addonSetEnabled = (manifestUrl: string, enabled: boolean) =>
  invoke<ManagedAddon[]>("addon_set_enabled", { manifestUrl, enabled });
export const addonRename = (manifestUrl: string, name: string | null) =>
  invoke<ManagedAddon[]>("addon_rename", { manifestUrl, name });
export const addonRemove = (manifestUrl: string) =>
  invoke<ManagedAddon[]>("addon_remove", { manifestUrl });
export const addonReorder = (manifestUrls: string[]) =>
  invoke<ManagedAddon[]>("addon_reorder", { manifestUrls });

export interface CatalogRequest {
  manifestUrl: string;
  kind: string;
  catalogId: string;
  genre?: string | null;
  search?: string | null;
  skip?: number | null;
  requestId?: string | null;
}

export const catalogFetch = (request: CatalogRequest) =>
  invoke<CatalogPage>("catalog_fetch", { request });

export const metaFetch = (kind: string, id: string, requestId?: string, forDetails = false) =>
  invoke<MetaDetails>("meta_fetch", { kind, id, requestId: requestId ?? null, forDetails });
/** `applyMoreLikeThisSource`: the shown meta with the selected source's More Like This rail. */
export const metaRelated = (kind: string, id: string, meta: MetaDetails) =>
  invoke<MetaDetails>("meta_related", { kind, id, meta });

/** `StreamsEmptyStateReason` values the backend can decide before any addon is asked. */
export type StreamSourcesEmptyReason = "NoAddonsInstalled" | "NoCompatibleAddons";

export interface StreamSource {
  addonId: string;
  addonName: string;
  addonLogo: string | null;
  preferred: boolean;
}

export interface StreamSources {
  sources: StreamSource[];
  /** `installedAddonOrder`: the addons' names with built-in Usenet at its place among them. */
  installedOrder: string[];
  emptyReason: StreamSourcesEmptyReason | null;
  /** `findEmbeddedStreams`: the meta video's own streams, shown alone (`addonId = "embedded"`). */
  embedded: { addonName: string; streams: StreamItem[] } | null;
}

export const streamsSources = (
  kind: string,
  id: string,
  season: number | null = null,
  episode: number | null = null,
  parentMetaId: string | null = null,
) => invoke<StreamSources>("streams_sources", { kind, id, season, episode, parentMetaId });

export interface PlaybackAvailability {
  canStream: boolean;
  canPlay: boolean;
}
export const playbackAvailability = (
  contentType: string,
  videoId: string,
  parentMetaId: string,
  parentMetaType: string,
  seasonNumber: number | null = null,
  episodeNumber: number | null = null,
) =>
  invoke<PlaybackAvailability>("playback_availability", {
    contentType,
    videoId,
    parentMetaId,
    parentMetaType,
    seasonNumber,
    episodeNumber,
  });

export const streamsBadgesCancel = (
  kind: string,
  id: string,
  season: number | null = null,
  episode: number | null = null,
) => invoke<void>("streams_badges_cancel", { kind, id, season, episode });

/** One result of the shared source search (`StreamLoadCompletion`), already presented. */
export type StreamSearchEvent =
  | { kind: "addon"; addonId: string; streams: StreamItem[]; error: string | null; loading: boolean }
  | { kind: "plugin"; addonId: string; streams: StreamItem[]; error: string | null };

/**
 * `StreamSearchSessions.search`: joins (or starts) the search shared with the player panels, the
 * next-episode preload and the source fallback. `onEvent` gets the results already in, then each
 * new one; the promise settles when the search ends or `cancelRequest(requestId)` stops listening
 * (the search itself carries on).
 */
export const streamsSearch = (
  kind: string,
  id: string,
  season: number | null,
  episode: number | null,
  requestId: string,
  forceRefresh: boolean,
  onEvent: (event: StreamSearchEvent) => void,
  /** The title's own id, which built-in Usenet maps an anime catalog's episode by. */
  parentMetaId: string | null = null,
) =>
  new Promise<void>((resolve, reject) => {
    const channel = new Channel<StreamSearchEvent | { kind: "done" }>();
    channel.onmessage = (event) => {
      if (event.kind === "done") resolve();
      else onEvent(event);
    };
    invoke<void>("streams_search", {
      kind,
      id,
      season,
      episode,
      requestId,
      forceRefresh,
      parentMetaId,
      onEvent: channel,
    }).catch(reject);
  });

export const cancelRequest = (requestId: string) =>
  invoke<void>("cancel_request", { requestId });

export const libraryList = () => invoke<LibraryItem[]>("library_list");
export const libraryMembershipLookup = () => invoke<string[]>("library_membership_lookup");
export const libraryMembershipContains = (id: string, kind: string) =>
  invoke<boolean>("library_membership_contains", { id, kind });
export const libraryMembershipContainsMany = (items: { id: string; kind: string }[]) =>
  invoke<Record<string, boolean>>("library_membership_contains_many", { items });
/** `LibraryUiState`: the active library source with its items and (provider) sections. */
export interface LibraryUiState {
  sourceMode: LibrarySourceMode;
  items: LibraryItem[];
  sections: { type: string; displayTitle: string; items: LibraryItem[] }[];
  isLoaded: boolean;
  isLoading: boolean;
  errorMessage: string | null;
}
export const libraryState = () => invoke<LibraryUiState>("library_state");
/**
 * `LibraryRepository.pullFromServer(refreshIntent)`: the active provider refreshes (or the Nuvio
 * library is pulled); the screens reload on the `cloud-sync` / `library-changed` events.
 */
export const libraryPull = (userInitiated: boolean) => invoke<void>("library_pull", { userInitiated });
/** `observeAddedOrder`/`observeReleaseOrder` of the MDBList list sorter (provider order keys). */
export const libraryProviderOrder = (listKey: string, sortOption: string) =>
  invoke<string[] | null>("library_provider_order", { listKey, sortOption });
export type MdbListLibraryListOption = { key: string; name: string; visible: boolean };
export type MdbListLibraryListsUi = { options: MdbListLibraryListOption[]; isLoading: boolean };
/** `MdbListLibraryService.listOptions` for the Library lists picker. */
export const mdblistLibraryLists = () => invoke<MdbListLibraryListsUi>("mdblist_library_lists");
/** `MdbListLibraryService.prepare`: an automatic refresh when the picker is opened. */
export const mdblistLibraryPrepare = () => invoke<void>("mdblist_library_prepare");
/** `MdbListLibraryService.setListVisible`: shows or hides a list in the Library. */
export const mdblistSetListVisible = (key: string, visible: boolean) =>
  invoke<void>("mdblist_library_set_list_visible", { key, visible });
export type TrackingLibraryTabKind = "WATCHLIST" | "PERSONAL" | "STATUS" | "EXTERNAL";
export type LibraryListPrivacy = "PRIVATE" | "LINK" | "FRIENDS" | "PUBLIC";
export type TrackingLibraryTab = {
  key: string;
  title: string;
  kind: TrackingLibraryTabKind;
  supportedContentTypes: string[] | null;
  isMembershipDestination: boolean;
  description: string | null;
  privacy: LibraryListPrivacy | null;
};
/** `MdbListLibraryService.snapshot().tabs` (visible lists) for the Manage Lists dialog, with the
 *  `LibraryManagementContext` (profile + MDBList account generation; `null` without a manager). */
export const mdblistLibraryTabs = () =>
  invoke<{ tabs: TrackingLibraryTab[]; context: string | null }>("mdblist_library_tabs");
/** Rejection of a list write made for a context that is no longer current. */
export const LIBRARY_LIST_CONTEXT_CHANGED = "library_list_context_changed";
/** `MdbListLibraryWriter.createList` through `listManager(context)`. */
export const mdblistLibraryCreateList = (context: string, name: string, privacy: LibraryListPrivacy) =>
  invoke<void>("mdblist_library_create_list", { context, name, privacy });
/** `MdbListLibraryWriter.updateList` through `listManager(context)`. */
export const mdblistLibraryUpdateList = (context: string, key: string, name: string, privacy: LibraryListPrivacy) =>
  invoke<void>("mdblist_library_update_list", { context, key, name, privacy });
/** `MdbListLibraryWriter.deleteList` through `listManager(context)`. */
export const mdblistLibraryDeleteList = (context: string, key: string) =>
  invoke<void>("mdblist_library_delete_list", { context, key });
export type LibraryListTab = {
  key: string;
  title: string;
  providerId: string | null;
  providerName: string | null;
  kind: TrackingLibraryTabKind;
  selectionGroup: string | null;
  supportedContentTypes: string[] | null;
  isMembershipDestination: boolean;
  description: string | null;
  privacy: LibraryListPrivacy | null;
};
/** `LibraryRepository.libraryListTabs(item)`: the Nuvio statuses plus the providers' tabs. */
export const libraryListTabs = (item: LibraryItem) =>
  invoke<LibraryListTab[]>("library_list_tabs", { kind: item.type, item });
/** `LibraryRepository.getMembershipSnapshot(item)`: list key to membership. */
export const libraryMembershipSnapshot = (item: LibraryItem) =>
  invoke<Record<string, boolean>>("library_membership_snapshot", { item });
/** `LibraryRepository.applyMembershipChanges` for the library lists picker; resolves to the
 *  provider status rewrites (`TrackingMembershipApplyResult.rewrites`). */
export const libraryApplyMembership = (
  item: LibraryItem,
  desiredMembership: Record<string, boolean>,
  confirmedRemovalProviders: string[] = [],
) =>
  invoke<MembershipResolution[]>("library_apply_membership", {
    item,
    desiredMembership,
    confirmedRemovalProviders,
  });
/** `LibraryRepository.removeFromList`: clears only one list (the Nuvio library for a status key). */
export const libraryRemoveFromList = (
  item: LibraryItem,
  listKey: string,
  confirmedRemovalProviders: string[] = [],
) =>
  invoke<void>("library_remove_from_list", {
    item,
    listKey,
    confirmedRemovalProviders,
  });
/** `toggleSaved` → add, through `TrackingMembershipRemovalConfirmationHost` when a provider asks,
 *  then `showTrackingMembershipRewriteFeedback` (Details and the hover preview, as upstream). */
export const libraryAdd = async (item: LibraryItem) => {
  let result: LibraryAddResult = { rewrites: [], addedStatus: null };
  await withRemovalConfirmation(item.name, async (confirmedRemovalProviders) => {
    result = await invoke<LibraryAddResult>("library_add", { item, confirmedRemovalProviders });
  });
  showTrackingMembershipRewriteFeedback(result.rewrites);
  return result;
};
/** `toggleSaved` → remove; `title` names the item in the removal confirmation. */
export const libraryRemove = (kind: string, id: string, title?: string) =>
  withRemovalConfirmation(title ?? id, async (confirmedRemovalProviders) => {
    await invoke<boolean>("library_remove", { kind, id, confirmedRemovalProviders });
  });
export const libraryContains = (kind: string, id: string) =>
  invoke<boolean>("library_contains", { kind, id });

export const settingsGet = (key: string) => invoke<string | null>("settings_get", { key });
export const settingsSet = (key: string, value: string) =>
  invoke<void>("settings_set", { key, value });

export const searchHistory = () => invoke<string[]>("search_history");
export const searchHistoryAdd = (query: string) =>
  invoke<void>("search_history_add", { query });
export const searchHistoryRemove = (query: string) =>
  invoke<void>("search_history_remove", { query });
export const searchHistoryClear = () => invoke<void>("search_history_clear");
export const searchHistoryEnabled = () => invoke<boolean>("search_history_enabled");
export const setSearchHistoryEnabled = (enabled: boolean) =>
  invoke<boolean>("search_history_enabled_set", { enabled });
export const discoverCatalogKey = () => invoke<string | null>("discover_catalog_key");
export const setDiscoverCatalogKey = (key: string) =>
  invoke<void>("discover_catalog_key_set", { key });

export const storageDiagnostics = () =>
  invoke<StorageDiagnostics>("storage_diagnostics");

export interface LegacyImportSummary {
  sourceDir: string | null;
  available: boolean;
  applied: boolean;
  addons: number;
  addonsFailed: number;
  library: number;
  theme: string | null;
  amoled: boolean | null;
  customTheme: boolean;
  navBarStyle: string | null;
  homeCatalog: boolean;
  playerSettings: boolean;
  /** A registered account is signed in: applying is refused (cloud sync audit CS-02). */
  signedIn: boolean;
}

export interface HomeCatalogPreference {
  key: string;
  customTitle: string;
  enabled: boolean;
  heroSourceEnabled: boolean;
  order: number;
}

export interface HomeCatalogSettings {
  heroEnabled: boolean;
  showCatalogType: boolean;
  hideUnreleasedContent: boolean;
  followAddonsOrder: boolean;
  items: HomeCatalogPreference[];
}

export const homeCatalogSettings = () =>
  invoke<HomeCatalogSettings>("home_catalog_settings_get");

/** The stored Home layout of `profile` and the revision a write must name (`home_layout.rs`). */
export interface HomeLayoutSnapshot {
  profile: number;
  revision: string;
  settings: HomeCatalogSettings;
}

/** `conflict`: the stored layout changed since `revision`; nothing was written. */
export interface HomeLayoutWrite {
  status: "written" | "unchanged" | "conflict";
  snapshot: HomeLayoutSnapshot;
}

/**
 * The only way the UI reads for a write and writes the Home layout (`lib/homeLayoutStore.ts`):
 * a normalization stays on this device; a user change pushes when `push` is set.
 */
export const homeLayoutBackend = {
  read: () => invoke<HomeLayoutSnapshot>("home_catalog_settings_read"),
  normalize: (revision: string, settings: HomeCatalogSettings) =>
    invoke<HomeLayoutWrite>("home_catalog_settings_normalize", { revision, settings }),
  update: (revision: string, settings: HomeCatalogSettings, push: boolean) =>
    invoke<HomeLayoutWrite>("home_catalog_settings_update", { revision, settings, push }),
};

/** `legacy_import`: reads `%APPDATA%\Nuvio` (never writes it) and optionally applies it. */
export const legacyImport = (apply: boolean) =>
  invoke<LegacyImportSummary>("legacy_import", { apply });

export interface PlayerOpenRequest {
  behaviorHints?: StreamItem["behaviorHints"];
  externalSubtitles?: StreamItem["externalSubtitles"];
  source: string;
  title?: string | null;
  headers?: [string, string][];
  decoderPriority?: "hardwareOnly" | "auto" | "software";
  rtxSuperResolution?: boolean;
  rtxHdr?: boolean;
  startPositionMs?: number;
  /** Resume by fraction (`initialProgressFraction`); sent only when `startPositionMs` is absent. */
  startProgressFraction?: number;
  /** What the player records as watch progress; `profileId` is filled in by the shell. */
  progress?: WatchProgressPlaybackSession | null;
  /** A torrent: the player opens on its `torrent://` sentinel and starts P2P itself. */
  torrent?: P2pStreamRequest | null;
  /** `PlayerLaunch.stream`, for the source fallback. */
  stream?: StreamItem | null;
  /** `PlayerLaunch.sourceAutoSelected`. */
  sourceAutoSelected?: boolean;
  /** `PlayerLaunch.sourceFromLinkCache`. */
  sourceFromLinkCache?: boolean;
  /** `PlayerLaunch.sourceAudioUrl`: a separate audio URL hides the external-player button. */
  sourceAudioUrl?: string | null;
  /** Localized Stream info labels resolved from i18n keys by the main UI. */
  streamInfoLabels?: Record<string, string> | null;
  /** Localized PiP button and lock labels (`PlayerControlsState.pipLabel` etc.). */
  pipLabel?: string;
  lockLabel?: string;
  unlockLabel?: string;
  /** Localized `compose_player_pip_window_title` resolved by the main UI. */
  pipWindowTitle?: string;
  /** `PlayerControlsState.theme*` values (`PlayerScreenRuntimeUi.kt:443-465`). */
  theme?: Record<string, unknown>;
}

/** `WatchProgressPlaybackSession`: the item being played, as stored with its progress. */
export interface WatchProgressPlaybackSession {
  contentType: string;
  parentMetaId: string;
  parentMetaType: string;
  videoId: string;
  title: string;
  /** `metaUiState.meta?.imdbId`: media-server scrobbles use it instead of `srv1:` ids. */
  imdbId?: string | null;
  logo: string | null;
  poster: string | null;
  background: string | null;
  seasonNumber: number | null;
  episodeNumber: number | null;
  episodeTitle: string | null;
  episodeThumbnail: string | null;
  providerName: string | null;
  providerAddonId: string | null;
  lastStreamTitle: string | null;
  lastStreamSubtitle: string | null;
  pauseDescription: string | null;
  lastSourceUrl: string | null;
}

export interface ExternalPlayerApp {
  id: string;
  name: string;
  supportedHeaders: string[];
  supportsPlaybackOptions: boolean;
}

export interface ExternalSubtitleInput {
  url: string;
  name: string;
  lang: string;
}

export interface ExternalPlaybackRequest {
  sourceUrl: string;
  title: string;
  streamTitle?: string | null;
  sourceHeaders: Record<string, string>;
  resumePositionMs: number;
  subtitles?: ExternalSubtitleInput[] | null;
  season?: number | null;
  episode?: number | null;
  episodeTitle?: string | null;
  skipSegmentsJson?: string | null;
  durationMs?: number | null;
  playbackSession?: WatchProgressPlaybackSession | null;
  behaviorHints?: StreamItem["behaviorHints"] | null;
  /** The stream context menu's forced external open (`forceExternal`). */
  forceExternal?: boolean;
}

export type ExternalPlayerOpenResult =
  | "opened"
  | "notConfigured"
  | "noPlayerAvailable"
  | "failed";

export const externalPlayersList = (refresh = false) =>
  invoke<ExternalPlayerApp[]>("external_players_list", { refresh });
export const externalPlayerSelectCustom = () =>
  invoke<ExternalPlayerApp | null>("external_player_select_custom");
/**
 * `external-player-overlay`: the Streams loading overlay while an external launch prepares
 * subtitles (`StreamsRepository.setOverlayVisible`); the payload is an i18n key.
 */
export const EVENT_EXTERNAL_PLAYER_OVERLAY = "external-player-overlay";
export const externalPlayerOpen = (request: ExternalPlaybackRequest) =>
  invoke<ExternalPlayerOpenResult>("external_player_open", { request });

/** `resolveStreamResumeState` over the stored progress, and the addon it was played from. */
export interface StreamResume {
  positionMs: number | null;
  progressFraction: number | null;
  providerAddonId: string | null;
  lastUpdatedEpochMs: number | null;
}

export const watchProgressResume = (
  videoId: string,
  parentMetaId: string | null,
  season: number | null,
  episode: number | null,
  /** Where to start when the video has no progress of its own (`StreamLaunch.resumePositionMs`). */
  initialPositionMs: number | null = null,
) => invoke<StreamResume>("watch_progress_resume", { videoId, parentMetaId, season, episode, initialPositionMs });

/** `ContinueWatchingItem` for an in-progress row. */
export interface ContinueWatchingItem {
  parentMetaId: string;
  parentMetaType: string;
  videoId: string;
  title: string;
  subtitle: string;
  imageUrl: string | null;
  logo: string | null;
  poster: string | null;
  background: string | null;
  seasonNumber: number | null;
  episodeNumber: number | null;
  episodeTitle: string | null;
  episodeThumbnail: string | null;
  pauseDescription: string | null;
  released: string | null;
  isNextUp: boolean;
  /** The watched episode a next-up card follows; the rewatch run's own position for its card. */
  nextUpSeedSeasonNumber?: number | null;
  nextUpSeedEpisodeNumber?: number | null;
  isReleaseAlert: boolean;
  isNewSeasonRelease: boolean;
  resumePositionMs: number;
  resumeProgressFraction: number | null;
  durationMs: number;
  progressFraction: number;
  shufflePlayback: boolean;
  isWatched: boolean;
  isPremiere?: boolean;
  rawPosterUrl?: string | null;
  rawBackgroundUrl?: string | null;
}

/** `ContinueWatchingSectionStyle`. */
export type ContinueWatchingSectionStyle = "Card" | "Wide" | "Poster";
/** `ContinueWatchingSortMode`. */
export type ContinueWatchingSortMode = "DEFAULT" | "STREAMING_STYLE" | "SPLIT_UPCOMING";
/** `ContinueWatchingClickAction`. */
export type ContinueWatchingClickAction = "STREAM" | "DETAILS" | "DETAILS_FOR_UPCOMING";

/** `StoredContinueWatchingPreferences`, with its stored field names. */
export interface ContinueWatchingPreferences {
  isVisible: boolean;
  style: ContinueWatchingSectionStyle;
  upNextFromFurthestEpisode: boolean;
  use_episode_thumbnails_in_cw: boolean;
  show_unaired_next_up: boolean;
  show_premieres_in_cw: boolean;
  blur_continue_watching_next_up: boolean;
  dismissedNextUpKeys: string[];
  showResumePromptOnLaunch: boolean;
  sort_mode: ContinueWatchingSortMode;
  click_action: ContinueWatchingClickAction;
}

/** The Home rows: Continue Watching, the Upcoming row of `SPLIT_UPCOMING`, and the preferences. */
export interface ContinueWatchingRows {
  items: ContinueWatchingItem[];
  upcoming: ContinueWatchingItem[];
  preferences: ContinueWatchingPreferences;
  premiereNextChangeMs: number | null;
}

export const continueWatchingItems = (
  refresh: boolean,
  online: boolean,
  visit?: number | null,
) => invoke<ContinueWatchingRows>("continue_watching_items", { refresh, online, visit: visit ?? null });
export const continueWatchingPreferencesGet = () =>
  invoke<ContinueWatchingPreferences>("continue_watching_preferences_get");
export const continueWatchingPreferencesSet = (preferences: ContinueWatchingPreferences) =>
  invoke<ContinueWatchingPreferences>("continue_watching_preferences_set", { preferences });

/** `TmdbSettings` of the active profile. */
export interface TmdbSettings {
  enabled: boolean;
  apiKey: string;
  language: string;
  useTrailers: boolean;
  useArtwork: boolean;
  useBasicInfo: boolean;
  useDetails: boolean;
  useCredits: boolean;
  useProductions: boolean;
  useNetworks: boolean;
  useEpisodes: boolean;
  useSeasonPosters: boolean;
  useMoreLikeThis: boolean;
  useCollections: boolean;
}

export const tmdbSettingsGet = () => invoke<TmdbSettings>("tmdb_settings_get");
/** `TmdbMetadataService.fetchLocalizedBackdrop`: the best backdrop in the profile's TMDB language. */
export const tmdbLocalizedBackdrop = (id: string, kind: string) =>
  invoke<string | null>("tmdb_localized_backdrop", { id, kind });

/** `PersonDetail`. */
export interface PersonDetail {
  tmdbId: number;
  name: string;
  biography: string | null;
  birthday: string | null;
  deathday: string | null;
  placeOfBirth: string | null;
  profilePhoto: string | null;
  knownFor: string | null;
  movieCredits: MetaPreview[];
  tvCredits: MetaPreview[];
}

/** `TmdbMetadataService.fetchPersonDetail`; `null` when TMDB is off or the person failed. */
export const tmdbPersonDetail = (personId: number, preferCrew: boolean) =>
  invoke<PersonDetail | null>("tmdb_person_detail", { personId, preferCrew });
/** `TmdbEntityHeader`. */
export interface TmdbEntityHeader {
  id: number;
  kind: "company" | "network";
  name: string;
  logo: string | null;
  originCountry: string | null;
  secondaryLabel: string | null;
  description: string | null;
}

/** `TmdbEntityRail`. */
export interface TmdbEntityRail {
  mediaType: "movie" | "tv";
  railType: "popular" | "top_rated" | "recent";
  items: MetaPreview[];
  currentPage: number;
  hasMore: boolean;
}

/** `TmdbEntityBrowseData`. */
export interface TmdbEntityBrowseData {
  header: TmdbEntityHeader;
  rails: TmdbEntityRail[];
}

/** `TmdbMetadataService.fetchEntityBrowse`: `null` when TMDB is off or nothing loads. */
export const tmdbEntityBrowse = (entityKind: string, entityId: number, entityName: string, sourceType: string) =>
  invoke<TmdbEntityBrowseData | null>("tmdb_entity_browse", { entityKind, entityId, entityName, sourceType });
/** `rememberOpenMeta`: the IMDb id of a `tmdb:` poster when TMDB knows it. */
export const metaOpenId = (id: string, kind: string) => invoke<string>("meta_open_id", { id, kind });
/** The `TmdbSettingsRepository.set*` setters for the fields in `patch`. */
export const tmdbSettingsUpdate = (patch: Partial<TmdbSettings>) =>
  invoke<TmdbSettings>("tmdb_settings_update", { patch });

/** `ContinueWatchingItem.isUpcoming`. */
export const isUpcomingContinueWatching = (item: ContinueWatchingItem, nowMs = Date.now()) =>
  item.isNextUp && isReleaseAired(item.released ?? "", nowMs) === false;

/** `ContinueWatchingClickAction.opensDetails`. */
export const continueWatchingOpensDetails = (
  action: ContinueWatchingClickAction,
  item: ContinueWatchingItem,
  nowMs = Date.now(),
) =>
  action === "DETAILS" || (action === "DETAILS_FOR_UPCOMING" && isUpcomingContinueWatching(item, nowMs));
/** Removes the card. The card of a rewatch run closes its Simkl session instead of being dismissed. */
export const watchProgressRemove = (item: ContinueWatchingItem) =>
  invoke<void>("watch_progress_remove", {
    contentId: item.parentMetaId,
    nextUp: item.isNextUp,
    seedSeason: item.nextUpSeedSeasonNumber ?? null,
    seedEpisode: item.nextUpSeedEpisodeNumber ?? null,
  });
/** `WatchingActions.markContinueWatchingWatched`. */
export const continueWatchingMarkWatched = (parentMetaId: string, videoId: string) =>
  invoke<void>("continue_watching_mark_watched", { parentMetaId, videoId });

export const canMarkContinueWatchingWatched = (item: ContinueWatchingItem) =>
  item.parentMetaType.toLowerCase() !== "cloud" &&
  (!item.isNextUp || isReleaseAired(item.released ?? "", Date.now()) !== false);

/** `watched`: the active profile's watched history changed. */
export const EVENT_WATCHED = "watched";

/** One video's watched state on the details screen (aligned with `meta.videos`). */
export interface EpisodeWatchState {
  watched: boolean;
  /** The episode card's progress bar, when the row has a duration and is not completed. */
  progressFraction: number | null;
  /** The running Simkl rewatch has covered this episode. */
  rewatched: boolean;
}

export interface DetailsWatchedState {
  posterWatched: boolean;
  episodes: EpisodeWatchState[];
  /** The title has a running rewatch, so its watched episodes offer the rewatch action. */
  hasActiveRewatch: boolean;
}

/** The episode action overlay's labels and visibility (as `EpisodeWatchedActionSheet`). */
export interface EpisodeWatchedActions {
  episodeWatched: boolean;
  canMarkPrevious: boolean;
  previousWatched: boolean;
  seasonWatched: boolean;
}

/** `SeasonWatchedActionSheet` labels and visibility. */
export interface SeasonWatchedActions {
  seasonWatched: boolean;
  canMarkPreviousSeasons: boolean;
}

export type EpisodeWatchScope =
  | { kind: "episode"; videoIndex: number }
  | { kind: "previous"; videoIndex: number }
  | { kind: "season"; season: number }
  | { kind: "previousSeasons"; season: number };

export const detailsWatchedState = (meta: MetaDetails) =>
  invoke<DetailsWatchedState>("details_watched_state", { meta });
/** `SeriesPrimaryAction`. */
export interface SeriesPrimaryAction {
  /** English label; the screen shows the localized label for `kind`. */
  label: string;
  kind: "RESUME" | "UP_NEXT" | "PLAY" | "WATCH_AGAIN";
  videoId: string;
  seasonNumber: number | null;
  episodeNumber: number | null;
  episodeTitle: string | null;
  episodeThumbnail: string | null;
  resumePositionMs: number | null;
}
/** The details play action: `seriesPrimaryAction`, or whether a movie resumes. */
export interface DetailsPrimaryAction {
  series: SeriesPrimaryAction | null;
  movieResume: boolean;
}
export const detailsPrimaryAction = (meta: MetaDetails, shuffleVisit?: number | null) =>
  invoke<DetailsPrimaryAction>("details_primary_action", { meta, shuffleVisit: shuffleVisit ?? null });
/** `EpisodeShuffleSettings`. */
export interface EpisodeShuffleSettings {
  enabled: boolean;
  includeWatched: boolean;
}
/** `EpisodeShuffleProfile`. */
export interface EpisodeShuffleProfile {
  available: boolean;
  shows: Record<string, EpisodeShuffleSettings>;
}
export interface ShuffleSheetData {
  profileId: number;
  allCount: number;
  unwatchedCount: number;
  watchedVideoIds: string[];
}
export interface ShuffleSheetPick {
  video: MetaVideo;
  watched: boolean;
  resume: boolean;
}
export interface CalendarEpisodeView {
  video_id: string;
  season: number;
  episode: number;
  title: string | null;
  released: string;
  thumbnail: string | null;
}
export interface CalendarEntryView {
  key: string;
  contentId: string;
  contentType: string;
  name: string;
  poster: string | null;
  background: string | null;
  episode: CalendarEpisodeView;
  releasedAt: number;
}
export interface CalendarDayView {
  epochDay: number;
  entries: CalendarEntryView[];
}
export interface CalendarStateView {
  days: CalendarDayView[];
  daysByDate: Record<string, CalendarDayView>;
  today: number;
  firstMonth: { year: number; month: number };
  lastMonth: { year: number; month: number };
  focusDayIndex: number;
  hasRefreshed: boolean;
  isRefreshing: boolean;
  isLoading: boolean;
  blurUnwatchedEpisodes: boolean;
  useEpisodeThumbnails: boolean;
  watchedKeys: string[];
  completedRefreshes: number;
  targetsSignature: string;
}
export interface CalendarMonthGridView {
  cells: {
    epochDay: number;
    dayOfMonth: number;
    inMonth: boolean;
    isToday: boolean;
    poster: string | null;
    background: string | null;
    overflow: number;
  }[];
}
export interface CalendarPremieresView {
  premieres: { contentId: string; contentType: string; name: string; poster: string | null; background: string | null; logo: string | null }[];
  refreshIds: string[];
}
export const calendarStateGet = () => invoke<CalendarStateView>("calendar_state_get");
export const calendarRefresh = (only?: string[] | null) =>
  invoke<CalendarStateView>("calendar_refresh", { only: only ?? null });
export const calendarViewModeGet = () => invoke<string>("calendar_view_mode_get");
export const calendarViewModeSet = (mode: string) => invoke<string>("calendar_view_mode_set", { mode });
export const calendarViewModeToggle = () => invoke<string>("calendar_view_mode_toggle");
export const calendarExpireAll = () => invoke<unknown>("calendar_expire_all");
export const watchProgressClearCache = () => invoke<void>("watch_progress_clear_cache");
export const calendarPremieresGet = () => invoke<CalendarPremieresView>("calendar_premieres_get");
export const calendarMonthGrid = (year: number, month: number, firstDayOfWeek: number) =>
  invoke<CalendarMonthGridView>("calendar_month_grid", { year, month, firstDayOfWeek });
export const shuffleProfileGet = () => invoke<EpisodeShuffleProfile>("shuffle_profile_get");
export const shuffleSetAvailable = (available: boolean) =>
  invoke<boolean>("shuffle_set_available", { available });
export const shuffleSave = (
  contentId: string,
  settings: EpisodeShuffleSettings,
  profileId?: number | null,
) => invoke<boolean>("shuffle_save", { contentId, settings, profileId: profileId ?? null });
export const shuffleSheetBegin = (meta: MetaDetails) =>
  invoke<ShuffleSheetData>("shuffle_sheet_begin", { meta });
export const shuffleSheetPick = (meta: MetaDetails, includeWatched: boolean) =>
  invoke<ShuffleSheetPick | null>("shuffle_sheet_pick", { meta, includeWatched });
/** `WatchedUiState.watchedKeys` (titles only) and `WatchedRepository.fullyWatchedSeriesKeys`. */
export interface PosterWatchedKeys {
  watchedKeys: string[];
  fullyWatchedSeriesKeys: string[];
}

export const watchedPosterKeys = () => invoke<PosterWatchedKeys>("watched_poster_keys");
/** `MetaScreenSectionKey`. */
export type MetaScreenSectionKey =
  | "ACTIONS"
  | "OVERVIEW"
  | "PRODUCTION"
  | "CAST"
  | "COMMENTS"
  | "TRAILERS"
  | "EPISODES"
  | "DETAILS"
  | "COLLECTION"
  | "MORE_LIKE_THIS";
export type MetaScreenBackgroundMode = "Normal" | "Cinematic" | "DominantColor";
export type MetaEpisodeCardStyle = "Horizontal" | "List";
export type EpisodeRatingsVisibility = "SHOW_ALL" | "HIDE_EPISODES" | "HIDE_UNWATCHED_EPISODES";
/** `MetaScreenSectionItem` (the title and description are the UI's). */
export interface MetaScreenSectionItem {
  key: MetaScreenSectionKey;
  enabled: boolean;
  order: number;
  tabGroup: number | null;
}
/** `MetaScreenSettingsUiState`. */
export interface MetaScreenSettings {
  items: MetaScreenSectionItem[];
  backgroundMode: MetaScreenBackgroundMode;
  cinematicBackground: boolean;
  heroTrailerPlayback: boolean;
  tabLayout: boolean;
  episodeCardStyle: MetaEpisodeCardStyle;
  blurUnwatchedEpisodes: boolean;
  posterTransitionEnabled: boolean;
  showOverallRatings: boolean;
  episodeRatingsVisibility: EpisodeRatingsVisibility;
}
/** One `MetaScreenSettingsRepository` setter. */
export type MetaScreenSettingsChange =
  | { op: "backgroundMode"; mode: MetaScreenBackgroundMode }
  | { op: "posterTransitionEnabled"; enabled: boolean }
  | { op: "heroTrailerPlayback"; enabled: boolean }
  | { op: "tabLayout"; enabled: boolean }
  | { op: "episodeCardStyle"; style: MetaEpisodeCardStyle }
  | { op: "blurUnwatchedEpisodes"; enabled: boolean }
  | { op: "showOverallRatings"; enabled: boolean }
  | { op: "episodeRatingsVisibility"; visibility: EpisodeRatingsVisibility }
  | { op: "enabled"; key: MetaScreenSectionKey; enabled: boolean }
  | { op: "tabGroup"; key: MetaScreenSectionKey; group: number | null }
  | { op: "move"; from: MetaScreenSectionKey; to: MetaScreenSectionKey }
  | { op: "reset" };
/** `MetaScreenSettingsRepository.ensureLoaded` + `uiState`. */
/** The rows of `PlaybackAudioSettings` (synced in `player_settings`). */
export type AudioSettings = {
  /** `default`, `device`, `original` or a language code. */
  preferredLanguage: string;
  /** `null` (None), `original` or a language code. */
  secondaryLanguage: string | null;
  rememberAudioDelayPerDevice: boolean;
  downmixEnabled: boolean;
  /** An `AudioOutputChannels.settingValue` ("2.0" … "7.1"). */
  audioOutputChannels: string;
  maintainOriginalAudioOnDownmix: boolean;
  /** Read only: `decoder_priority` (Downmix needs 2, "Prefer app decoders"). */
  decoderPriority: number;
};
export const audioSettingsGet = () => invoke<AudioSettings>("audio_settings_get");
export const audioSettingsSet = (settings: AudioSettings) =>
  invoke<AudioSettings>("audio_settings_set", { settings });
export type NextEpisodeThresholdMode = "PERCENTAGE" | "MINUTES_BEFORE_END";
export type UpNextSettings = {
  autoPlayNextEpisodeEnabled: boolean;
  autoPlayNextEpisodeFallbackEnabled: boolean;
  stillWatchingEnabled: boolean;
  stillWatchingEpisodeThreshold: number;
  preloadNextEpisodeSources: boolean;
  thresholdMode: NextEpisodeThresholdMode;
  thresholdPercent: number;
  thresholdMinutesBeforeEnd: number;
};
export const upNextSettingsGet = () => invoke<UpNextSettings>("up_next_settings_get");
export const upNextSettingsSet = (settings: UpNextSettings) =>
  invoke<UpNextSettings>("up_next_settings_set", { settings });
export type StreamAutoPlayMode = "MANUAL" | "FIRST_STREAM" | "REGEX_MATCH";
export type StreamAutoPlaySource = "ALL_SOURCES" | "INSTALLED_ADDONS_ONLY" | "ENABLED_PLUGINS_ONLY";
export type StreamAutoPlaySettings = {
  reuseLastLinkEnabled: boolean;
  reuseLastLinkCacheHours: number;
  mode: StreamAutoPlayMode;
  source: StreamAutoPlaySource;
  selectedAddons: string[];
  selectedPlugins: string[];
  regex: string;
  timeoutSeconds: number;
  fallbackOnFailure: boolean;
  fallbackMaxSources: number;
  fallbackStartupTimeoutSeconds: number;
  preferBingeGroup: boolean;
  reuseBingeGroup: boolean;
};
/** `STREAM_AUTO_PLAY_TIMEOUT_VALUES`; the last one (`Int.MAX_VALUE`) is unlimited. */
export const STREAM_AUTO_PLAY_TIMEOUT_VALUES = [
  0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 25, 30, 2147483647,
];
export const streamAutoPlaySettingsGet = () =>
  invoke<StreamAutoPlaySettings>("stream_auto_play_settings_get");
export const streamAutoPlaySettingsSet = (settings: StreamAutoPlaySettings) =>
  invoke<StreamAutoPlaySettings>("stream_auto_play_settings_set", { settings });
export const streamAutoPlayRegexValid = (pattern: string) =>
  invoke<boolean>("stream_auto_play_regex_valid", { pattern });
/** `StreamAutoPlayPolicy.isEffectivelyEnabled`. */
export async function streamAutoPlayEffectivelyEnabled(
  settings: StreamAutoPlaySettings,
): Promise<boolean> {
  if (settings.reuseLastLinkEnabled) return true;
  if (settings.reuseBingeGroup && settings.preferBingeGroup) return true;
  if (settings.mode === "MANUAL") return false;
  if (settings.mode === "FIRST_STREAM") return true;
  if (settings.mode === "REGEX_MATCH") return streamAutoPlayRegexValid(settings.regex);
  return false;
}
/** `BingeGroupCacheRepository` entry. */
export type PersistedBingeGroup = {
  bingeGroup: string;
  filename: string | null;
  infoHash: string | null;
};
export type StreamAutoPlayContext = {
  settings: StreamAutoPlaySettings;
  autoPlayEnabled: boolean;
  persistedBingeGroup: PersistedBingeGroup | null;
};
export type StreamAutoPlayEvaluation = {
  stream: StreamItem | null;
  readyStreams: StreamItem[];
  hasPendingDebridCandidate: boolean;
};
/** `CachedStreamLink`. */
export type CachedStreamLink = {
  url: string;
  streamName: string;
  addonName: string;
  addonId: string;
  cachedAtMs: number;
  requestHeaders: Record<string, string>;
  responseHeaders: Record<string, string>;
  filename: string | null;
  videoHash: string | null;
  videoSize: number | null;
  infoHash: string | null;
  fileIdx: number | null;
  sources: string[];
  bingeGroup: string | null;
  streamType: string | null;
  contentLanguage: string | null;
  addonLogo: string | null;
  streamDescription: string | null;
  clearKeys: string | null;
  nzbUrl: string | null;
  releaseTitle: string | null;
  publishedAt: number | null;
  usenetSeason: number | null;
  usenetEpisode: number | null;
};
export type LinkCacheTarget = {
  kind: string;
  videoId: string;
  parentMetaId: string | null;
  season: number | null;
  episode: number | null;
};
export const streamAutoPlayContext = (parentMetaId: string | null) =>
  invoke<StreamAutoPlayContext>("stream_auto_play_context", { parentMetaId });
export const streamAutoPlayEvaluate = (request: {
  streams: StreamItem[];
  installedAddonNames: string[];
  preferredBingeGroup: string | null;
  bingeGroupOnly: boolean;
}) => invoke<StreamAutoPlayEvaluation>("stream_auto_play_evaluate", { request });
export const streamAutoPlayBingeMatch = (
  streams: StreamItem[],
  persisted: PersistedBingeGroup,
  season: number | null,
  episode: number | null,
) =>
  invoke<StreamItem | null>("stream_auto_play_binge_match", { streams, persisted, season, episode });
export const streamLinkCacheGet = (target: LinkCacheTarget) =>
  invoke<CachedStreamLink | null>("stream_link_cache_get", { target });
/** `effectiveVideoId`: the meta video id of this season and episode, or `null`. */
export const streamEffectiveVideoId = (kind: string, parentMetaId: string, season: number, episode: number) =>
  invoke<string | null>("stream_effective_video_id", { kind, parentMetaId, season, episode });
export const streamLinkCacheSave = (target: LinkCacheTarget, entry: Omit<CachedStreamLink, "cachedAtMs">) =>
  invoke<void>("stream_link_cache_save", { target, entry: { ...entry, cachedAtMs: 0 } });
export const streamLinkCacheRemove = (target: LinkCacheTarget) =>
  invoke<void>("stream_link_cache_remove", { target });
export type AutoSkipSegmentType = "intro" | "recap" | "outro" | "movie-credits";
export type SkipSegmentsSettings = {
  skipIntroEnabled: boolean;
  autoSkipSegmentTypes: AutoSkipSegmentType[];
  animeSkipEnabled: boolean;
  animeSkipClientId: string;
  introSubmitEnabled: boolean;
  introDbApiKey: string;
};
/** `SkipIntroRepository.verifyIntroDbApiKey`. */
export const introdbApiKeyVerify = (key: string) => invoke<boolean>("introdb_api_key_verify", { key });
export const skipSegmentsSettingsGet = () =>
  invoke<SkipSegmentsSettings>("skip_segments_settings_get");
export const skipSegmentsSettingsSet = (settings: SkipSegmentsSettings) =>
  invoke<SkipSegmentsSettings>("skip_segments_settings_set", { settings });
export type TraktConnectionMode = "DISCONNECTED" | "AWAITING_APPROVAL" | "CONNECTED";
export type TraktAuthUiState = {
  mode: TraktConnectionMode;
  credentialsConfigured: boolean;
  isLoading: boolean;
  username: string | null;
  tokenExpiresAtMillis: number | null;
  pendingDeviceUserCode: string | null;
  pendingDeviceVerificationUrl: string | null;
  pendingDeviceExpiresAtMillis: number | null;
  statusMessage: string | null;
  errorMessage: string | null;
  commentsEnabled: boolean;
  /** The Trakt snapshot is syncing. */
  isSyncing: boolean;
  /** Why the last sync failed, shown when there is no sign-in error. */
  syncErrorMessage: string | null;
};
export const traktAuthState = () => invoke<TraktAuthUiState>("trakt_auth_state");
export const traktConnect = () => invoke<TraktAuthUiState>("trakt_connect");
export const traktCancelConnect = () => invoke<TraktAuthUiState>("trakt_cancel_connect");
export const traktDisconnect = () => invoke<TraktAuthUiState>("trakt_disconnect");
export const traktSyncNow = () => invoke<TraktAuthUiState>("trakt_sync_now");
export const traktCommentsSet = (enabled: boolean) =>
  invoke<TraktAuthUiState>("trakt_comments_set", { enabled });
export type TraktCommentReview = {
  id: number;
  authorDisplayName: string;
  authorUsername: string | null;
  comment: string;
  spoiler: boolean;
  containsInlineSpoilers: boolean;
  hasSpoilerContent: boolean;
  review: boolean;
  likes: number;
  rating: number | null;
  createdAt: string | null;
  updatedAt: string | null;
};
export type TraktCommentsPage = {
  items: TraktCommentReview[];
  currentPage: number;
  pageCount: number;
  itemCount: number;
};
/** The `trakt_user_fallback` author arrives as a `ui_text` marker. `forceRefresh` (Retry) skips
 * and drops the 10-minute comments cache. */
export const traktCommentsFetch = async (kind: string, contentId: string, page = 1, forceRefresh = false) => {
  const result = await invoke<TraktCommentsPage>("trakt_comments_fetch", { kind, contentId, page, forceRefresh });
  return {
    ...result,
    items: result.items.map((item) => ({ ...item, authorDisplayName: localizeMessage(item.authorDisplayName) })),
  };
};
export type AddonEpisodeAirDate = {
  season: number | null;
  episode: number | null;
  released: string | null;
};
export const episodeRatingsFetch = (
  imdbId: string | null,
  tmdbId: number | null,
  episodes: AddonEpisodeAirDate[],
) => invoke<Record<string, number>>("episode_ratings_fetch", { imdbId, tmdbId, episodes });
export type ParentalWarning = {
  label: string;
  severity: string;
};
export const parentalGuideFetch = (contentId: string) =>
  invoke<ParentalWarning[]>("parental_guide_fetch", { contentId });
/** `SimklAuthError`. */
export type SimklAuthError =
  | "MISSING_CLIENT_ID"
  | "INVALID_CALLBACK"
  | "INVALID_CALLBACK_STATE"
  | "AUTHORIZATION_EXPIRED"
  | "TOKEN_EXCHANGE_FAILED"
  | "INVALID_TOKEN_RESPONSE"
  | "AUTHORIZATION_REVOKED";
/** `SimklAuthUiState`. */
export type SimklAuthUiState = {
  mode: TraktConnectionMode;
  credentialsConfigured: boolean;
  isLoading: boolean;
  username: string | null;
  accountId: number | null;
  tokenExpiresAtEpochMs: number | null;
  pendingAuthorizationStartedAtEpochMs: number | null;
  usesPinFlow: boolean;
  pendingPinUserCode: string | null;
  pendingPinVerificationUrl: string | null;
  pendingPinExpiresAtEpochMs: number | null;
  error: SimklAuthError | null;
  /** `SimklSyncRepository.state.isLoading`. */
  isSyncing: boolean;
  /** `SimklSyncRepository.state.errorMessage`. */
  syncErrorMessage: string | null;
};
export const simklAuthState = () => invoke<SimklAuthUiState>("simkl_auth_state");
/** "Sync now": `SimklSyncRepository.refresh(USER_INITIATED)`. */
export const simklSyncNow = () => invoke<SimklAuthUiState>("simkl_sync_now");
/** `onConnectRequested`: the PIN page to open, when one is ready. */
export const simklConnect = () => invoke<string | null>("simkl_connect");
/** `pendingAuthorizationUrl() ?: onConnectRequested()`. */
export const simklResumeAuthorization = () => invoke<string | null>("simkl_resume_authorization");
export const simklCancelConnect = () => invoke<SimklAuthUiState>("simkl_cancel_connect");
export const simklDisconnect = () => invoke<SimklAuthUiState>("simkl_disconnect");
/** Whether the Simkl plan allows the mode (Pro or VIP; Off always), read from the account. */
export const simklRewatchModeSelectable = (mode: SimklRewatchMode) =>
  invoke<boolean>("simkl_rewatch_mode_selectable", { mode });
/** `EpisodeRewatchActions`: what the write of an episode did. */
export type EpisodeRewatchOutcome = "marked" | "unmarked" | "tooSoon" | "notRecorded" | "failed" | "pending";
/** `markRewatched`: writes a watched episode into the running Simkl rewatch. */
export const episodeMarkRewatched = (media: RatingMedia) =>
  invoke<EpisodeRewatchOutcome>("episode_mark_rewatched", { media });
/** `unmarkRewatched`: removes the rewatch; the original watch stays. */
export const episodeUnmarkRewatched = (media: RatingMedia) =>
  invoke<EpisodeRewatchOutcome>("episode_unmark_rewatched", { media });
/** `simkl-rewatch-question`: the question before a playback opened (`true`) or closed. */
export const EVENT_REWATCH_QUESTION = "simkl-rewatch-question";
export const rewatchQuestionOpen = () => invoke<boolean>("rewatch_question_open");
export const rewatchQuestionShown = () => invoke<void>("rewatch_question_shown");
export const rewatchQuestionAnswer = (answer: "grant" | "decline" | "dismiss") =>
  invoke<void>("rewatch_question_answer", { answer });
export type MdbListAuthUiState = {
  mode: TraktConnectionMode;
  credentialsConfigured: boolean;
  isLoading: boolean;
  username: string | null;
  userCode: string | null;
  /** `settings_mdblist_syncing` while true. */
  isSyncing: boolean;
  /** `settings_mdblist_last_synced`. */
  lastSyncedAtEpochMs: number | null;
  errorMessage: string | null;
};
export const mdblistAuthState = () => invoke<MdbListAuthUiState>("mdblist_auth_state");
/** `onConnectRequested`: the sign-in page to open, if any. */
export const mdblistConnect = () => invoke<string | null>("mdblist_connect");
/** `onResumeAuthorization`: the sign-in page of the pending code. */
export const mdblistResumeAuthorization = () => invoke<string | null>("mdblist_resume_authorization");
export const mdblistCancelConnect = () => invoke<MdbListAuthUiState>("mdblist_cancel_connect");
export const mdblistDisconnect = () => invoke<MdbListAuthUiState>("mdblist_disconnect");
/** "Sync now": a user refresh of the MDBList snapshot. */
export const mdblistSyncNow = () => invoke<MdbListAuthUiState>("mdblist_sync_now");

/** `MetaExternalRating`: `source` is the MDBList provider id. */
export interface MetaExternalRating {
  source: string;
  value: number;
  isCertified: boolean;
}

/** `MdbListSettings` of the active profile (`accountScope` set when the profile is connected). */
export interface MdbListSettings {
  enabled: boolean;
  apiKey: string;
  useImdb: boolean;
  useTmdb: boolean;
  useTomatoes: boolean;
  useMetacritic: boolean;
  useTrakt: boolean;
  useLetterboxd: boolean;
  useAudience: boolean;
  useMal: boolean;
  showOnHero: boolean;
  /** All providers in display order. */
  ratingOrder: string[];
  accountScope: { profileId: number; generation: number } | null;
}

export interface MdbListSettingsPatch {
  enabled?: boolean;
  apiKey?: string;
  showOnHero?: boolean;
  /** `setProviderEnabled(providerId, value)`. */
  provider?: [string, boolean];
  /** `moveRatingProvider(fromProviderId, toProviderId)`. */
  moveRatingProvider?: [string, string];
}

export const mdblistSettingsGet = () => invoke<MdbListSettings>("mdblist_settings_get");
export const mdblistSettingsUpdate = (patch: MdbListSettingsPatch) =>
  invoke<MdbListSettings>("mdblist_settings_update", { patch });
/** `HomeHeroMetaRepository.fetchRatings`: a hero item's ratings, empty unless shown on the hero. */
export const mdblistHeroRatings = (id: string, kind: string) =>
  invoke<MetaExternalRating[]>("mdblist_hero_ratings", { id, kind });

export interface HomeHeroMeta {
  details: MetaDetails | null;
  ratings: MetaExternalRating[];
}

export const homeHeroMeta = (id: string, kind: string) =>
  invoke<HomeHeroMeta>("home_hero_meta", { id, kind });
/** `enrichForMetaScreen`: whether MDBList ratings are on and the enabled providers' ratings. */
export const mdblistMetaRatings = (id: string, kind: string, fallbackId: string, imdbId: string | null) =>
  invoke<{ isActive: boolean; ratings: MetaExternalRating[] }>("mdblist_meta_ratings", {
    id,
    kind,
    fallbackId,
    imdbId,
  });
export type TrackingProviderId = "TRAKT" | "SIMKL" | "MDBLIST";
export type WatchProgressSource = "TRAKT" | "SIMKL" | "NUVIO_SYNC" | "MDBLIST";
export type LibrarySourceMode = "LOCAL" | "TRAKT" | "SIMKL" | "MDBLIST";
export type MoreLikeThisSource = "TRAKT" | "TMDB" | "SIMKL";
export type SimklAnimeIdPreference = "IMDB" | "MAL" | "KITSU" | "TVDB";
/** `SimklRewatchMode`: how repeat viewings are recorded on Simkl. */
export type SimklRewatchMode = "OFF" | "SEMI_AUTOMATIC" | "AUTOMATIC";
/** `TraktSettingsUiState`. */
export type TrackingSettings = {
  watchProgressSource: WatchProgressSource;
  continueWatchingDaysCap: number;
  librarySourceMode: LibrarySourceMode;
  moreLikeThisSource: MoreLikeThisSource;
  simklAnimeIdPreference: SimklAnimeIdPreference;
  simklRewatchMode: SimklRewatchMode;
  /** Where a Simkl playback counts as finished, 80 to 100 %. */
  simklWatchedThresholdPercent: number;
  /** Where an MDBList playback counts as finished, 80 to 100 %. */
  mdbListWatchedThresholdPercent: number;
  ratingSource: TrackingProviderId | null;
};
export type TrackingSettingsUiState = TrackingSettings & {
  effectiveWatchProgressSource: WatchProgressSource;
  effectiveLibrarySourceMode: LibrarySourceMode;
  connectedProviders: TrackingProviderId[];
};
export const trackingSettingsGet = () => invoke<TrackingSettingsUiState>("tracking_settings_get");
/** The `TrackingSettingsRepository` setters: only the given preferences change. */
export const trackingSettingsSet = (patch: Partial<TrackingSettings>) =>
  invoke<TrackingSettingsUiState>("tracking_settings_set", { patch });
/** The subtitle rows of `PlaybackSubtitleSettings` (synced in `player_settings`). */
export type SubtitleSettings = {
  /** `none`, `device`, `forced` or a language code. */
  preferredLanguage: string;
  /** `null` (None), `forced` or a language code. */
  secondaryLanguage: string | null;
  stripSdh: boolean;
  useForcedSubtitles: boolean;
  showOnlyPreferredLanguages: boolean;
  /** Read-only `hasPreferredSubtitleLanguage`. */
  hasPreferredLanguage: boolean;
};
export const subtitleSettingsGet = () => invoke<SubtitleSettings>("subtitle_settings_get");
export const subtitleSettingsSet = (settings: SubtitleSettings) =>
  invoke<SubtitleSettings>("subtitle_settings_set", { settings });
/** `AutoSyncPreferencesRepository` (local per profile). `toleranceMs` 0 is Off. */
export type AutoSyncPreferences = { enabled: boolean; aggressive: boolean; toleranceMs: number };
export const AUTO_SYNC_TOLERANCE_OPTIONS_MS = [0, 100, 200, 300, 400, 500];
export const autoSyncSettingsGet = () => invoke<AutoSyncPreferences>("autosync_settings_get");
export const autoSyncSettingsSet = (preferences: AutoSyncPreferences) =>
  invoke<AutoSyncPreferences>("autosync_settings_set", { preferences });
export const metaScreenSettingsGet = () => invoke<MetaScreenSettings>("meta_screen_settings_get");
export const metaScreenSettingsUpdate = (change: MetaScreenSettingsChange) =>
  invoke<MetaScreenSettings>("meta_screen_settings_update", { change });
/** `TrailerPlaybackResolver.resolveFromYouTubeUrl`: `null` when nothing playable was found. */
export const trailerResolve = (youtubeUrl: string) =>
  invoke<{ videoUrl: string; audioUrl: string | null } | null>("trailer_resolve", { youtubeUrl });
/** `resolveHomePosterHoverTrailerPlaybackSource`: the title's hero trailer source, or `null`. */
export const trailerResolveForMeta = (kind: string, id: string) =>
  invoke<{ videoUrl: string; audioUrl: string | null } | null>("trailer_resolve_for_meta", { kind, id });
/** The details hero trailer: `selectHeroTrailer`, then its direct URL or YouTube source. */
export const trailerResolveHero = (trailers: MetaTrailer[]) =>
  invoke<{ videoUrl: string; audioUrl: string | null } | null>("trailer_resolve_hero", { trailers });
/** `EnterImmersivePlayerMode(keepScreenAwake)` for the trailer player. */
export const trailerKeepAwake = (enabled: boolean) => invoke<void>("trailer_keep_awake", { enabled });
/** `WatchingActions.togglePosterWatched`. */
export const posterToggleWatched = (preview: MetaPreview) =>
  invoke<void>("poster_toggle_watched", { preview });
export const detailsEpisodeActions = (meta: MetaDetails, videoIndex: number) =>
  invoke<EpisodeWatchedActions>("details_episode_actions", { meta, videoIndex });
export const detailsSeasonActions = (meta: MetaDetails, season: number) =>
  invoke<SeasonWatchedActions>("details_season_actions", { meta, season });
/** `WatchingActions.toggleEpisodeWatched` / `togglePreviousEpisodesWatched` / `toggleSeasonWatched`. */
export const detailsToggleEpisodes = (meta: MetaDetails, scope: EpisodeWatchScope, currentlyWatched: boolean) =>
  invoke<void>("details_toggle_episodes", { meta, scope, currentlyWatched });
/** `WatchingActions.togglePosterWatched` for the hero. */
export const detailsToggleWatched = (meta: MetaDetails) => invoke<void>("details_toggle_watched", { meta });
/** `WatchingActions.reconcileSeriesWatchedState`. */
export const detailsReconcileSeries = (meta: MetaDetails) => invoke<void>("details_reconcile_series", { meta });

/** `watch-progress`: the active profile's stored progress changed. */
export const EVENT_WATCH_PROGRESS = "watch-progress";

export const playerOpen = (request: PlayerOpenRequest) =>
  invoke<{ session: number; createMs: number }>("player_open", {
    request: {
      ...request,
      streamInfoLabels: request.streamInfoLabels ?? streamInfoLabels(),
      pipLabel: request.pipLabel ?? t("compose_player_picture_in_picture"),
      lockLabel: request.lockLabel ?? t("compose_player_lock_controls"),
      unlockLabel: request.unlockLabel ?? t("compose_player_unlock_controls"),
      pipWindowTitle: request.pipWindowTitle ?? t("compose_player_pip_window_title"),
      theme: request.theme ?? currentPlayerControlsTheme(),
    },
  });
export const playerClose = () => invoke<boolean>("player_close");

/** `nuvio-img://` URL of a poster; Windows/Android reach custom protocols via `*.localhost`. */
export function imageUrl(
  url: string | null | undefined,
  surface?: ImageSurface,
): string {
  return imageProtocolUrl(url, surface ? targetImageEdge(surface) : null);
}

/** A preview as a library item, for the hero's Add button. */
export function previewToLibrary(item: MetaPreview): LibraryItem {
  return {
    id: item.id,
    type: item.type,
    name: item.name,
    poster: item.poster,
    banner: item.banner,
    logo: item.logo,
    description: item.description,
    releaseInfo: item.releaseInfo,
    imdbRating: item.imdbRating,
    genres: item.genres,
    posterShape: item.posterShape,
    addonBaseUrl: null,
    landscapePoster: item.landscapePoster,
    savedAtEpochMs: Date.now(),
  };
}

/** `StreamFileSizeBadge`: GiB with one decimal from 1 GiB, rounded MiB below. */
export function formatFileSize(bytes: number | null | undefined): string | null {
  if (!bytes || bytes <= 0) return null;
  const gib = bytes / (1024 * 1024 * 1024);
  if (gib >= 1) return `${(Math.round(gib * 10) / 10).toFixed(1)} GB`;
  return `${Math.round(bytes / (1024 * 1024))} MB`;
}

export function streamIsPlayable(stream: StreamItem): boolean {
  const url = (stream.url ?? "").trim();
  return url.length > 0 && !/^(magnet:|torrent:\/\/)/i.test(url);
}

/** `StreamItem.directPlaybackUrl`: the trimmed url, magnet and torrent schemes included. */
export function streamDirectPlaybackUrl(stream: StreamItem): string | null {
  const url = (stream.url ?? "").trim();
  return url.length > 0 ? url : null;
}

/** `StreamItem.playableDirectUrl`: a URL a player or HTTP consumer can open. */
export function streamPlayableDirectUrl(stream: StreamItem): string | null {
  const url = streamDirectPlaybackUrl(stream);
  return url !== null && !/^(magnet:|torrent:\/\/)/i.test(url) ? url : null;
}

/** `StreamItem.externalOpenUrl`: the external URL when it is not a magnet or `torrent://`. */
export function streamExternalOpenUrl(stream: StreamItem): string | null {
  const url = (stream.externalUrl ?? "").trim();
  return url.length > 0 && !/^(magnet:|torrent:\/\/)/i.test(url) ? url : null;
}

/** `StreamClientResolve` (the fields the routing reads). */
export interface StreamClientResolve {
  type?: string | null;
  infoHash?: string | null;
  service?: string | null;
  isCached?: boolean | null;
  [key: string]: unknown;
}

/** `isUsenet`: an NZB with no direct URL yet. */
export function streamIsUsenet(stream: StreamItem): boolean {
  return Boolean(stream.nzbUrl?.trim()) && !(stream.url ?? "").trim();
}

/** `isDirectDebridStream` (`StreamClientResolve.isDirectDebridCandidate`). */
export function streamIsDirectDebrid(stream: StreamItem): boolean {
  const resolve = stream.clientResolve;
  return (
    (resolve?.type ?? "").toLowerCase() === "debrid" &&
    Boolean(resolve?.service?.trim()) &&
    resolve?.isCached === true
  );
}

/** `isInstalledAddonStream`: the `addon:` instance id of an installed addon. */
export function streamIsInstalledAddon(stream: StreamItem): boolean {
  return stream.addonId.startsWith("addon:");
}

/** `isTorrentStream`: an info hash, magnet or `torrent://` that is not Usenet or direct debrid. */
export function streamNeedsTorrentEngine(stream: StreamItem): boolean {
  if (streamIsUsenet(stream) || streamIsDirectDebrid(stream)) return false;
  if (stream.infoHash?.trim()) return true;
  return [stream.url, stream.externalUrl].some((value) =>
    /^(magnet:|torrent:\/\/)/i.test((value ?? "").trim()),
  );
}

/** `needsLocalDebridResolve`: a torrent without a playable URL. */
export function streamNeedsLocalDebridResolve(stream: StreamItem): boolean {
  return streamNeedsTorrentEngine(stream) && !streamIsPlayable(stream);
}

/** `isAddonDebridCandidate`. */
export function streamIsAddonDebridCandidate(stream: StreamItem): boolean {
  return (
    streamIsInstalledAddon(stream) && (streamNeedsLocalDebridResolve(stream) || streamIsDirectDebrid(stream))
  );
}

/** `isValidInfoHash`. */
function isValidInfoHash(value: string): boolean {
  return /^[0-9a-f]{40}$/i.test(value) || /^[2-7a-z]{32}$/i.test(value);
}

/** `p2pInfoHash`: `infoHash`, `clientResolve.infoHash`, the magnet's `btih`, the `torrent://` hash. */
export function streamP2pInfoHash(stream: StreamItem): string | null {
  const normalized = (value: unknown) =>
    typeof value === "string" && value.trim() ? value.trim() : null;
  const resolve = stream.clientResolve;
  const sources = [stream.url, stream.externalUrl];
  const magnet = sources.find((v) => /^\s*magnet:/i.test(v ?? ""))?.trim();
  const scheme = sources.find((v) => /^\s*torrent:\/\//i.test(v ?? ""))?.trimStart();
  let fromMagnet: string | null = null;
  if (magnet) {
    const index = magnet.toLowerCase().indexOf("btih:");
    if (index >= 0) {
      const start = index + "btih:".length;
      const end = magnet.indexOf("&", start);
      fromMagnet = normalized(magnet.substring(start, end >= 0 ? end : magnet.length));
    }
  }
  let fromScheme: string | null = null;
  if (scheme) {
    const hash = scheme.substring("torrent://".length).split("/")[0].split("?")[0].trim();
    fromScheme = isValidInfoHash(hash) ? hash : null;
  }
  return normalized(stream.infoHash) ?? normalized(resolve?.infoHash) ?? fromMagnet ?? fromScheme;
}

/** `p2pFileIdx`. */
export function streamP2pFileIdx(stream: StreamItem): number | null {
  if (stream.fileIdx != null) return stream.fileIdx;
  const scheme = [stream.url, stream.externalUrl]
    .find((v) => /^\s*torrent:\/\//i.test(v ?? ""))
    ?.trimStart();
  if (!scheme) return null;
  const path = scheme.substring("torrent://".length).split("?")[0];
  const slash = path.indexOf("/");
  if (slash < 0) return null;
  const segment = path.substring(slash + 1).trim();
  return /^\d+$/.test(segment) ? Number(segment) : null;
}

/** `p2pTrackers`: the `tracker:` sources. */
export function streamP2pTrackers(stream: StreamItem): string[] {
  const out: string[] = [];
  for (const source of stream.sources ?? []) {
    if (!source.startsWith("tracker:")) continue;
    const tracker = source.substring("tracker:".length).trim();
    if (tracker && !out.includes(tracker)) out.push(tracker);
  }
  return out;
}

/** `behaviorHints.proxyHeaders.request` as the `[name, value]` pairs `player_open` takes. */
export function streamHeaderPairs(stream: StreamItem): [string, string][] {
  return Object.entries(stream.behaviorHints.proxyHeaders?.request ?? {});
}

// ---- Debrid (Connected Services) ----

export const EVENT_DEBRID_CHANGED = "debrid-changed";

export type DebridAuthMethod = "apiKey" | "deviceCode";
/** `DebridStreamSortKey` / `DebridStreamSortDirection` constant names. */
export type DebridStreamSortKey =
  | "RESOLUTION"
  | "QUALITY"
  | "VISUAL_TAG"
  | "AUDIO_TAG"
  | "AUDIO_CHANNEL"
  | "ENCODE"
  | "SIZE"
  | "LANGUAGE"
  | "RELEASE_GROUP";
export type DebridStreamSortCriterion = { key: DebridStreamSortKey; direction: "ASC" | "DESC" };

export type DebridProviderStatus = {
  id: string;
  displayName: string;
  shortName: string;
  authMethod: DebridAuthMethod;
  connected: boolean;
  /** `maskDebridApiKey` for API-key providers; null when not set. */
  maskedKey: string | null;
  /** JVM `String.hashCode` of the key, used to detect account switches. */
  apiKeyHash: number | null;
};

/** `DebridStreamPreferences`; list values are the upstream enum constant names. */
export type DebridStreamPreferences = {
  maxResults: number;
  maxPerResolution: number;
  maxPerQuality: number;
  sizeMinGb: number;
  sizeMaxGb: number;
  preferredResolutions: string[];
  requiredResolutions: string[];
  excludedResolutions: string[];
  preferredQualities: string[];
  requiredQualities: string[];
  excludedQualities: string[];
  preferredVisualTags: string[];
  requiredVisualTags: string[];
  excludedVisualTags: string[];
  preferredAudioTags: string[];
  requiredAudioTags: string[];
  excludedAudioTags: string[];
  preferredAudioChannels: string[];
  requiredAudioChannels: string[];
  excludedAudioChannels: string[];
  preferredEncodes: string[];
  requiredEncodes: string[];
  excludedEncodes: string[];
  preferredLanguages: string[];
  requiredLanguages: string[];
  excludedLanguages: string[];
  requiredReleaseGroups: string[];
  excludedReleaseGroups: string[];
  sortCriteria: DebridStreamSortCriterion[];
};

export type DebridSettingsView = {
  enabled: boolean;
  cloudLibraryEnabled: boolean;
  canResolvePlayableLinks: boolean;
  canUseCloudLibrary: boolean;
  hasResolverProvider: boolean;
  hasCloudLibraryProvider: boolean;
  activeResolverProviderId: string | null;
  resolverProviderIds: string[];
  instantPlaybackPreparationLimit: number;
  streamPreferences: DebridStreamPreferences;
  streamNameTemplate: string;
  streamDescriptionTemplate: string;
  formatServerResults: boolean;
  providers: DebridProviderStatus[];
};

/** What `DebridDeviceAuthDialog` shows for a provider that is not connected. */
export type DebridDeviceAuthUiState = {
  providerId: string;
  isStarting: boolean;
  isPolling: boolean;
  userCode: string | null;
  verificationUrl: string | null;
  friendlyVerificationUrl: string | null;
  statusMessage: string | null;
  statusIsError: boolean;
  connected: boolean;
};

export type DebridFullState = {
  settings: DebridSettingsView;
  deviceAuth: DebridDeviceAuthUiState | null;
};

/** One `DebridSettingsRepository` setter. */
export type DebridSettingsChange =
  | { kind: "enabled"; value: boolean }
  | { kind: "cloudLibraryEnabled"; value: boolean }
  | { kind: "preferredResolverProviderId"; value: string }
  | { kind: "instantPlaybackPreparationLimit"; value: number }
  | { kind: "streamPreferences"; value: DebridStreamPreferences }
  | { kind: "streamNameTemplate"; value: string }
  | { kind: "streamDescriptionTemplate"; value: string }
  | { kind: "resetStreamTemplates" }
  | { kind: "detailedStreamTemplates" }
  | { kind: "formatServerResults"; value: boolean };

/** `DirectDebridPlayableResult`. */
export type DirectDebridPlayableResult =
  | { status: "success"; stream: StreamItem }
  | { status: "missingApiKey" }
  | { status: "notCached" }
  | { status: "stale" }
  | { status: "error" };

export type CloudLibraryItemType = "Torrent" | "Usenet" | "WebDownload" | "File";

export type CloudLibraryFile = {
  id: string | null;
  name: string;
  sizeBytes: number | null;
  mimeType: string | null;
  playable: boolean;
  playbackUrl: string | null;
};

export type CloudLibraryItem = {
  providerId: string;
  providerName: string;
  id: string;
  type: CloudLibraryItemType;
  name: string;
  status: string | null;
  sizeBytes: number | null;
  progressFraction: number | null;
  files: CloudLibraryFile[];
};

export type CloudLibraryProviderState = {
  providerId: string;
  providerName: string;
  isLoading: boolean;
  errorMessage: string | null;
  items: CloudLibraryItem[];
};

export type CloudLibraryUiState = {
  isLoaded: boolean;
  isEnabled: boolean;
  isRefreshing: boolean;
  providers: CloudLibraryProviderState[];
};

export type CloudLibraryPlaybackResult =
  | { status: "success"; url: string; filename: string | null; videoSizeBytes: number | null }
  | { status: "missingCredentials" }
  | { status: "notPlayable" }
  | { status: "failed"; message: string | null };

export const debridSettingsGet = () => invoke<DebridFullState>("debrid_settings_get");
export const debridSettingsUpdate = (change: DebridSettingsChange) =>
  invoke<DebridSettingsView>("debrid_settings_update", { change });
export const debridDisconnect = (providerId: string) =>
  invoke<DebridSettingsView>("debrid_disconnect", { providerId });
export const debridSetApiKey = (providerId: string, apiKey: string) =>
  invoke<DebridSettingsView>("debrid_set_api_key", { providerId, apiKey });
export const debridDeviceAuthOpen = (providerId: string, restart: boolean) =>
  invoke<DebridDeviceAuthUiState | null>("debrid_device_auth_open", { providerId, restart });
export const debridDeviceAuthClose = () => invoke<void>("debrid_device_auth_close");
/**
 * `DirectDebridPlaybackResolver.resolveToPlayableStream`: `null` when the resolver does not apply
 * (`shouldResolveToPlayableStream`), otherwise its result and `toastMessage`.
 */
export const debridResolvePlayable = (
  stream: StreamItem,
  season: number | null,
  episode: number | null,
  forceRefresh = false,
) =>
  invoke<{ result: DirectDebridPlayableResult; toast: string | null } | null>("debrid_resolve_playable", {
    stream,
    season,
    episode,
    forceRefresh,
  });
/** `DirectDebridStreamPreparer.prepare`: the streams with prepared Debrid links swapped in. */
export const debridPrepareStreams = (streams: StreamItem[], season: number | null, episode: number | null) =>
  invoke<StreamItem[]>("debrid_prepare_streams", { streams, season, episode });
export const cloudLibraryRefresh = () => invoke<CloudLibraryUiState>("cloud_library_refresh");
export const cloudLibraryResolvePlayback = (item: CloudLibraryItem, file: CloudLibraryFile) =>
  invoke<CloudLibraryPlaybackResult>("cloud_library_resolve_playback", { item, file });

// ---- P2P Torrent Streaming ----

export const EVENT_P2P_STATE = "p2p-state-changed";

export type P2pTorrentProfile = "SOFT" | "BALANCED" | "FAST";
export type P2pCacheSize = "MEMORY_ONLY" | "NONE" | "GB_2" | "GB_5" | "GB_10";

export type P2pSettings = {
  p2pEnabled: boolean;
  enableUpload: boolean;
  hideTorrentStats: boolean;
  torrentProfile: P2pTorrentProfile;
  cacheSize: P2pCacheSize;
};

export type P2pCacheState = {
  usedBytes: number;
  protectedBytes: number;
  isClearing: boolean;
  hasMeasurement: boolean;
};

export type P2pStreamingState =
  | { kind: "idle" }
  | {
      kind: "connecting";
      phase: string;
      downloadSpeed: number;
      uploadSpeed: number;
      peers: number;
      seeds: number;
    }
  | {
      kind: "streaming";
      localUrl: string;
      downloadSpeed: number;
      uploadSpeed: number;
      peers: number;
      seeds: number;
      bufferProgress: number;
      totalProgress: number;
      downloadedBytes: number;
      verifiedBytes: number;
      deliveredBytes: number;
    }
  | { kind: "error"; message: string };

export type P2pUiSnapshot = {
  settings: P2pSettings;
  cacheState: P2pCacheState;
  streamingState: P2pStreamingState;
  engineAvailable: boolean;
  engineError?: string;
  engineVersion: string | null;
};

export type P2pSettingsPatch = Partial<P2pSettings>;

/** `P2pStreamRequest`: what the player starts P2P with (`PlayerLaunch.torrent*`). */
export type P2pStreamRequest = {
  infoHash: string;
  fileIdx: number | null;
  filename: string | null;
  trackers: string[];
};

export type P2pCacheClearResult = {
  reclaimedBytes: number;
  remainingBytes: number;
  protectedBytes: number;
};

export const p2pSettingsGet = () => invoke<P2pUiSnapshot>("p2p_settings_get");
export const p2pSettingsUpdate = (patch: P2pSettingsPatch) =>
  invoke<P2pUiSnapshot>("p2p_settings_update", { patch });
export const p2pClearCache = () => invoke<P2pCacheClearResult>("p2p_clear_cache");

// ---- Media Servers (Jellyfin, Emby, Plex, Silo) ----

export type ServerMediaKind = "movie" | "series" | "collection" | "mixed";

export type ServerCapability =
  | "SEARCH"
  | "EXTERNAL_ID_LOOKUP"
  | "USER_STATE_READ"
  | "USER_STATE_WRITE"
  | "TRANSCODING";

export type ServerProviderInfo = {
  id: string;
  displayName: string;
  addDescription: string;
  supportsPlexPin: boolean;
  minimumVersion: string;
  capabilities: ServerCapability[];
};

export type ServerLibrary = {
  id: string;
  name: string;
  kind: ServerMediaKind;
  selected: boolean;
};

export type ServerConnectionView = {
  id: string;
  providerId: string;
  providerName: string;
  name: string;
  address: string;
  remoteServerId: string;
  userName: string;
  libraries: ServerLibrary[];
  enabled: boolean;
  useCatalogMetadata: boolean;
  importWatchState: boolean;
};

export type ServersListResponse = {
  providers: ServerProviderInfo[];
  connections: ServerConnectionView[];
  failures: Record<string, ServerFailure>;
};

export type ServerSignInInput = {
  providerId: string;
  address: string;
  username?: string | null;
  password?: string | null;
  token?: string | null;
  serverName?: string | null;
  remoteServerId?: string | null;
};

export type ServerFailure =
  | "AUTH_REQUIRED"
  | "UNREACHABLE"
  | "NOT_FOUND"
  | "INCOMPLETE"
  | "FORBIDDEN"
  | "UNSUPPORTED"
  | "REMOTE_PLAYBACK_BLOCKED"
  | "FAILED";

export type PlexPin = { id: number; code: string; expiresAtMs: number; strong: boolean };
export type PlexPinView = { pin: PlexPin; authPage: string | null };
export type PlexReach = "LOCAL" | "REMOTE" | "RELAY" | "OFFLINE";
export type PlexServerView = { machineId: string; name: string; owned: boolean; reach: PlexReach };
export type PlexHomeUser = {
  id: string;
  uuid: string;
  name: string;
  hasPin: boolean;
  admin: boolean;
  restricted: boolean;
};
export type PlexFinish =
  | { status: "wrongPin" }
  | { status: "connected"; connection: ServerConnectionView };

export type ServerUpdatePatch = {
  id: string;
  enabled?: boolean;
  useCatalogMetadata?: boolean;
  importWatchState?: boolean;
};

export const serversList = () => invoke<ServersListResponse>("servers_list");
export const serversSignIn = (input: ServerSignInInput) =>
  invoke<ServerConnectionView>("servers_sign_in", { input });
export const serversPlexPending = () => invoke<PlexPinView | null>("servers_plex_pending");
export const serversPlexClearPending = () => invoke<void>("servers_plex_clear_pending");
export const serversPlexStartPin = (strong: boolean) =>
  invoke<PlexPinView>("servers_plex_start_pin", { strong });
export const serversPlexCheckPin = (pin: PlexPin) =>
  invoke<"waiting" | "expired" | "linked">("servers_plex_check_pin", { pin });
export const serversPlexAccount = () =>
  invoke<{ accountName: string; servers: PlexServerView[] }>("servers_plex_account");
export const serversPlexReach = () =>
  invoke<{ servers: PlexServerView[]; users: PlexHomeUser[] }>("servers_plex_reach");
export const serversPlexFinish = (input: {
  machineId: string;
  userUuid: string | null;
  pin: string | null;
}) => invoke<PlexFinish>("servers_plex_finish", { input });
export const serversPlexClose = () => invoke<void>("servers_plex_close");

export type SiloSignInProblem =
  | "NOT_SILO"
  | "TEMPORARY_PASSWORD"
  | "PASSWORD_SIGN_IN_OFF"
  | "TOO_MANY_TRIES";
export type SiloFailure = { failure: ServerFailure; problem: SiloSignInProblem | null };
export type SiloServer = {
  address: string;
  serverId: string;
  name: string;
  passwordSignIn: boolean;
  codeSignIn: boolean;
};
export type SiloCodeView = {
  userCode: string;
  shownCode: string;
  link: string;
  linkWithCode: string;
  expiresAtMs: number;
  pollEveryMs: number;
};
export type SiloCodeEnd = "EXPIRED" | "DENIED" | "CANCELED" | "USED";
export type SiloPoll =
  | { status: "waiting"; opened: boolean; expiresAtMs: number; pollAfterMs: number }
  | { status: "approved" }
  | { status: "ended"; reason: SiloCodeEnd };
export type SiloProfile = {
  id: string;
  name: string;
  hasPin: boolean;
  isChild: boolean;
  isPrimary: boolean;
};
export type SiloFinish =
  | { status: "wrongPin" }
  | { status: "connected"; connection: ServerConnectionView };

export const serversSiloPending = () =>
  invoke<{ address: string; expiresAtMs: number } | null>("servers_silo_pending");
export const serversSiloClearPending = () => invoke<void>("servers_silo_clear_pending");
export const serversSiloFind = (address: string) =>
  invoke<SiloServer>("servers_silo_find", { address });
export const serversSiloResumePending = () =>
  invoke<SiloCodeView | null>("servers_silo_resume_pending");
export const serversSiloStartCode = () => invoke<SiloCodeView>("servers_silo_start_code");
export const serversSiloPollCode = () => invoke<SiloPoll>("servers_silo_poll_code");
export const serversSiloCancelCode = () => invoke<void>("servers_silo_cancel_code");
export const serversSiloPassword = (username: string, password: string) =>
  invoke<void>("servers_silo_password", { username, password });
export const serversSiloProfiles = () => invoke<SiloProfile[]>("servers_silo_profiles");
export const serversSiloFinish = (input: { profileId: string; pin: string | null }) =>
  invoke<SiloFinish>("servers_silo_finish", { input });
export const serversSiloClose = (withdraw: boolean) =>
  invoke<void>("servers_silo_close", { withdraw });
export const serversUpdate = (patch: ServerUpdatePatch) =>
  invoke<ServerConnectionView>("servers_update", { patch });
/** `ServerRepository.setLibrarySelected`: flips one library of the stored list. */
export const serversSetLibrarySelected = (id: string, libraryId: string, selected: boolean) =>
  invoke<ServerConnectionView>("servers_set_library_selected", { id, libraryId, selected });
export const serversRefreshLibraries = (id: string) =>
  invoke<ServerConnectionView>("servers_refresh_libraries", { id });
export const serversRemove = (id: string) => invoke<void>("servers_remove", { id });
export type ServerHomeDefinition = {
  key: string;
  defaultTitle: string;
  addonName: string;
  manifestUrl: string;
  owner: string;
  catalog: {
    type: string;
    id: string;
    name: string;
    extra: { name: string; isRequired: boolean; options: string[]; optionsLimit: number | null }[];
  };
  resume: boolean;
  connectionName: string;
};

export type ServerLibraryRef = {
  connectionId: string;
  connectionName: string;
  addonName: string;
  title: string;
  library: ServerLibrary;
};
export type ServerLibrarySection = {
  key: string;
  title: string;
  subtitle: string;
  addonName: string;
  connectionId: string;
  libraryId: string;
  kind: string;
  manifestUrl: string;
  items: MetaPreview[];
  rawItemCount: number;
  hasMore: boolean;
};
export type ServerLibraryShelf = {
  ref: ServerLibraryRef;
  section?: ServerLibrarySection | null;
  failure?: ServerFailure | null;
};
export type ServerCollectionTarget = {
  connectionId: string;
  collectionId: string;
  subtitle: string;
};
export const serversHomeDefinitions = () =>
  invoke<ServerHomeDefinition[]>("servers_home_definitions");
export const serversLibraryShelves = (limit: number | null = null) =>
  invoke<ServerLibraryShelf[]>("servers_library_shelves", { limit });
export const serversCollectionTarget = (id: string, kind: string) =>
  invoke<ServerCollectionTarget | null>("servers_collection_target", { id, kind });
export const serversTitleLibraries = () =>
  invoke<ServerLibraryRef[]>("servers_title_libraries");
export const serversPrepareStream = (stream: StreamItem) =>
  invoke<StreamItem>("servers_prepare_stream", { stream });
export const serversPrepareDownload = (stream: StreamItem) =>
  invoke<StreamItem>("servers_prepare_download", { stream });
/** `ServerPlayback.newerResumePositionMs` for a prepared server stream. */
export const serversNewerResumePosition = (url: string, savedAtEpochMs: number | null) =>
  invoke<number | null>("servers_newer_resume_position", { url, savedAtEpochMs });
export type ServerSearchSection = {
  key: string;
  connectionName: string;
  kind: string;
  addonName: string;
  items: MetaPreview[];
  /** `ServerFailure` code when this target's search failed (the items are then empty). */
  error?: string | null;
};
export const serversSearch = (query: string) =>
  invoke<ServerSearchSection[]>("servers_search", { query });
// ---- Collections ----

export const EVENT_COLLECTIONS_CHANGED = "collections-changed";
export const EVENT_LIBRARY = "library-changed";

export type CollectionCatalogSource = {
  addonId: string;
  type: string;
  catalogId: string;
  genre?: string | null;
};

export type CollectionSource = {
  provider: string;
  addonId?: string | null;
  type?: string | null;
  catalogId?: string | null;
  genre?: string | null;
  tmdbSourceType?: string | null;
  title?: string | null;
  tmdbId?: number | null;
  traktListId?: number | null;
  mediaType?: string | null;
  sortBy?: string | null;
  sortHow?: string | null;
  filters?: TmdbCollectionFilters | null;
};

/** `TmdbCollectionFilters`. */
export type TmdbCollectionFilters = {
  withGenres?: string | null;
  withoutGenres?: string | null;
  releaseDateGte?: string | null;
  releaseDateLte?: string | null;
  voteAverageGte?: number | null;
  voteAverageLte?: number | null;
  voteCountGte?: number | null;
  withOriginalLanguage?: string | null;
  withOriginCountry?: string | null;
  withKeywords?: string | null;
  withoutKeywords?: string | null;
  withCompanies?: string | null;
  withoutCompanies?: string | null;
  withNetworks?: string | null;
  year?: number | null;
  watchRegion?: string | null;
  withWatchProviders?: string | null;
  withoutWatchProviders?: string | null;
};

export type CollectionFolder = {
  id: string;
  title: string;
  coverImageUrl?: string | null;
  focusGifUrl?: string | null;
  focusGifEnabled: boolean;
  /** `@Transient mobileFocusGifEnabled`: this profile's local "Show GIF when configured"
   *  override (`CollectionMobileSettingsRepository`); never written to the collections JSON. */
  mobileFocusGifEnabled: boolean;
  coverEmoji?: string | null;
  tileShape: string;
  hideTitle: boolean;
  sources: CollectionSource[];
  catalogSources: CollectionCatalogSource[];
  heroBackdropUrl?: string | null;
  heroVideoUrl?: string | null;
  titleLogoUrl?: string | null;
};

export type CollectionItem = {
  id: string;
  title: string;
  backdropImageUrl?: string | null;
  pinToTop: boolean;
  viewMode: string;
  showAllTab: boolean;
  folders: CollectionFolder[];
};

export type AvailableCollectionCatalog = {
  addonId: string;
  addonName: string;
  type: string;
  catalogId: string;
  catalogName: string;
  genres: string[];
  genreRequired: boolean;
  /** The manifest `default` of a required `genre`. */
  defaultGenre: string | null;
};

export type CollectionValidationResult = {
  valid: boolean;
  error: string | null;
  collectionCount: number;
  folderCount: number;
};

export const collectionsList = () => invoke<CollectionItem[]>("collections_list");
export const collectionsAvailableCatalogs = () =>
  invoke<AvailableCollectionCatalog[]>("collections_available_catalogs");
/** `editedCollectionId`: the collection the editor saves (`CollectionEditorRepository.save`), whose
 *  folders' GIF overrides are stored on this device; none for deletes and reorders. */
export const collectionsSave = (collections: CollectionItem[], editedCollectionId: string | null = null) =>
  invoke<CollectionItem[]>("collections_save", { collections, editedCollectionId });
export const collectionsExportJson = () => invoke<string>("collections_export_json");
export const collectionsValidateJson = (raw: string) =>
  invoke<CollectionValidationResult>("collections_validate_json", { raw });
export const collectionsImportJson = (raw: string) =>
  invoke<CollectionItem[]>("collections_import_json", { raw });
export const collectionsPullRemote = () => invoke<CollectionItem[]>("collections_pull_remote");

/**
 * A failed TMDB or Trakt source request: the string resource upstream throws (`key`; with
 * `collections_trakt_error_with_code` also `fallbackKey` and `code`), or a transport failure's
 * own `message`.
 */
export type CollectionSourceError = {
  key: string;
  fallbackKey?: string;
  code?: number;
  message?: string;
};
/** `TmdbCollectionSourceResolver.resolve` / `TraktPublicListSourceResolver.resolve`: `nextSkip`
 *  is the next page number. */
export const collectionSourcePage = (source: CollectionSource, page: number) =>
  invoke<CatalogPage>("collection_source_page", { source, page });
/** `TmdbSourceImportMetadata`; `title` is `null` for DISCOVER. */
export type TmdbSourceImportMetadata = { title: string | null; coverImageUrl: string | null };
export const collectionsTmdbImportMetadata = (sourceType: string, id: number) =>
  invoke<TmdbSourceImportMetadata>("collections_tmdb_import_metadata", { sourceType, id });
export type TmdbCompanySearchResult = { id: number; name: string | null; originCountry: string | null };
export const collectionsTmdbSearchCompanies = (query: string) =>
  invoke<TmdbCompanySearchResult[]>("collections_tmdb_search_companies", { query });
export type TmdbCollectionSearchResult = { id: number; name: string | null };
export const collectionsTmdbSearchCollections = (query: string) =>
  invoke<TmdbCollectionSearchResult[]>("collections_tmdb_search_collections", { query });
/** `TmdbCollectionSourceResolver.presets()`: the source of each preset (its label is the title). */
export const collectionsTmdbPresets = () => invoke<CollectionSource[]>("collections_tmdb_presets");
export type TraktPublicListImportMetadata = {
  title: string | null;
  coverImageUrl: string | null;
  traktListId: number | null;
};
export const collectionsTraktListImportMetadata = (input: string) =>
  invoke<TraktPublicListImportMetadata>("collections_trakt_list_import_metadata", { input });
/** A public list before its texts (`TraktPublicListSearchResult`). */
export type TraktPublicListRaw = {
  traktListId: number;
  name: string | null;
  owner: string | null;
  itemCount: number | null;
  likeCount: number | null;
  coverImageUrl: string | null;
  sortBy: string | null;
  sortHow: string | null;
};
export const collectionsTraktSearchLists = (query: string) =>
  invoke<TraktPublicListRaw[]>("collections_trakt_search_lists", { query });
/** `trendingPublicLists` (`trending`) or `popularPublicLists`. */
export const collectionsTraktProminentLists = (trending: boolean) =>
  invoke<TraktPublicListRaw[]>("collections_trakt_prominent_lists", { trending });

// ---- Audio Sync ----

export const EVENT_AUDIOSYNC_MODEL = "audiosync-model-changed";

export type AudioSamplingMode = "OFF" | "LOW" | "HIGH";

export type AudioSyncSettings = {
  fallbackEnabled: boolean;
  samplingMode: AudioSamplingMode;
};

export type SpeechModelState = {
  supported: boolean;
  sizeMb: number;
  downloaded: boolean;
  downloading: boolean;
  progress: number;
  error: string | null;
};

export type AudioSyncUiState = {
  settings: AudioSyncSettings;
  model: SpeechModelState;
};

export const audioSyncStateGet = () => invoke<AudioSyncUiState>("audiosync_state_get");
export const audioSyncSettingsUpdate = (patch: Partial<AudioSyncSettings>) =>
  invoke<AudioSyncUiState>("audiosync_settings_update", { patch });
export const audioSyncModelDownload = () => invoke<SpeechModelState>("audiosync_model_download");
export const audioSyncModelDelete = () => invoke<SpeechModelState>("audiosync_model_delete");

// ---------------------------------------------------------------------------
// Supporter membership (`features/membership`)
// ---------------------------------------------------------------------------

export type MemberTier = "SUPPORTER" | "SUPPORTER_PLUS";

export type CosmeticEntitlement =
  | "GOLD_THEME"
  | "JADE_THEME"
  | "ROSE_GOLD_THEME"
  | "ARCTIC_BLUE_THEME"
  | "GRAPHITE_THEME"
  | "PROFILE_BACKGROUNDS"
  | "PROFILE_AVATARS";

export interface MemberAccess {
  tier: MemberTier | null;
  entitlements: CosmeticEntitlement[];
}

export interface MembershipOverview {
  status: string;
  tier: MemberTier | null;
  verifiedAt: string | null;
  supporterSince: string | null;
  providerConnected: boolean;
  hasSubscription: boolean;
  subscriptionActive: boolean;
  subscriptionStatus: string | null;
  billingProvider: string | null;
  membershipLevel: MemberTier | null;
  currentPeriodEnd: string | null;
  cancelsAtPeriodEnd: boolean;
  hasActiveGrant: boolean;
  grantIsLifetime: boolean;
  grantExpiresAt: string | null;
  grantKind: string | null;
  grantTier: MemberTier | null;
  grantSource: string | null;
  hasLifetimeGrant: boolean;
  lifetimeGrantTier: MemberTier | null;
  active: boolean;
}

export interface MembershipOverviewState {
  overview: MembershipOverview | null;
  isLoading: boolean;
  isRefreshing: boolean;
  errorMessage: string | null;
}

export interface ProfileBackgroundItem {
  id: string;
  displayName: string;
  storagePath: string;
  portraitStoragePath: string | null;
  assetVersion: number;
}

export const EVENT_MEMBERSHIP_ACCESS = "membership-access-changed";
export const EVENT_MEMBERSHIP_ACCESS_VERIFIED = "membership-access-verified";
export const EVENT_MEMBERSHIP_OVERVIEW = "membership-overview-changed";

export const membershipAccessGet = () => invoke<MemberAccess>("membership_access_get");

export const membershipAccessRefresh = () => invoke<MemberAccess>("membership_access_refresh");

export const membershipOverviewGet = () =>
  invoke<MembershipOverviewState>("membership_overview_get");

export const membershipOverviewRefresh = () =>
  invoke<MembershipOverviewState>("membership_overview_refresh");

export const membershipBackgroundsList = () =>
  invoke<ProfileBackgroundItem[]>("membership_backgrounds_list");
export const membershipBackgroundLoad = (id: string, portrait: boolean) =>
  invoke<string>("membership_background_load", { id, portrait });

export interface AppIconState {
  selected: string;
  pending: string | null;
  changeFailed: boolean;
  supported: boolean;
  requiresCloseConfirmation: boolean;
}

export const appIconState = () => invoke<AppIconState>("app_icon_state");
export const appIconPreviews = () => invoke<Record<string, string>>("app_icon_previews");
export const appIconSelect = (key: string) =>
  invoke<AppIconState>("app_icon_select", { key });
export const appIconClearFailure = () => invoke<AppIconState>("app_icon_clear_failure");

export interface CommunityHttpResponse {
  status: number;
  body: string;
}

export const communityHttpGet = (url: string) =>
  invoke<CommunityHttpResponse>("community_http_get", { url });

export interface DiscordRpcState {
  supported: boolean;
  enabled: boolean;
}

export type DiscordPresenceSnapshot =
  | { kind: "Tab"; tab: "Home" | "Search" | "Library" | "Settings" }
  | { kind: "Details"; title: string };

export const discordRpcState = () => invoke<DiscordRpcState>("discord_rpc_state");
export const discordRpcSetEnabled = (enabled: boolean) =>
  invoke<DiscordRpcState>("discord_rpc_set_enabled", { enabled });
export const discordPresencePublish = (snapshot: DiscordPresenceSnapshot) =>
  invoke<void>("discord_presence_publish", { snapshot });

/** `ControllerSoundSettings.enabled` / `ControllerSoundPlayer.kt`. */
export interface ControllerSoundState {
  supported: boolean;
  enabled: boolean;
}

export const controllerSoundState = () => invoke<ControllerSoundState>("controller_sound_state");
export const controllerSoundSetEnabled = (enabled: boolean) =>
  invoke<ControllerSoundState>("controller_sound_set_enabled", { enabled });
export const controllerSoundPlay = (kind: "navigate" | "select" | "back") =>
  invoke<void>("controller_sound_play", { kind });

/** `DesktopTraySettings` (Windows only). */
export interface DesktopTrayState {
  supported: boolean;
  closeToTray: boolean;
}

export const desktopTraySetCloseToTray = (enabled: boolean) =>
  invoke<DesktopTrayState>("desktop_tray_set_close_to_tray", { enabled });
export const desktopTraySetLabels = (open: string, quit: string) =>
  invoke<DesktopTrayState>("desktop_tray_set_labels", { open, quit });

export interface AppLanguageState {
  selected: string;
  deviceTags: string[];
}

export const appLanguageState = () => invoke<AppLanguageState>("app_language_state");
export const appLanguageSet = (code: string) =>
  invoke<AppLanguageState>("app_language_set", { code });

/** `WatchProgressSourceCoordinator.ensureStarted`: refreshes the active watch source once per
 * profile and effective source (Home, Tracking settings). */
export const watchSourceEnsureStarted = () => invoke<void>("watch_source_ensure_started");

/** `LibraryStatusAutomation.ensureStarted`: the main content starts the status automation. */
export const libraryStatusEnsureStarted = () => invoke<void>("library_status_ensure_started");

/** `MetaDetails.ratingReference(episode)`: what a rating is attached to. */
export type RatingMedia = {
  contentType: string;
  metaId: string;
  title: string | null;
  releaseInfo: string | null;
  imdbId: string | null;
  videoId: string | null;
  season: number | null;
  episode: number | null;
  episodeTitle: string | null;
};
/** `TrackingRatingState`: the rating source in use for the media (`null` hides rating) and its value. */
export type TrackingRatingState = { provider: TrackingProviderId | null; rating: number | null };
export const trackingRatingState = (media: RatingMedia) =>
  invoke<TrackingRatingState>("tracking_rating_state", { media });
/** `TrackingRatings.rate`: 1–10, or `null` to remove; `true` when saved. */
export const trackingRate = (media: RatingMedia, rating: number | null) =>
  invoke<boolean>("tracking_rate", { media, rating });
