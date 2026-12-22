<script lang="ts">
  // `FolderDetailRoute` → `FolderDestination` → `FolderDetailScreen` (desktop layout), loading
  // through a port of `FolderDetailRepository` (`lib/collection/folderDetail.ts`). App keeps this
  // screen mounted (hidden) while Details or a catalog is pushed on top, like the back stack keeps
  // the repository state; popping the route drops it (`FolderDetailRepository.clear()`).
  import { onDestroy, onMount, tick } from "svelte";
  import {
    addonList,
    catalogFetch,
    collectionSourcePage,
    collectionsList,
    type CollectionSource,
    homeCatalogSettings,
    imageUrl,
    type AddonCatalog,
    type MetaPreview,
  } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import Icon from "../lib/Icon.svelte";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import NuvioLoadingIndicator from "../lib/NuvioLoadingIndicator.svelte";
  import HomePosterCard from "../lib/home/HomePosterCard.svelte";
  import HomeCatalogRowSection from "../lib/home/HomeCatalogRowSection.svelte";
  import { openPreviewActions } from "../lib/posterActions.svelte";
  import { filterReleasedItems } from "../lib/release";
  import { customPosterMetas, ensureCustomPosterLoaded } from "../lib/customPosterSettings.svelte";
  import { localizedMediaTypeLabel } from "../lib/homeCatalog";
  import {
    CATALOG_PAGE_SIZE,
    mergeCatalogItems,
    nextCatalogPaginationState,
    pageNextSkip,
  } from "../lib/catalogPaging";
  import { catalogPosterBaseWidth } from "../lib/posterGridSizing";
  import { canOpenHomeCatalog, homeCatalogPreviewLimitForWidth } from "../lib/home/homeCatalogLoad";
  import {
    canLoadMore,
    folderRowSections,
    initialFolderState,
    isDirectSource,
    rebuildAllTab,
    selectedTabCanLoadMore,
    selectedTabIsLoadingMore,
    type FolderTab,
    type FolderViewMode,
  } from "../lib/collection/folderDetail";
  import type { PosterCardStyle } from "../lib/theme";
  import { collectionSourceErrorText } from "../lib/collection/sourceErrors";

  let {
    collectionId,
    folderId,
    posterStyle,
    onBack,
    onOpen,
    onCatalogClick,
  }: {
    collectionId: string;
    folderId: string;
    posterStyle: PosterCardStyle | null;
    onBack: () => void;
    onOpen: (item: MetaPreview) => void;
    /**
     * `onCatalogClick(HomeCatalogSection)`: a ROWS row's "View all" opens its addon catalog, or
     * for a TMDB / Trakt source `CatalogTarget.CollectionSource` (the source itself).
     */
    onCatalogClick: (target: {
      manifestUrl: string;
      catalog: AddonCatalog;
      genre: string | null;
      title: string;
      subtitle: string;
      collectionSource?: CollectionSource;
    }) => void;
  } = $props();

  let folderTitle = $state<string | null>(null);
  let coverImageUrl = $state<string | null>(null);
  let collectionTitle = $state("");
  let viewMode = $state<FolderViewMode>("TABBED_GRID");
  let tabs = $state<FolderTab[]>([]);
  let selectedTabIndex = $state(0);
  let isLoading = $state(true);
  let folderFound = $state(true);
  let hideUnreleased = false;
  let destroyed = false;
  const jobs = new Map<number, number>();
  let jobCounter = 0;

  let width = $state(0);
  let barHeight = $state(0);
  // `desktopPageHorizontalPaddingForWidth` (also `homeSectionHorizontalPaddingForWidth`).
  const pagePadding = $derived(width >= 1440 ? 32 : width >= 1024 ? 28 : width >= 768 ? 24 : 16);
  const baseWidth = $derived(catalogPosterBaseWidth(posterStyle?.widthDp ?? 126));
  const selectedTab = $derived(tabs[selectedTabIndex] ?? null);
  const canLoadMoreSelected = $derived(selectedTabCanLoadMore(tabs, selectedTabIndex));
  const loadingMoreSelected = $derived(selectedTabIsLoadingMore(tabs, selectedTabIndex));

  function updateTab(index: number, transform: (tab: FolderTab) => FolderTab) {
    if (!tabs[index]) return;
    const next = [...tabs];
    next[index] = transform(next[index]);
    tabs = next;
    isLoading = next.some((tab) => !tab.isAllTab && tab.isLoading);
  }

  /** `FolderDetailRepository.loadTabPage`. */
  async function loadTabPage(index: number, reset: boolean) {
    const current = tabs[index];
    if (!current) return;
    const requestedSkip = reset ? 0 : current.nextSkip;
    if (requestedSkip === null) return;
    const source = current.source;
    const direct = isDirectSource(source);
    if (!direct && current.manifestUrl === null) return;
    updateTab(index, (tab) =>
      reset
        ? { ...tab, items: [], isLoading: true, isLoadingMore: false, nextSkip: null, consecutiveDuplicatePages: 0, error: null }
        : { ...tab, isLoadingMore: true, error: null },
    );
    const job = ++jobCounter;
    jobs.set(index, job);
    try {
      // `TmdbCollectionSourceResolver.resolve` / `TraktPublicListSourceResolver.resolve` take the
      // page number (`nextSkip` of a direct source is the next page).
      const page = direct
        ? await collectionSourcePage(source, reset ? 1 : requestedSkip)
        : await catalogFetch({
            manifestUrl: current.manifestUrl!,
            kind: current.type,
            catalogId: current.catalogId,
            genre: current.genre,
            skip: requestedSkip > 0 ? requestedSkip : null,
            requestId: `folder:${collectionId}:${folderId}:${index}`,
          });
      if (destroyed || jobs.get(index) !== job) return;
      const pageItems = hideUnreleased ? filterReleasedItems(page.items) : page.items;
      updateTab(index, (tab) => {
        const merged = customPosterMetas(
          reset ? pageItems : mergeCatalogItems(tab.items, pageItems),
          "collections",
        );
        const supportsPagination = tab.supportsPagination || page.rawItemCount >= CATALOG_PAGE_SIZE;
        const loadedNewItems = reset || merged.length > tab.items.length;
        const pagination = nextCatalogPaginationState({
          supportsPagination,
          requestedSkip,
          rawItemCount: page.rawItemCount,
          nextSkip: direct ? (page.nextSkip ?? null) : pageNextSkip(requestedSkip, page.rawItemCount),
          loadedNewItems,
          consecutiveDuplicatePages: reset ? 0 : tab.consecutiveDuplicatePages,
        });
        return {
          ...tab,
          items: merged,
          supportsPagination,
          isLoading: false,
          isLoadingMore: false,
          nextSkip: pagination.nextSkip,
          consecutiveDuplicatePages: pagination.consecutiveDuplicatePages,
          error: null,
        };
      });
    } catch (failure) {
      if (destroyed || jobs.get(index) !== job) return;
      console.warn("folder source failed", current.catalogId, failure);
      updateTab(index, (tab) => ({
        ...tab,
        isLoading: false,
        isLoadingMore: false,
        nextSkip: reset ? null : tab.nextSkip,
        error: collectionSourceErrorText(failure, "catalog_load_failed"),
      }));
    }
    tabs = rebuildAllTab(tabs);
  }

  /** `loadMoreSelectedTab`: the All tab loads the next page of every source that has one. */
  function loadMoreSelectedTab() {
    const tab = tabs[selectedTabIndex];
    if (!tab) return;
    if (tab.isAllTab) {
      tabs.forEach((entry, index) => {
        if (!entry.isAllTab && canLoadMore(entry) && !entry.isLoading && !entry.isLoadingMore) {
          void loadTabPage(index, false);
        }
      });
      return;
    }
    if (canLoadMore(tab) && !tab.isLoading && !tab.isLoadingMore) void loadTabPage(selectedTabIndex, false);
  }

  /** `FolderDetailRepository.initialize`. */
  onMount(async () => {
    window.scrollTo({ top: 0 });
    const [collections, addons, settings] = await Promise.all([
      collectionsList(),
      addonList(),
      homeCatalogSettings(),
      ensureCustomPosterLoaded(),
    ]);
    if (destroyed) return;
    hideUnreleased = settings.hideUnreleasedContent;
    const state = initialFolderState(collections, collectionId, folderId, addons, settings.showCatalogType, {
      all: t("collections_tab_all"),
      traktMovieList: t("collections_folder_trakt_movie_list"),
      traktSeriesList: t("collections_folder_trakt_series_list"),
      addonNotFound: (addonId) => t("collections_folder_addon_not_found", addonId),
      typeLabel: (type) => localizedMediaTypeLabel(type),
      withType: (name, type) => t("home_catalog_default_title", name, type),
    });
    if (!state.folder) {
      folderFound = false;
      isLoading = false;
      return;
    }
    folderTitle = state.folder.title;
    coverImageUrl = state.folder.coverImageUrl?.trim() ? state.folder.coverImageUrl : null;
    collectionTitle = state.collectionTitle;
    viewMode = state.viewMode;
    tabs = state.tabs;
    selectedTabIndex = 0;
    // `isLoading` until every source tab answered; a missing addon is already a failed tab.
    isLoading = state.tabs.some((tab) => !tab.isAllTab && tab.isLoading);
    state.tabs.forEach((tab, index) => {
      if (!tab.isAllTab && tab.isLoading) void loadTabPage(index, true);
    });
  });

  onDestroy(() => {
    destroyed = true;
  });

  // `lastVisible >= totalItemsCount - 6` on the grid: the next page once the sixth card from the
  // end is on screen.
  let gridElement = $state<HTMLElement | null>(null);
  $effect(() => {
    const grid = gridElement;
    const count = selectedTab?.items.length ?? 0;
    if (!grid || count === 0 || !canLoadMoreSelected || loadingMoreSelected) return;
    let observer: IntersectionObserver | null = null;
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      const target = grid.children.item(Math.max(0, count - 6));
      if (!target) return;
      observer = new IntersectionObserver((entries) => {
        if (entries.some((entry) => entry.isIntersecting)) loadMoreSelectedTab();
      });
      observer.observe(target);
    });
    return () => {
      cancelled = true;
      observer?.disconnect();
    };
  });

  /** `getCatalogSectionsForRows`. */
  const rowSections = $derived(folderRowSections(tabs, folderId));
  const previewLimit = $derived(
    homeCatalogPreviewLimitForWidth(
      width,
      pagePadding,
      posterStyle?.widthDp ?? 126,
      posterStyle?.catalogLandscapeModeEnabled ?? false,
    ),
  );

  function openRowCatalog(tab: FolderTab) {
    if (isDirectSource(tab.source)) {
      // `CatalogTarget.CollectionSource(collectionId, folderId, sourceKey, contentType,
      // supportsPagination)`: the catalog screen resolves the source page by page.
      onCatalogClick({
        manifestUrl: `collection-source:${tab.sourceKey}`,
        catalog: {
          type: tab.type,
          id: tab.catalogId,
          name: tab.label,
          extra: tab.supportsPagination
            ? [{ name: "skip", isRequired: false, options: [], optionsLimit: null }]
            : [],
        },
        genre: null,
        title: tab.label,
        subtitle: tab.typeLabel,
        collectionSource: tab.source!,
      });
      return;
    }
    if (!tab.manifestUrl) return;
    onCatalogClick({
      manifestUrl: tab.manifestUrl,
      // `CatalogTarget.Addon(contentType, catalogId, genre, supportsPagination)`.
      catalog: {
        type: tab.type,
        id: tab.catalogId,
        name: tab.label,
        extra: tab.supportsPagination
          ? [{ name: "skip", isRequired: false, options: [], optionsLimit: null }]
          : [],
      },
      genre: tab.genre,
      title: tab.label,
      subtitle: tab.typeLabel,
    });
  }
