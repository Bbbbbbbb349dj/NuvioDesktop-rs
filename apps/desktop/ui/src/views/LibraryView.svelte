<script lang="ts" module>
  // `rememberSaveable` for the Library tab state: survive tab switches for the app session.
  let savedLibrarySourceMode: "Saved" | "Cloud" | "Servers" = "Saved";
  let savedCloudProviderId: string | null = null;
  let savedCloudType: string | null = null;
  let savedSelectedCloudItemKey: string | null = null;
  let savedCloudSearchQuery = "";
  // `rememberSaveable` genre, year and watched filters of the vertical layout.
  let savedLibraryGenre: string | null = null;
  let savedLibraryYear: string | null = null;
  let savedLibraryWatchedFilter: "ALL" | "WATCHED" | "UNWATCHED" = "ALL";
  // `RootTabHost` keys the tabs' saveable state by profile (`key(profileId)`, `RootTabHost.kt:43`):
  // another profile or account starts from the defaults (review finding RLIB-01).
  let savedStateOwner: string | null = null;

  function claimSavedLibraryState(owner: string) {
    if (savedStateOwner === owner) return;
    savedStateOwner = owner;
    savedLibrarySourceMode = "Saved";
    savedCloudProviderId = null;
    savedCloudType = null;
    savedSelectedCloudItemKey = null;
    savedCloudSearchQuery = "";
    savedLibraryGenre = null;
    savedLibraryYear = null;
    savedLibraryWatchedFilter = "ALL";
  }
</script>

