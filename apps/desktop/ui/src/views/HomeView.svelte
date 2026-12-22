<script lang="ts" module>
  // `MaintainHomeScrollPosition`: `rememberSaveable` profile id and whether the list scrolled.
  let homeScrollProfileId: number | null = null;
  let homeHasScrolled = false;
</script>

<script lang="ts">
  import { homeHeroSetting } from "../lib/home/homeHeroEnabled.svelte";
  import { BACKGROUND_MODES } from "../lib/details/metaScreenSettings";
  import { t } from "../lib/i18n.svelte";
  import { addonDisplayTitle } from "../lib/addonDisplayTitle";
  import { APP_FEATURE_POLICY } from "../lib/appFeaturePolicy";
  import { createUiTiming } from "../lib/uiTiming";

  import { cloudRevision, onCloudChange } from "../lib/cloud.svelte";
  import { session } from "../lib/session.svelte";
  import {
    shouldShowContinueWatching,
    takeWarmContinueWatching,
  } from "../lib/home/continueWatchingWarm";
  import { onDestroy, onMount, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { fastOutSlowInEasing } from "../lib/easing";
  import { listen } from "@tauri-apps/api/event";
  import {
    EVENT_COLLECTIONS_CHANGED,
    EVENT_WATCH_PROGRESS,
    EVENT_WATCHED,
    addonList,
    addonRefresh,
    catalogFetch,
    collectionSourcePage,
    collectionsList,
    continueWatchingItems,
    type ContinueWatchingRows,
    calendarPremieresGet,
    calendarRefresh,
    continueWatchingOpensDetails,
    watchProgressRemove,
    canMarkContinueWatchingWatched,
    continueWatchingMarkWatched,
    playbackAvailability,
    streamAutoPlayEffectivelyEnabled,
    streamAutoPlaySettingsGet,
    homeLayoutBackend,
    serversHomeDefinitions,
    homeHeroMeta,
    imageUrl,
    mdblistSettingsGet,
    metaScreenSettingsGet,
    type HomeHeroMeta,
    type MetaDetails,
    type MetaExternalRating,
    type AddonCatalog,
    type CollectionFolder,
    type CollectionItem,
    type ContinueWatchingItem,
    type ContinueWatchingPreferences,
    type HomeCatalogSettings,
    type ManagedAddon,
    type MetaPreview,
    watchSourceEnsureStarted,
  } from "../lib/api";
  import {
    addonCatalogSource,
    isDirectSource,
    catalogRouteKey,
    findCollectionCatalog,
    resolvedSources,
  } from "../lib/collection/folderDetail";
  import {
    HOME_COLLECTION_HERO_SOURCE_ITEM_LIMIT,
    HOME_COLLECTION_HERO_SOURCE_LIMIT,
    catalogHeroItems,
    collectionHeroItems,
  } from "../lib/home/homeHeroItems";
  import {
    buildCollectionDefinitions,
    catalogDefaultTitle,
    homeCatalogState,
    normalizeHomeCatalogSettings,
    type HomeCatalogDefinition,
  } from "../lib/homeCatalog";
  import { normalizeStoredLayout } from "../lib/homeLayoutStore";
  import {
    cloudLibraryState,
    ensureCloudLibraryLoaded,
    findCloudPlaybackTargetForProgress,
  } from "../lib/cloudLibrary.svelte";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import DetailRatingsRow from "../lib/details/DetailRatingsRow.svelte";
  import { ratingLogo } from "../lib/details/ratingDisplay";
  import { desktopDragSwipe, desktopVerticalDragScroll } from "../lib/desktopDragScroll";
  import { resolveHeroTargetPage } from "../lib/home/homeHeroPager";
  import HomeBackdrop from "../lib/home/HomeBackdrop.svelte";
  import { featherArtworkMask, snapToDevicePixelsOnLinux } from "../lib/home/homeBackdrop";
  import { heroBackdropScrollMotion } from "../lib/home/heroScrollMotion";
  import {
    HeroStretchState,
    bindHeroStretchWheel,
    heroStretchZoom,
  } from "../lib/heroStretch.svelte";
  import HomeCatalogRowSection from "../lib/home/HomeCatalogRowSection.svelte";
  import {
    showNoSources as computeShowNoSources,
    initialContentReady as computeInitialContentReady,
    shouldShowInitialHomeLoading,
  } from "../lib/home/homeInitialContent";
  import { episodeFocusFromContinueWatching } from "../lib/details/episodeFocus";
  import HomeCollectionRowSection from "../lib/home/HomeCollectionRowSection.svelte";
  import { collectionFolderCardSize } from "../lib/home/collectionFolderCard";
  import { prefetchDesktopPosterItems } from "../lib/home/homePrefetch";
  import {
    DESKTOP_HOME_ROW_ITEM_LIMIT,
    HOME_CATALOG_FETCH_BATCH_SIZE,
    canOpenHomeCatalog,
    catalogSupportsPagination,
    desktopRowContinuation,
    homeCatalogPreviewLimitForWidth,
    extendedRowSection,
    fetchDesktopRowRest,
    rowContinuesWith,
    type DesktopRowContinuation,
    type HomeRowSection,
    forEachWithSlots,
    homeCatalogCacheKey,
    homeCatalogDescriptorSignature,
    homeCatalogRequestKey,
    prioritizeHomeDefinitions,
    shouldPublishHomeRows,
  } from "../lib/home/homeCatalogLoad";
  import { homePrefetchWindowRows, sliceHomePrefetch, HOME_PREFETCH_MAX_DEFERRED_FRAMES } from "../lib/home/homeRowPrefetch";
  import { pageNextSkip } from "../lib/catalogPaging";
  import HomeHeroTrailerLayer from "../lib/home/HomeHeroTrailerLayer.svelte";
  import {
    customPosterContinueWatchingItems,
    customPosterMetas,
    ensureCustomPosterLoaded,
  } from "../lib/customPosterSettings.svelte";
  import { formatReleaseDateForDisplay, localizedMediaStatusLabel } from "../lib/release";
  import {
    HERO_TRAILER_VISIBLE_SCROLL_FRACTION,
    homeHeroTrailerState,
  } from "../lib/home/homeHeroTrailer.svelte";
  import Icon from "../lib/Icon.svelte";
  import { openPreviewActions } from "../lib/posterActions.svelte";
  import {
    continueWatchingDisintegrationRequests,
    continueWatchingItemKey,
  } from "../lib/disintegrationControllers";
  import type { DisintegrationRequest } from "../lib/disintegrationRequest";
  import HomeContinueWatchingSection from "../lib/home/HomeContinueWatchingSection.svelte";
  import {
    continueWatchingActionIds,
    isCloudContinueWatchingItem,
    type ContinueWatchingActionContext,
  } from "../lib/home/continueWatchingActions";
  import NuvioPosterZoomActionOverlay, {
    type PosterZoomAction,
    type PosterZoomAnchor,
  } from "../lib/NuvioPosterZoomActionOverlay.svelte";
  import HomeEmptyStateCard from "../lib/home/HomeEmptyStateCard.svelte";
  import NuvioNetworkOfflineCard from "../lib/NuvioNetworkOfflineCard.svelte";
  import { networkStatus, requestNetworkRefresh } from "../lib/networkStatus.svelte";
  import HomeSkeletonRow from "../lib/home/HomeSkeletonRow.svelte";
  import { originalTmdbImageUrl } from "../lib/dominantColor";
  import { filterReleasedItems } from "../lib/release";
  import {
    canBeRequestedWith,
    requiredGenreDefault,
    shouldShowOnHome,
  } from "../lib/addonCatalogRequirements";
  import type { PosterCardStyle } from "../lib/theme";
  import { isCancelledFailure, serverFailureText } from "../lib/servers/serverUi.svelte";

  let {
    posterStyle = null,
    onInitialContentRendered = undefined,
    onOpen,
    onSeeAll,
    onOpenFolder,
    onPlayContinueWatching,
    topChromePadding = null,
    screenActive = true,
  }: {
    posterStyle?: PosterCardStyle | null;
    onInitialContentRendered?: () => void;
    /** `LocalScreenActive`: false while another route (the streams sheet) covers Home. */
    screenActive?: boolean;
    /** `MainTabsDestination.topChromePadding`: null with the sidebar, 112 dp under the top bar. */
    topChromePadding?: number | null;
    onOpen: (item: MetaPreview) => void;
    /** `openContinueWatching`: the streams of the item, resumed or from the beginning, or the
     *  full stream list (`manualSelection`, "Play manually"). */
    onPlayContinueWatching: (
      item: ContinueWatchingItem,
      startFromBeginning: boolean,
      manualSelection?: boolean,
    ) => void;
    /** `onFolderClick(collectionId, folderId)` → `FolderDetailRoute(…, title)`. */
    onOpenFolder: (target: { collectionId: string; folderId: string; title: string }) => void;
    onSeeAll: (request: {
      manifestUrl: string;
      catalog: AddonCatalog;
      genre?: string | null;
      title: string;
      subtitle: string;
      posterScreen?: "home" | "library" | "collections";
    }) => void;
  } = $props();

  interface Shelf {
    key: string;
    title: string;
    addon: string;
    manifestUrl: string;
    catalog: AddonCatalog;
    items: MetaPreview[];
    /** `HomeCatalogSection.availableItemCount` and `hasMore`, for `canOpenCatalog`. */
    availableItemCount: number;
    hasMore: boolean;
  }

  /** `HERO_AUTO_SCROLL_INTERVAL_MS`. */
  const HERO_ROTATION_MS = 8000;

  let shelves = $state<Shelf[]>([]);
  let homeCollections = $state<CollectionItem[]>([]);
  let catalogDefinitions = $state<HomeCatalogDefinition[]>([]);
  let stopCollectionsEvent: (() => void) | undefined;
  let catalogSettings = $state<HomeCatalogSettings | null>(null);
  const collectionDefinitions = $derived(buildCollectionDefinitions(homeCollections));
  const catalogState = $derived(
    catalogSettings
      ? homeCatalogState(catalogSettings, catalogDefinitions, collectionDefinitions)
      : null,
  );
  interface HomeRow {
    key: string;
    collection?: CollectionItem;
    shelf?: Shelf;
  }
  const homeRows = $derived.by<HomeRow[]>(() => {
    const state = catalogState;
    if (!state) return [];
    const shelfByKey = new Map(shelves.map((shelf) => [shelf.key, shelf]));
    // `visibleCollections`: only collections with at least one folder are renderable.
    const visibleCollections = homeCollections.filter((collection) => collection.folders.length > 0);
    const collectionByKey = new Map(collectionDefinitions.map((definition) => [
      definition.key,
      visibleCollections.find((collection) => collection.id === definition.collectionId),
    ]));
    const rows: HomeRow[] = [];
    for (const item of state.items) {
      if (!item.enabled) continue;
      if (item.isCollection) {
        const collection = collectionByKey.get(item.key);
        if (collection) rows.push({ key: item.key, collection });
      } else {
        const shelf = shelfByKey.get(item.key);
        if (shelf && shelf.items.length > 0) rows.push({ key: item.key, shelf });
      }
    }
    return rows;
  });
  let heroSlides = $state<MetaPreview[]>([]);
  let heroFadeColor = $state<string | null>(null);
  let heroIndex = $state(0);
  // Continuous virtual pager position (exact port of Compose `HorizontalPager`'s
  // `currentPage + currentPageOffsetFraction`), driving drag, snap, timer, and dots.
  let heroPagerPos = $state(0);
  let heroDragging = $state(false);
  let heroAnimating = $state(false);
  let heroDragStartPos = 0;
  let heroPagerRaf = 0;
  let loading = $state(true);
  let error = $state("");
  let hasAddons = $state(true);
  let hasServerLibraries = $state(false);
  // `addonSignals.manifestErrorMessage` (`firstEnabledManifestError`) and `HomeRepository`'s
  // `lastErrorMessage` (the first failed catalog), shown when nothing loads.
  let manifestError = $state<string | null>(null);
  let firstCatalogError = $state<string | null>(null);
  let failedManifestUrls: string[] = [];
  const hasRenderableCollectionRows = $derived(homeRows.some((row) => row.collection !== undefined));
  const showNoSources = $derived(
    computeShowNoSources(hasAddons, hasServerLibraries, hasRenderableCollectionRows),
  );
  // `addonSignals.manifestsLoading`: an addon manifest is still being fetched.
  let addonManifestsLoading = $state(false);
  // `isInitialHomeContentLoading` = `shouldShowInitialHomeLoading(...)`.
  const isInitialHomeContentLoading = $derived(
    shouldShowInitialHomeLoading(homeRows.length > 0, addonManifestsLoading, loading),
  );
  const initialContentReady = $derived(
    computeInitialContentReady(homeRows.length > 0, showNoSources, isInitialHomeContentLoading),
  );
  let initialContentReported = false;
  $effect(() => {
    if (initialContentReported || !initialContentReady) return;
    initialContentReported = true;
    onInitialContentRendered?.();
    // TST-31: the launch screen lifts on this; what Continue Watching shows at that moment.
    const shown = continueWatching.length + upcoming.length;
    requestAnimationFrame(() => homeTiming("initial content shown, continue watching", shown));
  });

  // `isInitialHomeContentLoading`: skeleton rows only while nothing can be shown yet.
  const initialHomeLoading = $derived(isInitialHomeContentLoading);
  const hero = $derived(heroSlides[heroIndex] ?? null);
  const heroShown = $derived(hero !== null && (catalogSettings?.heroEnabled ?? true));
  $effect(() => {
    if (catalogSettings) homeHeroSetting.enabled = catalogSettings.heroEnabled;
  });
  // `isResolvingHeroSources = addonManifestsLoading || homeUiState.isLoading`.
  const isResolvingHeroSources = $derived(addonManifestsLoading || loading);
  // `shouldShowHomeHeroSlot`: the hero slot exists while hero sources resolve or rows exist.
  const showHeroSlot = $derived(
    (catalogSettings?.heroEnabled ?? true) &&
      (heroSlides.length > 0 ||
        isResolvingHeroSources ||
        homeRows.length > 0),
  );

  // `showHeroSkeleton`: the slot is shown, no hero item yet and the hero sources still resolve.
  const showHeroSkeleton = $derived(showHeroSlot && heroSlides.length === 0 && isResolvingHeroSources);

  // `MaintainHomeScrollPosition`: reset to the top on a profile change, or when the hero slot
  // appears before the list has scrolled.
  $effect(() => {
    const profile = session.profile;
    const showHero = showHeroSlot;
    if (homeScrollProfileId !== profile) {
      homeScrollProfileId = profile;
      homeHasScrolled = false;
      window.scrollTo({ top: 0 });
    } else if (showHero && !homeHasScrolled) {
      window.scrollTo({ top: 0 });
    }
  });

  // `heroScrollOffsetPx`: the page scroll, or the banner's full height once it has left the top
  // (`firstVisibleItemIndex > 0`); `isScrollInProgress` is a scroll event in the last 150 ms.
  let heroHeight = $state(0);
  let heroWidth = $state(0);
  const HERO_BACKGROUND_PARALLAX = 0.055;
  const HERO_CONTENT_PARALLAX = 0.18;
  const heroSettled = $derived(!heroDragging && !heroAnimating);

  function wrapSlideIndex(page: number, len: number): number {
    return ((page % len) + len) % len;
  }

  const heroVisibleLayers = $derived.by(() => {
    const len = heroSlides.length;
    if (len === 0) return [];
    const floor = Math.floor(heroPagerPos);
    const ceil = Math.ceil(heroPagerPos);
    const pages = floor === ceil ? [floor] : [floor, ceil];
    if (heroSettled && Math.abs(heroPagerPos - Math.round(heroPagerPos)) < 0.001) {
      const page = Math.round(heroPagerPos);
      const slideIndex = wrapSlideIndex(page, len);
      return [{ page, slideIndex, slide: heroSlides[slideIndex], pageOffset: 0, alpha: 1 }];
    }
    return pages
      .map((page) => {
        const slideIndex = wrapSlideIndex(page, len);
        const pageOffset = heroPagerPos - page;
        const alpha = Math.max(0, Math.min(1, 1 - Math.abs(pageOffset)));
        return { page, slideIndex, slide: heroSlides[slideIndex], pageOffset, alpha };
      })
      .filter((layer) => layer.alpha > 0.001);
  });

  function heroDotFraction(index: number): number {
    let frac = 0;
    for (const layer of heroVisibleLayers) {
      if (layer.slideIndex === index) frac = Math.max(frac, layer.alpha);
    }
    return frac;
  }

  function stopHeroAnim() {
    if (heroPagerRaf) {
      cancelAnimationFrame(heroPagerRaf);
      heroPagerRaf = 0;
    }
    heroAnimating = false;
  }

  function animateHeroTo(targetPage: number, durationMs = 460) {
    const len = heroSlides.length;
    if (len <= 1) return;
    stopHeroAnim();
    const nextIdx = wrapSlideIndex(targetPage, len);
    if (nextIdx !== heroIndex) {
      heroIndex = nextIdx;
    }
    const startPos = heroPagerPos;
    const delta = targetPage - startPos;
    if (Math.abs(delta) < 0.001) {
      heroPagerPos = targetPage;
      return;
    }
    heroAnimating = true;
    const startTime = performance.now();
    const step = (now: number) => {
      const t = Math.min(1, (now - startTime) / durationMs);
      const eased = 1 - Math.pow(1 - t, 3);
      heroPagerPos = startPos + delta * eased;
      if (t < 1) {
        heroPagerRaf = requestAnimationFrame(step);
      } else {
        heroPagerPos = targetPage;
        heroPagerRaf = 0;
        heroAnimating = false;
      }
    };
    heroPagerRaf = requestAnimationFrame(step);
  }

  function onHeroDragMove(dx: number, width: number) {
    if (width > 0) heroWidth = width;
    if (!heroDragging) {
      stopHeroAnim();
      heroDragStartPos = heroPagerPos;
      heroDragging = true;
    }
    const effectiveWidth = Math.max(1, width || heroWidth);
    const clampedFrac = Math.max(-1, Math.min(1, -dx / effectiveWidth));
    heroPagerPos = heroDragStartPos + clampedFrac;
  }

  function onHeroDragEnd(dx: number, velocityPxPerSec: number, width: number) {
    const basePage = Math.round(heroDragStartPos);
    const targetPage = resolveHeroTargetPage(basePage, dx, velocityPxPerSec, Math.max(1, width || heroWidth));
    heroDragging = false;
    animateHeroTo(targetPage, targetPage === basePage ? 280 : 340);
  }

  onDestroy(() => {
    stopHeroAnim();
  });
  let pageScrollY = $state(0);
  let pageScrolling = $state(false);
  let heroStretchPx = $state(0);
  const heroScrollOffset = $derived(Math.min(pageScrollY, heroHeight));
  onMount(() => {
    let idle: ReturnType<typeof setTimeout> | undefined;
    const update = () => {
      pageScrollY = window.scrollY;
      updateRowsTop();
      if (pageScrollY > 0) homeHasScrolled = true;
      pageScrolling = true;
      clearTimeout(idle);
      idle = setTimeout(() => (pageScrolling = false), 150);
    };
    pageScrollY = window.scrollY;
    updateRowsTop();
    if (pageScrollY > 0) homeHasScrolled = true;
    window.addEventListener("scroll", update, { passive: true });
    return () => {
      window.removeEventListener("scroll", update);
      clearTimeout(idle);
    };
  });

  // `HeroStretchOverscroll` on the Home list: only while Home is the screen shown, the hero slot
  // exists and the page is at the top, and only for wheel events of the Home list itself (not a
  // panel or dialog above it, RHS-01). It changes the hero height/zoom, never the page scroll.
  let homeRoot = $state<HTMLElement | null>(null);
  // TST-10/11: the Home list's mouse and touch drag (`nuvioDesktopDragScroll` on `NuvioScreen`)
  // dispatches through the same `HeroStretchOverscroll` connection.
  let heroStretchState: HeroStretchState | null = null;
  let dragScrolling = false;
  onMount(() => {
    const stretch = new HeroStretchState({
      isEnabled: () => screenActive && showHeroSlot,
      isAtTop: () => window.scrollY <= 0,
      isScrollInProgress: () => pageScrolling || dragScrolling,
      onChange: (value) => (heroStretchPx = value),
    });
    heroStretchState = stretch;
    const unbind = bindHeroStretchWheel(stretch, window, { root: () => homeRoot });
    return () => {
      unbind();
      stretch.dispose();
    };
  });

  // `HomeHeroTrailerLayer`'s `canPlay`: the screen is active and the banner at rest (not
  // crossfading between titles, the pager's scroll, and less than 35 % scrolled away).
  let heroTrailerActive = $state(false);
  let heroTrailerPlaying = $state(false);
  const heroTrailerCanPlay = $derived(
    screenActive &&
      heroSettled &&
      heroScrollOffset < heroHeight * HERO_TRAILER_VISIBLE_SCROLL_FRACTION,
  );

  // `ScreenActivityEffect(autoScrollPage, items.size, heroTrailerActive)`: 8 s after each settle
  // the banner moves on, waiting while Home scrolls or sits past the banner. The banner stays on
  // its title while that title's trailer is loading or playing.
  $effect(() => {
    void heroIndex;
    const count = heroSlides.length;
    if (!screenActive || !heroShown || count <= 1 || heroTrailerActive) return;
    let timer = setTimeout(function advance() {
      if (pageScrolling || !heroSettled || window.scrollY >= heroHeight) {
        timer = setTimeout(advance, 250);
        return;
      }
      animateHeroTo(Math.round(heroPagerPos) + 1, 520);
    }, HERO_ROTATION_MS);
    return () => clearTimeout(timer);
  });

  // `homeHeroLayout` + `ultrawideViewportProgress` (ResponsiveLayout.kt).
  let viewportWidth = $state(1280);
  let viewportHeight = $state(800);
  // The content area width (window minus the sidebar), as Compose's `BoxWithConstraints`.
  let homeWidth = $state(0);
  $effect(() => {
    if (homeWidth > 0) viewportWidth = homeWidth;
  });

  let mountedRowKeys = $state<Set<string>>(new Set());
  let rowMountQueue: string[] = [];
  let rowMountFrame = 0;
  let rowMountDeferred = 0;
  let homeRowsEl = $state<HTMLDivElement | null>(null);
  let rowsTop = $state(0);
  let rowHeightByKey = $state<Record<string, number>>({});

  function rowPosterMetrics() {
    const baseWidth = Math.round((posterStyle?.widthDp ?? 126) * 1.4);
    const landscapeMode = posterStyle?.catalogLandscapeModeEnabled ?? false;
    return {
      landscapeMode,
      cardWidth: landscapeMode ? Math.round((baseWidth * 180) / 110) : baseWidth,
      hideLabels: posterStyle?.hideLabelsEnabled ?? false,
    };
  }

  function estimateRowHeight(row: HomeRow): number {
    if (row.shelf) {
      const { landscapeMode, cardWidth, hideLabels } = rowPosterMetrics();
      const artHeight = cardWidth / (landscapeMode ? 1.77 : 0.675);
      const labels = hideLabels ? 0 : landscapeMode ? 6 + 20 : 12 + 20 + 16;
      return 32 + 10 + artHeight + labels + 12;
    }
    if (!row.collection) return 300;
    // `HomeCollectionRowSection`: a 40 dp header, 10 dp, the tallest folder card, 12 dp below.
    let tallest = 0;
    for (const folder of row.collection.folders) {
      const size = collectionFolderCardSize(
        folder,
        posterStyle?.widthDp ?? 126,
        posterStyle?.catalogLandscapeModeEnabled ?? false,
      );
      tallest = Math.max(tallest, size.width / size.aspectRatio + (folder.hideTitle ? 0 : 6 + 20));
    }
    const header = row.collection.title.trim() ? 40 + 10 : 0;
    return Math.ceil(header + tallest + 12);
  }

  function updateRowsTop() {
    const element = homeRowsEl;
    if (!element) {
      rowsTop = 0;
      return;
    }
    const top = element.getBoundingClientRect().top + window.scrollY;
    if (Math.abs(untrack(() => rowsTop) - top) > 0.5) rowsTop = top;
  }

  function updateRowHeight(key: string, height: number, node: HTMLElement) {
    if (!Number.isFinite(height) || height <= 0) return;
    const row = homeRows.find((candidate) => candidate.key === key);
    const previous = rowHeightByKey[key] ?? (row ? estimateRowHeight(row) : height);
    if (Math.abs(previous - height) < 0.5) return;
    const rect = node.getBoundingClientRect();
    const delta = height - previous;
    rowHeightByKey = { ...rowHeightByKey, [key]: height };
    if (rect.top < 0 && delta !== 0) {
      // Explicit scroll anchoring (CSS overflow-anchor is off on .home-rows): a row measured
      // above the viewport must not move the visible rows when its height settles.
      window.scrollBy(0, delta);
    }
  }

  function measureHomeRow(node: HTMLElement, params: { key: string; visible: boolean }) {
    let key = params.key;
    let visible = params.visible;
    let observer: ResizeObserver | null = null;
    let frame = 0;

    const disconnect = () => {
      observer?.disconnect();
      observer = null;
    };
    const measure = () => {
      if (!visible) return;
      const child = node.firstElementChild as HTMLElement | null;
      if (!child) return;
      updateRowHeight(key, child.getBoundingClientRect().height, node);
    };
    const attach = () => {
      disconnect();
      if (!visible) return;
      const child = node.firstElementChild as HTMLElement | null;
      if (!child) {
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(attach);
        return;
      }
      observer = new ResizeObserver(measure);
      observer.observe(child);
      measure();
    };
    attach();
    return {
      update(next: { key: string; visible: boolean }) {
        const changed = next.key !== key || next.visible !== visible;
        key = next.key;
        visible = next.visible;
        if (changed) {
          cancelAnimationFrame(frame);
          queueMicrotask(attach);
        }
      },
      destroy() {
        cancelAnimationFrame(frame);
        disconnect();
      },
    };
  }

  const homeRowLayout = $derived.by(() => {
    const base = homeRowLayoutBase;
    const { windowKeys } = homePrefetchWindowRows(
      base.map((layout) => ({ key: layout.row.key, top: layout.top, height: layout.height })),
      pageScrollY - rowsTop,
      0,
      viewportHeight,
    );
    const windowSet = new Set(windowKeys);
    return base.map((layout) => ({ ...layout, visible: windowSet.has(layout.row.key) }));
  });

  const homeRowLayoutBase = $derived.by(() => {
    let top = 0;
    return homeRows.map((row, index) => {
      const height = Math.max(1, rowHeightByKey[row.key] ?? estimateRowHeight(row));
      // The 12 dp list gap between rows (`.home-row + .home-row`).
      if (index > 0) top += 12;
      const layout = { row, index, top, height };
      top += height;
      return layout;
    });
  });

  function runRowMountFrame() {
    rowMountFrame = 0;
    if (rowMountQueue.length === 0) { rowMountDeferred = 0; return; }
    const next = new Set(mountedRowKeys);
    rowMountQueue = sliceHomePrefetch(rowMountQueue, (key) => next.add(key), () => performance.now());
    mountedRowKeys = next;
    if (rowMountQueue.length > 0) {
      rowMountDeferred += 1;
      if (rowMountDeferred < HOME_PREFETCH_MAX_DEFERRED_FRAMES) {
        rowMountFrame = requestAnimationFrame(runRowMountFrame);
      } else {
        rowMountQueue = [];
        rowMountDeferred = 0;
      }
    } else {
      rowMountDeferred = 0;
    }
  }

  $effect(() => {
    const layouts = homeRowLayoutBase;
    const { windowKeys, orderedKeys } = homePrefetchWindowRows(
      layouts.map((layout) => ({ key: layout.row.key, top: layout.top, height: layout.height })),
      pageScrollY - rowsTop,
      0,
      viewportHeight,
    );
    const windowSet = new Set(windowKeys);
    const current = new Set([...mountedRowKeys].filter((key) => windowSet.has(key)));
    if (current.size !== mountedRowKeys.size) mountedRowKeys = current;
    rowMountQueue = orderedKeys.filter((key) => !current.has(key));
    if (rowMountQueue.length > 0 && !rowMountFrame) rowMountFrame = requestAnimationFrame(runRowMountFrame);
    return () => { if (rowMountFrame) cancelAnimationFrame(rowMountFrame); rowMountFrame = 0; };
  });


  const lastVisibleHomeRowIndex = $derived.by(() => {
    const viewTop = pageScrollY - rowsTop;
    const viewBottom = viewTop + viewportHeight;
    let last = -1;
    for (const layout of homeRowLayout) {
      if (layout.top < viewBottom && layout.top + layout.height > viewTop) {
        last = layout.index;
      }
    }
    return last;
  });

  // Upstream `HomeScreen.kt:1007-1038`: after the last visible row settles (80 ms), prefetch
  // the first 8 posters of the next two rows.
  let prefetchTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const lastVisible = lastVisibleHomeRowIndex;
    clearTimeout(prefetchTimer);
    if (lastVisible < 0) return;
    prefetchTimer = setTimeout(() => {
      const start = lastVisible + 1;
      const end = Math.min(start + 2, homeRows.length);
      if (start >= end) return;
      const landscapeMode = posterStyle?.catalogLandscapeModeEnabled ?? false;
      const alwaysShowLandscapeClearlogo = posterStyle?.alwaysShowLandscapeClearlogo ?? false;
      const animated = (posterStyle?.animatedArtworkMode ?? "Off") !== "Off";
      for (let index = start; index < end; index++) {
        const shelf = homeRows[index]?.shelf;
        if (!shelf) continue;
        prefetchDesktopPosterItems(shelf.items.slice(0, 8), {
          isLandscapeMode: landscapeMode,
          alwaysShowLandscapeClearlogo,
          animated,
        });
      }
    }, 80);
    return () => clearTimeout(prefetchTimer);
  });

  // Re-measure rows when the poster card metrics change.
  const rowMetricsKey = $derived(
    `${posterStyle?.widthDp ?? 126}|${posterStyle?.catalogLandscapeModeEnabled ?? false}|${posterStyle?.hideLabelsEnabled ?? false}`,
  );
  $effect(() => {
    void rowMetricsKey;
    rowHeightByKey = {};
  });

  $effect(() => {
    const element = homeRowsEl;
    if (!element) return;
    updateRowsTop();
    const observer = new ResizeObserver(updateRowsTop);
    observer.observe(element);
    const parent = element.parentElement;
    if (parent) observer.observe(parent);
    return () => observer.disconnect();
  });

  const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);
  const lerp = (start: number, stop: number, fraction: number) => start + (stop - start) * fraction;
  // `desktopPageHorizontalPaddingForWidth`: 32 / 28 / 24 / 16.
  const pagePadding = (width: number) =>
    width >= 1440 ? 32 : width >= 1024 ? 28 : width >= 768 ? 24 : 16;

  const ultrawide = $derived(
    clamp(
      (viewportWidth / Math.max(viewportHeight, 1) - 16 / 9) / (32 / 9 - 16 / 9),
      0,
      1,
    ),
  );
  // `HomeSkeletonHero`: `containerWidth × 0.58 × 0.74`, capped at `760 × 0.74`.
  const skeletonLogoWidth = $derived(Math.min(viewportWidth * 0.58 * 0.74, 760 * 0.74));
  // `desktopHeroHeight`: the baseline `clamp(W × 0.56, 460, 640)`, towards the viewport height
  // (never below the baseline) as the window gets ultrawide.
  const heroBaselineHeight = $derived(clamp(viewportWidth * 0.56, 460, 640));
  const heroHeightPx = $derived(
    Math.round(lerp(heroBaselineHeight, Math.max(viewportHeight, heroBaselineHeight), ultrawide)),
  );
  // `homeCatalogPreviewLimitForWidth`: "View all" only when a row holds more than the posters that
  // fit in the width (at least 18) or has more pages (`canOpenCatalog`).
  const homeCatalogPreviewLimit = $derived(
    homeCatalogPreviewLimitForWidth(
      viewportWidth,
      pagePadding(viewportWidth),
      posterStyle?.widthDp ?? 126,
      posterStyle?.catalogLandscapeModeEnabled ?? false,
    ),
  );
  const heroBackdropHeightPx = $derived(Math.max(heroHeightPx, Math.round(viewportHeight)));
  // `HeroBackgroundLayers(desktopFrame)` + `scrollFade()`: the backdrop's scroll parallax, scale
  // and fade for the current `heroScrollOffsetPx`.
  const heroScrollMotion = $derived(
    heroBackdropScrollMotion(heroScrollOffset, heroHeight || heroHeightPx, heroBackdropHeightPx, ultrawide),
  );
  const heroBackdropStretchZoom = $derived(
    heroStretchZoom(heroStretchPx * (1 - ultrawide), heroBackdropHeightPx + Math.max(0, heroStretchPx)),
  );
  const heroStyle = $derived(
    [
      `--hero-height:${heroHeightPx}px`,
      `--hero-backdrop-height:${snapToDevicePixelsOnLinux(heroBackdropHeightPx)}px`,
      `--hero-stretch:${Math.max(0, heroStretchPx)}px`,
      `--hero-pad-x:${Math.round(lerp(pagePadding(viewportWidth), 120, ultrawide))}px`,
      `--hero-pad-bottom:${Math.round(lerp(40, 192, ultrawide))}px`,
    ].join(";"),
  );

  // `HomeHeroMetaLoadEffect` / `HomeHeroMetaRepository`: 400 ms after the hero items or settings
  // change, load the details of every hero item (genres, IMDb rating, runtime, status, age rating
  // and language) and, with MDBList ratings on the hero (`isActive && showOnHero`), its ratings.
  // Details fetch four at a time; stale generations are dropped.
  let showMdbListRatings = $state(false);
  let ratingOrder = $state<string[]>([]);
  let showOverallRatings = $state(true);
  let heroRatings = $state<Record<string, MetaExternalRating[]>>({});
  let heroDetails = $state<Record<string, MetaDetails>>({});
  let heroMetaGeneration = 0;

  // `MetaPreview.withHeroMeta`: details override each non-blank field; ratings replace the row.
  function withHeroMeta(slide: MetaPreview, details: MetaDetails | undefined): MetaPreview {
    if (!details) return slide;
    const nonBlank = (value: string | null | undefined) => value?.trim() || null;
    return {
      ...slide,
      genres: details.genres.length > 0 ? details.genres : slide.genres,
      imdbRating: nonBlank(details.imdbRating) ?? slide.imdbRating,
      runtime: nonBlank(details.runtime) ?? slide.runtime,
      status: nonBlank(details.status) ?? slide.status,
      ageRating: nonBlank(details.ageRating) ?? slide.ageRating,
      language: nonBlank(details.language) ?? slide.language,
    };
  }

  async function loadHeroMeta(items: MetaPreview[]) {
    const generation = ++heroMetaGeneration;
    await new Promise((resolve) => setTimeout(resolve, 400));
    if (generation !== heroMetaGeneration) return;
    let show = false;
    let showImdb = true;
    let order: string[] = [];
    try {
      const [settings, screen] = await Promise.all([mdblistSettingsGet(), metaScreenSettingsGet()]);
      show = settings.enabled && settings.showOnHero && (settings.apiKey.trim() !== "" || settings.accountScope !== null);
      showImdb = screen.showOverallRatings;
      order = settings.ratingOrder;
    } catch (failure) {
      console.warn("hero meta settings failed", failure);
    }
    if (generation !== heroMetaGeneration) return;
    showMdbListRatings = show;
    ratingOrder = order;
    showOverallRatings = showImdb;
    const keys = new Set(items.map((item) => `${item.type}:${item.id}`));
    heroRatings = Object.fromEntries(Object.entries(heroRatings).filter(([key]) => keys.has(key)));
    heroDetails = Object.fromEntries(Object.entries(heroDetails).filter(([key]) => keys.has(key)));
    let next = 0;
    const worker = async () => {
      while (generation === heroMetaGeneration) {
        const index = next++;
        const item = items[index];
        if (!item) return;
        const key = `${item.type}:${item.id}`;
        let meta: HomeHeroMeta | null = null;
        try {
          meta = await homeHeroMeta(item.id, item.type);
        } catch {
          meta = null;
        }
        if (generation !== heroMetaGeneration) return;
        if (meta?.details) heroDetails = { ...heroDetails, [key]: meta.details };
        heroRatings = { ...heroRatings, [key]: show ? (meta?.ratings ?? []) : [] };
      }
    };
    await Promise.all(Array.from({ length: Math.max(1, Math.min(4, items.length)) }, () => worker()));
  }

  $effect(() => {
    const items = heroSlides;
    void cloudRevision.settings;
    void loadHeroMeta(items);
  });

  // `HomeHeroMetaRows`: primary IMDb on the first row only for a movie without status badges;
  // MDBList ratings on the hero replace it and Overall Ratings hides the IMDb rating.
  function heroSlideMeta(slide: MetaPreview) {
    const cacheKey = `${slide.type}:${slide.id}`;
    const merged = withHeroMeta(slide, heroDetails[cacheKey]);
    const ratings = showMdbListRatings ? (heroRatings[cacheKey] ?? []) : [];
    const rawImdb = showOverallRatings ? merged.imdbRating?.trim() : null;
    const parsed = rawImdb && ratings.length === 0 ? Number.parseFloat(rawImdb) : Number.NaN;
    const imdbVal =
      Number.isFinite(parsed) && parsed > 0 ? (Math.round(parsed * 10) / 10).toFixed(1) : null;
    const typeLower = merged.type.trim().toLowerCase();
    const isSeries = typeLower === "series" || typeLower === "tv";
    const status = merged.status?.trim()
      ? localizedMediaStatusLabel(merged.status, isSeries).toUpperCase()
      : null;
    const badges = [merged.ageRating?.trim() || null, status].filter(
      (badge): badge is string => Boolean(badge),
    );
    const language = merged.language?.trim()?.toUpperCase() || null;
    const imdbPrimaryVal = !isSeries && badges.length === 0 ? imdbVal : null;
    const typeLabel =
      typeLower === "movie"
        ? t("media_movie")
        : typeLower === "series"
          ? t("media_series")
          : merged.type.charAt(0).toUpperCase() + merged.type.slice(1);
    return {
      logo: merged.logo,
      typeLabel,
      genre: merged.genres[0]?.trim() || null,
      runtime: formatRuntime(merged.runtime),
      release: merged.releaseInfo?.trim() ? formatReleaseDateForDisplay(merged.releaseInfo) : null,
      badges,
      language,
      imdbPrimary: imdbPrimaryVal,
      imdbSecondary: imdbPrimaryVal === null ? imdbVal : null,
      ratings,
    };
  }

  // `formatRuntimeForDisplay`: parse `parseRuntimeMinutes` forms, then `%dh %dm` / `%dh` / `%dm`.
  function formatRuntime(raw: string | null | undefined): string | null {
    const value = raw?.trim();
    if (!value) return null;
    let minutes: number | null = null;
    const colon = /^\s*(\d+)\s*:\s*(\d{1,2})\s*$/.exec(value);
    if (colon) minutes = Number(colon[1]) * 60 + Number(colon[2]);
    else {
      const hours = /(\d+)\s*h(?:ours?)?/i.exec(value);
      const mins = /(\d+)\s*m(?:in(?:ute)?s?)?/i.exec(value);
      if (hours || mins) minutes = Number(hours?.[1] ?? 0) * 60 + Number(mins?.[1] ?? 0);
      else if (/^\s*\d+\s*$/.test(value)) minutes = Number(value);
    }
    if (minutes === null) return value;
    if (minutes <= 0) return null;
    const h = Math.floor(minutes / 60);
    const m = minutes % 60;
    return h > 0 && m > 0
      ? t("details_runtime_hours_minutes", h, m)
      : h > 0
        ? t("details_runtime_hours_only", h)
        : t("details_runtime_minutes_only", m);
  }

  // Pulled addons or Home layout reload the rows (`HomeRepository` follows both).
  onCloudChange(["addons", "home", "servers"], () => void load());
  // `toHomeAddonSignals`: a manifest refresh started or ended (loading and error state).
  onCloudChange(["addonState"], () => void refreshAddonSignals());
  // A pulled settings blob may carry new Continue Watching preferences.
  onCloudChange(["settings"], () => void loadContinueWatching());

  // TST-31: the rows the profile gate loaded before Main (`warmProfileBoundRepositories`), for
  // Home's first render (`HomeScreen.kt:374-510`); Home's own loads replace them.
  const warmContinueWatching = takeWarmContinueWatching<ContinueWatchingRows>(session.profile);
  // Continue Watching follows the stored progress (`WatchProgressRepository.uiState`).
  let continueWatching = $state<ContinueWatchingItem[]>(warmContinueWatching?.rows.items ?? []);
  // `shuffleVisit`: one visit per Home screen mount, retained across refreshes and bumped
  // when the window becomes active again (ScreenActivityEffect). The gate's rows were shuffled
  // for this visit.
  let shuffleVisit = $state(warmContinueWatching?.visit ?? Date.now());
  // `splitUpcomingItems` and the preferences the rows were built with.
  let upcoming = $state<ContinueWatchingItem[]>(warmContinueWatching?.rows.upcoming ?? []);
  const hasContinueWatchingRows = $derived(continueWatching.length > 0 || upcoming.length > 0);
  function enrichCloudContinueWatching(item: ContinueWatchingItem): ContinueWatchingItem {
    if (item.parentMetaType.toLowerCase() !== "cloud") return item;
    const target = findCloudPlaybackTargetForProgress(
      item.parentMetaId,
      item.videoId,
      cloudLibraryState(),
    );
    if (!target) return item;
    const fileName = target.file.name.trim() || target.item.name.trim();
    if (!fileName) return item;
    const itemName = target.item.name.trim();
    return {
      ...item,
      title: fileName,
      pauseDescription:
        item.pauseDescription?.trim() ||
        (itemName && itemName !== fileName ? itemName : item.pauseDescription),
    };
  }
  const homeContinueWatching = $derived(continueWatching.map(enrichCloudContinueWatching));
  const homeUpcoming = $derived(upcoming.map(enrichCloudContinueWatching));
  let continueWatchingPreferences = $state<ContinueWatchingPreferences | null>(
    warmContinueWatching?.rows.preferences ?? null,
  );
  // `selectedContinueWatchingForActions` with its `selectedContinueWatchingZoomAnchor`.
  let continueWatchingActions = $state<{
    item: ContinueWatchingItem;
    anchor: PosterZoomAnchor;
    context: ContinueWatchingActionContext;
  } | null>(null);
  let continueWatchingActionsPending = false;

  /** `onContinueWatchingLongPress`: the overlay with the item's playback availability and the
   *  player's stream auto-play (`streamAutoPlayEnabled`, `PlaybackAvailability`). */
  async function openContinueWatchingActions(item: ContinueWatchingItem, anchor: PosterZoomAnchor) {
    if (continueWatchingActions || continueWatchingActionsPending) return;
    continueWatchingActionsPending = true;
    const cloud = isCloudContinueWatchingItem(item);
    const [availability, streamAutoPlayEnabled] = await Promise.all([
      cloud
        ? Promise.resolve({ canStream: false, canPlay: true })
        : playbackAvailability(
            item.parentMetaType,
            item.videoId,
            item.parentMetaId,
            item.parentMetaType,
            item.seasonNumber,
            item.episodeNumber,
          ).catch(() => ({ canStream: true, canPlay: true })),
      streamAutoPlaySettingsGet()
        .then(streamAutoPlayEffectivelyEnabled)
        .catch(() => false),
    ]);
    continueWatchingActionsPending = false;
    if (destroyed || continueWatchingActions) return;
    continueWatchingActions = {
      item,
      anchor,
      context: {
        streamAutoPlayEnabled,
        canStream: availability.canStream,
        canPlay: availability.canPlay,
        canMarkWatched: canMarkContinueWatchingWatched(item),
      },
    };
  }
  let continueWatchingDisintegrationRequest = $state<DisintegrationRequest<string> | null>(null);
  $effect(() =>
    continueWatchingDisintegrationRequests.subscribe((request) => {
      continueWatchingDisintegrationRequest = request;
    }),
  );

  // `localizedContinueWatchingSubtitle`.
  function continueWatchingSubtitle(item: ContinueWatchingItem): string {
    const base =
      item.seasonNumber !== null && item.episodeNumber !== null
        ? t("streams_episode_badge", item.seasonNumber, item.episodeNumber)
        : item.parentMetaType.toLowerCase() === "cloud"
          ? t("library_source_cloud")
          : t("media_movie");
    const title = item.episodeTitle?.trim();
    return title ? `${base} • ${title}` : base;
  }

  /** The Continue Watching overlay's actions (`MainAppContent.kt:2108-2155`). */
  function continueWatchingOverlayActions(
    item: ContinueWatchingItem,
    context: ContinueWatchingActionContext,
  ): PosterZoomAction[] {
    return continueWatchingActionIds(item, context).map((id): PosterZoomAction => {
      switch (id) {
        case "details":
          return { icon: "info", label: t("cw_action_go_to_details"), onSelected: () => onOpen(continueWatchingPreview(item)) };
        case "playManually":
          return { icon: "playArrow", label: t("play_manually"), onSelected: () => onPlayContinueWatching(item, false, true) };
        case "startFromBeginning":
          return {
            icon: "replay",
            label: t("cw_action_start_from_beginning"),
            onSelected: () => onPlayContinueWatching(item, true),
          };
        case "markWatched":
          return { icon: "checkCircle", label: t("hero_mark_watched"), onSelected: () => markContinueWatchingWatched(item) };
        case "remove":
          return {
            icon: "deleteOutline",
            label: t("cw_action_remove"),
            isDestructive: true,
            onSelected: () => removeContinueWatching(item),
          };
      }
    });
  }
  let continueWatchingGeneration = 0;
  // The load whose rows are on screen: 0 none yet, -1 the gate's rows.
  let continueWatchingShown = warmContinueWatching ? -1 : 0;
  // TST-31: Home's first frame and each change of the Continue Watching rows, in ms since the
  // page started (and the app's start in the log).
  const homeTiming = createUiTiming("home", 0);
  let continueWatchingSignature: string | null = null;
  function logContinueWatchingRows(items: ContinueWatchingItem[], more: ContinueWatchingItem[]) {
    const signature = [...items, ...more].map((item) => `${item.parentMetaId}:${item.videoId}`).join("|");
    if (signature === continueWatchingSignature) return;
    const first = continueWatchingSignature === null;
    continueWatchingSignature = signature;
    const count = items.length + more.length;
    requestAnimationFrame(() =>
      homeTiming(first ? "continue watching rows first shown" : "continue watching rows changed", count),
    );
  }
  onMount(() => {
    requestAnimationFrame(() => homeTiming("first frame", continueWatching.length + upcoming.length));
    if (warmContinueWatching) {
      logContinueWatchingRows(warmContinueWatching.rows.items, warmContinueWatching.rows.upcoming);
    }
  });
  let listening = $state(false);
  const online = $derived(networkStatus.condition === "Online");
  const stopProgressEvents: (() => void)[] = [];
  let destroyed = false;

  let premiereReloadTimer: ReturnType<typeof setTimeout> | undefined;
  let premiereRefreshTimer: ReturnType<typeof setTimeout> | undefined;
  let lastPremiereRefreshKey = "";
  async function checkPremieres() {
    try {
      const result = await calendarPremieresGet();
      if (destroyed) return;
      const key = result.refreshIds.join("\n");
      if (result.refreshIds.length === 0) {
        lastPremiereRefreshKey = "";
        return;
      }
      if (key !== lastPremiereRefreshKey) {
        lastPremiereRefreshKey = key;
        void calendarRefresh(result.refreshIds);
      }
    } catch (failure) {
      console.warn("calendar premieres failed", failure);
    }
  }
  function schedulePremiereCheck(delay = 500) {
    clearTimeout(premiereRefreshTimer);
    premiereRefreshTimer = setTimeout(() => void checkPremieres(), delay);
  }
  function schedulePremieres(delay = 5000) {
    clearTimeout(premiereRefreshTimer);
    premiereRefreshTimer = setTimeout(() => void checkPremieres(), delay);
  }

  async function loadContinueWatching(refresh = false) {
    const current = ++continueWatchingGeneration;
    try {
      const rows = await continueWatchingItems(refresh, online, shuffleVisit);
      if (destroyed) return;
      const latest = continueWatchingGeneration;
      if (!shouldShowContinueWatching(current, latest, continueWatchingShown)) return;
      continueWatchingShown = current;
      continueWatching = rows.items;
      upcoming = rows.upcoming;
      logContinueWatchingRows(rows.items, rows.upcoming);
      clearTimeout(premiereReloadTimer);
      if (rows.premiereNextChangeMs !== null) {
        const delay = Math.min(Math.max(rows.premiereNextChangeMs - Date.now() + 1000, 1000), 6 * 60 * 60 * 1000);
        premiereReloadTimer = setTimeout(() => void loadContinueWatching(), delay);
      }
      continueWatchingPreferences = rows.preferences;
      if (
        [...rows.items, ...rows.upcoming].some(
          (item) => item.parentMetaType.toLowerCase() === "cloud",
        )
      ) {
        void ensureCloudLibraryLoaded();
      }
    } catch (failure) {
      console.warn("continue watching failed", failure);
    }
  }

  /** `ContinueWatchingItem` → the details route (`DetailRoute(type, id, title)`). */
  function continueWatchingPreview(item: ContinueWatchingItem): MetaPreview {
    const preview: MetaPreview = {
      id: item.parentMetaId,
      type: item.parentMetaType,
      name: item.title,
      poster: item.poster,
      banner: item.background,
      logo: item.logo,
      posterShape: "poster",
      description: null,
      releaseInfo: null,
      rawReleaseDate: null,
      imdbRating: null,
      genres: [],
      landscapePoster: null,
      runtime: null,
      status: null,
      ageRating: null,
      language: null,
      popularity: null,
    };
    const focus = episodeFocusFromContinueWatching(item);
    if (focus) (preview as MetaPreview & { episodeFocus?: typeof focus }).episodeFocus = focus;
    return preview;
  }

  /** `onContinueWatchingClick`: the details page when `clickAction.opensDetails`, otherwise
   *  the streams. */
  function openContinueWatching(item: ContinueWatchingItem) {
    if (
      item.parentMetaType.toLowerCase() !== "cloud" &&
      continueWatchingOpensDetails(continueWatchingPreferences?.click_action ?? "STREAM", item)
    ) {
      onOpen(continueWatchingPreview(item));
    } else {
      onPlayContinueWatching(item, false);
    }
  }

  function removeContinueWatching(item: ContinueWatchingItem) {
    const request = continueWatchingDisintegrationRequests.arm(continueWatchingItemKey(item));
    void watchProgressRemove(item.parentMetaId, item.isNextUp).catch((failure) => {
      continueWatchingDisintegrationRequests.cancel(request);
      console.warn("remove progress failed", failure);
    });
  }

  function markContinueWatchingWatched(item: ContinueWatchingItem) {
    const request = continueWatchingDisintegrationRequests.arm(continueWatchingItemKey(item));
    void continueWatchingMarkWatched(item.parentMetaId, item.videoId).catch((failure) => {
      continueWatchingDisintegrationRequests.cancel(request);
      console.warn("mark watched failed", failure);
    });
  }

  onMount(() => {
    void listen<{ isRefreshing?: boolean }>("calendar-changed", (event) => {
      // The calendar also reports a running refresh and each saved batch (CNT-03); Home
      // reloads once the refresh ends.
      if (event.payload?.isRefreshing) return;
      void loadContinueWatching();
      schedulePremiereCheck(500);
    }).then((stop) => {
      if (destroyed) stop();
      else stopProgressEvents.push(stop);
    });
    for (const event of ["watch-progress", "watched", "library-changed", "cloud-sync"]) {
      void listen(event, () => schedulePremiereCheck(500)).then((stop) => {
        if (destroyed) stop();
        else stopProgressEvents.push(stop);
      });
    }
    const subscriptions = [EVENT_WATCH_PROGRESS, EVENT_WATCHED].map(async (event) => {
      const stop = await listen(event, () => void loadContinueWatching());
      if (destroyed) stop();
      else stopProgressEvents.push(stop);
    });
    void Promise.allSettled(subscriptions).then(() => {
      if (!destroyed) listening = true;
    });
    void listen<CollectionItem[]>(EVENT_COLLECTIONS_CHANGED, (ev) => {
      void applyCollections(ev.payload);
    }).then((stop) => {
      if (destroyed) stop();
      else stopCollectionsEvent = stop;
    });
  });

  $effect(() => {
    void cloudRevision.addons;
    if (listening) void loadContinueWatching(true);
  });

  onMount(() => void load());
  onMount(() => {
    schedulePremieres(5000);
    return () => clearTimeout(premiereRefreshTimer);
  });
  onMount(() => {
    let hidden = document.visibilityState === "hidden";
    const bump = () => {
      shuffleVisit += 1;
      void loadContinueWatching();
    };
    const onVisibility = () => {
      const nowHidden = document.visibilityState === "hidden";
      if (!nowHidden && hidden) bump();
      hidden = nowHidden;
    };
    window.addEventListener("focus", bump);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", bump);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  });
  // `WatchProgressSourceCoordinator.ensureStarted()` in `HomeScreen`.
  onMount(() => {
    void watchSourceEnsureStarted().catch(() => undefined);
  });
  onMount(() => {
    const update = () => {
      viewportWidth = homeWidth || window.innerWidth;
      viewportHeight = window.innerHeight;
      updateRowsTop();
    };
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  });
  onDestroy(() => {
    destroyed = true;
    clearTimeout(premiereReloadTimer);
    clearTimeout(premiereRefreshTimer);
    clearTimeout(prefetchTimer);
    stopProgressEvents.forEach((stop) => stop());
    stopCollectionsEvent?.();
  });

  function serverDefinitionsList(definitions: Awaited<ReturnType<typeof serversHomeDefinitions>>) {
    return definitions.map((definition) => ({
      key: definition.key,
      defaultTitle: definition.resume
        ? `${definition.connectionName} · ${t("servers_resume_row")}`
        : definition.defaultTitle,
      addonName: definition.addonName,
      manifestUrl: definition.manifestUrl,
      owner: definition.owner,
      catalog: definition.catalog as AddonCatalog,
      server: true,
    }));
  }

  function sameSettings(left: HomeCatalogSettings, right: HomeCatalogSettings): boolean {
    return JSON.stringify(left) === JSON.stringify(right);
  }

  async function applyCollections(nextCollections: CollectionItem[]) {
    homeCollections = nextCollections;
    if (!catalogSettings) return;
    const previous = catalogSettings;
    const normalized = normalizeHomeCatalogSettings(
      previous,
      catalogDefinitions,
      buildCollectionDefinitions(nextCollections),
    );
    catalogSettings = normalized;
    if (!sameSettings(normalized, previous)) await saveNormalizedSettings();
  }

  // `HomeCatalogSettingsRepository` normalizes its one live copy, so `syncCatalogs` and
  // `syncCollections` never write an old layout and never push. The Home here holds a copy read
  // earlier, and the start-up pull can store the account's layout meanwhile (the collections pull
  // runs beside the Home layout pull). `normalizeStoredLayout` normalizes the newest stored copy,
  // writes it only if that copy is still the stored one and keeps it on this device (LAY-01,
  // LAY-02); one write at a time, for the profile this Home shows (LAY-03).
  let settingsWrites: Promise<void> = Promise.resolve();
  let settingsWriteToken = 0;
  let layoutProfile: number | null = null;

  function saveNormalizedSettings(): Promise<void> {
    const token = ++settingsWriteToken;
    settingsWrites = settingsWrites.then(async () => {
      if (destroyed) return;
      try {
        const stored = await normalizeStoredLayout(
          homeLayoutBackend,
          (settings) =>
            normalizeHomeCatalogSettings(
              settings,
              catalogDefinitions,
              buildCollectionDefinitions(homeCollections),
            ),
          layoutProfile,
        );
        if (stored && !destroyed && token === settingsWriteToken) catalogSettings = stored.settings;
      } catch (failure) {
        console.warn("home settings normalize save failed", failure);
      }
    });
    return settingsWrites;
  }

  /** `HomeCatalogDefinition`: one addon or server catalog the Home can load. */
  interface HomeLoadDefinition {
    key: string;
    defaultTitle: string;
    catalogName: string;
    addonName: string;
    manifestUrl: string;
    owner: string;
    catalog: AddonCatalog;
    /** `HomeCatalogDefinition.genre`: the required genre's default, sent with Home requests. */
    genre: string | null;
    server: boolean;
    cacheKey: string;
  }
  /** `HomeRepository.cachedSections`: the fetched rows by cache key, kept across reloads. */
  let cachedSections = new Map<string, HomeRowSection<MetaPreview>>();
  let currentDefinitions: HomeLoadDefinition[] = [];
  let activeRequestKey: string | null = null;
  let loadedRequestKey: string | null = null;
  let lastErrorMessage: string | null = null;
  let setupGeneration = 0;
  let activeLoad = 0;
  /** `currentRequestKey`: the sorted cache keys of the last refresh, the hero shuffle seed. */
  let currentRequestKey: string | null = null;
  let cachedCollectionHeroItems: MetaPreview[] = [];
  let collectionHeroRequestKey: string | null = null;
  let collectionHeroGeneration = 0;
  let lastPublishedCatalogHeroEmpty = true;

  function localizedCatalogType(type: string): string {
    const typeLower = type.trim().toLowerCase();
    return typeLower === "movie"
      ? t("media_movies")
      : typeLower === "series"
        ? t("media_series")
        : typeLower === "anime"
          ? t("media_anime")
          : typeLower === "channel"
            ? t("media_channels")
            : typeLower === "tv"
              ? t("media_tv")
              : type.charAt(0).toUpperCase() + type.slice(1);
  }

  function sectionTitle(definition: HomeLoadDefinition, settings: HomeCatalogSettings): string {
    if (definition.server) return definition.defaultTitle;
    const baseName = definition.catalogName.trim() || definition.addonName;
    const typeLabel = localizedCatalogType(definition.catalog.type);
    return settings.showCatalogType && typeLabel
      ? t("home_catalog_default_title", baseName, typeLabel)
      : baseName;
  }

  /** `withPosterOverlay().withReleaseFilter()` on one cached section. */
  function presentedItems(items: MetaPreview[], settings: HomeCatalogSettings): MetaPreview[] {
    const withPosters = customPosterMetas(items, "home");
    return settings.hideUnreleasedContent ? filterReleasedItems(withPosters) : withPosters;
  }

  function setHeroSlides(next: MetaPreview[]) {
    // `if (_uiState.value != nextState)`: the same items keep the banner where it is.
    if (JSON.stringify(next) === JSON.stringify(heroSlides)) return;
    heroSlides = next;
    stopHeroAnim();
    heroIndex = 0;
    heroPagerPos = 0;
  }

  /**
   * `publishCurrentState`: the enabled rows in the stored order from the cached sections, the
   * first catalog error when no row is left, and the hero once its sources have answered.
   */
  function publishCurrentState(
    isLoading: boolean,
    heroSourcesResolved = !isLoading,
    keepHeroItems = false,
  ) {
    const settings = catalogSettings;
    loading = isLoading;
    if (!settings) return;
    const preferenceByKey = new Map(settings.items.map((item) => [item.key, item]));
    const sections: Shelf[] = [];
    const ordered = currentDefinitions
      .map((definition, index) => ({ definition, index }))
      .sort(
        (left, right) =>
          (preferenceByKey.get(left.definition.key)?.order ?? Number.MAX_SAFE_INTEGER) -
            (preferenceByKey.get(right.definition.key)?.order ?? Number.MAX_SAFE_INTEGER) ||
          left.index - right.index,
      )
      .map((entry) => entry.definition);
    for (const definition of ordered) {
      const preference = preferenceByKey.get(definition.key);
      if (preference?.enabled === false) continue;
      const cached = cachedSections.get(definition.cacheKey);
      if (!cached) continue;
      const items = presentedItems(cached.items, settings);
      if (items.length === 0) continue;
      sections.push({
        key: definition.key,
        title: preference?.customTitle.trim() || sectionTitle(definition, settings),
        addon: definition.addonName,
        manifestUrl: definition.manifestUrl,
        catalog: definition.catalog,
        items,
        availableItemCount: cached.availableItemCount,
        hasMore: cached.hasMore,
      });
    }
    shelves = sections;
    firstCatalogError = sections.length === 0 ? lastErrorMessage : null;
    if (settings.heroEnabled && !heroSourcesResolved) return;
    // `catalogHeroItems`: every loaded definition whose `heroSourceEnabled` is not off, its row
    // shown or not, shuffled with the request key; else the collection fallback.
    const catalogHero = settings.heroEnabled
      ? catalogHeroItems(
          currentDefinitions
            .filter((definition) => preferenceByKey.get(definition.key)?.heroSourceEnabled !== false)
            .flatMap((definition) => {
              const cached = cachedSections.get(definition.cacheKey);
              return cached ? [presentedItems(cached.items, settings)] : [];
            }),
          currentRequestKey,
        )
      : [];
    lastPublishedCatalogHeroEmpty = settings.heroEnabled && catalogHero.length === 0;
    if (!settings.heroEnabled) {
      setHeroSlides([]);
      return;
    }
    if (keepHeroItems && heroSlides.length > 0) return;
    setHeroSlides(catalogHero.length > 0 ? catalogHero : cachedCollectionHeroItems);
  }

  /** `enabledCollectionsForHero`: shown collections with folders, in the stored order. */
  function enabledCollectionsForHero(settings: HomeCatalogSettings): CollectionItem[] {
    const preferenceByKey = new Map(settings.items.map((item) => [item.key, item]));
    return homeCollections
      .map((collection, index) => ({ collection, index }))
      .filter(
        ({ collection }) =>
          collection.folders.length > 0 &&
          preferenceByKey.get(`collection_${collection.id}`)?.enabled !== false,
      )
      .sort(
        (left, right) =>
          (preferenceByKey.get(`collection_${left.collection.id}`)?.order ?? Number.MAX_SAFE_INTEGER) -
            (preferenceByKey.get(`collection_${right.collection.id}`)?.order ?? Number.MAX_SAFE_INTEGER) ||
          left.index - right.index,
      )
      .map(({ collection }) => collection);
  }

  /** `collectionHeroRequestKey`: what the collection fallback depends on. */
  function collectionHeroKey(
    collections: CollectionItem[],
    addons: ManagedAddon[],
    settings: HomeCatalogSettings,
    requestKey: string | null,
  ): string {
    const preferenceByKey = new Map(settings.items.map((item) => [item.key, item]));
    let key = `${requestKey ?? ""}|hideUnreleased=${settings.hideUnreleasedContent}|collections=`;
    for (const collection of collections) {
      const order = preferenceByKey.get(`collection_${collection.id}`)?.order ?? 2147483647;
      key += `${collection.id}:${order}:`;
      for (const folder of collection.folders) {
        key += `${folder.id}[${resolvedSources(folder).map((source) => `${catalogRouteKey(source)},`).join("")}]`;
      }
      key += ";";
    }
    key += "|addons=";
    for (const addon of addons) {
      key += `${addon.manifest?.id ?? ""}:${addon.manifestUrl}:${addon.manifest?.catalogs.length ?? 0};`;
    }
    return key;
  }

  /**
   * `ensureCollectionHeroFallback`: with hero sources but no catalog hero item, the first six
   * folder sources of the shown collections fill the hero (eight items each, round-robin).
   */
  async function ensureCollectionHeroFallback(addons: ManagedAddon[], refreshSources: boolean) {
    if (!lastPublishedCatalogHeroEmpty) return;
    const settings = catalogSettings;
    if (!settings?.heroEnabled) return;
    const collections = enabledCollectionsForHero(settings);
    if (collections.length === 0) {
      cachedCollectionHeroItems = [];
      collectionHeroRequestKey = null;
      return;
    }
    const nextKey = collectionHeroKey(collections, addons, settings, currentRequestKey);
    if (!refreshSources && collectionHeroRequestKey === nextKey) return;
    const generation = ++collectionHeroGeneration;
    collectionHeroRequestKey = nextKey;
    cachedCollectionHeroItems = [];
    publishCurrentState(loading);
    const sources = collections
      .flatMap((collection) => collection.folders)
      .flatMap((folder) => resolvedSources(folder))
      .slice(0, HOME_COLLECTION_HERO_SOURCE_LIMIT);
    const results = await Promise.all(
      sources.map(async (source) => {
        if (isDirectSource(source)) {
          // `TmdbCollectionSourceResolver` / `TraktPublicListSourceResolver.resolve(page = 1)`:
          // the whole first page, not cut to eight like an addon catalog.
          try {
            const page = await collectionSourcePage(source, 1);
            return settings.hideUnreleasedContent ? filterReleasedItems(page.items) : page.items;
          } catch {
            return [];
          }
        }
        const catalogSource = addonCatalogSource(source);
        if (!catalogSource) return [];
        const resolved = findCollectionCatalog(addons, catalogSource);
        if (!resolved) return [];
        // `HomeRepository.kt:576-578`: the source's genre, else the catalog's required default.
        const genre = catalogSource.genre?.trim()
          ? catalogSource.genre
          : requiredGenreDefault(resolved.catalog);
        if (!canBeRequestedWith(resolved.catalog, genre)) return [];
        try {
          const page = await catalogFetch({
            manifestUrl: resolved.addon.manifestUrl,
            kind: catalogSource.type,
            catalogId: catalogSource.catalogId,
            genre,
            skip: null,
            requestId: `home-collection-hero:${catalogRouteKey(source)}`,
          });
          const items = page.items.slice(0, HOME_COLLECTION_HERO_SOURCE_ITEM_LIMIT);
          return settings.hideUnreleasedContent ? filterReleasedItems(items) : items;
        } catch {
          return [];
        }
      }),
    );
    if (generation !== collectionHeroGeneration || destroyed) return;
    cachedCollectionHeroItems = collectionHeroItems(results, nextKey);
    publishCurrentState(loading);
  }

  /**
   * `toRow`: the first page of one catalog, cut to the 64 items of a desktop row, with where the
   * row continues (`desktopRowContinuation`); a failure keeps its message, a cancel nothing.
   */
  async function fetchSection(
    definition: HomeLoadDefinition,
  ): Promise<
    | { section: HomeRowSection<MetaPreview>; continuation: DesktopRowContinuation | null }
    | { failure: string }
    | null
  > {
    try {
      const page = await catalogFetch({
        manifestUrl: definition.manifestUrl,
        kind: definition.catalog.type,
        catalogId: definition.catalog.id,
        genre: definition.genre,
        skip: 0,
        requestId: `home:${definition.key}`,
      });
      const nextSkip = pageNextSkip(0, page.rawItemCount);
      if (definition.server) {
        // `toServerSection`: one page, no continuation.
        return {
          section: { items: page.items, availableItemCount: page.rawItemCount, hasMore: nextSkip !== null },
          continuation: null,
        };
      }
      const supportsPagination = catalogSupportsPagination(definition.catalog);
      const items = page.items.slice(0, DESKTOP_HOME_ROW_ITEM_LIMIT);
      if (items.length === 0) {
        return { section: { items: [], availableItemCount: 0, hasMore: false }, continuation: null };
      }
      return {
        section: {
          items,
          availableItemCount: page.rawItemCount,
          hasMore: supportsPagination && nextSkip !== null,
        },
        continuation: desktopRowContinuation(
          supportsPagination,
          { rawItemCount: page.rawItemCount, nextSkip },
          items.length,
        ),
      };
    } catch (failure) {
      if (isCancelledFailure(failure)) return null;
      console.warn("catalog failed", definition.addonName, definition.catalog.id, failure);
      return { failure: serverFailureText(failure) ?? String(failure) };
    }
  }

  /** The manifest loading and error parts of `toHomeAddonSignals`. */
  function applyAddonSignals(addons: ManagedAddon[]) {
    addonManifestsLoading = addons.some((addon) => addon.isRefreshing);
    const failedManifests = addons.filter(
      (addon) => addon.enabled && !addon.manifest && addon.errorMessage,
    );
    manifestError = failedManifests[0]?.errorMessage ?? null;
    failedManifestUrls = failedManifests.map((addon) => addon.manifestUrl);
  }

  async function refreshAddonSignals() {
    try {
      const addons = await addonList();
      if (!destroyed) applyAddonSignals(addons);
    } catch {
      // The next load reads them again.
    }
  }

  /**
   * `HomeRepository.refresh`. The rows already loaded stay on screen while a reload runs; the same
   * catalogs only publish again unless `force`; up to four catalogs load at a time and the rows
   * are published as they arrive (the first rows together, then every eight, and once the hero
   * sources answered).
   */
  async function load(force = false) {
    const generation = ++setupGeneration;
    // TST-28: whether Home fetched its catalogs or kept the loaded rows, and how long it took.
    const timing = createUiTiming("home catalogs");
    error = "";
    let setup;
    try {
      setup = await Promise.all([
        addonList(),
        homeLayoutBackend.read(),
        collectionsList(),
        ensureCustomPosterLoaded(),
        serversHomeDefinitions(),
      ]);
    } catch (failure) {
      if (generation === setupGeneration && !destroyed) {
        error = String(failure);
        loading = false;
      }
      return;
    }
    if (generation !== setupGeneration || destroyed) return;
    const [addons, layout, collectionsNow, , serverDefs] = setup;
    const settings = layout.settings;
    layoutProfile = layout.profile;
    homeCollections = collectionsNow;
    const active = addons.filter((addon) => addon.enabled && addon.manifest);
    hasAddons = active.length > 0;
    applyAddonSignals(addons);

    const seenKeys = new Set<string>();
    const addonDefinitions: HomeLoadDefinition[] = [];
    for (const addon of active) {
      const manifest = addon.manifest!;
      for (const catalog of manifest.catalogs.filter(shouldShowOnHome)) {
        const key = `${manifest.id}:${catalog.type}:${catalog.id}`;
        // `distinctBy(HomeCatalogDefinition::key)`.
        if (seenKeys.has(key)) continue;
        seenKeys.add(key);
        addonDefinitions.push({
          key,
          defaultTitle: catalogDefaultTitle(catalog.name, catalog.type),
          catalogName: catalog.name ?? "",
          addonName: addonDisplayTitle(addon, t("generic_addon")),
          manifestUrl: manifest.transportUrl,
          owner: manifest.transportUrl,
          catalog,
          genre: requiredGenreDefault(catalog),
          server: false,
          cacheKey: homeCatalogCacheKey(
            key,
            homeCatalogDescriptorSignature(addon.manifestUrl, manifest, catalog),
          ),
        });
      }
    }
    const serverRows: HomeLoadDefinition[] = serverDefinitionsList(serverDefs).map((definition) => ({
      ...definition,
      catalogName: definition.catalog.name ?? "",
      genre: null,
      cacheKey: homeCatalogCacheKey(definition.key, ""),
    }));
    hasServerLibraries = serverRows.length > 0;
    const requests = [...addonDefinitions, ...serverRows];
    catalogDefinitions = requests.map((definition) => ({
      key: definition.key,
      defaultTitle: definition.defaultTitle,
      addonName: definition.addonName,
      owner: definition.owner,
    }));
    const normalizedSettings = normalizeHomeCatalogSettings(
      settings,
      catalogDefinitions,
      buildCollectionDefinitions(collectionsNow),
    );
    catalogSettings = normalizedSettings;
    if (!sameSettings(normalizedSettings, settings)) void saveNormalizedSettings();

    currentDefinitions = requests;
    const requestCacheKeys = new Set(requests.map((definition) => definition.cacheKey));
    cachedSections = new Map([...cachedSections].filter(([cacheKey]) => requestCacheKeys.has(cacheKey)));
    const requestKey = homeCatalogRequestKey([...requestCacheKeys]);
    currentRequestKey = requestKey;
    if (!force && activeRequestKey === requestKey && loading) {
      timing("same catalogs already loading", requests.length);
      return;
    }
    if (!force && loadedRequestKey === requestKey && !loading) {
      // Same catalogs as the rows already loaded: show the new settings without fetching again
      // (`applyCurrentSettings`, which also re-checks the collection hero fallback).
      timing("rows reused for the same catalogs", requests.length);
      publishCurrentState(false);
      void ensureCollectionHeroFallback(active, false);
      return;
    }
    timing(
      force
        ? "fetching on refresh"
        : loadedRequestKey === null && activeRequestKey === null
          ? "fetching on first load"
          : "fetching for changed catalogs",
      requests.length,
    );
    loadedRequestKey = null;
    activeRequestKey = requestKey;
    const loadToken = ++activeLoad;

    if (requests.length === 0) {
      activeRequestKey = null;
      cachedSections = new Map();
      lastErrorMessage = null;
      publishCurrentState(false);
      void ensureCollectionHeroFallback(active, true);
      return;
    }

    loading = true;
    firstCatalogError = null;
    const preferenceByKey = new Map(normalizedSettings.items.map((item) => [item.key, item]));
    const prioritized = prioritizeHomeDefinitions(
      requests,
      preferenceByKey,
      normalizedSettings.heroEnabled,
    );
    const heroSourceKeys = new Set(
      prioritized
        .filter(
          (definition) =>
            normalizedSettings.heroEnabled &&
            preferenceByKey.get(definition.key)?.heroSourceEnabled !== false,
        )
        .map((definition) => definition.cacheKey),
    );
    const firstRowKeys = prioritized
      .slice(0, HOME_CATALOG_FETCH_BATCH_SIZE)
      .map((definition) => definition.cacheKey);
    const loadedSections = new Map(cachedSections);
    const desktopContinuations = new Map<string, DesktopRowContinuation>();
    const attempted = new Set<string>();
    let firstErrorMessage: string | null = null;
    let firstRowsPublished = false;
    let heroSourcesPublished = false;
    let finishedSincePublish = 0;

    await forEachWithSlots(prioritized, HOME_CATALOG_FETCH_BATCH_SIZE, async (definition) => {
      if (activeLoad !== loadToken || activeRequestKey !== requestKey || destroyed) return;
      const result = await fetchSection(definition);
      if (activeLoad !== loadToken || activeRequestKey !== requestKey || destroyed) return;
      if (result && "section" in result) {
        const cacheKey = definition.cacheKey;
        const earlier = loadedSections.get(cacheKey);
        if (!force && earlier && rowContinuesWith(earlier, result.section)) {
          // An earlier load already completed this row: keep it instead of one page.
          desktopContinuations.delete(cacheKey);
        } else {
          loadedSections.set(cacheKey, result.section);
          if (result.continuation) desktopContinuations.set(cacheKey, result.continuation);
          else desktopContinuations.delete(cacheKey);
        }
      }
      if (firstErrorMessage === null && result && "failure" in result) firstErrorMessage = result.failure;
      attempted.add(definition.cacheKey);
      finishedSincePublish += 1;
      const heroSourcesResolved = [...heroSourceKeys].every((key) => attempted.has(key));
      const firstRowsReady = firstRowKeys.every((key) => attempted.has(key));
      cachedSections = new Map(loadedSections);
      lastErrorMessage = firstErrorMessage;
      if (
        shouldPublishHomeRows({
          firstRowsReady,
          firstRowsPublished,
          finishedSincePublish,
          heroSourcesResolved,
          heroSourcesPublished,
        })
      ) {
        if (!firstRowsPublished) timing("first rows shown", loadedSections.size);
        publishCurrentState(true, heroSourcesResolved);
        heroSourcesPublished = heroSourcesResolved;
        firstRowsPublished = true;
        finishedSincePublish = 0;
      }
    });
    if (activeLoad !== loadToken || activeRequestKey !== requestKey || destroyed) return;
    cachedSections = new Map(loadedSections);
    lastErrorMessage = firstErrorMessage;
    activeRequestKey = null;
    loadedRequestKey = requestKey;
    timing("catalogs done", attempted.size);
    publishCurrentState(false);
    void ensureCollectionHeroFallback(active, true);
    if (desktopContinuations.size > 0) {
      void completeDesktopRows(prioritized, desktopContinuations, requestKey, loadToken);
    }
  }

  /**
   * `completeDesktopRows`: once the Home is shown, the rows shown with their first page only load
   * their next pages, four rows at a time, publishing after each batch without reshuffling the
   * hero; a newer Home load stops it.
   */
  async function completeDesktopRows(
    definitions: HomeLoadDefinition[],
    continuations: Map<string, DesktopRowContinuation>,
    requestKey: string,
    loadToken: number,
  ) {
    const pending = definitions.flatMap((definition) => {
      const continuation = continuations.get(definition.cacheKey);
      return continuation ? [{ definition, continuation }] : [];
    });
    for (let start = 0; start < pending.length; start += HOME_CATALOG_FETCH_BATCH_SIZE) {
      if (activeLoad !== loadToken || currentRequestKey !== requestKey || destroyed) return;
      const batch = pending.slice(start, start + HOME_CATALOG_FETCH_BATCH_SIZE);
      const pages = await Promise.all(
        batch.map(async ({ definition, continuation }) => {
          const loadedItemCount = cachedSections.get(definition.cacheKey)?.items.length;
          if (loadedItemCount === undefined) return null;
          try {
            const page = await fetchDesktopRowRest(continuation, loadedItemCount, async (skip, maxItems) => {
              const next = await catalogFetch({
                manifestUrl: definition.manifestUrl,
                kind: definition.catalog.type,
                catalogId: definition.catalog.id,
                genre: definition.genre,
                skip,
                requestId: `home-rest:${definition.key}:${skip}`,
              });
              return {
                items: next.items.slice(0, maxItems),
                rawItemCount: next.rawItemCount,
                nextSkip: pageNextSkip(skip, next.rawItemCount),
              };
            });
            return { cacheKey: definition.cacheKey, continuation, page };
          } catch {
            return null;
          }
        }),
      );
      if (activeLoad !== loadToken || currentRequestKey !== requestKey || destroyed) return;
      const updated = new Map(cachedSections);
      let changed = false;
      for (const entry of pages) {
        if (!entry) continue;
        const section = updated.get(entry.cacheKey);
        if (!section) continue;
        const extended = extendedRowSection(section, entry.page, entry.continuation);
        if (
          extended.items.length !== section.items.length ||
          extended.availableItemCount !== section.availableItemCount ||
          extended.hasMore !== section.hasMore
        ) {
          updated.set(entry.cacheKey, extended);
          changed = true;
        }
      }
      if (changed) {
        cachedSections = updated;
        // The hero was picked when the Home appeared; growing rows must not reshuffle it.
        publishCurrentState(false, true, true);
      }
    }
  }

  // `NetworkStatusRepository.requestRefresh(force = true)` plus `AddonRepository.refreshAll()` or
  // `HomeRepository.refresh(…, force = true)`.
  async function retryHome() {
    requestNetworkRefresh(true);
    if (!hasAddons && manifestError) {
      await Promise.allSettled(failedManifestUrls.map((url) => addonRefresh(url)));
    }
    await load(true);
  }

  // `HomeScreen.kt:225-240`: remember an offline condition observed by the active Home screen,
  // then force a `HomeRepository.refresh(enabledAddons, force = true)` when it returns Online.
  async function refreshHomeAfterReconnect() {
    console.debug("[Home] network returned Online: refreshing catalogs/hero");
    if (!hasAddons && manifestError) {
      await Promise.allSettled(failedManifestUrls.map((url) => addonRefresh(url)));
    }
    await load(true);
  }
  let observedOfflineState = false;
  $effect(() => {
    if (!screenActive) return;
    const condition = networkStatus.condition;
    if (condition === "NoInternet" || condition === "ServersUnreachable") {
      if (!observedOfflineState) {
        console.debug("[Home] observed offline condition", condition);
      }
      observedOfflineState = true;
      return;
    }
    if (condition !== "Online" || !observedOfflineState) return;
    console.debug("[Home] observed Online transition, clearing observedOfflineState");
    observedOfflineState = false;
    void refreshHomeAfterReconnect();
  });

  /** `onFolderClick`: the folder title, or the Collections title when it is blank. */
  function openCollectionFolder(collection: CollectionItem, folder: CollectionFolder) {
    onOpenFolder({
      collectionId: collection.id,
      folderId: folder.id,
      title: folder.title.trim() ? folder.title : t("collections_header"),
    });
  }

  function selectSlide(index: number) {
    const len = heroSlides.length;
    if (len <= 1) return;
    const curPage = Math.round(heroPagerPos);
    const curIdx = wrapSlideIndex(curPage, len);
    if (index === curIdx) return;
    let delta = index - curIdx;
    if (delta > len / 2) delta -= len;
    if (delta < -len / 2) delta += len;
    animateHeroTo(curPage + delta, 460);
  }
</script>

{#snippet continueWatchingSection()}
  <!-- `homeContinueWatchingSections`: between the hero and the catalog rows, hidden with
       `isVisible` off; the Upcoming row follows with `SPLIT_UPCOMING`. -->
  {#if continueWatchingPreferences?.isVisible ?? true}
    {#each [{ items: homeContinueWatching, title: t("compose_settings_page_continue_watching") }, { items: homeUpcoming, title: t("upcoming_section_title") }] as row (row.title)}
      <HomeContinueWatchingSection
        items={customPosterContinueWatchingItems(row.items, "continue_watching")}
        style={continueWatchingPreferences?.style ?? "Card"}
        title={row.title}
        useEpisodeThumbnails={continueWatchingPreferences?.use_episode_thumbnails_in_cw ?? true}
        blurNextUp={continueWatchingPreferences?.blur_continue_watching_next_up ?? false}
        {posterStyle}
        padX={pagePadding(viewportWidth)}
        {viewportWidth}
        onItemClick={openContinueWatching}
        onItemLongPress={(item, anchor) => void openContinueWatchingActions(item, anchor)}
        disintegrationRequest={continueWatchingDisintegrationRequest}
      />
    {/each}
  {/if}
{/snippet}

{#if continueWatchingActions}
  {@const { item, anchor, context } = continueWatchingActions}
  {#key continueWatchingActions}
    <NuvioPosterZoomActionOverlay
      title={item.title}
      subtitle={continueWatchingSubtitle(item)}
      {anchor}
      actions={continueWatchingOverlayActions(item, context)}
      onDismissed={() => (continueWatchingActions = null)}
    />
  {/key}
{/if}

<!-- `effectiveTopPadding`: none above the hero; otherwise `topChromePadding`, or the screen's
     10 dp top with the sidebar. -->
<HomeBackdrop
  items={heroSlides}
  mode={posterStyle?.homeBackgroundMode ?? BACKGROUND_MODES[0].mode}
  page={heroPagerPos}
  progress={heroPagerPos - Math.floor(heroPagerPos)}
      atTop={pageScrollY <= 0}
  onColor={(color) => (heroFadeColor = color ? `rgb(${Math.round(color.r)}, ${Math.round(color.g)}, ${Math.round(color.b)})` : null)}
/>

<section
  class="home"
  bind:this={homeRoot}
  use:desktopVerticalDragScroll={{
    scroller: "window",
    connection: () => (screenActive && showHeroSlot ? heroStretchState : null),
    onScrollInProgress: (active) => (dragScrolling = active),
  }}
  bind:clientWidth={homeWidth}
  style={`--page-pad-x:${pagePadding(viewportWidth)}px`}
  style:padding-top="{showHeroSlot ? 0 : (topChromePadding ?? 10)}px"
>
  <!-- `item(key = "home_hero")`: the hero slot; `HomeSkeletonHero` while the hero sources
       resolve with no hero item yet (`showHeroSkeleton`). -->
  {#if showHeroSlot}
    <!-- `HomeHeroTransition` (desktop): the hero (or its reserved space) once the sources answered,
         under the `HomeSkeletonHero`, which fades in and out over 320 ms on top of it. -->
    <div class="hero-slot">
    {#if showHeroSkeleton}
      <!-- `if (!loading) content(false)`: only the skeleton below while loading. -->
    {:else if hero && heroShown}
      <header
        class="hero"
        class:dragging={heroDragging}
        style="{heroStyle};--hero-fade-color:{heroFadeColor ?? 'var(--hero-fade-color, var(--nuvio-bg))'}"
        bind:clientHeight={heroHeight}
        bind:clientWidth={heroWidth}
        use:desktopDragSwipe={{
          enabled: heroSlides.length > 1,
          onDragMove: onHeroDragMove,
          onDragEnd: onHeroDragEnd,
        }}
      >
        <div
          class="hero-art"
          style={`background-color:var(--hero-fade-color, var(--nuvio-bg));` + (posterStyle?.homeBackgroundMode === BACKGROUND_MODES[1].mode ? `mask-image:${featherArtworkMask()};-webkit-mask-image:${featherArtworkMask()};opacity:${1 - heroScrollMotion.fade}` : "")}
        >
          {#each heroVisibleLayers as layer (layer.page)}
            {@const bgTx = -layer.pageOffset * heroWidth * HERO_BACKGROUND_PARALLAX}
            <!-- The desktop frame loads `originalTmdbImageUrl(banner ?: poster)`. -->
            <img
              crossorigin="anonymous"
              class="hero-backdrop"
              style={`opacity:${layer.alpha};transform:translate3d(${bgTx}px,${heroScrollMotion.translateY}px,0) scale(${heroScrollMotion.scale * heroBackdropStretchZoom});transform-origin:${heroStretchPx > 0.01 ? "50% 0%" : "50% 50%"}`}
              src={imageUrl(originalTmdbImageUrl(layer.slide.banner ?? layer.slide.poster) ?? "", "heroBackdrop")}
              alt=""
            />
          {/each}
          <!-- `HomeHeroTrailerLayer`: enabled with `IN_APP && homeHeroTrailerEnabled` (desktop
               plays trailers in the app), inside the backdrop box (`desktopHeroGradients`): over
               the images, under the top, side and bottom fades, at the backdrop height. -->
          {#if APP_FEATURE_POLICY.trailerPlaybackMode === "IN_APP" && APP_FEATURE_POLICY.heroTrailerPlaybackSupported && posterStyle?.homeHeroTrailerEnabled}
            {#key `${hero.type}:${hero.id}`}
              <HomeHeroTrailerLayer
                item={hero}
                nextItem={heroSlides[(heroIndex + 1) % heroSlides.length]}
                canPlay={heroTrailerCanPlay}
                muted={homeHeroTrailerState.muted}
                onActiveChange={(active) => (heroTrailerActive = active)}
                onPlayingChange={(playing) => (heroTrailerPlaying = playing)}
              />
            {/key}
          {/if}
          <div class="hero-top-fade"></div>
          <div class="hero-side-fade"></div>
          {#if posterStyle?.homeBackgroundMode !== BACKGROUND_MODES[1].mode}
            <div class="hero-bottom-fade"></div>
            <!-- The scroll fade: the background colour over the backdrop at `(offset / hero)²`
                 (the Cinematic mode fades the feathered artwork itself). -->
            {#if heroScrollMotion.fade > 0}
              <div class="hero-scroll-fade" style:opacity={heroScrollMotion.fade}></div>
            {/if}
          {/if}
        </div>
        <div class="hero-content">
          <!-- `DesktopHeroContentBlock` per visible layer (matches `HorizontalPager` parallax) -->
          {#each heroVisibleLayers as layer (layer.page)}
            {@const isCurrent = layer.slideIndex === heroIndex}
            {@const info = heroSlideMeta(layer.slide)}
            {@const copyTx = -layer.pageOffset * heroWidth * HERO_CONTENT_PARALLAX}
            <button
              type="button"
              class="hero-copy"
              class:active={isCurrent}
              tabindex={isCurrent ? 0 : -1}
              aria-hidden={!isCurrent}
              style={`opacity:${layer.alpha};transform:translate3d(${copyTx}px,0,0)`}
              onclick={() => isCurrent && onOpen(layer.slide)}
            >
              {#if info.logo}
                <span class="hero-logo-slot">
                  <img class="hero-logo" src={imageUrl(info.logo, "logo")} alt={layer.slide.name} />
                </span>
              {:else}
                <span class="hero-title">{layer.slide.name}</span>
              {/if}
              <span class="hero-meta-rows">
                <span class="hero-meta-row">
                  <span class="meta-text">{info.typeLabel}</span>
                  {#if info.genre}
                    <span class="meta-dot"></span><span class="meta-text shrink">{info.genre}</span>
                  {/if}
                  {#if info.runtime}
                    <span class="meta-dot"></span><span class="meta-text">{info.runtime}</span>
                  {/if}
                  {#if info.release}
                    <span class="meta-dot"></span><span class="meta-text">{info.release}</span>
                  {/if}
                  {#if info.imdbPrimary}
                    <span class="meta-dot"></span>
                    <span class="imdb-rating">
                      {#if APP_FEATURE_POLICY.imdbRatingLogoEnabled}<img class="imdb-logo" {...ratingLogo("rating_imdb")} alt={t("source_imdb")} />{/if}{info.imdbPrimary}
                    </span>
                  {/if}
                </span>
                {#if info.badges.length > 0 || info.imdbSecondary || info.language}
                  <span class="hero-meta-row">
                    {#if info.badges.length > 0}
                      <span class="meta-badge">
                        <span>{info.badges[0]}</span>
                        {#if info.badges[1]}
                          <span class="badge-divider"></span><span>{info.badges[1]}</span>
                        {/if}
                      </span>
                    {/if}
                    {#if info.imdbSecondary}
                      {#if info.badges.length > 0}<span class="meta-dot"></span>{/if}
                      <span class="imdb-rating">
                        {#if APP_FEATURE_POLICY.imdbRatingLogoEnabled}<img class="imdb-logo" {...ratingLogo("rating_imdb")} alt={t("source_imdb")} />{/if}{info.imdbSecondary}
                      </span>
                    {/if}
                    {#if info.language}
                      {#if info.badges.length > 0 || info.imdbSecondary}<span class="meta-dot"></span>{/if}
                      <span class="meta-text">{info.language}</span>
                    {/if}
                  </span>
                {/if}
                {#if info.ratings.length > 0}
                  <DetailRatingsRow ratings={info.ratings} order={ratingOrder} />
                {/if}
              </span>
              {#if layer.slide.description?.trim()}
                <span class="hero-description">{layer.slide.description}</span>
              {/if}
              <span class="hero-actions">
                <!-- `HomeHeroSection.kt:690-700`, `:1164-1172`: controllerFocusable
                     `home_hero_view_details`, `nuvioFocusBorder(RoundedCornerShape(40.dp))`,
                     `cornerRadius = 40.dp`; the content block's own Radius.md rings (:1031/
                     :1044/:1088) are not the controller focus target. -->
                <span
                  class="view-details"
                  data-focus-ring-target
                  data-focus-ring-radius="40"
                >{t("home_view_details")}</span>
              </span>
            </button>
          {/each}
          {#if heroTrailerPlaying}
            <!-- `HomeHeroTrailerMuteButton`: left of the fullscreen button while a trailer plays. -->
            <button
              type="button"
              class="hero-mute"
              data-nav-skip
              aria-label={homeHeroTrailerState.muted ? t("compose_player_unmute") : t("compose_player_mute")}
              onclick={() => (homeHeroTrailerState.muted = !homeHeroTrailerState.muted)}
            >
              <Icon
                name={homeHeroTrailerState.muted ? "roundedVolumeOff" : "roundedVolumeUp"}
                size={24}
              />
            </button>
          {/if}
          <span class="hero-fullscreen" data-nav-skip>
            <FullscreenActionButton
              size={48}
              iconSize={24}
              containerColor="color-mix(in srgb, var(--nuvio-surface-card) 82%, transparent)"
              contentColor="var(--nuvio-text)"
            />
          </span>
          {#if heroSlides.length > 1}
            <!-- `HeroPageIndicatorRow` -->
            <!-- Not arrow targets: `home_hero_view_details` is the hero's only controller node
                 (`HomeHeroSection.kt:707-717`). -->
            <div class="hero-dots" data-nav-skip>
              {#each heroSlides as slide, index (slide.type + slide.id + index)}
                {@const dotFrac = heroDotFraction(index)}
                <button
                  type="button"
                  class="hero-dot"
                  data-focus-ring-target
                  data-focus-ring-width="2"
                  class:active={index === heroIndex}
                  style={`width:${8 + 24 * dotFrac}px;opacity:${0.35 + 0.57 * dotFrac}`}
                  aria-label={`Featured ${index + 1}`}
                  onclick={() => selectSlide(index)}
                ></button>
              {/each}
            </div>
          {/if}
        </div>
      </header>
    {:else}
      <!-- `HomeHeroReservedSpace`: no hero item once the sources answered keeps the hero height. -->
      <div class="hero-reserved" style={heroStyle} aria-hidden="true"></div>
    {/if}
    {#if showHeroSkeleton}
      <!-- `HomeSkeletonHero` (desktop layout): a skeleton backdrop with the hero gradients, a
           logo block (58 % × 74 % of the width, at most 760 dp × 74 %) and a 156 dp line. -->
      <div
        class="skeleton-hero-frame"
        style={heroStyle}
        transition:fade={{ duration: 320, easing: fastOutSlowInEasing }}
      >
        <div class="skeleton skeleton-hero-art"></div>
        <div class="skeleton-hero-shade"></div>
        <div class="skeleton-hero-fade"></div>
        <div class="skeleton-hero-copy">
          <div
            class="skeleton-hero-logo"
            style:width="{skeletonLogoWidth}px"
            style:height="{skeletonLogoWidth / 2.6}px"
          >
            <span class="skeleton" style:width="{skeletonLogoWidth}px"></span>
          </div>
          <span class="skeleton skeleton-hero-line"></span>
        </div>
      </div>
    {/if}
    </div>
  {/if}
  {#if initialHomeLoading}
    {@render continueWatchingSection()}
    {#each Array(3) as _, index (index)}
      <div class="shelf-gap">
        <HomeSkeletonRow {posterStyle} padX={pagePadding(viewportWidth)} />
      </div>
    {/each}
  {:else if showNoSources}
    <!-- `HomeScreen.kt:1167`: no active addons, server libraries, or renderable collections. -->
    {@render continueWatchingSection()}
    <div class="empty-pad">
      {#if networkStatus.isOfflineLike && manifestError}
        <NuvioNetworkOfflineCard condition={networkStatus.condition} onRetry={retryHome} />
      {:else if manifestError}
        <HomeEmptyStateCard
          title={t("home_load_failed_title")}
          message={manifestError}
          actionLabel={t("action_retry")}
          onAction={retryHome}
        />
      {:else}
        <HomeEmptyStateCard
          title={t("home_empty_no_sources_title")}
          message={t("home_empty_no_sources_message")}
        />
      {/if}
    </div>
  {:else if shelves.length === 0 && heroSlides.length === 0 && (!(continueWatchingPreferences?.isVisible ?? true) || !hasContinueWatchingRows) && !hasRenderableCollectionRows}
    <!-- `HomeScreen.kt:1224-1226`: no catalog sections, hero, continue watching, or collections. -->
    {@const failure = error || firstCatalogError}
    <div class="empty-pad">
      {#if networkStatus.isOfflineLike && failure}
        <NuvioNetworkOfflineCard condition={networkStatus.condition} onRetry={retryHome} />
      {:else}
        <HomeEmptyStateCard
          title={failure ? t("home_load_failed_title") : t("home_empty_no_rows_title")}
          message={failure ??
            t("home_empty_no_rows_message")}
          actionLabel={failure ? t("action_retry") : null}
          onAction={failure ? retryHome : null}
        />
      {/if}
    </div>
  {:else}

    {@render continueWatchingSection()}
    <div class="home-rows" bind:this={homeRowsEl}>
      {#each homeRowLayout as layout (layout.row.key)}
        <div
          class="home-row"
          data-layout-top={layout.top}
          style:height={`${layout.height}px`}
          use:measureHomeRow={{ key: layout.row.key, visible: layout.visible }}
        >
          {#if layout.visible && mountedRowKeys.has(layout.row.key)}
            {#if layout.row.collection}
              <HomeCollectionRowSection
                collection={layout.row.collection}
                padX={pagePadding(viewportWidth)}
                scrollKey={layout.row.key}
                {posterStyle}
                animateGifs={screenActive}
                onOpenFolder={(folder) => openCollectionFolder(layout.row.collection!, folder)}
              />
            {:else if layout.row.shelf}
              {@const shelf = layout.row.shelf}
              <div class="shelf-gap">
                <HomeCatalogRowSection
                  title={shelf.title}
                  items={shelf.items}
                  {posterStyle}
                  padX={pagePadding(viewportWidth)}
                  scrollKey={layout.row.key}
                  {onOpen}
                  onLongPress={openPreviewActions}
                  onViewAll={canOpenHomeCatalog(shelf.availableItemCount, shelf.hasMore, homeCatalogPreviewLimit)
                    ? () =>
                        onSeeAll({
                          manifestUrl: shelf.manifestUrl,
                          catalog: shelf.catalog,
                          genre: requiredGenreDefault(shelf.catalog),
                          title: shelf.title,
                          subtitle: shelf.addon,
                        })
                    : null}
                />
              </div>
            {/if}
          {/if}
        </div>
      {/each}
    </div>
    {#if loading}
      <!-- `home_loading_more_catalogs`: one skeleton row while catalogs are still loading. -->
      <div class="shelf-gap">
        <HomeSkeletonRow {posterStyle} padX={pagePadding(viewportWidth)} />
      </div>
    {/if}

  {/if}
</section>

<style>
  .hero {
    position: relative;
    height: calc(var(--hero-height) + var(--hero-stretch, 0px));
    min-height: 460px;
    overflow: visible;
    isolation: isolate;
  }

  /* DesktopHomeHeroFrame extends only the artwork and gradients under the sidebar.
     The content and pager offsets still use the narrower HomeHeroSection width. */
  .hero-art {
    position: absolute;
    top: 0;
    left: calc(-1 * var(--content-start, 0px));
    right: 0;
    height: calc(var(--hero-backdrop-height, var(--hero-height)) + var(--hero-stretch, 0px));
    overflow: hidden;
    pointer-events: none;
    z-index: 0;
  }

  /* `HeroBackgroundLayers` (desktop frame): crop with `DesktopBackdropVerticalBias` -0.6 (20 %);
     pages crossfade by `heroPageVisibility`. */
  .hero-backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 20%;
    will-change: opacity, transform;
  }

  /* `topFadeBrush`: background at `Opacity.overlayHeavy` (0.82) to transparent, 160 dp. */
  .hero-top-fade {
    position: absolute;
    inset: 0 0 auto;
    height: 160px;
    background: linear-gradient(180deg, color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 82%, transparent), transparent);
  }

  /* `sideFadeBrush` colour stops. */
  .hero-side-fade {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 96%, transparent) 0%,
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 90%, transparent) 8%,
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 76%, transparent) 16%,
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 54%, transparent) 26%,
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 30%, transparent) 36%,
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 12%, transparent) 46%,
      transparent 54%
    );
  }

  /* `bottomFadeBrush`: transparent to background, 300 dp. */
  .hero-bottom-fade {
    position: absolute;
    inset: auto 0 0;
    height: 300px;
    background: linear-gradient(180deg, transparent, var(--hero-fade-color, var(--nuvio-bg)));
  }

  /* LXV-06: the backdrop images are 3D-transformed layers, and WebKitGTK clips them to the
     frame rounded out to device pixels, while this fade, painted with the frame, can stop short
     of the frame's last device row: the images then show there as a thin bright line across the
     window, under the rows. As a 3D layer the fade gets the same clip, and 4 px past the frame
     (which clips them) it covers that row; at the frame's bottom edge it is 296/300 opaque. */
  :global(:root[data-platform="linux"]) .hero-bottom-fade {
    bottom: -4px;
    transform: translateZ(0);
  }

  .hero-scroll-fade {
    position: absolute;
    inset: 0;
    background: var(--hero-fade-color, var(--nuvio-bg));
  }

  .hero-content {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }

  /* HomeHeroSection.kt:851-861. fillMaxWidth sets a tight width before widthIn.
     The preferred 760 dp maximum cannot shrink that minimum on wide windows. */
  .hero-copy {
    position: absolute;
    left: var(--hero-pad-x);
    bottom: var(--hero-pad-bottom);
    width: calc((100% - var(--hero-pad-x) - 32px) * 0.58);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    pointer-events: none;
    will-change: opacity, transform;
  }

  .hero-copy.active {
    pointer-events: auto;
  }

  /* `desktopHeroLogoSlotHeight` (120 dp at contentMaxWidth 760) and width fraction 0.74. */
  .hero-logo-slot {
    display: flex;
    align-items: center;
    width: 100%;
    height: 120px;
  }

  .hero-logo {
    width: 74%;
    height: 100%;
    object-fit: contain;
    object-position: left center;
  }

  /* `displayLarge` with `displayMd` (48 sp / 52 sp), ExtraBold, no tracking, three lines. */
  .hero-title {
    width: 100%;
    color: var(--nuvio-text);
    font-size: calc(48px * var(--nuvio-font-scale));
    line-height: calc(52px * var(--nuvio-font-scale));
    font-weight: 800;
    letter-spacing: 0;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* `HomeHeroMetaRows`: rows 8 dp apart, items 8 dp apart; 12 dp below the logo. */
  .hero-meta-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    margin-top: 12px;
  }

  .hero-meta-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  /* `labelLarge` (14 sp / 18 sp) SemiBold, onBackground. */
  .meta-text {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
  }

  .meta-text.shrink {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .meta-dot {
    flex: none;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--nuvio-text) 70%, transparent);
  }

  /* `HeroImdbRating`: rating_imdb logo (30 × 16 dp), 5 dp, rating in ImdbYellow. */
  .imdb-rating {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: #f5c518;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .imdb-logo {
    width: 30px;
    height: 16px;
    object-fit: contain;
  }

  /* `DetailHeroMetaBadge`: 1 dp border at 55 %, radius 6, padding 4 × 8, labelMedium. */
  .meta-badge {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border: 1px solid color-mix(in srgb, var(--nuvio-text) 55%, transparent);
    border-radius: 6px;
    padding: 4px 8px;
    color: var(--nuvio-text);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  .badge-divider {
    width: 1px;
    height: 12px;
    background: color-mix(in srgb, var(--nuvio-text) 55%, transparent);
  }

  /* `bodyLarge` at `bodyLg` (16 sp / 22 sp), onSurface, four lines; 16 dp above. */
  .hero-description {
    margin-top: 16px;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    letter-spacing: 0;
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .hero-actions {
    display: flex;
    gap: 12px;
    margin-top: 24px;
  }

  /* "View Details": 48 dp, radius 40, onBackground fill, background text, Material titleSmall
     (14 sp / 20 sp, default font) in Bold, 24 dp horizontal padding. */
  .view-details {
    display: inline-flex;
    align-items: center;
    height: 48px;
    padding: 0 24px;
    border-radius: 40px;
    background: var(--nuvio-text);
    color: var(--hero-fade-color, var(--nuvio-bg));
    font-family: system-ui, sans-serif;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(0.1px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  /* `FullscreenActionButton`: top-end, 32 dp from the top, contentHorizontalPadding from the end. */
  .hero-fullscreen {
    position: absolute;
    top: 32px;
    right: var(--hero-pad-x);
  }

  /* `HomeHeroTrailerMuteButton`: a 48 dp circle in surfaceVariant at 82 % with onSurface content
     and a 24 dp icon; top 32 dp, end contentHorizontalPadding + 48 + 12 dp (the fullscreen
     button's slot). */
  .hero-mute {
    position: absolute;
    top: 32px;
    right: calc(var(--hero-pad-x) + 60px);
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: color-mix(in srgb, var(--nuvio-surface-card) 82%, transparent);
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .hero-mute:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  /* `HeroPageIndicatorRow`: 8 dp apart, 8 dp tall, width 8 + 24 × active, alpha 0.35 + 0.57 ×
     active, onBackground; bottom 40 dp, end contentHorizontalPadding. */
  .hero-dots {
    position: absolute;
    right: var(--hero-pad-x);
    bottom: 40px;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hero-dot {
    width: 8px;
    height: 8px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--nuvio-text);
    opacity: 0.35;
    cursor: pointer;
  }

  .hero-dot.active {
    width: 32px;
    opacity: 0.92;
  }

  /* The hero and the skeleton share one cell, the skeleton on top while it fades out. */
  .hero-slot {
    display: grid;
  }

  .hero-slot > :global(*) {
    grid-area: 1 / 1;
  }

  .skeleton-hero-frame {
    position: relative;
    height: var(--hero-height);
    overflow: hidden;
    border-radius: 0 0 28px 28px;
  }

  .skeleton-hero-art {
    position: absolute;
    inset: 0;
  }

  .skeleton-hero-shade {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 2%, transparent),
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 12%, transparent),
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 34%, transparent),
      color-mix(in srgb, var(--hero-fade-color, var(--nuvio-bg)) 78%, transparent)
    );
  }

  /* `DESKTOP_HERO_BOTTOM_FADE_HEIGHT_DP` = 300. */
  .skeleton-hero-fade {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 300px;
    background: linear-gradient(180deg, transparent, var(--hero-fade-color, var(--nuvio-bg)));
  }

  .skeleton-hero-copy {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: var(--hero-pad-bottom) var(--page-pad-x) calc(var(--hero-pad-bottom) + 22px);
  }

  .skeleton-hero-logo {
    display: flex;
    align-items: flex-end;
  }

  .skeleton-hero-logo .skeleton {
    display: block;
    height: 32px;
    border-radius: 8px;
  }

  .skeleton-hero-line {
    display: block;
    width: 156px;
    height: 10px;
    margin-top: 12px;
    border-radius: 6px;
  }



  /* The empty-state item inside `NuvioScreen`: `homeSectionPadding` at the sides. */
  .empty-pad {
    padding: 0 var(--page-pad-x);
  }

  section.home {
    position: relative;
    z-index: 1;
    background: transparent;
  }

  /* NuvioScreen spaces its top-level LazyColumn items by listGap (12 dp).
     Keep the first item flush at the top even when the hero is disabled. */
  section.home > :global(* + *) {
    margin-top: 12px;
  }

  .hero-reserved {
    width: 100%;
    height: var(--hero-height);
  }

  /* `LazyColumn` draws later items over the hero item: the rows below the hero paint over the
     part of the backdrop frame that runs past the hero slot (RHOME-01). */
  section.home > :global(:not(.hero-slot)) {
    position: relative;
    z-index: 1;
  }

  .home-rows {
    position: relative;
    z-index: 1;
    overflow-anchor: none;
  }

  .home-row {
    width: 100%;
  }

  /* Each catalog and collection row is its own top-level item upstream, so the 12 dp listGap
     also separates consecutive rows (`HomeScreen.kt:1301-1347`, `NuvioReorderableList.kt:178`). */
  .home-row + .home-row {
    margin-top: 12px;
  }
</style>
