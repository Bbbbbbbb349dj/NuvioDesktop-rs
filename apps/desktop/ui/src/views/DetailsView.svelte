<script lang="ts">
  import { resolveFocusedEpisode, EpisodeFocusScrollKeeper, type EpisodeFocus } from "../lib/details/episodeFocus";
  import { localizeMessage, seriesPrimaryActionLabel, t } from "../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../lib/appFeaturePolicy";

  import { onDestroy, onMount, tick } from "svelte";
  import { Animatable, spring } from "../lib/motion";
  import {
    HeroStretchState,
    bindHeroStretchWheel,
    heroStretchZoom,
  } from "../lib/heroStretch.svelte";
  import ShelfRow from "../lib/ShelfRow.svelte";
  import { desktopVerticalDragScroll } from "../lib/desktopDragScroll";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { networkStatus, requestNetworkRefresh } from "../lib/networkStatus.svelte";
  import { serverFailureText } from "../lib/servers/serverUi.svelte";
  import NuvioLoadingIndicator from "../lib/NuvioLoadingIndicator.svelte";
  import {
    mdblistMetaRatings,
    mdblistSettingsGet,
    type MetaExternalRating,
  } from "../lib/api";
  import {
    EVENT_WATCH_PROGRESS,
    EVENT_WATCHED,
    cancelRequest,
    detailsEpisodeActions,
    detailsReconcileSeries,
    type RatingMedia,
    detailsSeasonActions,
    detailsToggleEpisodes,
    detailsToggleWatched,
    detailsWatchedState,
    episodeMarkRewatched,
    episodeUnmarkRewatched,
    type EpisodeRewatchOutcome,
    detailsPrimaryAction,
    type DetailsPrimaryAction,
    imageUrl,
    libraryAdd,
    libraryContains,
    libraryRemove,
    metaFetch,
    metaRelated,
    playbackAvailability,
    previewToLibrary,
    type DetailsWatchedState,
    type EpisodeWatchScope,
    type MetaCompany,
    type MetaDetails,
    type MetaPreview,
    type MetaTrailer,
    type MetaVideo,
    type SeasonWatchedActions,
    type TmdbSettings,
    tmdbSettingsGet,
    metaScreenSettingsGet,
    type MetaScreenSectionKey,
    type MetaScreenSettings,
    trailerResolve,
    trailerResolveHero,
    traktAuthState,
    traktCommentsFetch,
    type TraktAuthUiState,
    type TraktCommentReview,
    episodeRatingsFetch,
    shuffleProfileGet,
    shuffleSave,
    streamAutoPlayEffectivelyEnabled,
    streamAutoPlaySettingsGet,
    type EpisodeShuffleProfile,
    type EpisodeShuffleSettings,
  } from "../lib/api";
  import DetailActions from "../lib/details/DetailActions.svelte";
  import DetailRatingsRow from "../lib/details/DetailRatingsRow.svelte";
  import { ratingLogo } from "../lib/details/ratingDisplay";
  import DetailCommentsSection from "../lib/details/DetailCommentsSection.svelte";
  import { appendCommentsPage, canLoadMoreComments, firstCommentsPage } from "../lib/details/commentsPaging";
  import { isEpisodicType } from "../lib/details/episodicType";
  import DetailSeriesContent from "../lib/details/DetailSeriesContent.svelte";
  import DetailPosterRailSection from "../lib/details/DetailPosterRailSection.svelte";
  import { customPosterMetas } from "../lib/customPosterSettings.svelte";
  import DetailProductionSection from "../lib/details/DetailProductionSection.svelte";
  import DetailTrailersSection from "../lib/details/DetailTrailersSection.svelte";
  import NuvioPosterZoomActionOverlay, {
    type PosterZoomAction,
    type PosterZoomAnchor,
  } from "../lib/NuvioPosterZoomActionOverlay.svelte";
  import SeasonWatchedActionSheet from "../lib/details/SeasonWatchedActionSheet.svelte";
  import ShuffleSheet from "../lib/shuffle/ShuffleSheet.svelte";
  import { showToast } from "../lib/toast/toast.svelte";
  import TrailerPlayerPopup from "../lib/details/TrailerPlayerPopup.svelte";
  import type { TrailerPlaybackSource } from "../lib/trailer/trailerPlayback.svelte";
  import type { PosterCardStyle } from "../lib/theme";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import Icon from "../lib/Icon.svelte";
  import HeroTrailerPlayerSurface from "../lib/trailer/HeroTrailerPlayerSurface.svelte";
  import TabbedSectionGroup from "../lib/details/TabbedSectionGroup.svelte";
  import { heroTrailerAudioState } from "../lib/details/heroTrailerAudio.svelte";
  import { dominantBackdropColors, originalTmdbImageUrl } from "../lib/dominantColor";
  import { META_SECTION_DEFINITIONS, isDesktopHeroOwned } from "../lib/details/metaScreenSettings";
  import HomeBackdrop from "../lib/home/HomeBackdrop.svelte";
  import {
    detailBackdropFrame,
    detailCinematicScroll,
    featherArtworkMask,
  } from "../lib/home/homeBackdrop";
  import NuvioDesktopVerticalScrollbar from "../lib/NuvioDesktopVerticalScrollbar.svelte";
  import DetailRating from "../lib/details/DetailRating.svelte";
  import { openListPicker } from "../lib/listPicker.svelte";
  import { showLibraryToggleFeedback } from "../lib/library/trackingMembership";
  import { RemovalCancelled } from "../lib/removalConfirmation.svelte";
  import StreamsPanel from "./StreamsPanel.svelte";
  import type { PersonRoute } from "./PersonView.svelte";
  import type { EntityBrowseRoute } from "./EntityBrowseView.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../lib/cardDepth.svelte";
  import { formatReleaseDateForDisplay, localizedMediaStatusLabel } from "../lib/release";

  let {
    item,
    posterStyle = null,
    episodeFocus = null,
    onBack,
    onOpenMeta,
    onOpenPerson,
    onOpenEntity,
  }: {
    item: MetaPreview;
    posterStyle?: PosterCardStyle | null;
    episodeFocus?: EpisodeFocus | null;
    onBack: () => void;
    /** `onOpenMeta`: a collection or More Like This poster opens its own details. */
    onOpenMeta: (item: MetaPreview) => void;
    /** `onCastClick`: a cast member with a TMDB id opens the person page. */
    onOpenPerson: (route: PersonRoute) => void;
    /** `onCompanyClick`: a production / network chip opens the entity browse page. */
    onOpenEntity: (route: EntityBrowseRoute) => void;
  } = $props();

  // `onCompanyClick` in `DetailsDestination`: companies with a TMDB id, under the route type.
  function openCompany(company: MetaCompany, entityKind: "company" | "network") {
    if (company.tmdbId === null || company.tmdbId <= 0) return;
    onOpenEntity({ entityKind, entityId: company.tmdbId, entityName: company.name, sourceType: item.type });
  }

  // `onCastClick` in `DetailsDestination`: crew roles prefer the person's crew credits.
  function openCastMember(person: MetaDetails["cast"][number]) {
    if (person.tmdbId === null || person.tmdbId <= 0) return;
    const role = person.role?.toLowerCase() ?? "";
    onOpenPerson({
      personId: person.tmdbId,
      personName: person.name,
      personPhoto: person.photo,
      preferCrew: role === "director" || role === "writer" || role === "creator",
    });
  }

  const requestId = $derived(`details:${item.type}:${item.id}`);

  let meta = $state<MetaDetails | null>(null);
  const focusedEpisode = $derived(meta && episodeFocus ? resolveFocusedEpisode(meta.videos, episodeFocus) : null);
  let episodeFocusKeeper: EpisodeFocusScrollKeeper | null = null;
  let episodeFocusKeeperKey: string | null = null;

  $effect(() => {
    const focus = episodeFocus;
    const episode = focusedEpisode;
    if (!focus || !episode) {
      episodeFocusKeeper = null;
      episodeFocusKeeperKey = null;
      return;
    }
    const focusKey = `${focus.videoId}|${focus.seasonNumber ?? ""}|${focus.episodeNumber ?? ""}`;
    if (episodeFocusKeeperKey !== focusKey) {
      episodeFocusKeeper = new EpisodeFocusScrollKeeper();
      episodeFocusKeeperKey = focusKey;
    }
    const keeper = episodeFocusKeeper;
    if (!keeper) return;
    let frame = 0;
    const update = () => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const section = document.querySelector<HTMLElement>("[data-episodes-section]");
        if (!section) return;
        const top = window.scrollY + section.getBoundingClientRect().top;
        const target = keeper.repositionIfNeeded(window.scrollY, top, false);
        if (keeper.didFocus && target !== null) window.scrollTo({ top: target, behavior: "auto" });
      });
    };
    const initial = () => {
      const section = document.querySelector<HTMLElement>("[data-episodes-section]");
      if (!section) { requestAnimationFrame(initial); return; }
      const top = window.scrollY + section.getBoundingClientRect().top;
      const target = keeper.targetScrollY(top);
      if (target !== null) window.scrollTo({ top: target, behavior: "auto" });
    };
    requestAnimationFrame(initial);
    const observer = new ResizeObserver(update);
    observer.observe(document.body);
    const onUserScroll = () => keeper.markUserScroll();
    const onKey = (event: KeyboardEvent) => {
      if (["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End", " "].includes(event.key)) keeper.markUserScroll();
    };
    window.addEventListener("wheel", onUserScroll, { passive: true });
    window.addEventListener("touchmove", onUserScroll, { passive: true });
    window.addEventListener("keydown", onKey);
    return () => {
      observer.disconnect();
      if (frame) cancelAnimationFrame(frame);
      window.removeEventListener("wheel", onUserScroll);
      window.removeEventListener("touchmove", onUserScroll);
      window.removeEventListener("keydown", onKey);
    };
  });
  let loading = $state(true);
  let error = $state("");
  let episode = $state<MetaVideo | null>(null);
  let showStreams = $state(false);
  let saved = $state(false);
  let descriptionExpanded = $state(false);
  let logoFailed = $state(false);
  let heroHeight = $state(0);
  let heroStretchPx = $state(0);
  let detailsRoot = $state<HTMLElement | null>(null);
  let lastDetailsScrollAt = 0;
  // TST-10/11: the Details list's drag (`MetaDetailsScreen.kt:1381`) reaches the hero stretch.
  let heroStretchState: HeroStretchState | null = null;
  let dragScrolling = false;
  let scrollY = $state(0);
  let viewportWidth = $state(window.innerWidth);
  let viewportHeight = $state(window.innerHeight);
  let descriptionEl = $state<HTMLSpanElement | null>(null);
  let canExpand = $state(false);

  onMount(() => {
    const update = () => {
      scrollY = window.scrollY;
      viewportWidth = window.innerWidth;
      viewportHeight = window.innerHeight;
    };
    const onScroll = () => {
      lastDetailsScrollAt = performance.now();
      update();
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", update);
    const stretch = new HeroStretchState({
      isEnabled: () => Boolean(meta) && !loading && !error,
      isAtTop: () => window.scrollY <= 0,
      isScrollInProgress: () => dragScrolling || performance.now() - lastDetailsScrollAt < 150,
      onChange: (value) => (heroStretchPx = value),
    });
    heroStretchState = stretch;
    // RHS-01: only wheel events of the Details page itself, not of a dialog or sheet above it.
    const unbindStretch = bindHeroStretchWheel(stretch, window, { root: () => detailsRoot });
    return () => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", update);
      unbindStretch();
      stretch.dispose();
    };
  });

  // `ExpandableDescription`'s `animateContentSize()`: the height follows the default spring
  // (`StiffnessMediumLow`, no bounce, 1 px threshold) when the text expands or collapses.
  let descriptionButton = $state<HTMLButtonElement | null>(null);
  let descriptionHeight = $state<number | null>(null);
  const descriptionSize = new Animatable(0, () => (descriptionHeight = descriptionSize.value));

  async function toggleDescription() {
    const element = descriptionButton;
    if (!canExpand || !element) return;
    const from = element.offsetHeight;
    descriptionSize.stop();
    descriptionHeight = null;
    descriptionExpanded = !descriptionExpanded;
    await tick();
    const to = element.offsetHeight;
    descriptionSize.value = from;
    descriptionHeight = from;
    await descriptionSize.animateTo(to, spring(400, 1, 1));
    descriptionHeight = null;
  }

  // `ExpandableDescription`: "Show More" only when the collapsed text overflows its 4 lines.
  $effect(() => {
    const element = descriptionEl;
    void meta?.description;
    void viewportWidth;
    if (element && !descriptionExpanded) {
      requestAnimationFrame(() => {
        canExpand = element.scrollHeight > element.clientHeight + 1;
      });
    }
  });

  // The content area (window minus the sidebar), as Compose's `BoxWithConstraints`.
  let articleWidth = $state(0);
  const contentWidth = $derived(articleWidth || viewportWidth);
  // `desktopPageHorizontalPaddingForWidth`.
  const pagePadding = $derived(contentWidth >= 1440 ? 32 : contentWidth >= 1024 ? 28 : contentWidth >= 768 ? 24 : 16);

  // `MetaScreenSettingsRepository.uiState` (Settings -> Layout -> Detail Page); the defaults until
  // it loads.
  let metaScreen = $state<MetaScreenSettings | null>(null);
  const backgroundMode = $derived(metaScreen?.backgroundMode ?? "DominantColor");
  const cinematic = $derived(backgroundMode === "Cinematic");
  // `DesktopDetailBackdrop` artwork frame: 16:9 / 24:9 breakpoints and `expandingWideArtworkWidthDp`;
  // Cinematic always uses the full content width with ContentScale.Crop.
  const aspect = $derived(contentWidth / Math.max(viewportHeight, 1));
  const backdropFrame = $derived(detailBackdropFrame(contentWidth, viewportHeight, cinematic));
  const backdropFit = $derived(backdropFrame.fit);
  const backdropWidth = $derived(backdropFrame.width);
  const bottomSpread = $derived(Math.min(Math.max((21 / 9 - aspect) / (5 / 9), 0), 1));
  const heroBaseHeight = $derived(Math.max(0, heroHeight - Math.max(0, heroStretchPx)));
  const cinematicScroll = $derived(
    cinematic ? detailCinematicScroll(scrollY, heroBaseHeight, viewportHeight, contentWidth) : null,
  );
  const backdropFeather = $derived(featherArtworkMask());
  const backdropStyle = $derived(
    `--backdrop-width:${Math.round(backdropWidth)}px;--spread-alpha:${(0.12 * bottomSpread * 100).toFixed(2)}%;` +
      `--spread-radius:${Math.round(backdropWidth * 0.72)}px;` +
      (cinematicScroll
        ? `--backdrop-height:${cinematicScroll.frameHeight + Math.round(Math.max(0, heroStretchPx))}px;` +
          `--backdrop-offset:${cinematicScroll.offset}px;` +
          `--backdrop-opacity:${cinematicScroll.frameOpacity};` +
          `--backdrop-feather:${backdropFeather};` +
          `--artwork-offset-y:${cinematicScroll.artworkTranslateY}px;` +
          `--artwork-scale:${cinematicScroll.artworkScale * heroStretchZoom(Math.max(0, heroStretchPx) * cinematicScroll.motion, cinematicScroll.frameHeight + Math.max(0, heroStretchPx))};` +
          `--artwork-origin:${heroStretchPx > 0.01 ? "50% 0%" : "center center"};`
        : `--backdrop-stretch-scale:${heroStretchZoom(Math.max(0, heroStretchPx), viewportHeight)};`),
  );
  // `LocalOnBackdrop provides backgroundMode.usesBackdropBackground`.
  const onBackdrop = $derived(backgroundMode !== "Normal");
  const enabledSectionItems = $derived(
    (
      metaScreen?.items ??
      META_SECTION_DEFINITIONS.map((key) => ({ key, enabled: true, order: 0, tabGroup: null as number | null }))
    ).filter((item) => item.enabled && !isDesktopHeroOwned(item.key)),
  );

  /** `metaSectionHasContent` (includes Trakt comments when loaded). */
  function sectionHasContent(key: MetaScreenSectionKey, current: MetaDetails): boolean {
    switch (key) {
      case "EPISODES":
        // `hasEpisodes`: unnumbered videos alone do not make an Episodes section.
        return current.videos.some((video) => video.season !== null || video.episode !== null);
      case "PRODUCTION":
        return current.productionCompanies.length > 0 || current.networks.length > 0;
      case "CAST":
        return current.cast.length > 0;
      case "COMMENTS":
        // `MetaDetailsScreen.kt:2616`.
        return (
          shouldShowComments &&
          (isCommentsLoading || traktComments.length > 0 || !!commentsError?.trim())
        );
      case "TRAILERS":
        return current.trailers.length > 0;
      case "DETAILS":
        return extraRows.length > 0;
      case "COLLECTION":
        return (
          !current.videos.some((video) => video.season !== null || video.episode !== null) &&
          current.collectionName !== null &&
          current.collectionItems.length > 0
        );
      case "MORE_LIKE_THIS":
        return current.moreLikeThis.length > 0;
      default:
        return false;
    }
  }

  /** `MetaScreenSectionKey` tab titles (`MetaScreenSectionDefinition.titleRes`). */
  const SECTION_TAB_TITLE_KEYS: Record<MetaScreenSectionKey, string> = {
    ACTIONS: "meta_section_actions_title",
    OVERVIEW: "meta_section_overview_title",
    EPISODES: "settings_meta_episodes",
    PRODUCTION: "meta_section_production_title",
    CAST: "settings_meta_cast",
    COMMENTS: "detail_comments_title",
    TRAILERS: "detail_trailers_title",
    DETAILS: "meta_section_details_title",
    COLLECTION: "meta_section_collection_title",
    MORE_LIKE_THIS: "meta_section_more_like_this_title",
  };

  /**
   * `configuredMetaSectionItems`: without the tab layout every enabled section in order; with it,
   * ungrouped sections with content stand alone and each tab group (`tabGroupForRendering`: List
   * episodes never group) renders once, at its first member, as tabs when two or more members
   * have content.
   */
  const sectionUnits = $derived.by((): { id: string; keys: MetaScreenSectionKey[] }[] => {
    const current = meta;
    const items = enabledSectionItems;
    if (!metaScreen?.tabLayout || !current) return items.map((item) => ({ id: item.key, keys: [item.key] }));
    const groupOf = (item: (typeof items)[number]) =>
      item.key === "EPISODES" && metaScreen?.episodeCardStyle === "List" ? null : item.tabGroup;
    const units: { id: string; keys: MetaScreenSectionKey[] }[] = [];
    const processed = new Set<number>();
    for (const item of items) {
      const group = groupOf(item);
      if (group === null || group === undefined) {
        if (sectionHasContent(item.key, current)) units.push({ id: item.key, keys: [item.key] });
      } else if (!processed.has(group)) {
        processed.add(group);
        const members = items
          .filter((other) => groupOf(other) === group && sectionHasContent(other.key, current))
          .map((other) => other.key);
        if (members.length > 0) units.push({ id: `group-${group}`, keys: members });
      }
    }
    return units;
  });

  // `detailScrolledBackgroundProgress`: progress over 75 % of the hero height.
  const scrolledProgress = $derived(
    heroBaseHeight > 0 ? Math.min(Math.max(scrollY / (heroBaseHeight * 0.75), 0), 1) : 0,
  );
  // `detailScrolledBackgroundAlpha`: × 0.36 with the cinematic background, × 0.86 otherwise.
  const scrolledAlpha = $derived(scrolledProgress * (backgroundMode === "Cinematic" ? 0.36 : 0.86));

  // `desktopYearLabel` / `desktopSeasonCountLabel` / `formatRuntimeForDisplay`.
  const heroMetaItems = $derived.by(() => {
    if (!meta) return [];
    const items: string[] = [];
    const year = meta.releaseInfo?.trim();
    if (year && year.length >= 4) items.push(year.slice(0, 4));
    const seasons = new Set(meta.videos.map((video) => video.season).filter((value): value is number => (value ?? 0) > 0)).size;
    if (seasons > 0) items.push(t("details_season_count", seasons));
    const runtime = formatRuntime(meta.runtime);
    if (runtime) items.push(runtime);
    return items;
  });
  // `MdbListSettings.isActive` and `MetaDetails.externalRatings`.
  let mdbListActive = $state(false);
  let externalRatings = $state<MetaExternalRating[]>([]);
  let ratingOrder = $state<string[]>([]);
  const validImdb = $derived.by(() => {
    const raw = meta?.imdbRating?.trim();
    const value = raw ? Number.parseFloat(raw) : Number.NaN;
    return Number.isFinite(value) && value > 0 ? raw : null;
  });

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
    return episodeRuntime(minutes);
  }

  // `TmdbSettingsRepository.uiState` for the rails' localized backdrops.
  let tmdbSettings = $state<TmdbSettings | null>(null);
  // Trakt comments state (`MetaDetailsScreen.kt:310-315`), reset for every title.
  let traktComments = $state<TraktCommentReview[]>([]);
  let commentsCurrentPage = $state(0);
  let commentsPageCount = $state(0);
  let isCommentsLoading = $state(false);
  let isCommentsLoadingMore = $state(false);
  let commentsError = $state<string | null>(null);
  let commentsGeneration = 0;
  let traktAuth = $state<TraktAuthUiState | null>(null);
  const commentsMetaId = $derived(meta?.id ?? null);
  const commentsMetaType = $derived(meta?.type ?? null);
  // `shouldShowComments` (`MetaDetailsScreen.kt:384-387`).
  const shouldShowComments = $derived(
    !!traktAuth?.commentsEnabled &&
      traktAuth.mode === "CONNECTED" &&
      commentsMetaType !== null &&
      (commentsMetaType.toLowerCase() === "movie" || isEpisodicType(commentsMetaType, false)),
  );

  function commentsErrorText(failure: unknown): string {
    if (typeof failure === "string" && failure.trim()) return localizeMessage(failure);
    if (failure instanceof Error && failure.message.trim()) return failure.message;
    return t("details_comments_load_failed");
  }

  // Page 1, for the first load and for Retry (`MetaDetailsScreen.kt:397-416, 1459-1473`).
  async function loadFirstCommentsPage(type: string, id: string, forceRefresh = false) {
    const generation = commentsGeneration;
    isCommentsLoading = true;
    commentsError = null;
    try {
      const result = await traktCommentsFetch(type, id, 1, forceRefresh);
      if (generation !== commentsGeneration) return;
      const paging = firstCommentsPage(result);
      traktComments = paging.comments;
      commentsCurrentPage = paging.currentPage;
      commentsPageCount = paging.pageCount;
    } catch (failure) {
      if (generation !== commentsGeneration) return;
      commentsError = commentsErrorText(failure);
    }
    isCommentsLoading = false;
  }

  function retryComments() {
    const current = meta;
    // `getCommentsPage(meta, page = 1, forceRefresh = true)`.
    if (current) void loadFirstCommentsPage(current.type, current.id, true);
  }

  // `onLoadMoreComments` (`MetaDetailsScreen.kt:1474-1488`): the next page, without duplicates;
  // a failure is ignored.
  async function loadMoreComments() {
    const current = meta;
    if (!current) return;
    const generation = commentsGeneration;
    isCommentsLoadingMore = true;
    try {
      const result = await traktCommentsFetch(current.type, current.id, commentsCurrentPage + 1);
      if (generation !== commentsGeneration) return;
      const paging = appendCommentsPage(
        { comments: traktComments, currentPage: commentsCurrentPage, pageCount: commentsPageCount },
        result,
      );
      traktComments = paging.comments;
      commentsCurrentPage = paging.currentPage;
      commentsPageCount = paging.pageCount;
    } catch {
      // Ignored upstream.
    }
    if (generation === commentsGeneration) isCommentsLoadingMore = false;
  }

  // `MetaDetailsScreen.kt:397-416`: fetched once `deferredMetaWorkAllowed` (declared below) holds.
  $effect(() => {
    const id = commentsMetaId;
    const type = commentsMetaType;
    const show = shouldShowComments;
    const allowed = deferredMetaWorkAllowed;
    commentsGeneration += 1;
    traktComments = [];
    commentsCurrentPage = 0;
    commentsPageCount = 0;
    isCommentsLoading = false;
    isCommentsLoadingMore = false;
    commentsError = null;
    if (id === null || type === null || !show || !allowed) return;
    void loadFirstCommentsPage(type, id);
  });
  let episodeImdbRatings = $state<Record<string, number>>({});

  const metaWithEpisodeRatings = $derived.by(() => {
    if (!meta || Object.keys(episodeImdbRatings).length === 0) return meta;
    return {
      ...meta,
      videos: meta.videos.map((video) => {
        if (video.season === null || video.episode === null) return video;
        const external = episodeImdbRatings[`${video.season}:${video.episode}`];
        if (external === undefined || external <= 0) return video;
        return { ...video, rating: external };
      }),
    };
  });

  $effect(() => {
    const current = meta;
    if (!current) {
      episodeImdbRatings = {};
      return;
    }
    // `MetaDetailsScreen.kt:419-452`: deferred until `deferredMetaWorkAllowed`, and not loaded
    // at all while the ratings are hidden (`EpisodeRatingsVisibility.showRatings`).
    if (!deferredMetaWorkAllowed || (metaScreen?.episodeRatingsVisibility ?? "SHOW_ALL") === "HIDE_EPISODES") {
      episodeImdbRatings = {};
      return;
    }
    let cancelled = false;
    if (
      isEpisodicType(current.type, false) &&
      current.videos.some((video) => video.season !== null && video.episode !== null)
    ) {
      const imdbId = extractImdbId(current.id) ?? extractImdbId(item.id) ?? current.imdbId ?? null;
      const tmdbId = extractTmdbId(current.id) ?? extractTmdbId(item.id);
      const airDates = current.videos.map((v) => ({
        season: v.season,
        episode: v.episode,
        released: v.released,
      }));
      void episodeRatingsFetch(imdbId, tmdbId, airDates)
        .then((ratings) => {
          if (!cancelled) episodeImdbRatings = ratings;
        })
        .catch(() => {
          if (!cancelled) episodeImdbRatings = {};
        });
    } else {
      episodeImdbRatings = {};
    }
    return () => {
      cancelled = true;
    };
  });

  /** `extractImdbId`: the first `tt…` part of an id split on `:`, `/`, `?` and `&`. */
  function extractImdbId(value: string | null | undefined): string | null {
    const part = value?.trim().split(/[:/?&]/).find((piece) => piece.toLowerCase().startsWith("tt"));
    return part && part.length > 2 ? part : null;
  }

  /** `extractTmdbId`: `tmdb:<n>[:…][/…]`. */
  function extractTmdbId(value: string | null | undefined): number | null {
    const trimmed = value?.trim() ?? "";
    if (!trimmed.toLowerCase().startsWith("tmdb:")) return null;
    const number = trimmed.slice(5).split(":")[0].split("/")[0];
    return /^-?\d+$/.test(number) ? Number.parseInt(number, 10) : null;
  }

  /** `MdbListMetadataService.enrichMeta` for the shown meta. */
  function refreshMdbListRatings() {
    const loaded = meta;
    if (!loaded) return;
    void mdblistMetaRatings(loaded.id, loaded.type, item.id, loaded.imdbId)
      .then((result) => {
        if (destroyed || meta !== loaded) return;
        mdbListActive = result.isActive;
        externalRatings = result.ratings;
      })
      .catch((failure) => console.warn("mdblist ratings failed", failure));
  }

  /**
   * `applyMoreLikeThisSource` (`MetaDetailsRepository.kt:413-445`): the rail of the selected
   * source replaces the base meta's once it arrives (DET-07). Only the two rail fields change, so
   * the rest of the page does not reload.
   */
  function refreshRelated() {
    const loaded = meta;
    if (!loaded) return;
    void metaRelated(item.type, item.id, $state.snapshot(loaded) as MetaDetails)
      .then((result) => {
        if (destroyed || meta !== loaded) return;
        loaded.moreLikeThis = result.moreLikeThis;
        loaded.moreLikeThisSource = result.moreLikeThisSource;
      })
      .catch((failure) => console.warn("related titles failed", failure));
  }

  async function loadMeta() {
    loading = true;
    error = "";
    try {
      meta = await metaFetch(item.type, item.id, requestId, true);
      shuffleVisit = Date.now();
      showShuffle = false;
      // `enrichForMetaScreen`: the MDBList ratings and the More Like This source arrive after
      // the meta is shown.
      refreshMdbListRatings();
      refreshRelated();
      episode = null;
    } catch (failure) {
      error = String(failure) || "ALL_ADDONS_FAILED";
    } finally {
      loading = false;
    }
    if (meta && !destroyed) void onWatchedDataChanged();
  }

  onMount(async () => {
    void refreshSaved();
    void metaScreenSettingsGet()
      .then((settings) => (metaScreen = settings))
      .catch((failure) => console.warn("meta screen settings failed", failure));
    void tmdbSettingsGet()
      .then((settings) => (tmdbSettings = settings))
      .catch((failure) => console.warn("tmdb settings failed", failure));
    void mdblistSettingsGet()
      .then((settings) => {
        mdbListActive = settings.enabled && (settings.apiKey.trim() !== "" || settings.accountScope !== null);
        ratingOrder = settings.ratingOrder;
      })
      .catch((failure) => console.warn("mdblist settings failed", failure));
    await loadMeta();
  });

  onMount(() => {
    void streamAutoPlaySettingsGet()
      .then(async (settings) => {
        showManualPlayOption = await streamAutoPlayEffectivelyEnabled(settings);
      })
      .catch(() => {});
  });

  // Watched marks and progress: the poster's watched state, the episode badges and progress
  // bars, and `reconcileSeriesWatchedState` when the screen opens and whenever the watched keys
  // or the progress entries change.
  let watchState = $state<DetailsWatchedState | null>(null);
  // `seriesAction` / `movieProgress`: refreshed with the watched state.
  let primaryAction = $state<DetailsPrimaryAction | null>(null);
  let shuffleProfile = $state<EpisodeShuffleProfile | null>(null);
  let shuffleVisit = $state(Date.now());
  let showShuffle = $state(false);
  let playbackCheck = $state({ canStream: true, canPlay: true });
  let playbackCheckGeneration = 0;
  let showManualPlayOption = $state(false);
  let streamStartFromBeginning = $state(false);
  let streamManualSelection = $state(false);
  let destroyed = false;
  let stopWatchedEvents: UnlistenFn | null = null;
  let stopProgressEvents: UnlistenFn | null = null;
  let stopTraktAuthEvents: UnlistenFn | null = null;
  let stopMdbListAuthEvents: UnlistenFn | null = null;

  async function refreshWatchState() {
    const current = meta;
    if (!current) return;
    try {
      const [state, action] = await Promise.all([
        detailsWatchedState(current),
        detailsPrimaryAction(current, shuffleVisit),
      ]);
      if (!destroyed && meta === current) primaryAction = action;
      if (!destroyed && meta === current) watchState = state;
    } catch (failure) {
      console.warn("watched state failed", failure);
    }
  }

  async function refreshShuffleProfile() {
    try {
      shuffleProfile = await shuffleProfileGet();
    } catch (failure) {
      console.warn("shuffle profile failed", failure);
    }
  }

  async function onWatchedDataChanged() {
    await refreshWatchState();
    const current = meta;
    if (current && !destroyed) {
      void detailsReconcileSeries(current).catch((failure) => console.warn("series reconcile failed", failure));
    }
  }

  onMount(() => {
    void refreshShuffleProfile();
    void listen(EVENT_WATCHED, () => void onWatchedDataChanged()).then((stop) => {
      if (destroyed) stop();
      else stopWatchedEvents = stop;
    });
    void listen(EVENT_WATCH_PROGRESS, () => void onWatchedDataChanged()).then((stop) => {
      if (destroyed) stop();
      else stopProgressEvents = stop;
    });
    // Trakt connection and the Comments setting (`shouldShowComments`).
    void traktAuthState()
      .then((state) => {
        if (!destroyed) traktAuth = state;
      })
      .catch(() => {});
    // `MetaDetailsScreen.kt:461-476`: a Trakt connection or MDBList change re-enriches the meta.
    void listen<TraktAuthUiState>("trakt-auth-changed", ({ payload }) => {
      const modeChanged = traktAuth !== null && traktAuth.mode !== payload.mode;
      traktAuth = payload;
      if (modeChanged) refreshRelated();
    }).then((stop) => {
      if (destroyed) stop();
      else stopTraktAuthEvents = stop;
    });
    void listen("mdblist-auth-changed", () => refreshMdbListRatings()).then((stop) => {
      if (destroyed) stop();
      else stopMdbListAuthEvents = stop;
    });
  });

  onDestroy(() => {
    destroyed = true;
    stopWatchedEvents?.();
    stopProgressEvents?.();
    stopTraktAuthEvents?.();
    stopMdbListAuthEvents?.();
    void cancelRequest(requestId);
  });

  const isSeriesLike = $derived(
    meta?.type === "series" || (meta?.videos.some((video) => video.season !== null || video.episode !== null) ?? false),
  );
  const savedShuffle = $derived.by((): EpisodeShuffleSettings => {
    const saved = meta ? (shuffleProfile?.shows[meta.id] ?? { enabled: false, includeWatched: false }) : { enabled: false, includeWatched: false };
    const seriesType = isEpisodicType(meta?.type, false);
    return {
      enabled: saved.enabled && (shuffleProfile?.available ?? false) && seriesType,
      includeWatched: saved.includeWatched,
    };
  });
  const hasShuffleEpisodes = $derived(
    meta?.videos.some((video) => (video.season ?? 0) > 0 && (video.episode ?? 0) > 0) ?? false,
  );
  const showShuffleButton = $derived(
    // `meta.type.lowercase() in setOf("series", "tv", "show", "tvshow")` (no anime).
    (shuffleProfile?.available ?? false) &&
      isEpisodicType(meta?.type, false) &&
      (savedShuffle.enabled || hasShuffleEpisodes),
  );

  async function saveShuffle(next: EpisodeShuffleSettings, profileId?: number): Promise<boolean> {
    if (!meta) return false;
    const current = savedShuffle;
    let saved = false;
    try {
      saved = await shuffleSave(meta.id, next, profileId ?? null);
    } catch (failure) {
      console.warn("shuffle save failed", failure);
    }
    if (!saved) {
      showToast(t("shuffle_save_failed"));
      return false;
    }
    await refreshShuffleProfile();
    const changed = current.enabled !== next.enabled || (next.enabled && current.includeWatched !== next.includeWatched);
    if (changed) {
      showToast(
        !next.enabled
          ? t("shuffle_disabled")
          : next.includeWatched
            ? t("shuffle_enabled_all")
            : t("shuffle_enabled_unwatched"),
      );
    }
    await refreshWatchState();
    return true;
  }

  function onShuffleClick() {
    if (savedShuffle.enabled) void saveShuffle({ ...savedShuffle, enabled: false });
    else showShuffle = true;
  }

  function toggleWatched() {
    if (!meta) return;
    void detailsToggleWatched(meta).catch((failure) => console.warn("toggle watched failed", failure));
  }

  // `MetaDetailsScreen`'s trailer popup state (desktop: `TrailerPlaybackMode.IN_APP` with YouTube
  // playback enabled, so every trailer plays in the app).
  let selectedTrailer = $state<MetaTrailer | null>(null);
  let trailerPlaybackSource = $state<TrailerPlaybackSource | null>(null);
  let trailerLoading = $state(false);
  let trailerErrorMessage = $state<string | null>(null);
  let trailerRequestToken = 0;

  // `deferredMetaWorkAllowed`: deferred work starts 250 ms after the meta is shown. The streams
  // screen is a separate destination upstream, so leaving for it and coming back starts over.
  let deferredMetaWorkAllowed = $state(false);
  $effect(() => {
    const id = meta?.id;
    const covered = showStreams;
    deferredMetaWorkAllowed = false;
    if (!id || covered) return;
    const timer = setTimeout(() => (deferredMetaWorkAllowed = true), 250);
    return () => clearTimeout(timer);
  });

  // The hero trailer: `selectHeroTrailer` over the trailers (desktop plays YouTube in the app),
  // resolved once deferred work is allowed when Hero Trailer Playback is on.
  const heroTrailerPlaybackEnabled = $derived(
    (metaScreen?.heroTrailerPlayback ?? false) &&
      APP_FEATURE_POLICY.heroTrailerPlaybackSupported &&
      APP_FEATURE_POLICY.trailerPlaybackMode === "IN_APP",
  );
  const visibleTrailers = $derived(
    APP_FEATURE_POLICY.youTubeTrailerPlaybackEnabled
      ? (meta?.trailers ?? [])
      : (meta?.trailers ?? []).filter((trailer) => trailer.url !== null),
  );
  let heroTrailerPlaybackSource = $state<TrailerPlaybackSource | null>(null);
  let heroTrailerReady = $state(false);
  let heroTrailerFinished = $state(false);
  let isLeavingDetails = $state(false);
  $effect(() => {
    const trailers = meta?.trailers;
    const allowed = deferredMetaWorkAllowed;
    const enabled = heroTrailerPlaybackEnabled;
    heroTrailerPlaybackSource = null;
    heroTrailerReady = false;
    heroTrailerFinished = false;
    if (!allowed || !enabled || !trailers || trailers.length === 0) return;
    let cancelled = false;
    void trailerResolveHero($state.snapshot(trailers))
      .then((source) => {
        if (cancelled) return;
        if (source) heroTrailerPlaybackSource = source;
        else heroTrailerFinished = true;
      })
      .catch(() => {
        if (!cancelled) heroTrailerFinished = true;
      });
    return () => {
      cancelled = true;
    };
  });
  const heroTrailerSourceUrl = $derived(
    heroTrailerPlaybackSource?.videoUrl &&
      heroTrailerPlaybackEnabled &&
      !heroTrailerFinished &&
      !isLeavingDetails
      ? heroTrailerPlaybackSource.videoUrl
      : null,
  );
  const heroTrailerSourceAudioUrl = $derived(
    heroTrailerSourceUrl !== null && heroTrailerPlaybackSource?.audioUrl ? heroTrailerPlaybackSource.audioUrl : null,
  );
  // `isHeroCollapsed`: scrolled past the measured hero.
  const isHeroCollapsed = $derived(heroBaseHeight > 0 && scrollY > heroBaseHeight);
  const heroTrailerPlayWhenReady = $derived(heroTrailerSourceUrl !== null && !isLeavingDetails && !isHeroCollapsed);

  function finishHeroTrailer() {
    heroTrailerReady = false;
    heroTrailerFinished = true;
  }

  /**
   * The failed-load message (`MetaDetailsScreen.kt:538-542`): the network condition first, then
   * the repository's message (`details_no_addon_meta`, `details_load_failed_all_addons`, or a
   * media server's `ServerFailure.message()`).
   */
  const errorMessage = $derived.by(() => {
    if (networkStatus.condition === "NoInternet") return t("details_check_connection");
    if (networkStatus.condition === "ServersUnreachable") return t("details_servers_unreachable");
    if (error === "NO_ADDON_META") return t("details_no_addon_meta");
    return serverFailureText(error) ?? t("details_load_failed_all_addons");
  });

  /** `onBackFromDetails`. */
  function onBackFromDetails() {
    isLeavingDetails = true;
    finishHeroTrailer();
    onBack();
  }

  /** `MetaTrailer.youtubePlaybackUrl`. */
  function youtubePlaybackUrl(trailer: MetaTrailer): string {
    return trailer.key.startsWith("http://") || trailer.key.startsWith("https://")
      ? trailer.key
      : `https://www.youtube.com/watch?v=${trailer.key}`;
  }

  /** `resolveTrailer`: a direct URL plays as it is; a YouTube key resolves in the background. */
  function resolveTrailer(trailer: MetaTrailer) {
    selectedTrailer = trailer;
    trailerErrorMessage = null;
    trailerRequestToken += 1;
    if (trailer.url !== null) {
      trailerPlaybackSource = { videoUrl: trailer.url, audioUrl: null };
      trailerLoading = false;
      return;
    }
    if (!APP_FEATURE_POLICY.youTubeTrailerPlaybackEnabled) {
      trailerPlaybackSource = null;
      trailerLoading = false;
      trailerErrorMessage = t("trailer_no_playable_stream");
      return;
    }
    trailerPlaybackSource = null;
    trailerLoading = true;
    const token = trailerRequestToken;
    void trailerResolve(youtubePlaybackUrl(trailer))
      .catch(() => null)
      .then((resolved) => {
        if (token !== trailerRequestToken) return;
        trailerPlaybackSource = resolved;
        trailerErrorMessage = resolved === null ? t("trailer_no_playable_stream") : null;
        trailerLoading = false;
      });
  }

  function dismissTrailer() {
    trailerRequestToken += 1;
    trailerLoading = false;
    trailerPlaybackSource = null;
    trailerErrorMessage = null;
    selectedTrailer = null;
  }

  // The desktop layout's episode `NuvioPosterZoomActionOverlay` / `SeasonWatchedActionSheet`.
  let episodeOverlay = $state<{
    video: MetaVideo;
    anchor: PosterZoomAnchor;
    subtitle: string;
    actions: PosterZoomAction[];
  } | null>(null);
  let seasonSheet = $state<{ season: number; actions: SeasonWatchedActions } | null>(null);

  function ratingMedia(parent: MetaDetails, video?: MetaVideo): RatingMedia {
    return {
      contentType: parent.type,
      metaId: parent.id,
      title: parent.name,
      releaseInfo: parent.releaseInfo ?? null,
      imdbId: parent.imdbId ?? null,
      videoId: video?.id ?? null,
      season: video?.season ?? null,
      episode: video?.episode ?? null,
      episodeTitle: video?.title ?? null,
    };
  }
  const seasonLabelOf = (value: number) => (value <= 0 ? t("episodes_specials") : t("episodes_season", value));

  async function openEpisodeOverlay(video: MetaVideo, anchor: PosterZoomAnchor) {
    const current = meta;
    if (!current || episodeOverlay) return;
    try {
      const videoIndex = current.videos.indexOf(video);
      const state = await detailsEpisodeActions(current, videoIndex);
      if (destroyed || meta !== current || episodeOverlay) return;
      const season = video.season ?? 0;
      const seasonLabel = seasonLabelOf(season);
      const actions: PosterZoomAction[] = [];
      const rewatched = watchState?.episodes[videoIndex]?.rewatched ?? false;
      if (state.episodeWatched && watchState?.hasActiveRewatch) {
        actions.push({
          icon: "refresh",
          label: rewatched ? t("episode_mark_not_rewatched") : t("episode_mark_rewatched"),
          onSelected: () => void toggleEpisodeRewatched(ratingMedia(current, video), rewatched),
        });
      }
      // A recorded rewatch owns the episode until it is removed: only the rewatch action shows, and
      // the original watch can be cleared once the rewatch is gone.
      if (!rewatched) {
        actions.push({
          icon: "checkCircle",
          label: state.episodeWatched ? t("episode_mark_unwatched") : t("episode_mark_watched"),
          onSelected: () => toggleEpisodes({ kind: "episode", videoIndex }, state.episodeWatched),
        });
      }
      if (state.canMarkPrevious) {
        actions.push({
          icon: "doneAll",
          label: state.previousWatched ? t("episode_mark_previous_unwatched") : t("episode_mark_previous_watched"),
          onSelected: () => toggleEpisodes({ kind: "previous", videoIndex }, state.previousWatched),
        });
      }
      actions.push({
        icon: "playlistAddCheckCircle",
        label: state.seasonWatched ? t("episode_mark_season_unwatched", seasonLabel) : t("episode_mark_season_watched", seasonLabel),
        onSelected: () => toggleEpisodes({ kind: "season", season }, state.seasonWatched),
      });
      // `play_manually` while auto-play is effectively on (`MetaDetailsScreen.kt:2175-2208`).
      if (showManualPlayOption) {
        actions.push({
          icon: "playArrow",
          label: t("play_manually"),
          onSelected: () => playEpisode(video, { manual: true }),
        });
      }
      // `localizedSeasonEpisodeCode ?: seasonLabel`.
      const subtitle =
        video.season !== null && video.episode !== null ? t("streams_episode_badge", video.season, video.episode) : seasonLabel;
      episodeOverlay = { video, anchor, subtitle, actions };
    } catch (failure) {
      console.warn("episode actions failed", failure);
    }
  }

  async function openSeasonSheet(value: number) {
    const current = meta;
    if (!current) return;
    try {
      const actions = await detailsSeasonActions(current, value);
      if (!destroyed && meta === current) seasonSheet = { season: value, actions };
    } catch (failure) {
      console.warn("season actions failed", failure);
    }
  }

  function toggleEpisodes(scope: EpisodeWatchScope, currentlyWatched: boolean) {
    if (!meta) return;
    void detailsToggleEpisodes(meta, scope, currentlyWatched).catch((failure) =>
      console.warn("toggle episodes failed", failure),
    );
  }

  const REWATCH_MESSAGES: Record<EpisodeRewatchOutcome, string | null> = {
    marked: "detail_episode_marked_rewatched",
    unmarked: "detail_episode_marked_not_rewatched",
    tooSoon: "detail_rewatch_too_soon",
    notRecorded: "detail_rewatch_not_recorded",
    failed: "detail_rewatch_update_failed",
    pending: null,
  };

  /** `EpisodeRewatchActions`: writes or removes the Simkl rewatch of a watched episode. */
  async function toggleEpisodeRewatched(media: RatingMedia, rewatched: boolean) {
    try {
      const outcome = await (rewatched ? episodeUnmarkRewatched(media) : episodeMarkRewatched(media));
      const message = REWATCH_MESSAGES[outcome];
      if (message) showToast(t(message));
    } catch (failure) {
      console.warn("episode rewatch failed", failure);
      showToast(t("detail_rewatch_update_failed"));
    }
  }

  function playEpisode(video: MetaVideo, options?: { startFromBeginning?: boolean; manual?: boolean }) {
    episode = video;
    streamStartFromBeginning = options?.startFromBeginning ?? false;
    streamManualSelection = options?.manual ?? false;
    showStreams = true;
  }

  async function refreshSaved() {
    try {
      saved = await libraryContains(item.type, item.id);
    } catch (failure) {
      console.warn("library state failed", failure);
    }
  }

  /**
   * `MetaDetails.toMetaPreview` / `toLibraryItem` (`LibraryModels.kt:68-83`): the loaded meta,
   * poster-shaped, rather than the card that opened the page (DET-22).
   */
  function libraryPreview(): MetaPreview {
    const current = meta;
    if (!current) return item;
    return {
      ...item,
      id: current.id,
      type: current.type,
      name: current.name,
      poster: current.poster,
      banner: current.background,
      logo: current.logo,
      description: current.description,
      releaseInfo: current.releaseInfo,
      imdbRating: current.imdbRating,
      genres: current.genres,
      posterShape: "poster",
      landscapePoster: null,
    };
  }

  async function toggleSaved() {
    const preview = libraryPreview();
    const wasSaved = saved;
    try {
      if (wasSaved) {
        await libraryRemove(preview.type, preview.id, preview.name);
        saved = false;
        showLibraryToggleFeedback(null, wasSaved);
      } else {
        const result = await libraryAdd({
          ...previewToLibrary(preview),
          imdbId: preview.id.startsWith("tt") ? preview.id : undefined,
        });
        saved = true;
        showLibraryToggleFeedback(result, wasSaved);
      }
    } catch (failure) {
      if (failure instanceof RemovalCancelled) return;
      // `error.message ?: tracking_lists_update_failed`: a command rejects with a bare string, an
      // i18n key such as `library_server_title_unsupported` or a `ui_text` marker
      // (`MetaDetailsScreen.kt:602-634`).
      const message = String(failure instanceof Error ? failure.message : failure).trim();
      showToast(message ? localizeMessage(message) : t("tracking_lists_update_failed"));
    }
  }

  // `DesktopDetailBackdrop`: `originalTmdbImageUrl(meta.background ?: meta.poster)`.
  const backdropUrl = $derived(meta?.background ?? meta?.poster ?? null);
  const backdrops = $derived(originalTmdbImageUrl(backdropUrl));

  // `MetaScreenBackgroundMode.DominantColor` (the default): the backdrop's dominant swatch
  // blended over the background colours the page, the side fade and the scrolled background.
  let backdropImage = $state<HTMLImageElement>();
  let dominantColor = $state<string | null>(null);
  // `extractedDominantColor` for the scrollbar (`adaptiveScrollbarColorEnabled` on the desktop
  // layout with a backdrop): `colorScheme.background` until the swatch is known.
  let scrollbarBackdrop = $state<string | null>(null);
  function backgroundHex(): string {
    return getComputedStyle(document.documentElement).getPropertyValue("--nuvio-bg").trim();
  }
  $effect(() => {
    const url = backdrops;
    dominantColor = null;
    scrollbarBackdrop = url ? backgroundHex() : null;
    if (!url || !backdropImage) return;
    let current = true;
    void dominantBackdropColors(url, backdropImage).then((colors) => {
      if (!current || !colors) return;
      dominantColor = colors.backdrop;
      scrollbarBackdrop = colors.dominant;
    });
    return () => {
      current = false;
    };
  });
  // `seriesActionVideo`: the episode of the series action, by season and episode or by its
  // playback id.
  const seriesActionVideo = $derived.by((): MetaVideo | null => {
    const action = primaryAction?.series;
    if (!meta || !action) return null;
    return (
      meta.videos.find((video) =>
        action.seasonNumber !== null && action.episodeNumber !== null
          ? video.season === action.seasonNumber && video.episode === action.episodeNumber
          : (video.season !== null && video.episode !== null
              ? `${meta!.id}:${video.season}:${video.episode}`
              : video.id || meta!.id) === action.videoId,
      ) ?? null
    );
  });
  // `hasEpisodes` (`MetaDetailsScreen.kt:724`): only videos with a season or an episode number.
  const hasEpisodes = $derived(
    meta?.videos.some((video) => video.season !== null || video.episode !== null) ?? false,
  );
  // `(meta.type == "series" || hasEpisodes) && seriesAction != null`: Play targets the series
  // action's episode for every episodic type, not only `series` (DET-01).
  const seriesPlayAction = $derived(isSeriesLike ? (primaryAction?.series ?? null) : null);
  // `seriesStreamVideoId ?: seriesAction?.videoId ?: meta.id`.
  const primaryVideoId = $derived(
    (seriesActionVideo?.id || null) ?? primaryAction?.series?.videoId ?? meta?.id ?? item.id,
  );
  const primarySeason = $derived(primaryAction?.series?.seasonNumber ?? null);
  const primaryEpisodeNumber = $derived(primaryAction?.series?.episodeNumber ?? null);

  /**
   * The episode the series action plays: its video in `meta.videos`, or (when the action's
   * episode is not listed) one built from the action, as upstream passes the action's id,
   * season, episode, title and thumbnail to `onPlay`.
   */
  function seriesActionEpisode(): MetaVideo | null {
    const action = seriesPlayAction;
    if (!action) return null;
    if (seriesActionVideo) return seriesActionVideo;
    return {
      id: action.videoId,
      title: action.episodeTitle ?? "",
      released: null,
      available: true,
      thumbnail: action.episodeThumbnail,
      seasonPoster: null,
      season: action.seasonNumber,
      episode: action.episodeNumber,
      overview: null,
      runtime: null,
      rating: null,
    };
  }
  const shufflePoolEmpty = $derived(savedShuffle.enabled && !primaryAction?.series);
  $effect(() => {
    const currentMeta = meta;
    if (!currentMeta) return;
    const generation = ++playbackCheckGeneration;
    void playbackAvailability(
      currentMeta.type,
      primaryVideoId,
      currentMeta.id,
      currentMeta.type,
      primarySeason,
      primaryEpisodeNumber,
    )
      .then((result) => {
        if (generation === playbackCheckGeneration) playbackCheck = result;
      })
      .catch(() => {
        if (generation === playbackCheckGeneration) {
          playbackCheck = { canStream: true, canPlay: true };
        }
      });
  });
  const playEnabled = $derived(
    shufflePoolEmpty || playbackCheck.canPlay,
  );
  // `playButtonLabel` / DesktopDetailHero/DetailActionButtons: disabled always reads
  // `playback_unavailable`; otherwise shufflePoolEmpty -> choose episodes first.
  const playLabel = $derived(
    !playEnabled
      ? t("playback_unavailable")
      : shufflePoolEmpty
        ? t("shuffle_change_selection")
        : seriesPlayAction
          ? seriesPrimaryActionLabel(seriesPlayAction)
          : meta?.type !== "series" && !hasEpisodes && primaryAction?.movieResume
            ? t("action_resume")
            : meta?.type !== "series" && !hasEpisodes && watchState?.posterWatched
              ? t("action_watch_again")
              : t("action_play"),
  );
  const onPrimaryPlayLongClick = $derived(
    !shufflePoolEmpty && showManualPlayOption && playbackCheck.canStream
      ? () => {
          episode = seriesActionEpisode();
          streamStartFromBeginning = false;
          streamManualSelection = true;
          showStreams = true;
        }
      : undefined,
  );

  // `castSectionSizing` from the section width.
  const castSizing = $derived.by(() => {
    const w = Math.max(0, contentWidth - pagePadding * 2);
    if (w >= 1200) return { avatar: 100, item: 112, gap: 20, name: 16, role: 14 };
    if (w >= 840) return { avatar: 90, item: 102, gap: 18, name: 15, role: 13 };
    if (w >= 600) return { avatar: 85, item: 98, gap: 16, name: 14, role: 12 };
    return { avatar: 80, item: 92, gap: 16, name: 14, role: 12 };
  });

  const extraRows = $derived.by(() => {
    if (!meta) return [];
    const rows: [string, string | null][] = [
      [t("details_status"), meta.status ? localizedMediaStatusLabel(meta.status, isSeriesLike) : null],
      [t("details_release_info"), meta.releaseInfo ? formatReleaseDateForDisplay(meta.releaseInfo) : null],
      [t("details_runtime"), formatRuntime(meta.runtime)],
      [t("details_certification"), meta.ageRating],
      [t("details_origin_country"), meta.country],
      [t("details_original_language"), meta.language?.toUpperCase() ?? null],
    ];
    return rows.filter((row): row is [string, string] => Boolean(row[1]?.trim()));
  });

  function episodeRuntime(minutes: number | null): string | null {
    if (!minutes || minutes <= 0) return null;
    const hours = Math.floor(minutes / 60);
    const rest = minutes % 60;
    if (hours > 0 && rest > 0) return t("details_runtime_hours_minutes", hours, rest);
    if (hours > 0) return t("details_runtime_hours_only", hours);
    return t("details_runtime_minutes_only", rest);
  }

  function initials(name: string): string {
    const parts = name.trim().split(/\s+/).filter(Boolean);
    if (parts.length >= 2) return `${parts[0][0]}${parts[parts.length - 1][0]}`.toUpperCase();
    return (parts[0] ?? "").slice(0, 2).toUpperCase();
  }
