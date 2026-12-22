<script module lang="ts">
  import type { MetaPreview } from "../lib/api";

  /** `searchFocusRequestCount` (`MainAppContent.kt`): bumped by Ctrl+K / Y and re-selecting the tab. */
  let focusRequestCount = $state(0);
  /** `rememberSaveable { handledFocusRequests }` (`SearchScreen.kt:120`): kept across tab switches. */
  let handledFocusRequests = 0;

  /** `searchFocusRequestCount++` (`MainAppContent.kt:452-456,1460-1467`). */
  export function requestSearchFocus(): void {
    focusRequestCount += 1;
  }

  // State that outlives the component, as upstream: `query`/`lastRequestedQuery` are
  // `rememberSaveable` (`SearchScreen.kt:138-139`) and `SearchRepository` is a singleton whose
  // `uiState`/`discoverUiState` survive Details and tab switches (`AppShellComponents.kt:243-245`).
  // Search and Discover requests keep running while the screen is hidden. A profile or account
  // change starts over (`SearchRepository.reset()`, `ProfileRepository.kt:222-223`).
  interface CatalogSection {
    key: string;
    title: string;
    items: MetaPreview[];
  }

  type SearchEmptyReason = "NoActiveAddons" | "NoSearchCatalogs" | "NoResults" | "RequestFailed";
  type DiscoverEmptyReason = "NoActiveAddons" | "NoDiscoverCatalogs" | "NoResults" | "RequestFailed";

  interface DiscoverCatalogOption {
    key: string;
    addonName: string;
    manifestUrl: string;
    type: string;
    catalogId: string;
    catalogName: string;
    genreOptions: string[];
    genreRequired: boolean;
    supportsPagination: boolean;
  }

  let stateOwner: string | null = null;
  let query = $state("");
  let lastRequestedQuery = $state<string | null>(null);

  // `SearchUiState` and `lastRequestKey`.
  let searchLoading = $state(false);
  let sections = $state<CatalogSection[]>([]);
  let searchEmptyReason = $state<SearchEmptyReason | null>(null);
  let searchError = $state<string | null>(null);
  let searchGeneration = 0;
  let searchRequestIds: string[] = [];
  let lastSearchKey: string | null = null;

  // `DiscoverUiState`, `discoverSources` and `lastDiscoverRequestKey`.
  let discoverSources = $state<DiscoverCatalogOption[]>([]);
  let typeOptions = $state<string[]>([]);
  let selectedType = $state<string | null>(null);
  let catalogOptions = $state<DiscoverCatalogOption[]>([]);
  let selectedCatalogKey = $state<string | null>(null);
  let selectedGenre = $state<string | null>(null);
  let discoverItems = $state<MetaPreview[]>([]);
  let discoverLoading = $state(false);
  let nextSkip = $state<number | null>(null);
  let duplicatePages = 0;
  let discoverEmptyReason = $state<DiscoverEmptyReason | null>(null);
  let discoverError = $state<string | null>(null);
  let discoverGeneration = 0;
  let lastDiscoverKey: string | null = null;
  let discoverRefreshGeneration = 0;

  /** `SearchRepository.reset()` plus fresh `rememberSaveable` values. */
  function resetSearchState(owner: string) {
    stateOwner = owner;
    searchGeneration += 1;
    discoverGeneration += 1;
    query = "";
    lastRequestedQuery = null;
    searchLoading = false;
    sections = [];
    searchEmptyReason = null;
    searchError = null;
    searchRequestIds = [];
    lastSearchKey = null;
    discoverSources = [];
    typeOptions = [];
    selectedType = null;
    catalogOptions = [];
    selectedCatalogKey = null;
    selectedGenre = null;
    discoverItems = [];
    discoverLoading = false;
    nextSkip = null;
    duplicatePages = 0;
    discoverEmptyReason = null;
    discoverError = null;
    lastDiscoverKey = null;
  }
</script>