<script lang="ts">
  import { localizeMessage, t } from "../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../lib/appFeaturePolicy";

  import { onCloudChange } from "../lib/cloud.svelte";
  import { desktopDragScroll, desktopVerticalDragScroll } from "../lib/desktopDragScroll";
  import { isPosterWatched } from "../lib/watched.svelte";
  import { openPosterActions, type PosterLongPressHandler } from "../lib/posterActions.svelte";
  import {
    libraryDisintegrationRequests,
    librarySectionItemKey,
  } from "../lib/disintegrationControllers";
  import type { DisintegrationRequest } from "../lib/disintegrationRequest";
  import { ScopedDisintegrationTracker } from "../lib/scopedDisintegrationTracker";
  import { session, storageKey } from "../lib/session.svelte";
  import { onMount, untrack } from "svelte";
  import {
    libraryProviderOrder,
    libraryPull,
    libraryState,
    libraryToPreview,
    serversLibraryShelves,
    type ServerLibraryShelf,
    type ServerLibrarySection,
    type CloudLibraryFile,
    type CloudLibraryItem,
    type CloudLibraryItemType,
    type LibraryItem,
    type LibrarySourceMode,
    type MetaPreview,
  } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import {
    cloudLibraryPlayableFiles,
    cloudLibraryStableKey,
    cloudLibraryState,
    ensureCloudLibraryLoaded,
    refreshCloudLibrary,
  } from "../lib/cloudLibrary.svelte";
  import { showToast } from "../lib/toast/toast.svelte";
  import {
    isCancelledFailure,
    loadServers,
    serverFailureText,
    serverUi,
  } from "../lib/servers/serverUi.svelte";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import LibraryDownloadsButton from "../lib/library/LibraryDownloadsButton.svelte";
  import HomeCatalogRowSection from "../lib/home/HomeCatalogRowSection.svelte";
  import HomeEmptyStateCard from "../lib/home/HomeEmptyStateCard.svelte";
  import NuvioNetworkOfflineCard from "../lib/NuvioNetworkOfflineCard.svelte";
  import { networkStatus, requestNetworkRefresh } from "../lib/networkStatus.svelte";
  import HomeSkeletonRow from "../lib/home/HomeSkeletonRow.svelte";
  import PosterGrid from "../lib/home/PosterGrid.svelte";
  import NuvioDropdownChip, { type DropdownOption } from "../lib/NuvioDropdownChip.svelte";
  import { posterGridColumnCountForViewport } from "../lib/posterGridSizing";
  import { mediaTypeLabel } from "../lib/release";
  import type { PosterCardStyle } from "../lib/theme";
  import LibraryListManagementDialog from "../lib/LibraryListManagementDialog.svelte";
  import {
    LIBRARY_SORT_LABEL_KEYS,
    availableLibrarySortOptions,
    effectiveLibrarySortOption,
    isLibrarySortOption,
    libraryEmptyKeys,
    libraryHeaderTitleKey,
    libraryLoadFailedKey,
    librarySectionSubtitleKey,
    librarySectionTitleKey,
    libraryItemCategory,
    libraryProviderOrderListKeys,
    libraryNetworkTransition,
    localLibraryStatusSections,
    LOCAL_LIBRARY_ALL_KEY,
    homeSectionHorizontalPadding,
    showLibrarySkeleton,
    type LibrarySortOption,
  } from "../lib/library/libraryScreen";
  import {
    customPosterLibraryItem,
    ensureCustomPosterLoaded,
  } from "../lib/customPosterSettings.svelte";

  // Port of `LibraryScreen` for the local source: the Saved view with horizontal shelves or the
  // vertical grid (`LibrarySavedControls`, `LibraryDisplaySettings`), and the Cloud chip.

  let {
    posterStyle,
    topChromePadding = null,
    onOpen,
    onSectionViewAll,
    onOpenSettings,
    onOpenCalendar,
    onOpenDownloads,
    onCloudFilePlay,
    onServerCatalogOpen,
  }: {
    posterStyle: PosterCardStyle | null;
    topChromePadding?: number | null;
    onOpen: (item: MetaPreview) => void;
    /** `onSectionViewAllClick` → the catalog screen with the section's sorted items. */
    onSectionViewAll: (request: { title: string; subtitle: string; items: MetaPreview[]; sectionType?: string }) => void;
    onOpenSettings: () => void;
    onOpenCalendar?: () => void;
    onOpenDownloads?: () => void;
    /** `onCloudFilePlay`: resolve and launch a cloud library file. */
    onCloudFilePlay?: (item: CloudLibraryItem, file: CloudLibraryFile) => void;
    /** `onCatalogClick`: a media-server library shelf opens its paged catalog. */
    onServerCatalogOpen?: (section: ServerLibrarySection) => void;
  } = $props();

  type LayoutMode = "HORIZONTAL" | "VERTICAL";
  type SortOption = LibrarySortOption;
  type WatchedFilter = "ALL" | "WATCHED" | "UNWATCHED";

  interface LibrarySection {
    type: string;
    displayTitle: string;
    items: LibraryItem[];
  }

  interface FilterOption {
    key: string;
    count: number;
  }

  // `LIBRARY_SECTION_PREVIEW_LIMIT`; `LibraryDisplaySettingsStorage` (`layout_mode`, `sort_option`,
  // `selected_section_key`, `selected_type`).
  const PREVIEW_LIMIT = 18;
  const DISPLAY_SETTINGS_KEY = storageKey("nuvio.libraryDisplaySettings");
  /** `librarySortOptionLabel`. */
  function sortLabel(option: SortOption): string {
    return t(LIBRARY_SORT_LABEL_KEYS[option]);
  }
  /** Sorts whose provider order comes from the MDBList list sorter. */
  const PROVIDER_ORDER_SORTS: SortOption[] = ["ADDED_DESC", "ADDED_ASC", "RELEASED_DESC", "RELEASED_ASC"];
  const WATCHED_LABEL_KEYS: Record<WatchedFilter, string> = {
    ALL: "library_watched_filter_all",
    WATCHED: "library_watched_filter_watched",
    UNWATCHED: "library_watched_filter_unwatched",
  };
  function watchedLabel(filter: WatchedFilter): string {
    return t(WATCHED_LABEL_KEYS[filter]);
  }
  const TYPE_ORDER = ["movie", "series", "tv", "show", "anime"];

  let width = $state(0);
  let viewportHeight = $state(window.innerHeight);
  let items = $state<LibraryItem[]>([]);
  // `LibraryUiState.sourceMode` and the provider sections (one per non-empty list).
  let librarySource = $state<LibrarySourceMode>("LOCAL");
  let providerSections = $state<LibrarySection[]>([]);
  let isLoaded = $state(false);
  let isLoading = $state(false);
  let errorMessage = $state<string | null>(null);
  claimSavedLibraryState(`${session.status?.scope ?? ""}:${session.profile}`);
  let sourceMode = $state<"Saved" | "Cloud" | "Servers">(savedLibrarySourceMode);
  let serverShelves = $state<ServerLibraryShelf[] | null>(null);
  const hasServers = $derived(serverUi.connections.some((connection) => connection.enabled));
  // `CloudLibraryRepository.uiState` and the cloud view filters (`LibraryScreen`).
  const CLOUD_TYPE_ORDER: CloudLibraryItemType[] = ["Torrent", "Usenet", "WebDownload", "File"];
  const CLOUD_TYPE_LABEL_KEYS: Record<CloudLibraryItemType, string> = {
    Torrent: "cloud_library_type_torrents",
    Usenet: "cloud_library_type_usenet",
    WebDownload: "cloud_library_type_web",
    File: "cloud_library_type_files",
  };
  let cloudProviderId = $state<string | null>(savedCloudProviderId);
  let cloudType = $state<CloudLibraryItemType | null>(savedCloudType as CloudLibraryItemType | null);
  let selectedCloudItemKey = $state<string | null>(savedSelectedCloudItemKey);
  let cloudSearchQuery = $state(savedCloudSearchQuery);
  $effect(() => {
    savedLibrarySourceMode = sourceMode;
    savedCloudProviderId = cloudProviderId;
    savedCloudType = cloudType;
    savedSelectedCloudItemKey = selectedCloudItemKey;
    savedCloudSearchQuery = cloudSearchQuery;
  });
  $effect(() => {
    if (serverUi.loaded && sourceMode === "Servers" && !hasServers) {
      sourceMode = "Saved";
    }
  });
  const cloudState = $derived(cloudLibraryState());
  const cloudItems = $derived(cloudState.providers.flatMap((provider) => provider.items));
  const cloudProviderItems = $derived(
    cloudItems.filter((item) => cloudProviderId === null || item.providerId === cloudProviderId),
  );
  const cloudAvailableTypes = $derived(
    [...new Set(cloudProviderItems.map((item) => item.type))].sort(
      (left, right) => CLOUD_TYPE_ORDER.indexOf(left) - CLOUD_TYPE_ORDER.indexOf(right),
    ),
  );
  const cloudEffectiveType = $derived(
    cloudType !== null && cloudAvailableTypes.includes(cloudType) ? cloudType : null,
  );
  const cloudFilteredItems = $derived.by(() => {
    let list = cloudProviderItems.filter(
      (item) => cloudEffectiveType === null || item.type === cloudEffectiveType,
    );
    const query = cloudSearchQuery.trim().toLowerCase();
    if (query) {
      list = list.filter(
        (item) =>
          item.name.toLowerCase().includes(query) ||
          item.files.some((file) => file.name.toLowerCase().includes(query)),
      );
    }
    return list;
  });
  const cloudSelectedItem = $derived(
    cloudFilteredItems.find((item) => cloudLibraryStableKey(item) === selectedCloudItemKey) ?? null,
  );
  const cloudHasActiveFilter = $derived(
    cloudProviderId !== null || cloudEffectiveType !== null || cloudSearchQuery.trim().length > 0,
  );
  const cloudFailedProviders = $derived(
    cloudState.providers.filter(
      (provider) =>
        (cloudProviderId === null || provider.providerId === cloudProviderId) &&
        (provider.errorMessage?.trim().length ?? 0) > 0 &&
        provider.items.length === 0,
    ),
  );
  const cloudProviderOptions = $derived<DropdownOption[]>([
    { key: "", label: t("cloud_library_provider_all") },
    ...cloudState.providers.map((provider) => ({
      key: provider.providerId,
      label: provider.providerName,
    })),
  ]);
  const cloudTypeOptions = $derived<DropdownOption[]>([
    { key: "", label: t("cloud_library_type_all") },
    ...cloudAvailableTypes.map((type) => ({ key: type, label: cloudTypeLabel(type) })),
  ]);
  const cloudSelectedProviderName = $derived(
    cloudState.providers.find((provider) => provider.providerId === cloudProviderId)?.providerName ??
      t("cloud_library_provider_all"),
  );
  const cloudSelectedTypeLabel = $derived(
    cloudEffectiveType ? cloudTypeLabel(cloudEffectiveType) : t("cloud_library_type_all"),
  );

  let layoutMode = $state<LayoutMode>("HORIZONTAL");
  let sortOption = $state<SortOption>("DEFAULT");
  /** `LibraryProviderOrders.ranks`: provider rank per list key and card key (`type:id`). */
  let providerOrders = $state<Record<string, Record<string, number>>>({});
  let providerOrdersGeneration = 0;
  let providerOrdersSort: SortOption | null = null;
  /** `LibraryListManagementButton`: the MDBList Manage Lists dialog. */
  let listManagerOpen = $state(false);
  // `reconcileContext`: leaving Saved or losing the MDBList source dismisses the dialog.
  $effect(() => {
    if (sourceMode !== "Saved" || librarySource !== "MDBLIST") listManagerOpen = false;
  });
  let selectedSectionKey = $state<string | null>(null);
  let selectedType = $state<string | null>(null);
  let selectedGenre = $state<string | null>(savedLibraryGenre);
  let selectedYear = $state<string | null>(savedLibraryYear);
  let watchedFilter = $state<WatchedFilter>(savedLibraryWatchedFilter);
  $effect(() => {
    savedLibraryGenre = selectedGenre;
    savedLibraryYear = selectedYear;
    savedLibraryWatchedFilter = watchedFilter;
  });

  const isRemoteSource = $derived(librarySource !== "LOCAL");
  // `availableLibrarySortOptions` and `effectiveLibrarySortOption`: an option the source does not
  // offer falls back to the provider order (remote) or Recently Added (local).
  const SORT_OPTIONS = $derived(availableLibrarySortOptions(librarySource));
  const effectiveSort = $derived(effectiveLibrarySortOption(sortOption, librarySource));
  // `localLibraryStatusSections` (upstream PR #3021): one section per status, newest first.
  const sections = $derived.by<LibrarySection[]>(() => {
    if (isRemoteSource) return providerSections;
    const newest = [...items].sort((left, right) => right.savedAtEpochMs - left.savedAtEpochMs);
    return localLibraryStatusSections(newest).map((section) => ({
      type: section.type,
      displayTitle: t(section.titleKey),
      items: section.items,
    }));
  });
  /** The status section each local title is listed in, for its card's list key. */
  const localSectionOf = $derived(
    new Map(
      sections.flatMap((section) => section.items.map((item) => [`${item.type}:${item.id}`, section.type] as const)),
    ),
  );
  const sortedSections = $derived(
    sections.map((section) => ({
      ...section,
      items: sortItems(section.items, effectiveSort, section.type, providerOrders[section.type] ?? null),
    })),
  );
  const gridColumns = $derived(
    posterGridColumnCountForViewport(width, viewportHeight, posterStyle?.widthDp ?? 126),
  );
  const projection = $derived(buildVerticalProjection());
  let libraryDisintegrationRequest = $state<DisintegrationRequest<string> | null>(null);
  $effect(() =>
    libraryDisintegrationRequests.subscribe((request) => {
      libraryDisintegrationRequest = request;
    }),
  );
  interface TrackedLibraryEntry {
    sectionType: string;
    sectionTitle: string;
    item: LibraryItem;
    index: number;
  }
  interface DisplayLibraryEntry {
    key: string;
    item: LibraryItem;
    exiting: boolean;
  }
  interface DisplayLibrarySection {
    type: string;
    displayTitle: string;
    source: LibrarySection | null;
    entries: DisplayLibraryEntry[];
  }
  const libraryTracker = new ScopedDisintegrationTracker<string, string, TrackedLibraryEntry>(
    (entry) => librarySectionItemKey(entry.sectionType, entry.item),
  );
  let libraryTrackerVersion = $state(0);
  function onLibraryDisintegrated(key: string) {
    libraryTracker.onDisintegrated(key);
    libraryTrackerVersion++;
  }
  const horizontalDisplaySections = $derived.by<DisplayLibrarySection[]>(() => {
    void libraryTrackerVersion;
    const flat: TrackedLibraryEntry[] = [];
    sortedSections.forEach((section) => {
      section.items.slice(0, PREVIEW_LIMIT).forEach((item, index) => {
        flat.push({
          sectionType: section.type,
          sectionTitle: sectionTitle(section),
          item,
          index,
        });
      });
    });
    const tracked = libraryTracker.sync(
      `${librarySource}:${layoutMode}`,
      flat,
      libraryDisintegrationRequest,
    );
    const exitingByType = new Map<string, TrackedLibraryEntry[]>();
    for (const entry of tracked) {
      if (!entry.exiting) continue;
      const list = exitingByType.get(entry.item.sectionType) ?? [];
      list.push(entry.item);
      exitingByType.set(entry.item.sectionType, list);
    }
    const seenTypes = new Set<string>();
    const result: DisplayLibrarySection[] = [];
    for (const section of sortedSections) {
      seenTypes.add(section.type);
      const entries: DisplayLibraryEntry[] = section.items
        .slice(0, PREVIEW_LIMIT)
        .map((item) => ({
          key: librarySectionItemKey(section.type, item),
          item,
          exiting: false,
        }));
      const existing = new Set(entries.map((entry) => entry.key));
      const extras = (exitingByType.get(section.type) ?? []).sort(
        (left, right) => left.index - right.index,
      );
      for (const extra of extras) {
        const key = librarySectionItemKey(section.type, extra.item);
        if (existing.has(key)) continue;
        const insertAt = Math.min(entries.length, Math.max(0, extra.index));
        entries.splice(insertAt, 0, { key, item: extra.item, exiting: true });
        existing.add(key);
      }
      result.push({
        type: section.type,
        displayTitle: sectionTitle(section),
        source: section,
        entries,
      });
    }
    for (const [type, extras] of exitingByType) {
      if (seenTypes.has(type)) continue;
      const sorted = [...extras].sort((left, right) => left.index - right.index);
      result.push({
        type,
        displayTitle: sorted[0]?.sectionTitle ?? type,
        source: null,
        entries: sorted.map((extra) => ({
          key: librarySectionItemKey(type, extra.item),
          item: extra.item,
          exiting: true,
        })),
      });
    }
    return result;
  });
  const verticalDisplayEntries = $derived.by(() => {
    void libraryTrackerVersion;
    const sectionTypeFor = (item: LibraryItem) =>
      isRemoteSource
        ? (projection.selectedSectionKey ?? item.type)
        : (localSectionOf.get(`${item.type}:${item.id}`) ?? item.type);
    const flat: TrackedLibraryEntry[] = projection.entries.map((item, index) => {
      const sectionType = sectionTypeFor(item);
      return {
        sectionType,
        sectionTitle: sectionType,
        item,
        index,
      };
    });
    const tracked = libraryTracker.sync(
      `${librarySource}:${layoutMode}`,
      flat,
      libraryDisintegrationRequest,
    );
    return tracked.map((entry) => ({
      key: entry.key,
      item: entry.item.item,
      exiting: entry.exiting,
    }));
  });

  const typeOptions = $derived<DropdownOption[]>([
    { key: "", label: `${t("library_filter_all_types")} (${projection.allTypesCount})` },
    ...projection.availableTypes.map((type) => ({
      key: type,
      label: `${mediaTypeLabel(type)} (${projection.typeCounts.get(type) ?? 0})`,
    })),
  ]);

  // `retryLibraryLoad`: `NetworkStatusRepository.requestRefresh(force = true)` and
  // `LibraryRepository.pullFromServer(USER_INITIATED)`; the pull's events reload the screen.
  function retryLibraryLoad() {
    requestNetworkRefresh(true);
    void libraryPull(true).catch((failure) => console.warn("library pull failed", failure));
    void load();
  }

  // Back online with a remote source: `pullFromServer` (AUTOMATIC) once the network returns.
  let observedOfflineState = false;
  $effect(() => {
    const condition = networkStatus.condition;
    const remote = isRemoteSource;
    untrack(() => {
      const next = libraryNetworkTransition(observedOfflineState, condition, remote);
      observedOfflineState = next.observedOffline;
      if (next.pull) void libraryPull(false).catch((failure) => console.warn("library pull failed", failure));
    });
  });

  onCloudChange(["library"], () => void load());
  // `ServerRepository.uiState`: a pull that changed the media servers reloads their shelves.
  onCloudChange(["servers"], () => {
    void loadServers().then(() => {
      if (sourceMode === "Servers") void loadServerShelves();
    });
  });
  onCloudChange(["settings"], () => {
    if (sourceMode === "Cloud") {
      selectedCloudItemKey = null;
      void ensureCloudLibraryLoaded();
    }
  });

  function cloudTypeLabel(type: CloudLibraryItemType): string {
    return t(CLOUD_TYPE_LABEL_KEYS[type]);
  }

  function formatCloudBytes(bytes: number): string {
    if (bytes <= 0) return `0 ${t("unit_bytes_b")}`;
    const kib = 1024;
    const mib = kib * 1024;
    const gib = mib * 1024;
    if (bytes >= gib) return `${(Math.trunc((bytes / gib) * 10) / 10).toFixed(1)} ${t("unit_bytes_gb")}`;
    if (bytes >= mib) return `${(Math.trunc((bytes / mib) * 10) / 10).toFixed(1)} ${t("unit_bytes_mb")}`;
    if (bytes >= kib) return `${(Math.trunc((bytes / kib) * 10) / 10).toFixed(1)} ${t("unit_bytes_kb")}`;
    return `${bytes} ${t("unit_bytes_b")}`;
  }

  function displayCloudStatus(status: string): string {
    const normalized = status.replaceAll("_", " ").toLowerCase();
    return normalized.charAt(0).toUpperCase() + normalized.slice(1);
  }

  function cloudSubtitle(item: CloudLibraryItem): string {
    const playable = cloudLibraryPlayableFiles(item);
    const fileLine =
      playable.length === 0
        ? t("cloud_library_no_playable_files")
        : playable.length === 1
          ? playable[0].name
          : t("cloud_library_playable_file_count", playable.length);
    return [item.providerName, cloudTypeLabel(item.type), fileLine].join(" • ");
  }

  function cloudStatusLine(item: CloudLibraryItem): string {
    const playable = cloudLibraryPlayableFiles(item);
    const fallback = playable.length === 0 ? t("cloud_library_no_playable_files") : t("cloud_library_status_ready");
    const parts: string[] = [];
    if (item.status?.trim()) parts.push(displayCloudStatus(item.status));
    if (item.sizeBytes !== null) parts.push(formatCloudBytes(item.sizeBytes));
    if (item.progressFraction !== null) parts.push(`${Math.trunc(item.progressFraction * 100)}%`);
    return parts.length > 0 ? parts.join(" • ") : fallback;
  }

  function selectCloudItem(item: CloudLibraryItem) {
    const playable = cloudLibraryPlayableFiles(item);
    if (playable.length === 1) onCloudFilePlay?.(item, playable[0]);
    else if (playable.length > 1) selectedCloudItemKey = cloudLibraryStableKey(item);
  }

  function selectCloudProvider(key: string) {
    cloudProviderId = key.trim() ? key : null;
    cloudType = null;
    selectedCloudItemKey = null;
  }

  function selectCloudType(key: string) {
    cloudType = key.trim() ? (key as CloudLibraryItemType) : null;
    selectedCloudItemKey = null;
  }

  function changeCloudSearch(value: string) {
    cloudSearchQuery = value;
    selectedCloudItemKey = null;
  }

  onMount(() => {
    loadDisplaySettings();
    void ensureCustomPosterLoaded();
    void load();
    void loadServers().then(() => {
      if (sourceMode === "Servers") void loadServerShelves();
    });
    if (sourceMode === "Cloud") {
      selectedCloudItemKey = null;
      void ensureCloudLibraryLoaded();
    }
    const onResize = () => (viewportHeight = window.innerHeight);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  });

  async function load() {
    try {
      const state = await libraryState();
      librarySource = state.sourceMode;
      items = state.items;
      providerSections = state.sections;
      errorMessage = state.errorMessage;
      // A provider source shows the skeleton until its first snapshot (`hasLoaded`).
      isLoaded = state.isLoaded;
      isLoading = state.isLoading;
    } catch (failure) {
      errorMessage = String(failure);
      isLoaded = true;
      isLoading = false;
    }
    void refreshProviderOrders();
  }

  /** `observeLibraryProviderOrders`: MDBList's added/released order for the observed lists. */
  async function refreshProviderOrders() {
    const generation = ++providerOrdersGeneration;
    const sort = effectiveSort;
    // `orderListKeys`: every shelf in horizontal, only the selected list in vertical.
    const listKeys = libraryProviderOrderListKeys(
      sourceMode,
      layoutMode,
      providerSections.map((section) => section.type),
      selectedSectionKey,
    );
    const observesOrders = librarySource === "MDBLIST" && PROVIDER_ORDER_SORTS.includes(sort) && listKeys.length > 0;
    if (!observesOrders) {
      providerOrders = {};
      providerOrdersSort = null;
      return;
    }
    // `remember(..., sortOption)`: a new sort starts from no ranks until its order arrives.
    if (providerOrdersSort !== sort) {
      providerOrders = {};
      providerOrdersSort = sort;
    }
    try {
      const orders = await Promise.all(listKeys.map((listKey) => libraryProviderOrder(listKey, sort)));
      if (generation !== providerOrdersGeneration) return;
      const ranks: Record<string, Record<string, number>> = {};
      orders.forEach((keys, index) => {
        if (!keys) return;
        const listRanks: Record<string, number> = {};
        keys.forEach((key, rank) => {
          listRanks[key] = rank;
        });
        ranks[listKeys[index]] = listRanks;
      });
      providerOrders = ranks;
    } catch (failure) {
      if (generation !== providerOrdersGeneration) return;
      console.warn("library provider order failed", failure);
      providerOrders = {};
      providerOrdersSort = null;
      // `LibrarySortEffect`: a failed provider order shows the provider order again.
      showToast(t("library_error_sort_failed"));
      sortOption = "DEFAULT";
      persistDisplaySettings();
    }
  }

  function loadDisplaySettings() {
    try {
      const stored = JSON.parse(localStorage.getItem(DISPLAY_SETTINGS_KEY) ?? "{}");
      if (stored.layout_mode === "VERTICAL" || stored.layout_mode === "HORIZONTAL") {
        layoutMode = stored.layout_mode;
      }
      if (isLibrarySortOption(stored.sort_option)) {
        sortOption = stored.sort_option;
      }
      if (typeof stored.selected_section_key === "string") selectedSectionKey = stored.selected_section_key;
      if (typeof stored.selected_type === "string") selectedType = stored.selected_type;
    } catch {
      // A damaged payload keeps the defaults, as `decodeLibraryDisplaySettings` does.
    }
  }

  function persistDisplaySettings() {
    localStorage.setItem(
      DISPLAY_SETTINGS_KEY,
      JSON.stringify({
        layout_mode: layoutMode,
        sort_option: sortOption,
        selected_section_key: selectedSectionKey,
        selected_type: selectedType,
      }),
    );
  }

  /** `localizedLibrarySectionTitle` (Simkl status lists included). */
  function sectionTitle(section: LibrarySection): string {
    const key = librarySectionTitleKey(section.type);
    return key ? t(key) : section.displayTitle;
  }

  function titleTieBreakKey(item: LibraryItem): string {
    return (item.name.trim() === "" ? item.id : item.name).toLowerCase();
  }

  function titleSortKey(item: LibraryItem): string {
    return titleTieBreakKey(item).trim().replace(/^(the|an|a)\s+/i, "");
  }

  function compare(left: string | number, right: string | number): number {
    return left < right ? -1 : left > right ? 1 : 0;
  }

  /** `libraryDisplayItemKey`: `type:id` used by the provider order ranks. */
  function libraryDisplayItemKey(item: LibraryItem): string {
    return `${item.type.trim().toLowerCase()}:${item.id.trim()}`;
  }

  /** `libraryProviderOrderComparator`: provider rank, unknown ranks last, then id. */
  function providerOrderComparator(ranks: Record<string, number>) {
    return (left: LibraryItem, right: LibraryItem) =>
      compare(
        ranks[libraryDisplayItemKey(left)] ?? Number.MAX_SAFE_INTEGER,
        ranks[libraryDisplayItemKey(right)] ?? Number.MAX_SAFE_INTEGER,
      ) || compare(left.id, right.id);
  }

  /** `sortLibraryItems` (`LibraryDisplaySettings.kt`). */
  function sortItems(
    list: LibraryItem[],
    option: SortOption,
    listKey: string | null = null,
    providerOrder: Record<string, number> | null = null,
  ): LibraryItem[] {
    const byTitleThenId = (left: LibraryItem, right: LibraryItem) =>
      compare(titleTieBreakKey(left), titleTieBreakKey(right)) || compare(left.id, right.id);
    const rank = (item: LibraryItem) =>
      (listKey !== null ? item.listRanks?.[listKey] : undefined) ?? item.traktRank ?? Number.MAX_SAFE_INTEGER;
    const yearOf = (item: LibraryItem) => {
      const year = releaseYear(item);
      return year === null ? null : Number(year);
    };
    const byReleaseYear = (descending: boolean) => (left: LibraryItem, right: LibraryItem) => {
      const leftYear = yearOf(left);
      const rightYear = yearOf(right);
      if (leftYear === null || rightYear === null) {
        // `compareByDescending` puts nulls last; `RELEASED_ASC` uses `nullsLast()` explicitly.
        if (leftYear === null && rightYear === null) return byTitleThenId(left, right);
        return leftYear === null ? 1 : -1;
      }
      return (descending ? rightYear - leftYear : leftYear - rightYear) || byTitleThenId(left, right);
    };
    return [...list].sort((left, right) => {
      switch (option) {
        case "DEFAULT":
          return (
            compare(rank(left), rank(right)) ||
            compare(right.savedAtEpochMs, left.savedAtEpochMs) ||
            byTitleThenId(left, right)
          );
        case "ADDED_ASC":
          return providerOrder
            ? providerOrderComparator(providerOrder)(left, right)
            : compare(left.savedAtEpochMs, right.savedAtEpochMs) || byTitleThenId(left, right);
        case "RELEASED_DESC":
          return providerOrder
            ? providerOrderComparator(providerOrder)(left, right)
            : byReleaseYear(true)(left, right);
        case "RELEASED_ASC":
          return providerOrder
            ? providerOrderComparator(providerOrder)(left, right)
            : byReleaseYear(false)(left, right);
        case "TITLE_ASC":
          return compare(titleSortKey(left), titleSortKey(right)) || compare(left.id, right.id);
        case "TITLE_DESC":
          return compare(titleSortKey(right), titleSortKey(left)) || compare(left.id, right.id);
        default:
          return providerOrder
            ? providerOrderComparator(providerOrder)(left, right)
            : compare(right.savedAtEpochMs, left.savedAtEpochMs) || byTitleThenId(left, right);
      }
    });
  }

  function releaseYear(item: LibraryItem): string | null {
    return /\d{4}/.exec(item.releaseInfo ?? "")?.[0] ?? null;
  }

  function hasGenre(item: LibraryItem, genre: string): boolean {
    return item.genres.some((value) => value.trim().toLowerCase() === genre.toLowerCase());
  }

  function countBy(values: string[]): Map<string, number> {
    const counts = new Map<string, number>();
    for (const value of values) counts.set(value, (counts.get(value) ?? 0) + 1);
    return counts;
  }

  /** `buildLibraryVerticalProjection`: one list in vertical layout; the Nuvio library also "All". */
  function buildVerticalProjection() {
    const remote = isRemoteSource;
    const availableSections: LibrarySection[] = remote
      ? sections
      : [
          {
            type: LOCAL_LIBRARY_ALL_KEY,
            displayTitle: t("library_type_all"),
            items: sections.flatMap((section) => section.items),
          },
          ...sections,
        ];
    const selectedSection = remote
      ? (sections.find((section) => section.type === selectedSectionKey) ?? sections[0] ?? null)
      : (sections.find((section) => section.type === selectedSectionKey) ?? null);
    const baseItems = selectedSection
      ? selectedSection.items
      : sections.flatMap((section) => section.items);
    const unique = new Map<string, LibraryItem>();
    for (const item of baseItems) {
      const key = `${item.type.trim().toLowerCase()}:${item.id.trim()}`;
      if (!unique.has(key)) unique.set(key, item);
    }
    const entries = [...unique.values()];
    const typeOf = libraryItemCategory;
    const availableTypes = [...new Set(entries.map(typeOf).filter((type) => type !== ""))].sort(
      (left, right) => {
        const rank = (type: string) => (TYPE_ORDER.includes(type) ? TYPE_ORDER.indexOf(type) : TYPE_ORDER.length);
        return rank(left) - rank(right) || compare(left, right);
      },
    );
    const normalizedType = selectedType?.trim().toLowerCase() ?? null;
    const effectiveType = normalizedType && availableTypes.includes(normalizedType) ? normalizedType : null;
    const typeFiltered = entries.filter((item) => effectiveType === null || typeOf(item) === effectiveType);
    const effectiveGenre =
      selectedGenre && typeFiltered.some((item) => hasGenre(item, selectedGenre!)) ? selectedGenre : null;
    const effectiveYear =
      selectedYear && typeFiltered.some((item) => releaseYear(item) === selectedYear) ? selectedYear : null;
    const genreOptions: FilterOption[] = [
      ...countBy(
        typeFiltered
          .filter((item) => effectiveYear === null || releaseYear(item) === effectiveYear)
          .flatMap((item) => item.genres.map((genre) => genre.trim()).filter((genre) => genre !== "")),
      ).entries(),
    ]
      .sort(([left], [right]) => compare(left.toLowerCase(), right.toLowerCase()))
      .map(([key, count]) => ({ key, count }));
    const yearOptions: FilterOption[] = [
      ...countBy(
        typeFiltered
          .filter((item) => effectiveGenre === null || hasGenre(item, effectiveGenre))
          .flatMap((item) => releaseYear(item) ?? []),
      ).entries(),
    ]
      .sort(([left], [right]) => compare(right, left))
      .map(([key, count]) => ({ key, count }));
    const forTypeCounts = entries.filter(
      (item) =>
        (effectiveGenre === null || hasGenre(item, effectiveGenre)) &&
        (effectiveYear === null || releaseYear(item) === effectiveYear),
    );
    const filtered = typeFiltered.filter(
      (item) =>
        (effectiveGenre === null || hasGenre(item, effectiveGenre)) &&
        (effectiveYear === null || releaseYear(item) === effectiveYear) &&
        (watchedFilter === "ALL" || (watchedFilter === "WATCHED") === isPosterWatched(item)),
    );
    const selectedListKey = selectedSection?.type ?? null;
    return {
      availableSections,
      selectedSectionKey: selectedListKey ?? (remote ? null : LOCAL_LIBRARY_ALL_KEY),
      availableTypes,
      selectedType: effectiveType,
      entries: sortItems(
        filtered,
        effectiveSort,
        selectedListKey,
        selectedListKey ? (providerOrders[selectedListKey] ?? null) : null,
      ),
      typeCounts: countBy(forTypeCounts.map(typeOf)),
      allTypesCount: forTypeCounts.length,
      availableGenres: genreOptions,
      selectedGenre: effectiveGenre,
      availableYears: yearOptions,
      selectedYear: effectiveYear,
    };
  }

  function toggleLayout() {
    layoutMode = layoutMode === "HORIZONTAL" ? "VERTICAL" : "HORIZONTAL";
    persistDisplaySettings();
    void refreshProviderOrders();
  }

  function selectSource(next: "Saved" | "Cloud" | "Servers") {
    sourceMode = next;
    if (next === "Cloud") {
      selectedCloudItemKey = null;
      void ensureCloudLibraryLoaded();
    } else if (next === "Servers") {
      void loadServerShelves();
    }
    void refreshProviderOrders();
  }

  async function loadServerShelves() {
    serverShelves = null;
    try {
      serverShelves = await serversLibraryShelves(18);
    } catch (failure) {
      // A cancelled load (profile/list change) leaves the skeleton for the next load.
      if (isCancelledFailure(failure)) return;
      console.warn("server shelves failed", failure);
      serverShelves = [];
    }
  }

  function selectSort(option: DropdownOption) {
    if (!isLibrarySortOption(option.key)) return;
    sortOption = option.key;
    persistDisplaySettings();
    void refreshProviderOrders();
  }

  /** `LibraryDisplaySettingsRepository.selectSection`: clears the type filter and persists. */
  function selectSection(option: DropdownOption) {
    const key = option.key || null;
    if (selectedSectionKey === key && selectedType === null) return;
    selectedSectionKey = key;
    selectedType = null;
    persistDisplaySettings();
    void refreshProviderOrders();
  }

  function selectType(option: DropdownOption) {
    selectedType = option.key || null;
    persistDisplaySettings();
  }

  function facetOptions(options: FilterOption[]): DropdownOption[] {
    return [
      { key: "", label: t("library_type_all") },
      ...options.map((option) => ({ key: option.key, label: `${option.key} (${option.count})` })),
    ];
  }

  /** `onLibraryPosterLongClick`: the poster's library entry and its list key are the action target. */
  function openLibraryActionsForItem(listKey: string | null): PosterLongPressHandler {
    return (preview, anchor) => {
      const libraryItem =
        sections.flatMap((section) => section.items).find((item) => item.type === preview.type && item.id === preview.id) ??
        null;
      openPosterActions({
        preview,
        libraryItem,
        // `section.type`: the list the card sits in.
        libraryListKey:
          listKey ?? (libraryItem ? (localSectionOf.get(`${libraryItem.type}:${libraryItem.id}`) ?? libraryItem.type) : null),
        anchor,
      });
    };
  }

  function openLibraryActionsFor(listKey: string | null): PosterLongPressHandler {
    return openLibraryActionsForItem(listKey);
  }

  function libraryPreview(item: LibraryItem): MetaPreview {
    return libraryToPreview(customPosterLibraryItem(item, "library"));
  }

  function openSection(section: LibrarySection) {
    onSectionViewAll({
      title: sectionTitle(section),
      subtitle: t(librarySectionSubtitleKey(librarySource)),
      items: section.items.map(libraryPreview),
      sectionType: section.type,
    });
  }
