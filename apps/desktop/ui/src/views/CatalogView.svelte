<script lang="ts" module>
  import type { MetaPreview } from "../lib/api";

  // `CatalogRepository`: the loaded state and scroll position outlive the screen, so going back
  // to the same catalog shows it where it was left.
  interface CatalogState {
    items: MetaPreview[];
    nextSkip: number | null;
    duplicatePages: number;
    scrollY: number;
  }

  const catalogStates = new Map<string, CatalogState>();
</script>

<script lang="ts">
  import { t } from "../lib/i18n.svelte";

  import { catalogSupportsPagination } from "../lib/home/homeCatalogLoad";
  import { onDestroy, onMount, tick } from "svelte";
  import {
    catalogFetch,
    collectionSourcePage,
    homeCatalogSettings,
    previewToLibrary,
    type AddonCatalog,
    type CollectionSource,
  } from "../lib/api";
  import { collectionSourceErrorText } from "../lib/collection/sourceErrors";
  import {
    CATALOG_PAGE_SIZE,
    dedupeCatalogItems,
    mergeCatalogItems,
    nextCatalogPaginationState,
    pageNextSkip,
  } from "../lib/catalogPaging";
  import HomeEmptyStateCard from "../lib/home/HomeEmptyStateCard.svelte";
  import NuvioNetworkOfflineCard from "../lib/NuvioNetworkOfflineCard.svelte";
  import { networkStatus, requestNetworkRefresh } from "../lib/networkStatus.svelte";
  import HomePosterCard from "../lib/home/HomePosterCard.svelte";
  import { openPosterActions, type PosterLongPressHandler } from "../lib/posterActions.svelte";
  import NuvioLoadingIndicator from "../lib/NuvioLoadingIndicator.svelte";
  import {
    catalogPosterBaseWidth,
    landscapePosterWidth,
    posterGridColumnCountForViewport,
  } from "../lib/posterGridSizing";
  import { filterReleasedItems } from "../lib/release";
  import { isCancelledFailure, serverFailureText } from "../lib/servers/serverUi.svelte";
  import type { PosterCardStyle } from "../lib/theme";
  import { customPosterMetas, ensureCustomPosterLoaded } from "../lib/customPosterSettings.svelte";

  // Port of `CatalogScreen` (desktop) with `CatalogRepository.load` / `loadMore`.

  let {
    manifestUrl,
    catalog,
    title,
    subtitle = "",
    staticItems = null,
    libraryListKey = null,
    posterScreen = null,
    genre = null,
    collectionSource = null,
    posterStyle,
    onBack,
    onOpen,
  }: {
    manifestUrl: string;
    catalog: AddonCatalog;
    title: string;
    /** `HomeCatalogSection.subtitle`: the addon name. */
    subtitle?: string;
    /** `CatalogTarget.Library`: the section's items, already sorted, with no paging. */
    staticItems?: MetaPreview[] | null;
    /** `CatalogTarget.Library.sectionType`: the library list the section came from. */
    libraryListKey?: string | null;
    posterScreen?: "home" | "library" | "collections" | null;
    /** `CatalogTarget.Addon.genre`: a collection folder source's genre. */
    genre?: string | null;
    /** `CatalogTarget.CollectionSource`: a TMDB or Trakt folder source, resolved page by page. */
    collectionSource?: CollectionSource | null;
    posterStyle: PosterCardStyle | null;
    onBack: () => void;
    onOpen: (item: MetaPreview) => void;
  } = $props();

  /** `CatalogDestination`'s `onPosterLongClick`: a Library section's items are library entries. */
  const openCatalogActions: PosterLongPressHandler = (preview, anchor) =>
    openPosterActions({
      preview,
      libraryItem: staticItems ? previewToLibrary(preview) : null,
      libraryListKey: staticItems !== null ? libraryListKey : null,
      anchor,
    });

  let width = $state(0);
  let viewportHeight = $state(window.innerHeight);
  let headerHeight = $state(0);
  let items = $state<MetaPreview[]>([]);
  let loading = $state(false);
  let nextSkip = $state<number | null>(null);
  let duplicatePages = 0;
  let errorMessage = $state<string | null>(null);
  let hideUnreleased = false;
  let generation = 0;
  let stateKey = "";
  let gridElement = $state<HTMLDivElement | null>(null);
  let observer: IntersectionObserver | undefined;

  const pagePadding = $derived(width >= 1440 ? 32 : width >= 1024 ? 28 : width >= 768 ? 24 : 16);
  const landscape = $derived(posterStyle?.catalogLandscapeModeEnabled ?? false);
  const baseWidth = $derived(catalogPosterBaseWidth(posterStyle?.widthDp ?? 126));
  // `GridCells.FixedSize`: the catalog poster width, or its landscape width.
  const cellWidth = $derived(landscape ? landscapePosterWidth(baseWidth) : baseWidth);
  const effectiveColumns = $derived(
    Math.max(1, Math.trunc((Math.max(0, width - pagePadding * 2) + 12) / (cellWidth + 12))),
  );
  const skeletonColumns = $derived(
    posterGridColumnCountForViewport(width, viewportHeight, posterStyle?.widthDp ?? 126),
  );
  const loadMoreThreshold = $derived(Math.max(effectiveColumns * 3, 18));
  const supportsPagination = $derived(
    catalogSupportsPagination(catalog),
  );
  const loadFailed = $derived(Boolean(errorMessage?.trim()));
  // `CatalogRepository`: Library sections use the Library pattern, collection sources the
  // Collections pattern and addon catalogs the Home pattern.
  const activePosterScreen = $derived(
    posterScreen ?? (staticItems ? ("library" as const) : ("home" as const)),
  );
  const displayItems = $derived(customPosterMetas(items, activePosterScreen));

  onMount(() => {
    const onResize = () => (viewportHeight = window.innerHeight);
    window.addEventListener("resize", onResize);
    void ensureCustomPosterLoaded();
    void initialize();
    return () => window.removeEventListener("resize", onResize);
  });

  onDestroy(() => {
    generation += 1;
    observer?.disconnect();
    const saved = catalogStates.get(stateKey);
    if (saved) saved.scrollY = window.scrollY;
  });

  async function initialize() {
    if (staticItems) {
      items = staticItems;
      window.scrollTo({ top: 0 });
      return;
    }
    try {
      hideUnreleased = (await homeCatalogSettings()).hideUnreleasedContent;
    } catch (failure) {
      console.warn("home settings failed", failure);
    }
    stateKey = `${manifestUrl}|${catalog.type}|${catalog.id}|${genre ?? ""}|${hideUnreleased}`;
    const saved = catalogStates.get(stateKey);
    if (saved && saved.items.length > 0) {
      items = saved.items;
      nextSkip = saved.nextSkip;
      duplicatePages = saved.duplicatePages;
      await tick();
      window.scrollTo({ top: saved.scrollY });
      observeLoadMore();
      return;
    }
    window.scrollTo({ top: 0 });
    await fetchPage(true);
  }

  /** `CatalogRepository.fetchPage`. */
  async function fetchPage(reset: boolean) {
    const requestedSkip = reset ? 0 : nextSkip;
    if (requestedSkip === null) return;
    const current = ++generation;
    const previous = reset ? [] : items;
    loading = true;
    errorMessage = null;
    if (reset) {
      items = [];
      nextSkip = null;
    }
    try {
      // `fetchCollectionSourcePage(target, page = requestedSkip.takeIf { it > 0 } ?: 1)`.
      const page = collectionSource
        ? await collectionSourcePage(collectionSource, requestedSkip > 0 ? requestedSkip : 1)
        : await catalogFetch({
            manifestUrl,
            kind: catalog.type,
            catalogId: catalog.id,
            genre,
            skip: requestedSkip > 0 ? requestedSkip : null,
            requestId: `catalog:${catalog.type}:${catalog.id}`,
          });
      if (current !== generation) return;
      const pageItems = hideUnreleased ? filterReleasedItems(page.items) : page.items;
      const merged = reset ? dedupeCatalogItems(pageItems) : mergeCatalogItems(previous, pageItems);
      const hasServerPagination = page.hasMore !== undefined && page.hasMore !== null;
      const pageNext = collectionSource
        ? (page.nextSkip ?? null)
        : hasServerPagination
        ? page.hasMore
          ? (page.nextSkip ?? null)
          : null
        : pageNextSkip(requestedSkip, page.rawItemCount);
      const pagination = nextCatalogPaginationState({
        supportsPagination:
          supportsPagination || page.rawItemCount >= CATALOG_PAGE_SIZE || hasServerPagination,
        requestedSkip,
        rawItemCount: page.rawItemCount,
        nextSkip: pageNext,
        loadedNewItems: reset || merged.length > previous.length,
        consecutiveDuplicatePages: reset ? 0 : duplicatePages,
      });
      items = merged;
      nextSkip = pagination.nextSkip;
      duplicatePages = pagination.consecutiveDuplicatePages;
      catalogStates.set(stateKey, { items: merged, nextSkip, duplicatePages, scrollY: window.scrollY });
    } catch (failure) {
      if (current !== generation) return;
      if (isCancelledFailure(failure)) return;
      items = previous;
      nextSkip = null;
      errorMessage = collectionSource
        ? collectionSourceErrorText(failure, "catalog_load_failed")
        : (serverFailureText(failure) ??
          ((failure instanceof Error ? failure.message : String(failure)) || t("catalog_load_failed")));
    } finally {
      if (current === generation) loading = false;
    }
    await tick();
    observeLoadMore();
  }

  /** `lastVisible >= totalItemsCount - loadMoreThreshold`: watch the item at that index. */
  function observeLoadMore() {
    observer?.disconnect();
    if (!gridElement || nextSkip === null || items.length === 0) return;
    const index = Math.max(0, items.length - loadMoreThreshold);
    const target = gridElement.children.item(index);
    if (!target) return;
    observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting) && !loading && nextSkip !== null) {
        observer?.disconnect();
        void fetchPage(false);
      }
    });
    observer.observe(target);
  }

  function retry() {
    catalogStates.delete(stateKey);
    void fetchPage(true);
  }

  // `NetworkStatusRepository.requestRefresh(force = true)` + `CatalogRepository.load(force = true)`.
  function retryWithNetwork() {
    requestNetworkRefresh(true);
    retry();
  }