</script>

{#snippet detailSection(key: MetaScreenSectionKey, meta: MetaDetails, showHeader: boolean = true)}
  <!-- `ConfiguredMetaSections` (no tab layout): one section, shown only with content
       (`metaSectionHasContent`). -->
  {#if key === "EPISODES"}
    {#if meta.videos.some((video) => video.season !== null || video.episode !== null)}
      <section class="detail-section" data-episodes-section>
        <DetailSeriesContent
          meta={metaWithEpisodeRatings ?? meta}
          width={Math.max(0, contentWidth - pagePadding * 2)}
          {pagePadding}
          cornerRadius={posterStyle?.cornerRadiusDp ?? 12}
          watchStates={watchState?.episodes ?? []}
          episodeCardStyle={metaScreen?.episodeCardStyle ?? "Horizontal"}
          episodeRatingsVisibility={metaScreen?.episodeRatingsVisibility ?? "SHOW_ALL"}
          blurUnwatchedEpisodes={metaScreen?.blurUnwatchedEpisodes ?? false}
          focusedEpisode={focusedEpisode}
          preferredSeasonNumber={primaryAction?.series?.seasonNumber ?? null}
          preferredEpisodeNumber={primaryAction?.series?.episodeNumber ?? null}
          {onBackdrop}
          onEpisodeClick={playEpisode}
          onEpisodeLongPress={(video, anchor) => void openEpisodeOverlay(video, anchor)}
          onSeasonLongPress={(value) => void openSeasonSheet(value)}
        />
      </section>
    {/if}
  {:else if key === "PRODUCTION"}
    {#if meta.productionCompanies.length > 0 || meta.networks.length > 0}
      <section class="detail-section">
        <DetailProductionSection
          {meta}
          width={Math.max(0, contentWidth - pagePadding * 2)}
          {showHeader}
          onCompanyClick={openCompany}
        />
      </section>
    {/if}
  {:else if key === "CAST"}
    {#if meta.cast.length > 0}
      <!-- `DetailCastSection` -->
      <section class="detail-section">
        {#if showHeader}<h2>{t("settings_meta_cast")}</h2>{/if}
        <ShelfRow rowClass="cast-row" rowStyle={`gap:${castSizing.gap}px`}>
          {#each meta.cast as person, index (`${person.name}-${person.role ?? ""}-${index}`)}
            <button
              type="button"
              class="cast-item"
              style={`width:${castSizing.item}px`}
              disabled={person.tmdbId === null || person.tmdbId <= 0}
              onclick={() => openCastMember(person)}
            >
              <span
                class="cast-avatar"
                class:card-depth={isCardDepthEnabledFor("cast")}
                style={`width:${castSizing.avatar}px;height:${castSizing.avatar}px;${cardDepthCss("cast")}`}
              >
                {#if person.photo}
                  <img src={imageUrl(person.photo, "castAvatar")} alt={person.name} loading="lazy" />
                {:else}
                  <span class="cast-initials">{initials(person.name)}</span>
                {/if}
              </span>
              <span class="cast-name" style={`font-size:calc(${castSizing.name}px * var(--nuvio-font-scale))`}>{person.name}</span>
              {#if person.role?.trim()}
                <span class="cast-role" style={`font-size:calc(${castSizing.role}px * var(--nuvio-font-scale))`}>{person.role}</span>
              {/if}
            </button>
          {/each}
        </ShelfRow>
      </section>
    {/if}
  {:else if key === "TRAILERS"}
    {#if visibleTrailers.length > 0}
      <section class="detail-section">
        <DetailTrailersSection
        trailers={visibleTrailers}
          width={Math.max(0, contentWidth - pagePadding * 2)}
          {pagePadding}
          cornerRadius={posterStyle?.cornerRadiusDp ?? 12}
          fallbackThumbnail={meta.background ?? meta.poster}
          {showHeader}
          onTrailerClick={resolveTrailer}
        />
      </section>
    {/if}
  {:else if key === "COMMENTS"}
    {#if sectionHasContent("COMMENTS", meta)}
      <section class="detail-section">
        <DetailCommentsSection
          comments={traktComments}
          isLoading={isCommentsLoading}
          isLoadingMore={isCommentsLoadingMore}
          canLoadMore={canLoadMoreComments({ currentPage: commentsCurrentPage, pageCount: commentsPageCount })}
          error={commentsError}
          onRetry={retryComments}
          onLoadMore={() => void loadMoreComments()}
          {showHeader}
          {pagePadding}
        />
      </section>
    {/if}
  {:else if key === "DETAILS"}
    {#if extraRows.length > 0}
      <!-- `DetailAdditionalInfoSection` -->
      <section class="detail-section">
        {#if showHeader}<h2>{isSeriesLike ? t("details_show_details") : t("details_movie_details")}</h2>{/if}
        <div class="info-rows">
          {#each extraRows as [label, value], index (label)}
            <div class="info-row">
              <span class="info-label">{label}</span>
              <span class="info-value">{value}</span>
            </div>
            {#if index < extraRows.length - 1}<div class="info-divider"></div>{/if}
          {/each}
        </div>
      </section>
    {/if}
  {:else if key === "COLLECTION"}
    {#if !meta.videos.some((video) => video.season !== null || video.episode !== null) && meta.collectionName !== null && meta.collectionItems.length > 0}
      <section class="detail-section">
        <DetailPosterRailSection
          title={showHeader ? meta.collectionName : ""}
          items={customPosterMetas(meta.collectionItems, "details")}
          {posterStyle}
          {pagePadding}
          {tmdbSettings}
          {onBackdrop}
          onOpen={onOpenMeta}
        />
      </section>
    {/if}
  {:else if key === "MORE_LIKE_THIS"}
    {#if meta.moreLikeThis.length > 0}
      <section class="detail-section">
        <DetailPosterRailSection
          title={showHeader ? t("details_more_like_this") : ""}
          items={customPosterMetas(meta.moreLikeThis, "details")}
          {posterStyle}
          {pagePadding}
          {tmdbSettings}
          sourceLabel={meta.moreLikeThisSource === "TMDB"
            ? t("detail_more_like_this_powered_by_tmdb")
            : meta.moreLikeThisSource === "TRAKT"
              ? t("detail_more_like_this_powered_by_trakt")
              : meta.moreLikeThisSource === "SIMKL"
                ? t("detail_more_like_this_powered_by_simkl")
                : null}
          {onBackdrop}
          onOpen={onOpenMeta}
        />
      </section>
    {/if}
  {/if}
{/snippet}

<article
  class="details"
  bind:this={detailsRoot}
  use:desktopVerticalDragScroll={{
    scroller: "window",
    connection: () => (meta && !loading && !error ? heroStretchState : null),
    onScrollInProgress: (active) => (dragScrolling = active),
  }}
  data-compose-route
  bind:clientWidth={articleWidth}
  data-cinematic={backgroundMode === "Cinematic"}
  style:--page-pad="{pagePadding}px"
  style:--detail-fade={(backgroundMode !== "Normal" ? dominantColor : null) ?? "var(--nuvio-bg)"}
>
  {#if loading}
    <!-- `NuvioLoadingIndicator` in the centre while the meta loads. -->
    <div class="state">
      <NuvioLoadingIndicator />
    </div>
  {:else if error}
    <!-- Failed to load: titleLarge title, bodyMedium message, 8 dp apart, then Retry. -->
    <div class="state">
      <div class="error-state">
        <h1 class="error-title">{t("details_failed_to_load")}</h1>
        <p class="error-message">{errorMessage}</p>
        <button
          type="button"
          class="retry"
          onclick={() => {
            requestNetworkRefresh(true);
            void loadMeta();
          }}>{t("action_retry")}</button
        >
      </div>
    </div>
  {/if}
  {#if !meta || loading || error}
    <!-- `NuvioBackButton` while there is no meta (`MetaDetailsScreen.kt:2038-2063`). -->
    <button type="button" class="back" aria-label={t("action_back")} onclick={onBack}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path
          d="M19 11H7.83l4.88-4.88c.39-.39.39-1.03 0-1.42a.996.996 0 0 0-1.41 0l-6.59 6.59a.996.996 0 0 0 0 1.41l6.59 6.59a.996.996 0 1 0 1.41-1.41L7.83 13H19c.55 0 1-.45 1-1s-.45-1-1-1z"
        />
      </svg>
    </button>
  {/if}
  {#if meta && !loading && !error}
    <!-- `DesktopDetailBackdrop`: fixed behind the page; the side fade covers the artwork frame. -->
    <div
      class="backdrop"
      style={backdropStyle}
      style:--fade-k={heroTrailerReady ? 0.3 : 1}
      aria-hidden="true"
    >
      {#if backgroundMode === "Cinematic" && backdrops}
        <HomeBackdrop items={[{ banner: backdrops }]} mode="Cinematic" page={0} progress={0} atTop={scrollY <= 0} />
      {/if}
      {#if backdrops}
        <img
          bind:this={backdropImage}
          crossorigin="anonymous"
          class="backdrop-art backdrop-image"
          class:fit={backdropFit}
          src={imageUrl(backdrops, "detailBackdrop")}
          alt=""
        />
      {/if}
      {#if heroTrailerSourceUrl}
        <!-- `HeroTrailerPlayerSurface(fillFrame = true)` on the artwork frame, faded in when ready. -->
        <div class="backdrop-art hero-trailer" class:ready={heroTrailerReady}>
          <HeroTrailerPlayerSurface
            videoUrl={heroTrailerSourceUrl}
            audioUrl={heroTrailerSourceAudioUrl}
            playWhenReady={heroTrailerPlayWhenReady}
            muted={heroTrailerAudioState.muted}
            fillFrame
            onReady={() => {
              if (!heroTrailerFinished) heroTrailerReady = true;
            }}
            onEnded={finishHeroTrailer}
            onError={finishHeroTrailer}
          />
        </div>
      {/if}
      {#if cinematic}
        <div class="backdrop-gradients">
          <div class="backdrop-gradient-top"></div>
          <div class="backdrop-gradient-side"></div>
        </div>
      {:else}
        <div class="backdrop-fade"></div>
      {/if}
    </div>

    <!-- Scrolled background: background colour fading in over 75 % of the hero height, max 0.86. -->
    <div class="scrolled-bg" style={`opacity:${scrolledAlpha}`} aria-hidden="true"></div>

    <!-- `NuvioBackButton` (desktop): 48 dp, black at 0.34, 32 dp from the top. -->
    <button type="button" class="back" aria-label={t("action_back")} onclick={onBackFromDetails}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path
          d="M19 11H7.83l4.88-4.88c.39-.39.39-1.03 0-1.42a.996.996 0 0 0-1.41 0l-6.59 6.59a.996.996 0 0 0 0 1.41l6.59 6.59a.996.996 0 1 0 1.41-1.41L7.83 13H19c.55 0 1-.45 1-1s-.45-1-1-1z"
        />
      </svg>
    </button>

    <!-- `DesktopDetailHero` -->
    <header class="hero" bind:clientHeight={heroHeight} style:--hero-stretch={`${Math.max(0, heroStretchPx)}px`}>
      {#if heroTrailerSourceUrl}
        <!-- The hero trailer's sound: left of the fullscreen button, faded in when ready. -->
        <button
          type="button"
          class="hero-mute"
          class:ready={heroTrailerReady}
          disabled={!heroTrailerReady}
          aria-label={heroTrailerAudioState.muted ? t("compose_player_unmute") : t("compose_player_mute")}
          onclick={() => (heroTrailerAudioState.muted = !heroTrailerAudioState.muted)}
        >
          <Icon name={heroTrailerAudioState.muted ? "roundedVolumeOff" : "roundedVolumeUp"} size={24} />
        </button>
      {/if}
      <span class="hero-fullscreen">
        <FullscreenActionButton
          size={48}
          iconSize={24}
          containerColor="color-mix(in srgb, var(--nuvio-surface-card) 82%, transparent)"
          contentColor="var(--nuvio-text)"
        />
      </span>
      <div class="hero-body">
        {#if meta.logo && !logoFailed}
          <img
            class="hero-logo"
            src={imageUrl(meta.logo, "logo")}
            alt={t("detail_logo_content_description", meta.name)}
            onerror={() => (logoFailed = true)}
          />
        {:else}
          <h1 class="hero-title">{meta.name}</h1>
        {/if}
        <!-- `DesktopHeroMetaRow` -->
        <div class="hero-meta">
          {#each heroMetaItems as metaItem (metaItem)}
            <span class="meta-item">{metaItem}</span>
          {/each}
          {#if meta.ageRating?.trim()}
            <span class="age-badge">{meta.ageRating}</span>
          {/if}
          {#if validImdb && (metaScreen?.showOverallRatings ?? true) && !mdbListActive}
            <span class="imdb">
              {#if APP_FEATURE_POLICY.imdbRatingLogoEnabled}<img class="imdb-logo" {...ratingLogo("rating_imdb")} alt={t("source_imdb")} />{/if}{validImdb}
            </span>
          {/if}
          <!-- `DetailRating` (`meta.ratingReference()`), while a rating source applies. -->
          <DetailRating
            media={ratingMedia(meta)}
            title={meta.name}
          />
        </div>
        {#if mdbListActive && externalRatings.length > 0}
          <div class="hero-ratings">
            <DetailRatingsRow ratings={externalRatings} order={ratingOrder} />
          </div>
        {/if}
        {#if meta.genres.length > 0}
          <p class="genres">{meta.genres.slice(0, 4).join(" \u2022 ")}</p>
        {/if}
        {#if meta.description?.trim()}
          <!-- `ExpandableDescription(collapsedMaxLines = 4)` -->
          <button
            type="button"
            class="description"
            class:can-expand={canExpand}
            class:animating={descriptionHeight !== null}
            style:height={descriptionHeight === null ? undefined : `${descriptionHeight}px`}
            bind:this={descriptionButton}
            onclick={() => void toggleDescription()}
          >
            <span class="description-text" class:expanded={descriptionExpanded} bind:this={descriptionEl}
              >{meta.description}</span
            >
            {#if canExpand}
              <!-- The old text arrow is trimmed from the string; the chevron is an icon. -->
              <span class="show-more">
                <span class="show-more-label"
                  >{descriptionExpanded ? t("details_show_less") : t("details_show_more").trimEnd().replace(/\u25be$/, "").trimEnd()}</span
                >
                <Icon name={descriptionExpanded ? "keyboardArrowUp" : "keyboardArrowDown"} size={20} />
              </span>
            {/if}
          </button>
        {/if}
        <div class="hero-actions">
          <DetailActions
            {playLabel}
            {playEnabled}
            isSaved={saved}
            isWatched={watchState?.posterWatched ?? false}
            shuffleEnabled={savedShuffle.enabled}
            onShuffleClick={showShuffleButton ? onShuffleClick : undefined}
            onPlay={() => {
              if (shufflePoolEmpty) {
                showShuffle = true;
                return;
              }
              if (!playbackCheck.canPlay) return;
              // A movie (or a series without an action) plays `meta.id` with no episode.
              episode = seriesActionEpisode();
              streamStartFromBeginning = false;
              streamManualSelection = false;
              showStreams = true;
            }}
            onPlayLongClick={onPrimaryPlayLongClick}
            onToggleWatched={toggleWatched}
            onToggleSaved={toggleSaved}
            onChooseList={() => void openListPicker(libraryPreview(), refreshSaved)}
            {onBackdrop}
          />
        </div>
      </div>
    </header>

    <!-- `configuredMetaSectionItems` without the hero-owned sections (Actions, Overview): the
         enabled sections in the Detail Page order. -->
    <div class="detail-sections">
      {#each sectionUnits as unit (unit.id)}
        {#if unit.keys.length === 1}
          {@render detailSection(unit.keys[0], meta)}
        {:else}
          <section class="detail-section tab-group">
            <TabbedSectionGroup
              tabs={unit.keys.map((key) => ({ key, title: t(SECTION_TAB_TITLE_KEYS[key]) }))}
              initialKey={focusedEpisode && unit.keys.includes("EPISODES") ? "EPISODES" : null}
              width={Math.max(0, contentWidth - pagePadding * 2)}
            >
              {#snippet content(key)}
                {@render detailSection(key, meta!, false)}
              {/snippet}
            </TabbedSectionGroup>
          </section>
        {/if}
      {/each}
    </div>
  {/if}
</article>

{#if !showStreams}
  <NuvioDesktopVerticalScrollbar backgroundColor={scrollbarBackdrop} />
{/if}

{#if showStreams && meta}
  {#key episode?.id ?? meta.id}
    <StreamsPanel
      {meta}
      title={meta.name}
      logo={meta.logo}
      poster={meta.poster}
      background={meta.background}
      {episode}
      startFromBeginning={streamStartFromBeginning}
      manualSelection={streamManualSelection}
      onClose={() => {
        streamStartFromBeginning = false;
        streamManualSelection = false;
        showStreams = false;
      }}
    />
  {/key}
{/if}

{#if showShuffle && meta && showShuffleButton}
  <ShuffleSheet
    {meta}
    settings={savedShuffle}
    blurUnwatchedEpisodes={metaScreen?.blurUnwatchedEpisodes ?? false}
    onSave={saveShuffle}
    onPlay={(video) => playEpisode(video)}
    onPlayManually={(video) => playEpisode(video, { manual: true })}
    onStartFromBeginning={(video) => playEpisode(video, { startFromBeginning: true })}
    onDismiss={() => (showShuffle = false)}
  />
{/if}

{#if episodeOverlay && meta}
  {#key episodeOverlay}
    <NuvioPosterZoomActionOverlay
      title={episodeOverlay.video.title}
      subtitle={episodeOverlay.subtitle}
      anchor={episodeOverlay.anchor}
      actions={episodeOverlay.actions}
      onDismissed={() => (episodeOverlay = null)}
    />
  {/key}
{/if}

{#if selectedTrailer && meta}
  <TrailerPlayerPopup
    trailerTitle={selectedTrailer.displayName ?? selectedTrailer.name}
    trailerType={selectedTrailer.type}
    contentTitle={meta.name}
    playbackSource={trailerPlaybackSource}
    isLoading={trailerLoading}
    errorMessage={trailerErrorMessage}
    onDismiss={dismissTrailer}
    onRetry={() => selectedTrailer && resolveTrailer(selectedTrailer)}
  />
{/if}

{#if seasonSheet && meta}
  {@const sheetSeason = seasonSheet.season}
  <SeasonWatchedActionSheet
    seasonLabel={seasonLabelOf(sheetSeason)}
    actions={seasonSheet.actions}
    onDismiss={() => (seasonSheet = null)}
    onToggleSeasonWatched={() =>
      toggleEpisodes({ kind: "season", season: sheetSeason }, seasonSheet?.actions.seasonWatched ?? false)}
    onMarkPreviousSeasonsWatched={() => toggleEpisodes({ kind: "previousSeasons", season: sheetSeason }, false)}
  />
{/if}

<style>
  /* The dominant colour animates in over 320 ms (`LinearOutSlowInEasing`). */
  .details {
    position: relative;
    min-height: 100vh;
    transition: --detail-fade 320ms cubic-bezier(0, 0, 0.2, 1);
  }

  /* `DesktopDetailBackdrop`: fills the content area behind the list. The artwork frame is
     right-aligned; wider than 16:9 it is 16:9 plus the width past 24:9 (`ContentScale.Fit` between
     16:9 and 24:9, `Crop` otherwise), cropped at the -0.6 vertical bias. */
  .backdrop {
    position: fixed;
    inset: 0 0 0 var(--content-start, 0px);
    z-index: 0;
    background: var(--detail-fade);
    transition: --fade-k 300ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .backdrop-art,
  .backdrop-fade {
    position: absolute;
    top: 0;
    right: 0;
    width: var(--backdrop-width);
    height: 100%;
  }

  .backdrop-art {
    object-fit: cover;
    object-position: center 20%;
  }

  /* `DesktopDetailBackdrop` non-cinematic root: `heroStretchZoom(stretchPx)` from the top. */
  .details:not([data-cinematic="true"]) .backdrop {
    transform: scale(var(--backdrop-stretch-scale, 1));
    transform-origin: 50% 0%;
  }

  .details[data-cinematic="true"] .backdrop {
    bottom: auto;
    height: var(--backdrop-height, 100%);
    background: var(--detail-fade);
    transform: translateY(calc(-1 * var(--backdrop-offset, 0px)));
    opacity: var(--backdrop-opacity, 1);
    mask-image: var(--backdrop-feather);
    -webkit-mask-image: var(--backdrop-feather);
  }

  .details[data-cinematic="true"] .backdrop-image {
    transform: translate3d(0, var(--artwork-offset-y, 0px), 0) scale(var(--artwork-scale, 1));
    transform-origin: var(--artwork-origin, center center);
  }

  .backdrop-art.fit {
    object-fit: contain;
  }

  .backdrop-gradients {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .backdrop-gradient-top {
    position: absolute;
    inset: 0 0 auto 0;
    height: 160px;
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--detail-fade) calc(82% * var(--fade-k)), transparent) 0%,
      transparent 100%
    );
  }

  .backdrop-gradient-side {
    position: absolute;
    inset: 0;
    clip-path: inset(0 46% 0 0);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--detail-fade) calc(96% * var(--fade-k)), transparent) 0%,
      color-mix(in srgb, var(--detail-fade) calc(90% * var(--fade-k)), transparent) 8%,
      color-mix(in srgb, var(--detail-fade) calc(76% * var(--fade-k)), transparent) 16%,
      color-mix(in srgb, var(--detail-fade) calc(54% * var(--fade-k)), transparent) 26%,
      color-mix(in srgb, var(--detail-fade) calc(30% * var(--fade-k)), transparent) 36%,
      color-mix(in srgb, var(--detail-fade) calc(12% * var(--fade-k)), transparent) 46%,
      transparent 54%
    );
  }

  /* The trailer frame fades in over `sheetEnterMillis` once its first frame is up. */
  .hero-trailer {
    opacity: 0;
    transition: opacity 300ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .hero-trailer.ready {
    opacity: 1;
  }

  /* Side fade over the frame (0 / 0.12 / 0.34 / 0.62 / 0.86 / 1) and the bottom-left radial
     spread; with the trailer up the stops after the first fall to 30 % (`gradientIntensity`). */
  .backdrop-fade {
    background:
      radial-gradient(
        circle var(--spread-radius) at 0 115%,
        color-mix(in srgb, var(--detail-fade) calc(var(--spread-alpha) * var(--fade-k)), transparent) 0%,
        color-mix(in srgb, var(--detail-fade) calc(var(--spread-alpha) * var(--fade-k)), transparent) 55%,
        transparent 100%
      ),
      linear-gradient(
        90deg,
        var(--detail-fade) 0%,
        color-mix(in srgb, var(--detail-fade) calc(98% * var(--fade-k)), transparent) 12%,
        color-mix(in srgb, var(--detail-fade) calc(82% * var(--fade-k)), transparent) 34%,
        color-mix(in srgb, var(--detail-fade) calc(35% * var(--fade-k)), transparent) 62%,
        color-mix(in srgb, var(--detail-fade) calc(6% * var(--fade-k)), transparent) 86%,
        transparent 100%
      );
  }

  .scrolled-bg {
    position: fixed;
    inset: 0 0 0 var(--content-start, 0px);
    z-index: 0;
    background: var(--detail-fade);
    pointer-events: none;
  }

  .back {
    position: fixed;
    top: 32px;
    left: calc(var(--content-start, 0px) + var(--page-pad));
    z-index: 30;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgb(0 0 0 / 34%);
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .back svg {
    width: 24px;
    height: 24px;
    fill: currentColor;
  }

  .back:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  /* `DesktopDetailHero`: at least 660 dp tall, content bottom-start, max 760 dp, padded
     page-padding / 32 dp / 40 dp. */
  .hero {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    min-height: calc(660px + var(--hero-stretch, 0px));
  }

  .hero-fullscreen {
    position: absolute;
    top: 32px;
    right: var(--page-pad);
  }

  /* 48 dp circle, surfaceVariant at 0.82, 60 dp left of the fullscreen button. */
  .hero-mute {
    position: absolute;
    top: 32px;
    right: calc(var(--page-pad) + 60px);
    z-index: 2;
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
    opacity: 0;
    transition: opacity 300ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .hero-mute.ready {
    opacity: 1;
  }

  .hero-mute:disabled {
    cursor: default;
  }

  .hero-mute:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .hero-body {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    max-width: 760px;
    padding: 0 32px 40px var(--page-pad);
    box-sizing: border-box;
  }

  /* Logo: up to 560 dp wide, 120 dp tall, `Fit`, start-aligned. */
  .hero-logo {
    max-width: min(560px, 100%);
    height: 120px;
    object-fit: contain;
    object-position: left center;
  }

  /* Title fallback: `displayMd` 48 / 52, ExtraBold, three lines. */
  .hero-title {
    margin: 0;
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

  /* `DesktopHeroMetaRow`: 20 dp below the logo, items 16 dp apart. */
  .hero-meta {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 20px;
  }

  /* Material titleSmall (default font) at bodyLg 16 sp, Bold, onBackground. */
  .meta-item {
    color: var(--nuvio-text);
    font-family: system-ui, sans-serif;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 700;
    white-space: nowrap;
  }

  /* Age rating: 1 dp border at overlayLight (0.35), `Radius.sm`, 2 × 8 dp, 13 sp SemiBold muted. */
  .age-badge {
    border: 1px solid color-mix(in srgb, var(--nuvio-text) 35%, transparent);
    border-radius: 6px;
    padding: 2px 8px;
    color: var(--nuvio-text-muted);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
  }

  /* rating_imdb logo (30 × 16), 4 dp, titleSmall Bold in ImdbYellow. */
  .imdb {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: #f5c518;
    font-family: system-ui, sans-serif;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .imdb-logo {
    width: 30px;
    height: 16px;
    object-fit: contain;
  }

  /* `DetailRatingsRow`: 12 dp below the meta row, at most 520 dp wide. */
  .hero-ratings {
    margin-top: 12px;
    max-width: 520px;
  }

  /* Genres: 12 dp below, bodyMedium 14 sp SemiBold, onSurfaceVariant, one line. */
  .genres {
    margin: 12px 0 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }

  .description {
    display: flex;
    align-self: stretch;
    flex-direction: column;
    gap: 4px;
    margin-top: 16px;
    padding: 0;
    border: 0;
    background: transparent;
    font: inherit;
    text-align: left;
    cursor: default;
  }

  .description.animating {
    overflow: hidden;
  }

  .description.can-expand {
    cursor: pointer;
  }

  /* bodyLarge at bodyLg 16 / 22, onSurface, four lines collapsed. */
  .description-text {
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

  .description-text.expanded {
    display: block;
    -webkit-line-clamp: unset;
    line-clamp: unset;
  }

  /* `ExpandableDescription`: a row 12 dp in from each side, at least 32 dp tall, the bodyMedium
     onSurfaceVariant label (4 dp vertical padding) and a 20 dp chevron 5 dp apart. */
  .show-more {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 32px;
    padding: 0 12px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .show-more-label {
    padding: 4px 0;
  }

  /* 28 dp above the actions row. */
  .hero-actions {
    width: 100%;
    margin-top: 28px;
  }

  /* `DetailSectionContainer` (desktop): full width, page padding, 20 dp below each section. */
  .detail-sections {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    /* The last section's 20 dp, then `nuvioSafeBottomPadding(32.dp)`. */
    padding: 0 var(--page-pad) 32px;
  }

  .detail-section {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding-bottom: 20px;
  }

  /* One `DetailSectionContainer` holds the whole tab group. */
  .tab-group .detail-section {
    padding-bottom: 0;
  }

  /* `DetailSectionTitle`: titleLarge at 22 sp (>= 720 dp), SemiBold, onBackground. */
  .detail-section h2 {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* `CastItem`: column 8 dp apart; circular surfaceVariant avatar; name bodyMedium onSurface,
     role bodySmall onSurfaceVariant, centred, one line each. Rows bleed to the page edge. */
  :global(.cast-row) {
    display: flex;
    overflow-x: auto;
    margin: 0 calc(-1 * var(--page-pad));
    padding: 0 var(--page-pad);
    scrollbar-width: none;
  }

  .cast-item:disabled {
    cursor: default;
  }

  .cast-item:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .cast-item {
    flex: none;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .cast-avatar {
    position: relative;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
  }

  .cast-avatar img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cast-initials {
    color: var(--nuvio-text-muted);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .cast-name,
  .cast-role {
    width: 100%;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cast-name {
    color: var(--nuvio-text);
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `bodySmall` (Material default family, 0.4 sp tracking; the official app on Windows draws the
     role that much wider, WIN-04). */
  .cast-role {
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  /* `DetailInfoRow` (desktop): 10 dp vertical padding, 176 dp label in SemiBold onSurface 0.8,
     value Medium after 16 dp, 1 dp divider at onSurface 0.10; at most 720 dp wide. */
  .info-rows {
    max-width: 720px;
  }

  .info-row {
    display: flex;
    align-items: center;
    padding: 10px 0;
  }

  .info-label {
    flex: none;
    width: 176px;
    color: color-mix(in srgb, var(--nuvio-text) 80%, transparent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .info-value {
    flex: 1;
    min-width: 0;
    padding-left: 16px;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .info-divider {
    height: 1px;
    background: color-mix(in srgb, var(--nuvio-text) 10%, transparent);
  }

  /* Loading and error states fill the content area, centred. */
  .state {
    display: grid;
    place-items: center;
    min-height: 100vh;
  }

  /* `Column(Alignment.Center, padding 32 dp, spacedBy 8 dp, CenterHorizontally)`. */
  .error-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px;
    text-align: center;
  }

  /* titleLarge (18 / 24 SemiBold), onBackground. */
  .error-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* bodyMedium (14 / 20), onSurfaceVariant. */
  .error-message {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `Spacer(8.dp)` (with the column's 8 dp on both sides) then a Material 3 `Button`: 40 dp,
     24 × 8 dp padding, pill, primary, labelLarge. */
  .retry {
    margin-top: 16px;
    min-height: 40px;
    padding: 8px 24px;
    border: 0;
    border-radius: 999px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .retry:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