</script>

{#snippet coverLayer()}
  <!-- The folder cover, blurred 28 dp at 1.06 × and 72 %, under a background gradient. -->
  <img src={imageUrl(coverImageUrl, "heroBackdrop")} alt="" />
  <div class="cover-shade"></div>
{/snippet}

<div
  class="folder"
  bind:clientWidth={width}
  style:--page-pad="{pagePadding}px"
  style:--bar-height="{barHeight}px"
>
  {#if coverImageUrl}
    <div class="cover" aria-hidden="true">{@render coverLayer()}</div>
  {/if}
  <!-- The header (and the tab row of the tabbed grid) stay put while the grid or rows scroll
       below them, as the Compose column does. The cover shows through the transparent header. -->
  <div class="bar" class:over-cover={coverImageUrl !== null} bind:clientHeight={barHeight}>
    {#if coverImageUrl}
      <div class="bar-cover" aria-hidden="true">{@render coverLayer()}</div>
    {/if}
    <!-- `NuvioScreenHeader(backgroundColor = Transparent)`: page padding, 32 dp top, 4 dp bottom,
         back + displayLarge title, fullscreen action. -->
    <header class="header">
      <div class="leading">
        <button type="button" class="back" aria-label={t("action_back")} title={t("action_back")} onclick={onBack}>
          <Icon name="arrowBack" size={24} />
        </button>
        <h1>{folderTitle ?? collectionTitle}</h1>
      </div>
      <div class="actions">
        <FullscreenActionButton size={48} iconSize={24} />
      </div>
    </header>
    {#if folderFound && viewMode === "TABBED_GRID"}
      {#if tabs.length > 1}
        <!-- `ScrollableTabRow`: page edge padding, transparent, onBackground, no divider, no
             ripple; tabs at least 90 dp wide and 48 dp tall with the 2 dp primary indicator. -->
        <div class="tab-row" role="tablist" data-focus-row>
          {#each tabs as tab, index (index)}
            <button
              type="button"
              role="tab"
              class="tab"
              class:selected={index === selectedTabIndex}
              aria-selected={index === selectedTabIndex}
              onclick={() => (selectedTabIndex = index)}
            >
              <span>{tab.isAllTab ? t("collections_tab_all") : tab.label}</span>
            </button>
          {/each}
        </div>
      {/if}
      <div class="tab-gap"></div>
    {/if}
  </div>

  <div class="body">
    {#if !folderFound && !isLoading}
      <div class="center"><p class="muted">{t("collections_folder_not_found")}</p></div>
    {:else if viewMode === "TABBED_GRID"}
      {#if selectedTab}
        {#if selectedTab.isLoading && selectedTab.items.length === 0}
          <div class="center"><NuvioLoadingIndicator size={32} /></div>
        {:else if selectedTab.error !== null && selectedTab.items.length === 0}
          <div class="center padded"><p class="error">{selectedTab.error}</p></div>
        {:else if selectedTab.items.length === 0}
          <div class="center padded"><p class="muted">{t("collections_folder_empty_items")}</p></div>
        {:else}
          <!-- `LazyVerticalGrid(GridCells.FixedSize(basePosterWidth))`: 8 dp top, 18 dp bottom,
               12 dp between cells and 18 dp between rows; poster cards only. -->
          <div class="grid" bind:this={gridElement} style:--cell-width="{baseWidth}px">
            {#each selectedTab.items as item, index (`${item.type}:${item.id}:${index}`)}
              <div class="cell">
                <HomePosterCard
                  {item}
                  imageSurface="catalogScreenPoster"
                  width={baseWidth}
                  {baseWidth}
                  radius={posterStyle?.cornerRadiusDp ?? 12}
                  hideLabels={posterStyle?.hideLabelsEnabled ?? false}
                  landscapeMode={false}
                  {onOpen}
                  onLongPress={openPreviewActions}
                />
              </div>
            {/each}
          </div>
          {#if loadingMoreSelected}
            <div class="loading-footer"><NuvioLoadingIndicator size={28} /></div>
          {/if}
        {/if}
      {/if}
    {:else if isLoading && rowSections.length === 0}
      <!-- ROWS / FOLLOW_LAYOUT: `RowsContent`. -->
      <div class="center"><NuvioLoadingIndicator size={32} /></div>
    {:else if rowSections.length === 0}
      <div class="center padded"><p class="muted">{t("collections_folder_empty_items")}</p></div>
    {:else}
      <!-- `LazyColumn(spacedBy(16.dp), bottom 18 dp)` of `HomeCatalogRowSection`s with every
           fetched item; "View all" only when `canOpenCatalog(previewLimit)`. -->
      <div class="rows">
        {#each rowSections as { tab, key } (key)}
          <HomeCatalogRowSection
            title={tab.label}
            items={tab.items}
            {posterStyle}
            padX={pagePadding}
            bottomPadding={0}
            {onOpen}
            onLongPress={openPreviewActions}
            onViewAll={canOpenHomeCatalog(tab.items.length, canLoadMore(tab), previewLimit)
              ? () => openRowCatalog(tab)
              : null}
          />
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .folder {
    position: relative;
    min-height: 100vh;
    background: var(--nuvio-bg);
  }

  .cover,
  .bar-cover {
    overflow: hidden;
    pointer-events: none;
  }

  .cover {
    position: fixed;
    top: 0;
    bottom: 0;
    left: var(--content-start, 0px);
    right: 0;
  }

  /* The same cover, clipped to the fixed bar, so the bar keeps showing it while content scrolls
     under. */
  .bar-cover {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100vh;
  }

  .cover img,
  .bar-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transform: scale(1.06);
    filter: blur(28px);
    opacity: 0.72;
  }

  .cover-shade {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--nuvio-bg) 50%, transparent) 0%,
      color-mix(in srgb, var(--nuvio-bg) 72%, transparent) 42%,
      color-mix(in srgb, var(--nuvio-bg) 88%, transparent) 100%
    );
  }

  .bar {
    position: fixed;
    top: 0;
    left: var(--content-start, 0px);
    right: 0;
    z-index: 5;
    overflow: hidden;
    background: var(--nuvio-bg);
  }

  .bar > :not(.bar-cover) {
    position: relative;
  }

  .header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    padding: 32px var(--page-pad) 4px;
  }

  .leading {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  /* `IconButton` (48 dp) with the 24 dp `ArrowBack` in the primary text colour. */
  .back {
    display: grid;
    place-items: center;
    flex: none;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .back:hover {
    background: rgb(245 247 248 / 8%);
  }

  .back:focus-visible,
  .tab:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  /* displayLarge: JetBrains Sans 38 / 42, Bold, -1.2 sp. */
  h1 {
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

  .tab-row {
    display: flex;
    overflow-x: auto;
    padding: 0 var(--page-pad);
    scrollbar-width: none;
  }

  .tab-row::-webkit-scrollbar {
    display: none;
  }

  /* Material `Tab` text: titleSmall (14 / 20, Medium, 0.1 sp, default font), one line. */
  .tab {
    position: relative;
    flex: none;
    min-width: 90px;
    height: 48px;
    padding: 0 16px;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    font-family: system-ui, sans-serif;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.1px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  .tab span {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tab.selected::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: var(--nuvio-accent);
  }

  /* `Spacer(height = 8.dp)` between the tab row and the grid. */
  .tab-gap {
    height: 8px;
  }

  .body {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    padding-top: var(--bar-height);
    box-sizing: border-box;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, var(--cell-width));
    gap: 18px 12px;
    padding: 8px var(--page-pad) 18px;
  }

  /* Off-screen cells skip rendering; the 8 px inset keeps the 1.045 hover scale unclipped. */
  .cell {
    padding: 8px;
    margin: -8px;
    content-visibility: auto;
    contain-intrinsic-size: auto 320px;
  }

  .rows {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding-bottom: 18px;
  }

  .center {
    flex: 1;
    display: grid;
    place-items: center;
  }

  .center.padded {
    padding: 32px;
  }

  /* bodyLarge, onSurfaceVariant (empty, not found) or error (failed source). */
  .muted,
  .error {
    margin: 0;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: center;
  }

  .muted {
    color: var(--nuvio-text-muted);
  }

  .error {
    color: var(--nuvio-danger);
  }

  .loading-footer {
    display: flex;
    justify-content: center;
    padding: 8px 0;
  }
</style>