<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { catalogSupportsPagination } from "../lib/home/homeCatalogLoad";

  import { desktopDragScroll, desktopVerticalDragScroll } from "../lib/desktopDragScroll";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { session } from "../lib/session.svelte";
  import { onCloudChange } from "../lib/cloud.svelte";
  import { controllerState } from "../lib/controller.svelte";
  import { fade } from "svelte/transition";
  import {
    addonList,
    addonRefresh,
    cancelRequest,
    catalogFetch,
    discoverCatalogKey,
    homeCatalogSettings,
    searchHistory,
    searchHistoryAdd,
    searchHistoryEnabled,
    searchHistoryRemove,
    setDiscoverCatalogKey,
    serversSearch,
    serversTitleLibraries,
    type AddonCatalog,
    type ManagedAddon,
    type ServerSearchSection,
  } from "../lib/api";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import HomeCatalogRowSection from "../lib/home/HomeCatalogRowSection.svelte";
  import { customPosterMetas, ensureCustomPosterLoaded } from "../lib/customPosterSettings.svelte";
  import { openPreviewActions } from "../lib/posterActions.svelte";
  import HomeEmptyStateCard from "../lib/home/HomeEmptyStateCard.svelte";
  import NuvioNetworkOfflineCard from "../lib/NuvioNetworkOfflineCard.svelte";
  import { networkStatus, requestNetworkRefresh } from "../lib/networkStatus.svelte";
  import HomeSkeletonRow from "../lib/home/HomeSkeletonRow.svelte";
  import PosterGrid from "../lib/home/PosterGrid.svelte";
  import NuvioDropdownChip, { type DropdownOption } from "../lib/NuvioDropdownChip.svelte";
  import NuvioLoadingIndicator from "../lib/NuvioLoadingIndicator.svelte";
  import {
    CATALOG_PAGE_SIZE,
    mergeCatalogItems,
    nextCatalogPaginationState,
    pageNextSkip,
  } from "../lib/catalogPaging";
  import { posterGridColumnCountForCatalogWidth } from "../lib/posterGridSizing";
  import { filterReleasedItems, mediaTypeLabel } from "../lib/release";
  import { withDuplicateSafeKeys } from "../lib/search/duplicateSafeKeys";
  import { isCancelledFailure, serverFailureText } from "../lib/servers/serverUi.svelte";
  import { canReuseRequestState, shouldLoadMoreDiscover } from "../lib/search/searchState";
  import type { PosterCardStyle } from "../lib/theme";

  // Port of `SearchScreen`, `SearchRepository` and `SearchDiscoverContent`.

  let {
    posterStyle,
    topChromePadding = null,
    onOpen,
  }: {
    posterStyle: PosterCardStyle | null;
    /** `MainTabsDestination.topChromePadding`: null with the sidebar, 112 dp under the top bar. */
    topChromePadding?: number | null;
    onOpen: (item: MetaPreview) => void;
  } = $props();

  let width = $state(0);
  let scrollY = $state(0);
  let headerHeight = $state(0);
  let inputElement = $state<HTMLInputElement | null>(null);
  let gridHost = $state<HTMLDivElement | null>(null);
  let destroyed = false;

  let addons = $state<ManagedAddon[]>([]);
  let hideUnreleased = $state(false);
  let recentSearches = $state<string[]>([]);
  let recentSearchesEnabled = $state(true);
  let discoverCatalogKeyValue = $state<string | null>(null);
  let isSearchFocused = $state(false);
  let debounce: ReturnType<typeof setTimeout> | undefined;

  // A profile or account change drops the previous profile's search state.
  {
    const owner = `${session.status?.scope ?? ""}:${session.profile}`;
    if (stateOwner !== owner) resetSearchState(owner);
  }

  const pagePadding = $derived(width >= 1440 ? 32 : width >= 1024 ? 28 : width >= 768 ? 24 : 16);
  const selectedCatalog = $derived(
    catalogOptions.find((option) => option.key === selectedCatalogKey) ?? null,
  );
  const displayDiscoverItems = $derived(customPosterMetas(discoverItems, "search"));
  const displaySections = $derived(
    sections.map((section) => ({
      ...section,
      items: customPosterMetas(section.items, "search"),
    })),
  );
  const discoverColumns = $derived(
    posterGridColumnCountForCatalogWidth(width, posterStyle?.widthDp ?? 126),
  );
  const normalizedQuery = $derived(query.trim());
  const discoverInFocus = $derived(normalizedQuery === "" && scrollY > headerHeight);
  const headerTitle = $derived(discoverInFocus ? t("compose_search_discover_title") : t("compose_nav_search"));
  const isWaitingForSearch = $derived(normalizedQuery !== "" && lastRequestedQuery !== normalizedQuery);
  const genreOptions = $derived<DropdownOption[]>([
    ...(selectedCatalog?.genreRequired ? [] : [{ key: "", label: t("discover_all_genres") }]),
    ...(selectedCatalog?.genreOptions ?? []).map((genre) => ({ key: genre, label: genre })),
  ]);
  const searchEmptyText = $derived.by(() => {
    switch (searchEmptyReason) {
      case "NoActiveAddons":
        return {
          title: t("home_empty_no_sources_title"),
          message: t("search_empty_no_sources_message"),
        };
      case "NoSearchCatalogs":
        return {
          title: t("compose_search_empty_no_search_catalogs_title"),
          message: t("compose_search_empty_no_search_catalogs_message"),
        };
      case "RequestFailed":
        return {
          title: t("compose_search_empty_failed_title"),
          message: searchError ?? t("compose_search_empty_failed_message"),
        };
      default:
        return {
          title: t("compose_search_empty_no_results_title"),
          message: t("compose_search_empty_no_results_message"),
        };
    }
  });
  const discoverEmptyText = $derived.by(() => {
    switch (discoverEmptyReason) {
      case "NoActiveAddons":
        return {
          title: t("home_empty_no_sources_title"),
          message: t("search_empty_no_sources_message"),
        };
      case "NoDiscoverCatalogs":
        return {
          title: t("discover_empty_no_catalogs_title"),
          message: t("discover_empty_no_catalogs_message"),
        };
      case "RequestFailed":
        return {
          title: t("discover_empty_load_failed_title"),
          message: discoverError ?? t("discover_empty_load_failed_message"),
        };
      default:
        return {
          title: t("discover_empty_no_results_title"),
          message: t("discover_empty_no_results_message"),
        };
    }
  });

  onMount(() => {
    void initialize();
    const onScroll = () => {
      scrollY = window.scrollY;
      maybeLoadMoreDiscover();
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  });

  // `ScreenActivityEffect(addonRefreshKey, hideUnreleasedContent)` (`SearchScreen.kt:154-178`):
  // addons or the Home settings changed by a cloud pull while the screen is shown refresh Discover
  // and re-run the query (the same request key keeps the results).
  onCloudChange(["addons", "home"], () => void reloadSources());

  async function reloadSources() {
    try {
      const [list, settings] = await Promise.all([addonList(), homeCatalogSettings()]);
      if (destroyed) return;
      addons = list;
      hideUnreleased = settings.hideUnreleasedContent;
    } catch (failure) {
      console.warn("search sources reload failed", failure);
      return;
    }
    void refreshDiscover();
    if (normalizedQuery) scheduleSearch(normalizedQuery);
  }

  // `SearchScreen.kt:204-236`: back Online after NoInternet/ServersUnreachable, Discover or the
  // query is loaded again with `forceRefresh`.
  let observedOfflineState = false;
  $effect(() => {
    const condition = networkStatus.condition;
    untrack(() => {
      if (condition === "NoInternet" || condition === "ServersUnreachable") {
        observedOfflineState = true;
        return;
      }
      if (condition !== "Online" || !observedOfflineState) return;
      observedOfflineState = false;
      if (normalizedQuery) void search(normalizedQuery, true);
      else void refreshDiscover(true);
    });
  });

  // `SearchScreen.kt:285-292`: when the screen is shown, focus the field for a fresh request
  // (Ctrl+K, re-selecting the tab) or when not navigating with the keyboard/controller.
  $effect(() => {
    const count = focusRequestCount;
    untrack(() => {
      const fresh = count > handledFocusRequests;
      handledFocusRequests = count;
      if (fresh || !controllerState.isNavigationActive) void focusSearchInput();
    });
  });

  async function focusSearchInput() {
    await tick();
    // The input sits inside `.sticky`; `preventScroll` keeps a tab-reselect smooth scroll-to-top
    // from being interrupted by the browser's instant scroll-into-view.
    inputElement?.focus({ preventScroll: true });
  }

  // Only the debounce stops with the screen (`ScreenActivityEffect`); running requests finish into
  // the kept state, as `SearchRepository`'s jobs outlive the screen.
  onDestroy(() => {
    destroyed = true;
    if (debounce) clearTimeout(debounce);
  });

  async function initialize() {
    try {
      const [list, settings, history, enabled, catalogKey] = await Promise.all([
        addonList(),
        homeCatalogSettings(),
        searchHistory(),
        searchHistoryEnabled(),
        discoverCatalogKey(),
        ensureCustomPosterLoaded(),
      ]);
      addons = list;
      hideUnreleased = settings.hideUnreleasedContent;
      recentSearches = history;
      recentSearchesEnabled = enabled;
      discoverCatalogKeyValue = catalogKey;
    } catch (failure) {
      console.warn("search setup failed", failure);
    }
    if (destroyed) return;
    void refreshDiscover();
    // Coming back to the screen re-runs the query effect: after the debounce the same request key
    // reuses the kept results (`canReuseRequestState`).
    if (normalizedQuery) scheduleSearch(normalizedQuery);
  }

  function displayTitle(addon: ManagedAddon): string {
    return addon.userSetName?.trim() || addon.manifest?.name || "";
  }

  function enabledAddons(): ManagedAddon[] {
    return addons.filter((addon) => addon.enabled);
  }

  function hasPendingManifests(list: ManagedAddon[]): boolean {
    return list.some((addon) => !addon.manifest && addon.isRefreshing);
  }

  function firstManifestError(list: ManagedAddon[]): string | null {
    return list.find((addon) => !addon.manifest && addon.errorMessage)?.errorMessage ?? null;
  }

  // `AddonCatalog.supportsSearch` / `supportsDiscover` / `supportsPagination`.
  function supportsSearch(catalog: AddonCatalog): boolean {
    return (
      catalog.extra.some((extra) => extra.name === "search") &&
      !catalog.extra.some((extra) => extra.isRequired && extra.name !== "search")
    );
  }

  function supportsDiscover(catalog: AddonCatalog): boolean {
    if (catalog.extra.some((extra) => extra.name === "search" && extra.isRequired)) return false;
    return !catalog.extra.some((extra) => {
      if (extra.name === "genre") return extra.isRequired && extra.options.length === 0;
      if (extra.name === "skip" || extra.name === "search") return false;
      return extra.isRequired;
    });
  }

  function supportsPagination(catalog: AddonCatalog): boolean {
    return catalogSupportsPagination(catalog);
  }

  function releasedOnly(items: MetaPreview[]): MetaPreview[] {
    return hideUnreleased ? filterReleasedItems(items) : items;
  }

  // ---- search ----

  function onQueryInput() {
    if (debounce) clearTimeout(debounce);
    const value = query.trim();
    if (!value) {
      lastRequestedQuery = null;
      clearSearch();
      return;
    }
    scheduleSearch(value);
  }

  /** `delay(350)`, then `lastRequestedQuery = query` and `SearchRepository.search`. */
  function scheduleSearch(value: string) {
    if (debounce) clearTimeout(debounce);
    debounce = setTimeout(() => {
      lastRequestedQuery = value;
      void search(value);
    }, 350);
  }

  function clearQuery() {
    query = "";
    onQueryInput();
    inputElement?.focus();
  }

  /** `onSecondaryAction` of the search node (`SearchScreen.kt:305-314`): controller X clears. */
  function secondaryAction(node: HTMLInputElement) {
    const handler = (event: Event) => {
      event.preventDefault();
      if (query !== "") clearQuery();
    };
    node.addEventListener("nuvio-secondary-action", handler);
    return {
      destroy() {
        node.removeEventListener("nuvio-secondary-action", handler);
      },
    };
  }

  function cancelSearchRequests() {
    for (const id of searchRequestIds) void cancelRequest(id);
    searchRequestIds = [];
  }

  function clearSearch() {
    searchGeneration += 1;
    lastSearchKey = null;
    cancelSearchRequests();
    searchLoading = false;
    sections = [];
    searchEmptyReason = null;
    searchError = null;
  }

  type SearchResult = { section: CatalogSection } | { error: string };

  /**
   * `ServerCatalog.searchSection` as a loader result: a failure carries `serverMessage()`, an
   * empty section fails with `search_error_no_results_for_catalog` (`SearchRepository.kt:144-147`).
   */
  function serverResult(section: ServerSearchSection): SearchResult {
    if (section.error) return { error: serverFailureText(section.error) ?? section.error };
    const label = section.kind === "series" ? t("media_series") : t("media_movies");
    const title = `${section.connectionName} \u00b7 ${label}`;
    if (section.items.length === 0) return { error: t("search_error_no_results_for_catalog", title) };
    // Server sections are not filtered for unreleased titles (only `toSection` is, `:485`).
    return { section: { key: section.key, title, items: section.items } };
  }

  /** `SearchRepository.search`: one section per searchable catalog, in addon order. */
  async function search(value: string, forceRefresh = false) {
    const enabled = enabledAddons();
    const pending = hasPendingManifests(enabled);
    const manifestError = firstManifestError(enabled);
    const active = enabled.filter((addon) => addon.manifest);
    // `requestKey` (`SearchRepository.kt:123-139`): the same query against the same catalogs and
    // server libraries keeps the current results (`canReuseRequestState`).
    let serverLibraries: Awaited<ReturnType<typeof serversTitleLibraries>> = [];
    try {
      serverLibraries = await serversTitleLibraries();
    } catch (failure) {
      console.warn("server search targets failed", failure);
    }
    const requestKey = [
      value.toLowerCase(),
      String(hideUnreleased),
      String(pending),
      ...active.flatMap((addon) =>
        addon.manifest!.catalogs
          .filter(supportsSearch)
          .map((catalog) => `${addon.manifest!.transportUrl}:${catalog.type}:${catalog.id}`),
      ),
      ...serverLibraries.map(
        (reference) => `server:${reference.connectionId}:${reference.library.kind}:${reference.library.id}`,
      ),
    ].join("|");
    if (canReuseRequestState(forceRefresh, requestKey, lastSearchKey)) return;
    const generation = ++searchGeneration;
    cancelSearchRequests();
    const requests = active.flatMap((addon) =>
      addon.manifest!.catalogs.filter(supportsSearch).map((catalog) => ({ addon, catalog })),
    );
    // Each server target (connection × movie/series) is one more loader after the addon catalogs
    // (`SearchRepository.kt:140-150`).
    let serverResults: SearchResult[] | null = null;
    const serverDone = serversSearch(value).then(
      (list) => list.map(serverResult),
      (failure) => {
        if (!isCancelledFailure(failure)) console.warn("server search failed", failure);
        return [] as SearchResult[];
      },
    );
    searchLoading = true;
    sections = [];
    searchEmptyReason = null;
    searchError = null;
    if (requests.length === 0) {
      // `activeAddons.isEmpty() && serverSearches.isEmpty()` and `requests.isEmpty() &&
      // serverSearches.isEmpty()` (`SearchRepository.kt:94,113`): the server targets are known
      // once the server search answers.
      const list = await serverDone;
      if (generation !== searchGeneration) return;
      if (list.length === 0) {
        lastSearchKey = null;
        searchLoading = pending;
        if (active.length === 0) {
          searchEmptyReason = pending ? null : manifestError ? "RequestFailed" : "NoActiveAddons";
          searchError = manifestError;
        } else {
          searchEmptyReason = pending ? null : "NoSearchCatalogs";
          searchError = null;
        }
        return;
      }
      serverResults = list;
    }
    lastSearchKey = requestKey;

    const results: (SearchResult | null)[] = requests.map(() => null);
    // `orderedSections`: index order, the server targets after the addon catalogs.
    const ordered = () =>
      [...results, ...(serverResults ?? [])].flatMap((result) =>
        result && "section" in result ? [result.section] : [],
      );
    const publish = () => {
      if (generation !== searchGeneration) return;
      const current = ordered();
      if (current.length > 0) sections = current;
    };
    publish();
    const serverTask = serverResults
      ? Promise.resolve()
      : serverDone.then((list) => {
          serverResults = list;
          publish();
        });

    await Promise.all([
      ...requests.map(async ({ addon, catalog }, index) => {
        const manifest = addon.manifest!;
        const requestId = `search:${generation}:${index}`;
        searchRequestIds.push(requestId);
        try {
          const page = await catalogFetch({
            manifestUrl: manifest.transportUrl,
            kind: catalog.type,
            catalogId: catalog.id,
            search: value,
            requestId,
          });
          const items = releasedOnly(page.items);
          if (items.length === 0) {
            throw new Error(t("search_error_no_results_for_catalog", catalog.name));
          }
          results[index] = {
            section: {
              key: `${manifest.id}:search:${catalog.type}:${catalog.id}:${value.toLowerCase()}`,
              title: `${catalog.name} • ${mediaTypeLabel(catalog.type)}`,
              items,
            },
          };
        } catch (failure) {
          results[index] = { error: failure instanceof Error ? failure.message : String(failure) };
        }
        publish();
      }),
      serverTask,
    ]);
    if (generation !== searchGeneration) return;
    const finalSections = ordered();
    const completed = [...results, ...(serverResults ?? [])].filter((result) => result !== null);
    const allFailed = completed.length > 0 && completed.every((result) => "error" in result);
    const firstFailure =
      completed.find((result): result is { error: string } => "error" in result)?.error ?? null;
    searchLoading = finalSections.length === 0 && pending;
    sections = finalSections;
    searchEmptyReason =
      finalSections.length > 0 ? null : pending ? null : allFailed ? "RequestFailed" : "NoResults";
    searchError = allFailed ? firstFailure : null;
    // `SearchHistoryRepository.recordSearch`: only queries that returned results.
    if (finalSections.length > 0 && value.length >= 2 && lastRequestedQuery === value) {
      try {
        await searchHistoryAdd(value);
        recentSearches = await searchHistory();
      } catch (failure) {
        console.warn("search history failed", failure);
      }
    }
  }

  // `onRetry`: `NetworkStatusRepository.requestRefresh(force = true)`, then
  // `AddonRepository.refreshAll()` while an enabled manifest failed, else the search again.
  async function refreshFailedManifests(): Promise<boolean> {
    const failed = enabledAddons().filter((addon) => !addon.manifest && addon.errorMessage);
    if (failed.length === 0) return false;
    await Promise.allSettled(failed.map((addon) => addonRefresh(addon.manifestUrl)));
    try {
      addons = await addonList();
    } catch (failure) {
      console.warn("addons failed", failure);
    }
    return true;
  }

  async function retrySearch() {
    if (!normalizedQuery) return;
    requestNetworkRefresh(true);
    await refreshFailedManifests();
    void search(normalizedQuery, true);
  }

  async function retryDiscover() {
    requestNetworkRefresh(true);
    await refreshFailedManifests();
    void refreshDiscover(true);
  }

  async function removeRecentSearch(value: string) {
    try {
      await searchHistoryRemove(value);
      recentSearches = recentSearches.filter((entry) => entry !== value);
    } catch (failure) {
      console.warn("search history failed", failure);
    }
  }

  function useRecentSearch(value: string) {
    query = value;
    onQueryInput();
  }

  // ---- discover ----

  /** `SearchRepository.refreshDiscover`. */
  async function refreshDiscover(forceRefresh = false) {
    const enabled = enabledAddons();
    const pending = hasPendingManifests(enabled);
    const manifestError = firstManifestError(enabled);
    const active = enabled.filter((addon) => addon.manifest);
    const generation = ++discoverRefreshGeneration;
    let serverLibraries: Awaited<ReturnType<typeof serversTitleLibraries>> = [];
    try {
      serverLibraries = await serversTitleLibraries();
    } catch (failure) {
      console.warn("server discover sources failed", failure);
    }
    if (generation !== discoverRefreshGeneration) return;
    const serverSources = serverLibraries
      .filter(
        (reference) =>
          reference.library.kind !== "collection" && reference.library.kind !== "mixed",
      )
      .map(
        (reference) =>
          ({
            key: `server:${reference.connectionId}:${reference.library.id}`,
            addonName: reference.addonName,
            manifestUrl: `server:${reference.connectionId}`,
            type: reference.library.kind,
            catalogId: reference.library.id,
            catalogName: reference.title,
            genreOptions: [],
            genreRequired: false,
            supportsPagination: true,
          }) satisfies DiscoverCatalogOption,
      );
    if (active.length === 0 && serverLibraries.length === 0) {
      discoverGeneration += 1;
      discoverSources = [];
      lastDiscoverKey = null;
      resetDiscoverState();
      discoverLoading = pending;
      discoverEmptyReason = pending ? null : manifestError ? "RequestFailed" : "NoActiveAddons";
      discoverError = manifestError;
      return;
    }
    const addonSources = active.flatMap((addon) => {
      const manifest = addon.manifest!;
      return manifest.catalogs.filter(supportsDiscover).map((catalog) => {
        const genre = catalog.extra.find((extra) => extra.name === "genre");
        return {
          key: `${manifest.id}:${catalog.type}:${catalog.id}`,
          addonName: displayTitle(addon),
          manifestUrl: addon.manifestUrl,
          type: catalog.type,
          catalogId: catalog.id,
          catalogName: catalog.name,
          genreOptions: genre?.options ?? [],
          genreRequired: genre?.isRequired === true,
          supportsPagination: supportsPagination(catalog),
        } satisfies DiscoverCatalogOption;
      });
    });
    const sources = [...addonSources, ...serverSources];
    // `DiscoverRequestKey` (`SearchRepository.kt:278-291`): unchanged sources keep the current
    // selection, items, pages and loading state.
    const requestKey = JSON.stringify({ sources, hideUnreleased, pending });
    if (canReuseRequestState(forceRefresh, requestKey, lastDiscoverKey)) return;
    lastDiscoverKey = requestKey;
    discoverSources = sources;
    if (sources.length === 0) {
      discoverGeneration += 1;
      resetDiscoverState();
      discoverLoading = pending;
      discoverEmptyReason = pending ? null : "NoDiscoverCatalogs";
      return;
    }
    // `resolveDiscoverCatalog`: the stored choice, then the current one, then the first.
    const preferred = discoverCatalogKeyValue?.trim() || null;
    const catalog =
      sources.find((source) => source.key === preferred) ??
      sources.find((source) => source.key === selectedCatalogKey) ??
      sources[0];
    typeOptions = [...new Set(sources.map((source) => source.type))];
    selectedType = catalog.type;
    catalogOptions = sources.filter((source) => source.type === catalog.type);
    selectedCatalogKey = catalog.key;
    selectedGenre = resolveGenre(catalog, selectedGenre);
    discoverItems = [];
    nextSkip = null;
    discoverEmptyReason = null;
    discoverError = null;
    loadDiscoverFeed(true);
  }

  function resetDiscoverState() {
    typeOptions = [];
    selectedType = null;
    catalogOptions = [];
    selectedCatalogKey = null;
    selectedGenre = null;
    discoverItems = [];
    nextSkip = null;
    discoverError = null;
  }

  /** `DiscoverCatalogOption.resolveGenreSelection`. */
  function resolveGenre(catalog: DiscoverCatalogOption, requested: string | null): string | null {
    if (catalog.genreOptions.length === 0) return null;
    if (requested !== null && catalog.genreOptions.includes(requested)) return requested;
    return catalog.genreRequired ? (catalog.genreOptions[0] ?? null) : null;
  }

  function selectDiscoverType(type: string) {
    if (selectedType === type) return;
    const options = discoverSources.filter((source) => source.type === type);
    const catalog = options[0];
    discoverGeneration += 1;
    selectedType = type;
    catalogOptions = options;
    discoverItems = [];
    discoverLoading = false;
    nextSkip = null;
    discoverError = null;
    if (!catalog) {
      selectedCatalogKey = null;
      selectedGenre = null;
      discoverEmptyReason = "NoDiscoverCatalogs";
      return;
    }
    selectedCatalogKey = catalog.key;
    selectedGenre = resolveGenre(catalog, null);
    discoverEmptyReason = null;
    discoverCatalogKeyValue = catalog.key;
    void setDiscoverCatalogKey(catalog.key).catch(() => undefined);
    loadDiscoverFeed(true);
  }

  function selectDiscoverCatalog(key: string) {
    if (selectedCatalogKey === key) return;
    const catalog = catalogOptions.find((option) => option.key === key);
    if (!catalog) return;
    discoverGeneration += 1;
    selectedCatalogKey = catalog.key;
    selectedGenre = resolveGenre(catalog, null);
    discoverItems = [];
    nextSkip = null;
    discoverEmptyReason = null;
    discoverError = null;
    discoverCatalogKeyValue = catalog.key;
    void setDiscoverCatalogKey(catalog.key).catch(() => undefined);
    loadDiscoverFeed(true);
  }

  function selectDiscoverGenre(genre: string | null) {
    const catalog = selectedCatalog;
    if (!catalog) return;
    const normalized = resolveGenre(catalog, genre);
    if (selectedGenre === normalized) return;
    discoverGeneration += 1;
    selectedGenre = normalized;
    discoverItems = [];
    nextSkip = null;
    discoverEmptyReason = null;
    discoverError = null;
    loadDiscoverFeed(true);
  }

  function maybeLoadMoreDiscover() {
    if (destroyed || normalizedQuery || !gridHost) return;
    const rows = gridHost.querySelectorAll<HTMLElement>(".grid > .row");
    const rowTops = Array.from(rows, (row) => row.getBoundingClientRect().top);
    if (
      shouldLoadMoreDiscover({
        rowTops,
        viewportBottom: window.innerHeight,
        canLoadMore: nextSkip !== null,
        isLoading: discoverLoading,
      })
    ) {
      loadDiscoverFeed(false);
    }
  }

  // `ScreenActivityEffect(listState, query, canLoadMore, isLoading)`: re-checked after every page,
  // resize and query change, not only on scroll.
  $effect(() => {
    void [width, discoverItems.length, nextSkip, discoverLoading, normalizedQuery, discoverColumns];
    void tick().then(() => untrack(maybeLoadMoreDiscover));
  });

  /** `SearchRepository.loadDiscoverFeed` with `nextCatalogPaginationState` and `mergeCatalogItems`. */
  async function loadDiscoverFeed(reset: boolean) {
    const catalog = selectedCatalog;
    if (!catalog) return;
    const requestedSkip = reset ? 0 : nextSkip;
    if (requestedSkip === null) return;
    const generation = ++discoverGeneration;
    const genre = selectedGenre;
    discoverLoading = true;
    if (reset) {
      discoverItems = [];
      nextSkip = null;
      duplicatePages = 0;
    }
    discoverEmptyReason = null;
    discoverError = null;
    try {
      const manifest = addons.find((addon) => addon.manifestUrl === catalog.manifestUrl)?.manifest;
      const page = await catalogFetch({
        manifestUrl: manifest?.transportUrl ?? catalog.manifestUrl,
        kind: catalog.type,
        catalogId: catalog.catalogId,
        genre,
        skip: requestedSkip > 0 ? requestedSkip : null,
        requestId: `discover:${catalog.key}`,
      });
      if (generation !== discoverGeneration) return;
      const pageItems = releasedOnly(page.items);
      const merged = reset ? pageItems : mergeCatalogItems(discoverItems, pageItems);
      const pagination = nextCatalogPaginationState({
        supportsPagination: catalog.supportsPagination || page.rawItemCount >= CATALOG_PAGE_SIZE,
        requestedSkip,
        rawItemCount: page.rawItemCount,
        nextSkip:
          page.nextSkip !== undefined && page.nextSkip !== null
            ? page.nextSkip
            : page.hasMore === false
              ? null
              : pageNextSkip(requestedSkip, page.rawItemCount),
        loadedNewItems: reset || merged.length > discoverItems.length,
        consecutiveDuplicatePages: reset ? 0 : duplicatePages,
      });
      duplicatePages = pagination.consecutiveDuplicatePages;
      const next = pagination.nextSkip;
      discoverItems = merged;
      nextSkip = next;
      discoverEmptyReason = merged.length === 0 ? "NoResults" : null;
    } catch (failure) {
      if (generation !== discoverGeneration) return;
      if (String(failure).includes("cancelled")) return;
      if (reset) discoverItems = [];
      nextSkip = null;
      discoverEmptyReason = "RequestFailed";
      discoverError =
        (failure instanceof Error ? failure.message : String(failure)) ||
        t("discover_empty_load_failed_message");
    } finally {
      if (generation === discoverGeneration) discoverLoading = false;
    }
  }
</script>

<div
  class="search"
  use:desktopVerticalDragScroll={{ scroller: "window" }}
  bind:clientWidth={width}
  style:--page-pad="{pagePadding}px"
  style:padding-top="{topChromePadding === null ? 10 : 0}px"
>
  <!-- `stickyHeader`: background, `NuvioScreenHeader`, 6 dp, the input, 14 dp. -->
  <div class="sticky" bind:clientHeight={headerHeight}>
    <!-- The header's fullscreen button is not a controller node on this engine-driven screen. -->
    <div class="header" style:padding-top="{topChromePadding ?? 0}px" data-nav-skip>
      <div class="title-slot">
        {#key headerTitle}
          <h1 class="title" in:fade={{ duration: 220 }} out:fade={{ duration: 220 }}>{headerTitle}</h1>
        {/key}
      </div>
      <FullscreenActionButton size={48} iconSize={24} />
    </div>
    <div class="input-wrap">
      <div class="input-field" class:focused={isSearchFocused}>
<input
  bind:this={inputElement}
  data-controller-text-input
  data-controller-secondary-action={query !== "" ? "true" : null}
  use:secondaryAction
  bind:value={query}
          type="text"
          placeholder={t("compose_search_placeholder")}
          spellcheck="false"
          autocomplete="off"
          dir="auto"
          oninput={onQueryInput}
          onfocus={() => (isSearchFocused = true)}
          onblur={() => (isSearchFocused = false)}
        />
        {#if query !== ""}
          <button type="button" class="clear" aria-label={t("compose_search_clear")} onclick={clearQuery}>
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path
                d="M18.3 5.71a.996.996 0 0 0-1.41 0L12 10.59 7.11 5.7A.996.996 0 1 0 5.7 7.11L10.59 12 5.7 16.89a.996.996 0 1 0 1.41 1.41L12 13.41l4.89 4.89a.996.996 0 1 0 1.41-1.41L13.41 12l4.89-4.89c.38-.38.38-1.02 0-1.4z"
              />
            </svg>
          </button>
        {/if}
      </div>
    </div>
  </div>

  <div class="items">
    {#if normalizedQuery === ""}
      {#if isSearchFocused && recentSearchesEnabled && recentSearches.length > 0}
        <!-- `SearchRecentSection`; pressing a row keeps the input focused (`captureFocus`). -->
        <div class="recent" role="presentation" onmousedown={(event) => event.preventDefault()}>
          <h2 class="recent-title">{t("compose_search_recent_searches")}</h2>
          {#each recentSearches as recent (recent)}
            <div class="recent-row">
              <!-- `canFocus = !isDesktop` (`SearchScreen.kt:548,569`): pointer only, not a key target. -->
              <button
                type="button"
                class="recent-query"
                dir="auto"
                tabindex="-1"
                data-nav-skip
                onclick={() => useRecentSearch(recent)}
              >
                {recent}
              </button>
              <button
                type="button"
                class="recent-remove"
                tabindex="-1"
                data-nav-skip
                aria-label={t("compose_search_remove_recent_search")}
                onclick={() => removeRecentSearch(recent)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path
                    d="M18.3 5.71a.996.996 0 0 0-1.41 0L12 10.59 7.11 5.7A.996.996 0 1 0 5.7 7.11L10.59 12 5.7 16.89a.996.996 0 1 0 1.41 1.41L12 13.41l4.89 4.89a.996.996 0 1 0 1.41-1.41L13.41 12l4.89-4.89c.38-.38.38-1.02 0-1.4z"
                  />
                </svg>
              </button>
            </div>
          {/each}
        </div>
      {/if}

      <!-- `discoverContent` -->
      <h2 class="discover-title">{t("compose_search_discover_title")}</h2>
      <div class="filters" use:desktopDragScroll>
        <NuvioDropdownChip
          title={t("discover_select_type")}
          label={selectedType ? mediaTypeLabel(selectedType) : t("discover_type")}
          selectedKey={selectedType}
          options={typeOptions.map((type) => ({ key: type, label: mediaTypeLabel(type) }))}
          enabled={typeOptions.length > 0}
          onSelected={(option) => selectDiscoverType(option.key)}
        />
        <NuvioDropdownChip
          title={t("discover_select_catalog")}
          label={selectedCatalog?.catalogName ?? t("discover_catalog")}
          selectedKey={selectedCatalogKey}
          options={catalogOptions.map((option) => ({ key: option.key, label: option.catalogName }))}
          enabled={catalogOptions.length > 0}
          onSelected={(option) => selectDiscoverCatalog(option.key)}
        />
        <NuvioDropdownChip
          title={t("discover_select_genre")}
          label={selectedGenre ?? t("discover_all_genres")}
          selectedKey={selectedGenre ?? ""}
          options={genreOptions}
          enabled={genreOptions.length > 1 || selectedCatalog?.genreRequired === true}
          onSelected={(option) => selectDiscoverGenre(option.key || null)}
        />
      </div>
      {#if selectedCatalog}
        <p class="discover-context">
          {t("discover_catalog_context", selectedCatalog.addonName, mediaTypeLabel(selectedCatalog.type))}
        </p>
      {/if}
      <div class="grid-pad" bind:this={gridHost}>
        <!-- `(isLoading || isSourceLoading) && items.isEmpty()` (`SearchDiscoverContent.kt:78`). -->
        {#if (discoverLoading || hasPendingManifests(enabledAddons())) && discoverItems.length === 0}
          <PosterGrid columns={discoverColumns} {posterStyle} skeletonRows={2} />
        {:else if discoverItems.length === 0}
          {#if discoverEmptyReason === "RequestFailed" && networkStatus.isOfflineLike}
            <NuvioNetworkOfflineCard condition={networkStatus.condition} onRetry={retryDiscover} />
          {:else}
            <HomeEmptyStateCard
              title={discoverEmptyText.title}
              message={discoverEmptyText.message}
              actionLabel={discoverEmptyReason === "RequestFailed" ? t("action_retry") : null}
              onAction={discoverEmptyReason === "RequestFailed" ? retryDiscover : null}
            />
          {/if}
        {:else}
          <PosterGrid
            items={displayDiscoverItems}
            columns={discoverColumns}
            {posterStyle}
            {onOpen}
            onLongPress={openPreviewActions}
          />
          {#if discoverLoading}
            <div class="loading-footer"><NuvioLoadingIndicator size={22} /></div>
          {/if}
        {/if}
      </div>
    {:else if isWaitingForSearch || (searchLoading && sections.length === 0)}
      <HomeSkeletonRow {posterStyle} padX={pagePadding} />
      <HomeSkeletonRow {posterStyle} padX={pagePadding} />
    {:else if sections.length === 0}
      <div class="page-pad">
        {#if searchEmptyReason === "RequestFailed" && networkStatus.isOfflineLike}
          <NuvioNetworkOfflineCard condition={networkStatus.condition} onRetry={retrySearch} />
        {:else}
          <HomeEmptyStateCard
            title={searchEmptyText.title}
            message={searchEmptyText.message}
            actionLabel={searchEmptyReason === "RequestFailed" ? t("action_retry") : null}
            onAction={searchEmptyReason === "RequestFailed" ? retrySearch : null}
          />
        {/if}
      </div>
    {:else}
      <!-- `withDuplicateSafeLazyKeys` (`SearchScreen.kt:422-425`): the same addon installed twice
           gives two sections with one key. -->
      {#each withDuplicateSafeKeys(displaySections, (entry) => entry.key) as { value: section, key } (key)}
        <HomeCatalogRowSection
          title={section.title}
          items={section.items}
          {posterStyle}
          padX={pagePadding}
          {onOpen}
          onLongPress={openPreviewActions}
        />
      {/each}
      {#if searchLoading}
        <HomeSkeletonRow {posterStyle} padX={pagePadding} />
      {/if}
    {/if}
  </div>
</div>

<style>
  /* `NuvioScreen(horizontalPadding = 0)`: 10 dp top (sidebar), 18 dp bottom, items 12 dp apart. */
  .search {
    min-height: 100vh;
    padding-bottom: 18px;
    background: var(--nuvio-bg);
  }

  .sticky {
    position: sticky;
    top: 0;
    z-index: 5;
    padding-bottom: 14px;
    background: var(--nuvio-bg);
  }

  /* `NuvioScreenHeader`: 16 dp sides, 4 dp below, bottom-aligned title and fullscreen button. */
  .header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    padding: 0 16px 4px;
  }

  .title-slot {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  /* displayLarge: JetBrains Sans 38 / 42, Bold, -1.2 sp. */
  .title {
    grid-area: 1 / 1;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
  }

  .input-wrap {
    margin-top: 6px;
    padding: 0 16px;
  }

  /* `NuvioInputField` (OutlinedTextField): 56 dp, `Radius.xl` 16 dp, surfaceCard, 1 dp
     borderDefault, 2 dp borderFocus when focused. */
  .input-field {
    display: flex;
    align-items: center;
    height: 56px;
    border: 1px solid var(--nuvio-border);
    border-radius: 16px;
    background: var(--nuvio-surface-card);
  }

  .input-field.focused {
    border: 2px solid var(--nuvio-focus-ring);
  }

  .input-field input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 16px;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    caret-color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .input-field.focused input {
    padding-left: 15px;
  }

  .input-field input::placeholder {
    color: var(--nuvio-text-muted);
  }

  .clear,
  .recent-remove {
    display: grid;
    flex: none;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .clear:hover,
  :root:not([data-nav-active="true"]) .recent-remove:hover {
    background: rgb(245 247 248 / 8%);
  }

  .clear svg,
  .recent-remove svg {
    width: 24px;
    height: 24px;
    fill: var(--nuvio-text-muted);
  }

  /* The first item sits one `listGap` below the sticky header. */
  .items {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 12px;
  }

  .page-pad {
    padding: 0 var(--page-pad);
  }

  /* `SearchRecentSection`: 16 × 4 dp padding, 4 dp apart, titleMedium SemiBold. */
  .recent {
    display: flex;
    flex-direction: column;
    gap: 4px;
    /* 4 dp padding + the trailing `Spacer(6)` and its 4 dp gap. */
    padding: 4px 16px 14px;
  }

  /* `Spacer(4)` and its 4 dp gap before the first row. */
  .recent-title {
    margin: 0 0 8px;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* `SearchRecentRow`: 2 dp vertical inset, background at radius 16, 2 / 4 / 4 dp padding. */
  .recent-row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 2px 0;
    padding: 4px 4px 4px 2px;
    border-radius: 16px;
    background: var(--nuvio-bg);
  }

  .recent-query {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: start;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }

  /* `DiscoverSectionHeader`: Material displaySmall (default font, 36 / 44). */
  .discover-title {
    margin: 0;
    padding: 0 16px;
    color: var(--nuvio-text);
    font-family: system-ui, sans-serif;
    font-size: calc(36px * var(--nuvio-font-scale));
    line-height: calc(44px * var(--nuvio-font-scale));
    font-weight: 400;
  }

  .filters {
    display: flex;
    gap: 8px;
    padding: 0 16px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .filters::-webkit-scrollbar {
    display: none;
  }

  /* bodyMedium at 14 sp Medium, onSurfaceVariant. */
  .discover-context {
    margin: 0;
    padding: 0 16px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .grid-pad {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 0 16px;
  }

  .loading-footer {
    display: flex;
    justify-content: center;
    padding: 8px 0;
  }
</style>