</script>

<div class="catalog" bind:clientWidth={width} style:--page-pad="{pagePadding}px">
  <!-- `CatalogHeader`: background, page padding, 32 dp top, 12 dp bottom. -->
  <header class="header" bind:clientHeight={headerHeight}>
    <button type="button" class="back" aria-label={t("action_back")} onclick={onBack}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path
          d="M19 11H7.83l4.88-4.88c.39-.39.39-1.03 0-1.42a.996.996 0 0 0-1.41 0l-6.59 6.59a.996.996 0 0 0 0 1.41l6.59 6.59a.996.996 0 1 0 1.41-1.41L7.83 13H19c.55 0 1-.45 1-1s-.45-1-1-1z"
        />
      </svg>
    </button>
    <h1>{title}</h1>
    {#if subtitle.trim()}
      <p>{subtitle}</p>
    {/if}
  </header>

  <div class="body" style:padding-top="{headerHeight + 12}px">
    {#if items.length === 0 && loading}
      <div class="grid" style:--cell-width="{cellWidth}px">
        {#each Array(skeletonColumns * 3) as _, index (index)}
          <div
            class="skeleton-tile"
            style:aspect-ratio={landscape ? 1.77 : 0.68}
            style:border-radius="{posterStyle?.cornerRadiusDp ?? 12}px"
          ></div>
        {/each}
      </div>
    {:else if items.length === 0}
      <!-- `CatalogEmptyState`. -->
      {#if loadFailed && networkStatus.isOfflineLike}
        <NuvioNetworkOfflineCard condition={networkStatus.condition} onRetry={retryWithNetwork} />
      {:else}
        <HomeEmptyStateCard
          title={loadFailed ? t("catalog_load_failed_title") : t("catalog_empty_title")}
          message={errorMessage ?? t("catalog_empty_message")}
          actionLabel={loadFailed ? t("action_retry") : null}
          onAction={loadFailed ? retryWithNetwork : null}
        />
      {/if}
    {:else}
      <div class="grid" bind:this={gridElement} style:--cell-width="{cellWidth}px">
        {#each displayItems as item (`${item.type}:${item.id}`)}
          <div class="cell">
  <HomePosterCard
    {item}
    imageSurface="catalogScreenPoster"
              width={cellWidth}
              {baseWidth}
              radius={posterStyle?.cornerRadiusDp ?? 12}
              hideLabels={posterStyle?.hideLabelsEnabled ?? false}
              landscapeMode={landscape}
              alwaysShowLandscapeClearlogo={posterStyle?.alwaysShowLandscapeClearlogo ?? false}
              {onOpen}
              onLongPress={openCatalogActions}
            />
          </div>
        {/each}
      </div>
      {#if loading}
        <div class="loading-footer"><NuvioLoadingIndicator size={22} /></div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .catalog {
    min-height: 100vh;
    background: var(--nuvio-bg);
  }

  .header {
    position: fixed;
    top: 0;
    left: var(--content-start, 0px);
    right: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 32px var(--page-pad) 12px;
    background: var(--nuvio-bg);
  }

  /* `NuvioBackButton(48 dp, surface, onSurface, 24 dp icon)`; on desktop the container is
     transparent without `showContainerOnDesktop` (LXV-30). */
  .back {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .back:hover {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  .back:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  .back svg {
    width: 24px;
    height: 24px;
    fill: var(--nuvio-text);
  }

  /* Material displaySmall (default font, 36 / 44), two lines. */
  h1 {
    margin: 16px 0 0;
    color: var(--nuvio-text);
    font-family: system-ui, sans-serif;
    font-size: calc(36px * var(--nuvio-font-scale));
    line-height: calc(44px * var(--nuvio-font-scale));
    font-weight: 400;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* bodyMedium at 14 sp Medium, onSurfaceVariant, 6 dp below the title. */
  p {
    margin: 6px 0 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* `LazyVerticalGrid`: page padding, 28 dp bottom, cells 12 dp apart, rows 18 dp apart. */
  .body {
    padding: 0 var(--page-pad) 28px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, var(--cell-width));
    gap: 18px 12px;
  }

  /* Off-screen cells skip rendering; the 8 px inset keeps the 1.045 hover scale unclipped. */
  .cell {
    padding: 8px;
    margin: -8px;
    content-visibility: auto;
    contain-intrinsic-size: auto 320px;
  }

  /* `CatalogSkeletonTile`: a surface block at the poster or landscape ratio. */
  .skeleton-tile {
    width: 100%;
    background: var(--nuvio-surface);
  }

  .loading-footer {
    display: flex;
    justify-content: center;
    padding: 12px 0;
  }
</style>