</script>

<div
  class="library"
  use:desktopVerticalDragScroll={{ scroller: "window" }}
  bind:clientWidth={width}
  style:padding-top="{topChromePadding === null ? 10 : 0}px"
>
  <div class="sticky">
    <!-- `NuvioScreenHeader` with the fullscreen button and the layout toggle. -->
    <div class="header" style:padding-top="{topChromePadding ?? 0}px">
      <h1 class="title">{t(libraryHeaderTitleKey(sourceMode, librarySource))}</h1>
      <!-- `NuvioScreenHeader` puts `FullscreenActionButton` before the screen actions
           (`Components.kt:247-254`); the Library actions follow in `LibraryScreen.kt:368-414`
           order: Create List, layout toggle (Saved only), Calendar, Downloads. -->
      <div class="actions">
        <FullscreenActionButton size={48} iconSize={24} />
        {#if sourceMode === "Saved"}
          {#if librarySource === "MDBLIST"}
            <!-- `LibraryListManagementButton`: `Icons.Rounded.Add`, the MDBList list manager. -->
            <button
              type="button"
              class="icon-button"
              aria-label={t("library_create_list")}
              title={t("library_create_list")}
              onclick={() => (listManagerOpen = true)}
            >
              <Icon name="roundedAdd" size={24} />
            </button>
          {/if}
          <button
            type="button"
            class="icon-button"
            aria-label={layoutMode === "HORIZONTAL" ? t("library_layout_show_vertical") : t("library_layout_show_horizontal")}
            title={layoutMode === "HORIZONTAL" ? t("library_layout_show_vertical") : t("library_layout_show_horizontal")}
            onclick={toggleLayout}
          >
            {#key layoutMode}
              <svg viewBox="0 0 24 24" aria-hidden="true">
                {#if layoutMode === "HORIZONTAL"}
                  <!-- Rounded.GridView -->
                  <path
                    d="M5 11h4c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2v4c0 1.1.9 2 2 2zm0 10h4c1.1 0 2-.9 2-2v-4c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2v4c0 1.1.9 2 2 2zm8-16v4c0 1.1.9 2 2 2h4c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2h-4c-1.1 0-2 .9-2 2zm2 16h4c1.1 0 2-.9 2-2v-4c0-1.1-.9-2-2-2h-4c-1.1 0-2 .9-2 2v4c0 1.1.9 2 2 2z"
                  />
                {:else}
                  <!-- Rounded.ViewAgenda -->
                  <path
                    d="M19 13H5c-1.1 0-2 .9-2 2v4c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2v-4c0-1.1-.9-2-2-2zm0-10H5c-1.1 0-2 .9-2 2v4c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2z"
                  />
                {/if}
              </svg>
            {/key}
          </button>
        {/if}
        {#if onOpenCalendar}
          <button
            type="button"
            class="icon-button"
            aria-label={t("calendar_title")}
            title={t("calendar_title")}
            onclick={onOpenCalendar}
          >
            <Icon name="calendarMonth" size={24} />
          </button>
        {/if}
        {#if onOpenDownloads && APP_FEATURE_POLICY.downloadsEnabled}
          <LibraryDownloadsButton onclick={onOpenDownloads} />
        {/if}
      </div>
    </div>
    <!-- `LibrarySourceSwitch` -->
    <div class="source-switch">
      <button
        type="button"
        class="library-chip"
        class:selected={sourceMode === "Saved"}
        onclick={() => selectSource("Saved")}
      >
        {t("library_source_saved")}
      </button>
      <button
        type="button"
        class="library-chip"
        class:selected={sourceMode === "Cloud"}
        onclick={() => selectSource("Cloud")}
      >
        {t("library_source_cloud")}
      </button>
      {#if hasServers}
        <button
          type="button"
          class="library-chip"
          class:selected={sourceMode === "Servers"}
          onclick={() => selectSource("Servers")}
        >
          {t("library_source_servers")}
        </button>
      {/if}
    </div>
  </div>

  <div class="items">
    <!-- `cloudLibrarySkeletonItems`: the chip-bar item (112 and 92 dp blocks, radius 12) and three
         `CloudLibrarySkeletonRow` items (`LibraryScreen.kt:768-777, 1202-1267`). -->
    {#snippet cloudLibrarySkeleton()}
      <div class="cloud-skeleton-toolbar">
        <span class="skeleton cloud-skeleton-chip" style="width:112px"></span>
        <span class="skeleton cloud-skeleton-chip" style="width:92px"></span>
      </div>
      {#each Array(3) as _, index (index)}
        <div class="cloud-skeleton-row">
          <div class="cloud-skeleton-copy">
            <span class="skeleton" style="width:74%;height:18px;border-radius:6px"></span>
            <span class="skeleton" style="width:90%;height:14px;border-radius:6px"></span>
            <span class="skeleton" style="width:52%;height:12px;border-radius:6px"></span>
          </div>
          <span class="skeleton cloud-skeleton-play"></span>
        </div>
      {/each}
    {/snippet}
    {#if sourceMode === "Cloud"}
      {#if !cloudState.isLoaded}
        {@render cloudLibrarySkeleton()}
      {:else if !cloudState.isEnabled}
        <div class="pad">
          <HomeEmptyStateCard
            title={t("cloud_library_disabled_title")}
            message={t("cloud_library_disabled_message")}
            actionLabel={t("cloud_library_disabled_action")}
            onAction={onOpenSettings}
          />
        </div>
      {:else if cloudState.providers.length === 0}
        <div class="pad">
          <HomeEmptyStateCard
            title={t("cloud_library_connect_title")}
            message={t("cloud_library_connect_message")}
            actionLabel={t("cloud_library_connect_action")}
            onAction={onOpenSettings}
          />
        </div>
      {:else if cloudSelectedItem}
        {@const item = cloudSelectedItem}
        <div class="cloud-picker">
          <div class="cloud-picker-head">
            <!-- No tint: `LocalContentColor` of the surfaceContainerLow card, i.e. onSurface. -->
            <button
              type="button"
              class="icon-button on-surface"
              aria-label={t("action_back")}
              title={t("action_back")}
              onclick={() => (selectedCloudItemKey = null)}
            >
              <Icon name="arrowBack" size={24} />
            </button>
            <div class="cloud-picker-title">
              <strong>{item.name}</strong>
              <span>{t("cloud_library_file_picker_title")}</span>
            </div>
          </div>
          {#if cloudLibraryPlayableFiles(item).length === 0}
            <div class="cloud-no-files">
              <strong>{t("cloud_library_no_files_title")}</strong>
              <span>{t("cloud_library_no_files_message")}</span>
            </div>
          {:else}
            {#each cloudLibraryPlayableFiles(item) as file (file.id ?? file.name)}
              <button
                type="button"
                class="cloud-file-row"
                onclick={() => onCloudFilePlay?.(item, file)}
              >
                <span class="cloud-file-name">
                  <!-- `Icons.AutoMirrored.Filled.InsertDriveFile`, 18 dp, primary. -->
                  <svg class="cloud-file-icon" viewBox="0 0 24 24" aria-hidden="true">
                    <path d="M6 2c-1.1 0-1.99.9-1.99 2L4 20c0 1.1.89 2 2 2h12c1.1 0 2-.9 2-2V8l-6-6H6zm7 7V3.5L18.5 9H13z" />
                  </svg>
                  <span>{file.name}</span>
                </span>
                <span class="cloud-file-meta">
                  <span>{file.sizeBytes !== null ? formatCloudBytes(file.sizeBytes) : ""}</span>
                  <span class="cloud-play-icon" aria-label={t("cloud_library_play_file")}>
                    <Icon name="play" size={24} />
                  </span>
                </span>
              </button>
            {/each}
          {/if}
        </div>
      {:else}
        <div class="cloud-toolbar">
          <div class="cloud-filter-row" use:desktopDragScroll>
            <NuvioDropdownChip
              title={t("cloud_library_select_provider")}
              label={cloudSelectedProviderName}
              selectedKey={cloudProviderId ?? ""}
              options={cloudProviderOptions}
              enabled={cloudProviderOptions.length > 1}
              onSelected={(option) => selectCloudProvider(option.key)}
            />
            <NuvioDropdownChip
              title={t("cloud_library_select_type")}
              label={cloudSelectedTypeLabel}
              selectedKey={cloudEffectiveType ?? ""}
              options={cloudTypeOptions}
              enabled={cloudTypeOptions.length > 1}
              onSelected={(option) => selectCloudType(option.key)}
            />
          </div>
          <button
            type="button"
            class="icon-button"
            aria-label={t("cloud_library_refresh")}
            title={t("cloud_library_refresh")}
            onclick={() => void refreshCloudLibrary()}
          >
            <Icon name="refresh" size={24} />
          </button>
        </div>
        <div class="cloud-search">
          <span class="cloud-search-icon"><Icon name="search" size={24} /></span>
          <input
            type="text"
            placeholder={t("cloud_library_search_label")}
            aria-label={t("cloud_library_search_label")}
            value={cloudSearchQuery}
            oninput={(event) => changeCloudSearch(event.currentTarget.value)}
          />
          {#if cloudSearchQuery.length > 0}
            <button
              type="button"
              class="cloud-search-clear"
              aria-label={t("compose_search_clear")}
              onclick={() => changeCloudSearch("")}
            >
              <Icon name="roundedClose" size={24} />
            </button>
          {/if}
        </div>
        {#each cloudFailedProviders as provider (provider.providerId)}
          <div class="pad">
            <HomeEmptyStateCard
              title={t("cloud_library_load_failed", provider.providerName)}
              message={localizeMessage(provider.errorMessage ?? "")}
              actionLabel={t("action_retry")}
              onAction={() => void refreshCloudLibrary()}
            />
          </div>
        {/each}
        {#if cloudState.isRefreshing && cloudFilteredItems.length === 0}
          {@render cloudLibrarySkeleton()}
        {:else if cloudFilteredItems.length === 0 && cloudFailedProviders.length === 0}
          <div class="pad">
            <HomeEmptyStateCard
              title={cloudHasActiveFilter ? t("cloud_library_no_matches_title") : t("cloud_library_empty_title")}
              message={cloudHasActiveFilter
                ? t("cloud_library_no_matches_message")
                : t("cloud_library_empty_message")}
              actionLabel={cloudHasActiveFilter ? null : t("action_retry")}
              onAction={cloudHasActiveFilter ? null : () => void refreshCloudLibrary()}
            />
          </div>
        {:else}
          {#each cloudFilteredItems as item (cloudLibraryStableKey(item))}
            {@const playableCount = cloudLibraryPlayableFiles(item).length}
            <div class="cloud-row-wrap">
              <button
                type="button"
                class="cloud-row"
                disabled={playableCount === 0}
                onclick={() => selectCloudItem(item)}
              >
                <div class="cloud-row-head">
                  <div class="cloud-row-text">
                    <strong>{item.name}</strong>
                    <span>{cloudSubtitle(item)}</span>
                    <small>{cloudStatusLine(item)}</small>
                  </div>
                  {#if playableCount > 0}
                    <span class="cloud-row-play"><Icon name="play" size={24} /></span>
                  {/if}
                </div>
                {#if item.progressFraction !== null && item.progressFraction >= 0 && item.progressFraction <= 0.999}
                  <!-- Material 3 `LinearProgressIndicator`: 4 dp, round caps, 4 dp gap before the
                       surfaceVariant track and a 4 dp stop indicator at its end. -->
                  <div class="cloud-progress" style:--progress="{item.progressFraction * 100}%">
                    <span class="cloud-progress-indicator"></span>
                    <span class="cloud-progress-track"></span>
                    <span class="cloud-progress-stop"></span>
                  </div>
                {/if}
              </button>
            </div>
          {/each}
        {/if}
      {/if}
    {:else if sourceMode === "Servers"}
      {#if serverShelves === null}
        {#each Array(3) as _, index (index)}
          <HomeSkeletonRow {posterStyle} padX={16} />
        {/each}
      {:else if serverShelves.length === 0}
        <div class="pad">
          <HomeEmptyStateCard
            title={t("library_servers_empty_title")}
            message={t("library_servers_empty_message")}
          />
        </div>
      {:else}
        {#each serverShelves as shelf (`${shelf.ref.connectionId}:${shelf.ref.library.id}`)}
          {#if shelf.section && shelf.section.items.length > 0}
            <HomeCatalogRowSection
              title={shelf.section.title}
              items={shelf.section.items}
              {posterStyle}
              padX={homeSectionHorizontalPadding(width)}
              scrollKey={`library-server:${shelf.ref.connectionId}:${shelf.ref.library.id}`}
              bottomPadding={0}
              {onOpen}
              onViewAll={shelf.section.hasMore && onServerCatalogOpen
                ? () => onServerCatalogOpen(shelf.section!)
                : null}
            />
          {:else if shelf.failure}
            <div class="pad">
              <HomeEmptyStateCard
                title={t("library_server_load_failed", shelf.ref.title)}
                message={serverFailureText(shelf.failure) ?? t("servers_error_failed")}
                actionLabel={t("action_retry")}
                onAction={() => void loadServerShelves()}
              />
            </div>
          {/if}
        {/each}
      {/if}
    {:else if showLibrarySkeleton({ isLoaded, isLoading, sectionCount: sections.length })}
      {#if layoutMode === "VERTICAL"}
        <div class="pad"><PosterGrid columns={gridColumns} {posterStyle} skeletonRows={2} inLibraryView /></div>
      {:else}
        {#each Array(3) as _, index (index)}
          <HomeSkeletonRow {posterStyle} padX={16} />
        {/each}
      {/if}
    {:else if errorMessage && sections.length === 0}
      <div class="pad">
        {#if networkStatus.isOfflineLike}
          <NuvioNetworkOfflineCard condition={networkStatus.condition} onRetry={retryLibraryLoad} />
        {:else}
          <HomeEmptyStateCard
            title={t(libraryLoadFailedKey(librarySource))}
            message={localizeMessage(errorMessage)}
            actionLabel={t("action_retry")}
            onAction={retryLibraryLoad}
          />
        {/if}
      </div>
    {:else if sections.length === 0}
      <div class="pad">
        <HomeEmptyStateCard
          title={t(libraryEmptyKeys(librarySource).title)}
          message={t(libraryEmptyKeys(librarySource).message)}
        />
      </div>
    {:else}
      <!-- `LibrarySavedControls` -->
      <div class="controls">
        <div class="chip-row" use:desktopDragScroll>
          {#if layoutMode === "VERTICAL"}
            {@const selectedSection =
              projection.availableSections.find((section) => section.type === projection.selectedSectionKey) ?? null}
            <NuvioDropdownChip
              title={t("library_filter_list")}
              label={selectedSection ? sectionTitle(selectedSection) : ""}
              selectedKey={projection.selectedSectionKey ?? ""}
              options={projection.availableSections.map((section) => ({
                key: section.type,
                label: sectionTitle(section),
              }))}
              enabled={projection.availableSections.length > 1}
              onSelected={selectSection}
            />
            <NuvioDropdownChip
              title={t("library_filter_type")}
              label={projection.selectedType ? mediaTypeLabel(projection.selectedType) : t("library_filter_all_types")}
              selectedKey={projection.selectedType ?? ""}
              options={typeOptions}
              enabled={typeOptions.length > 1}
              onSelected={selectType}
            />
          {/if}
          <NuvioDropdownChip
            title={t("library_filter_sort")}
            label={sortLabel(effectiveSort)}
            selectedKey={effectiveSort}
            options={SORT_OPTIONS.map((option) => ({ key: option, label: sortLabel(option) }))}
            enabled={SORT_OPTIONS.length > 1}
            onSelected={selectSort}
          />
        </div>
        {#if layoutMode === "VERTICAL"}
          <div class="filter-row" use:desktopDragScroll>
            {#if projection.availableGenres.length > 0}
              <div class="filter-slot">
                <NuvioDropdownChip
                  title={t("library_filter_genre")}
                  label={`${t("library_filter_genre")}: ${projection.selectedGenre ?? t("library_type_all")}`}
                  selectedKey={projection.selectedGenre ?? ""}
                  options={facetOptions(projection.availableGenres)}
                  fillWidth
                  onSelected={(option) => (selectedGenre = option.key || null)}
                />
              </div>
            {/if}
            {#if projection.availableYears.length > 0}
              <div class="filter-slot">
                <NuvioDropdownChip
                  title={t("library_filter_year")}
                  label={`${t("library_filter_year")}: ${projection.selectedYear ?? t("library_type_all")}`}
                  selectedKey={projection.selectedYear ?? ""}
                  options={facetOptions(projection.availableYears)}
                  fillWidth
                  onSelected={(option) => (selectedYear = option.key || null)}
                />
              </div>
            {/if}
            <div class="filter-slot">
              <NuvioDropdownChip
                title={t("library_filter_watched")}
                label={`${t("library_filter_watched")}: ${watchedLabel(watchedFilter)}`}
                selectedKey={watchedFilter}
                options={(["ALL", "WATCHED", "UNWATCHED"] as WatchedFilter[]).map((filter) => ({
                  key: filter,
                  label: watchedLabel(filter),
                }))}
                fillWidth
                onSelected={(option) => (watchedFilter = option.key as WatchedFilter)}
              />
            </div>
          </div>
        {/if}
      </div>

      {#if layoutMode === "HORIZONTAL"}
        {#each horizontalDisplaySections as display (display.type)}
          <HomeCatalogRowSection
            title={display.displayTitle}
            items={display.entries.map((entry) => libraryPreview(entry.item))}
            itemState={(preview) => {
              const entry = display.entries.find(
                (entry) => entry.item.type === preview.type && entry.item.id === preview.id,
              );
              return entry ? { exiting: entry.exiting, key: entry.key } : null;
            }}
            onDisintegrated={onLibraryDisintegrated}
            isInLibrary={false}
            titleClickable={false}
            scrollKey={`library:${librarySource}:${display.type}`}
            {posterStyle}
            padX={16}
            bottomPadding={0}
            {onOpen}
            onLongPress={display.source ? openLibraryActionsFor(display.source.type) : null}
            onViewAll={display.source && display.source.items.length > PREVIEW_LIMIT
              ? () => openSection(display.source!)
              : null}
          />
        {/each}
      {:else}
        <div class="pad">
          <PosterGrid
            items={verticalDisplayEntries.map((entry) => libraryPreview(entry.item))}
            itemState={(preview) => {
              const entry = verticalDisplayEntries.find(
                (entry) => entry.item.type === preview.type && entry.item.id === preview.id,
              );
              return entry ? { exiting: entry.exiting, key: entry.key } : null;
            }}
            onDisintegrated={onLibraryDisintegrated}
            columns={gridColumns}
            inLibraryView
            {posterStyle}
            {onOpen}
            onLongPress={openLibraryActionsForItem(isRemoteSource ? (projection.selectedSectionKey ?? null) : null)}
          />
        </div>
      {/if}
    {/if}
  </div>
  {#if listManagerOpen && librarySource === "MDBLIST"}
    <LibraryListManagementDialog onClose={() => (listManagerOpen = false)} />
  {/if}
</div>

<style>
  /* `NuvioScreen(horizontalPadding = 0)`: 10 dp top with the sidebar, 18 dp bottom. */
  .library {
    min-height: 100vh;
    padding-bottom: 18px;
    background: var(--nuvio-bg);
  }

  .sticky {
    position: sticky;
    top: 0;
    z-index: 5;
    padding-bottom: 6px;
    background: var(--nuvio-bg);
  }

  .header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    padding: 0 16px 4px;
  }

  /* displayLarge: JetBrains Sans 38 / 42, Bold, -1.2 sp. */
  .title {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  /* `IconButton` with a 24 dp onSurfaceVariant icon (`Icon` paints with `currentColor`). */
  .icon-button {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text-muted);
    cursor: pointer;
  }

  .icon-button.on-surface {
    color: var(--nuvio-text);
  }

  :root:not([data-nav-active="true"]) .icon-button:hover {
    background: rgb(245 247 248 / 8%);
  }

  .icon-button svg {
    width: 24px;
    height: 24px;
    fill: var(--nuvio-text-muted);
  }

  .source-switch {
    display: flex;
    gap: 8px;
    padding: 0 16px;
  }

  /* `LibraryChip`: radius 18, 14 × 8 dp, labelMedium; selected on primaryContainer with a 45 %
     primary border, otherwise surfaceContainerLow and onSurfaceVariant. The `Surface` border is
     drawn inside the 30 dp chip and only when selected, hence the inset shadow. */
  .library-chip {
    padding: 8px 14px;
    border: 0;
    border-radius: 18px;
    background: #1d1b20;
    color: var(--nuvio-text-muted);
    font: inherit;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 400;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
    cursor: pointer;
  }

  .library-chip.selected {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--nuvio-accent) 45%, transparent);
    background: var(--nuvio-focus-bg);
    color: var(--nuvio-text);
    font-weight: 600;
  }

  .items {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 12px;
  }

  .pad {
    padding: 0 16px;
  }

  .controls {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 16px;
  }

  .chip-row {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  /* `LibraryFilterRow`: equal shares when every chip fits, otherwise natural widths that scroll. */
  .filter-row {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .filter-slot {
    display: flex;
    flex: 1 1 0;
    min-width: max-content;
  }

  .cloud-toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px;
  }

  .cloud-filter-row {
    display: flex;
    flex: 1 1 auto;
    gap: 8px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  /* `CloudLibrarySearchField`: `OutlinedTextField` 56 dp, radius 12, transparent container, 1 dp
     `outline` border (2 dp primary when focused, drawn inside), a 48 dp leading icon area, the
     text 4 dp after it (52 dp) in bodyLarge, and a 48 dp clear `IconButton` 4 dp after the text. */
  .cloud-search {
    display: flex;
    align-items: center;
    height: 56px;
    margin: 8px 16px;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px var(--nuvio-border);
    background: transparent;
  }

  .cloud-search:focus-within {
    box-shadow: inset 0 0 0 2px var(--nuvio-accent);
  }

  .cloud-search-icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 48px;
    height: 48px;
    color: var(--nuvio-text-muted);
  }

  /* bodyLarge: JetBrains Sans 15 / 22, onSurface; placeholder onSurfaceVariant. */
  .cloud-search input {
    flex: 1 1 auto;
    min-width: 0;
    margin: 0 16px 0 4px;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--nuvio-text);
    caret-color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .cloud-search input:has(+ .cloud-search-clear) {
    margin-right: 4px;
  }

  .cloud-search input::placeholder {
    color: var(--nuvio-text-muted);
  }

  .cloud-search-clear {
    display: grid;
    flex: none;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text-muted);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .cloud-search-clear:hover,
  .cloud-search-clear:focus-visible {
    background: rgb(245 247 248 / 8%);
  }

  /* `CloudLibraryRow`: `Surface(shapes.medium = 12 dp, surfaceContainerLow)` padded 12 × 6 dp,
     content 14 × 12 dp in a column 8 dp apart; clickable only with playable files, with no
     other disabled styling. */
  .cloud-row-wrap {
    padding: 6px 12px;
  }

  .cloud-row {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    padding: 12px 14px;
    border: 0;
    border-radius: 12px;
    background: #1d1b20;
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .cloud-row:disabled {
    cursor: default;
  }

  :root:not([data-nav-active="true"]) .cloud-row:not(:disabled):hover {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  .cloud-row-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
  }

  .cloud-row-text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  /* Material default type (no Nuvio override): titleSmall 14 / 20 (0.1 sp) SemiBold onSurface,
     bodySmall 12 / 16 (0.4 sp) and labelSmall 11 / 16 Medium (0.5 sp) onSurfaceVariant. */
  .cloud-row-text strong,
  .cloud-picker-title strong,
  .cloud-no-files strong {
    overflow: hidden;
    color: var(--nuvio-text);
    font-family: system-ui, sans-serif;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.1px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cloud-row-text span,
  .cloud-row-text small {
    overflow: hidden;
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cloud-row-text span,
  .cloud-picker-title span,
  .cloud-file-meta > span:first-child {
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .cloud-row-text small {
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
  }

  /* The trailing Play `IconButton` (48 dp) inherits the card's onSurface. */
  .cloud-row-play {
    display: grid;
    flex: none;
    place-items: center;
    width: 48px;
    height: 48px;
    color: var(--nuvio-text);
  }

  .cloud-progress {
    position: relative;
    height: 4px;
  }

  .cloud-progress-indicator,
  .cloud-progress-track,
  .cloud-progress-stop {
    position: absolute;
    top: 0;
    height: 4px;
    border-radius: 2px;
  }

  .cloud-progress-indicator {
    left: 0;
    width: var(--progress);
    background: var(--nuvio-accent);
  }

  .cloud-progress-track {
    left: calc(var(--progress) + 4px);
    right: 0;
    background: var(--nuvio-surface-card);
  }

  .cloud-progress-stop {
    right: 0;
    width: 4px;
    background: var(--nuvio-accent);
  }

  /* `CloudLibraryFilePicker`: the same card, its header and file rows 12 dp apart. */
  .cloud-picker {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 6px 12px;
    padding: 12px 14px;
    border-radius: 12px;
    background: #1d1b20;
  }

  .cloud-picker-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .cloud-picker-title {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-width: 0;
  }

  .cloud-picker-title span {
    color: var(--nuvio-text-muted);
  }

  /* titleSmall (Medium) onSurface and bodyMedium onSurfaceVariant, 6 dp apart. */
  .cloud-no-files {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .cloud-no-files strong {
    font-weight: 500;
    white-space: normal;
  }

  .cloud-no-files span {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `CloudLibraryFileRow`: radius 8, surfaceContainerHigh at 58 %, 14 × 12 dp, rows 10 dp apart. */
  .cloud-file-row {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;
    padding: 12px 14px;
    border: 0;
    border-radius: 8px;
    background: rgb(43 41 48 / 58%);
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .cloud-file-row:hover {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  /* The 18 dp primary file icon (2 dp down) and the name in bodyMedium SemiBold, 10 dp apart. */
  .cloud-file-name {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .cloud-file-icon {
    flex: none;
    width: 18px;
    height: 18px;
    margin-top: 2px;
    fill: var(--nuvio-accent);
  }

  .cloud-file-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--nuvio-text-muted);
  }

  .cloud-play-icon {
    display: flex;
    flex: none;
    color: var(--nuvio-accent);
  }

  .cloud-skeleton-toolbar {
    display: flex;
    gap: 8px;
    padding: 0 16px;
  }

  .cloud-skeleton-chip {
    height: 36px;
    border-radius: 12px;
  }

  /* `CloudLibrarySkeletonRow`: the row card with a weighted column of 18 / 14 / 12 dp blocks
     4 dp apart (74 %, 90 %, 52 % wide) and a 48 dp circle. */
  .cloud-skeleton-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    margin: 6px 12px;
    padding: 12px 14px;
    border-radius: 12px;
    background: #1d1b20;
  }

  .cloud-skeleton-copy {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 4px;
  }

  .cloud-skeleton-copy .skeleton {
    display: block;
  }

  .cloud-skeleton-play {
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: 50%;
  }
</style>
