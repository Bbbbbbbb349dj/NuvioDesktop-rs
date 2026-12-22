<script lang="ts">
  import { modalFocus } from "../lib/modalFocus";
  import { useBackHandler } from "../lib/backHandler.svelte";
  import { t } from "../lib/i18n.svelte";
  import {
    BUILT_IN_USENET_GROUP_ID,
    EVENT_USENET_FALLBACK_ATTEMPT,
    EVENT_USENET_OUTCOMES,
    usenetArrangeOutcomes,
    usenetCancelPrefetch,
    usenetPrefetchFirst,
    usenetPrepare,
    usenetPrepareWithFallback,
    type UsenetFallbackAttempt,
    usenetRememberForReuse,
    usenetRestoreForReuse,
  } from "../lib/usenet/usenetApi";
  import {
    shownStreamText,
    usenetBadgeText,
    usenetFailureMessage,
    usenetNextReleaseMessage,
  } from "../lib/usenet/usenetText";
  import { createSelectionGuard } from "../lib/streamSelection";
  import { ensureUsenetLoaded, usenetSupported } from "../lib/usenet/usenet.svelte";
  import { APP_FEATURE_POLICY } from "../lib/appFeaturePolicy";

  import { onDestroy, onMount, tick, untrack } from "svelte";
  import {
    ESTIMATED_ROW_HEIGHT,
    anchorFor,
    anchoredScrollTop,
    layoutRows,
    visibleRange,
    type ScrollAnchor,
  } from "../lib/streams/streamListWindow";
  import { createUiTiming } from "../lib/uiTiming";
  import { listen } from "@tauri-apps/api/event";
  import { onCloudChange } from "../lib/cloud.svelte";
  import { desktopDragScroll } from "../lib/desktopDragScroll";
  import { composeEmojiPresentation, desktopPlatform } from "../lib/desktopPlatform";
  import Icon from "../lib/Icon.svelte";
  import { dominantBackdropColor } from "../lib/dominantColor";
  import NuvioDesktopVerticalScrollbar from "../lib/NuvioDesktopVerticalScrollbar.svelte";
  import {
    enqueueDownload,
    findPlayableDownload,
    openDownloadedItem,
  } from "../lib/downloads.svelte";
  import {
    buildPluginProviderGroups,
    enabledPluginScrapers,
    ensurePluginsStarted,
    pluginsStore,
    sortStreamsForGroupedDisplay,
    type PluginScraper,
  } from "../lib/plugins.svelte";
  import {
    isCancelledFailure,
    serverFailureText,
    serverDownloadFailureText,
    serverPlaybackFailureText,
  } from "../lib/servers/serverUi.svelte";
  import P2pConsentDialog from "../lib/p2p/P2pConsentDialog.svelte";
  import StreamOpeningOverlay from "../lib/StreamOpeningOverlay.svelte";
  import {
    mergeStreamBadgeMatches,
    streamBadgeEventMatches,
    type StreamBadgeMatchPayload,
    type StreamBadgeSearchKey,
  } from "../lib/streamBadges";
  import {
    cancelRequest,
    debridPrepareStreams,
    debridResolvePlayable,
    streamIsAddonDebridCandidate,
  streamsBadgesCancel,
    streamIsDirectDebrid,
    streamNeedsLocalDebridResolve,
    debridSettingsGet,
    EVENT_WATCH_PROGRESS,
    imageUrl,
    EVENT_EXTERNAL_PLAYER_OVERLAY,
    externalPlayerOpen,
    externalPlayersList,
    metaFetch,
    openExternalUrl,
    p2pSettingsGet,
    p2pSettingsUpdate,
    playerOpen,
    playerSettingsGet,
    streamsSearch,
    streamsSources,
    serversNewerResumePosition,
    serversPrepareDownload,
    serversPrepareStream,
    streamAutoPlayBingeMatch,
    streamAutoPlayContext,
    streamAutoPlayEvaluate,
    streamBadgeSettingsGet,
    streamLinkCacheGet,
    streamLinkCacheRemove,
    streamLinkCacheSave,
    streamEffectiveVideoId,
    streamHeaderPairs,
    streamExternalOpenUrl,
    streamIsPlayable,
    streamIsUsenet,
    streamPlayableDirectUrl,
    streamP2pFileIdx,
    streamP2pInfoHash,
    streamP2pTrackers,
    watchProgressResume,
    type MetaDetails,
    type MetaVideo,
    type CachedStreamLink,
    type ExternalPlayerApp,
    type LinkCacheTarget,
    type P2pStreamRequest,
    type PersistedBingeGroup,
    type StreamAutoPlayEvaluation,
    type StreamAutoPlaySettings,
    type StreamBadge,
    type StreamItem,
    type StreamResume,
  } from "../lib/api";

  // Port of `StreamsScreen` with the desktop branch of `TabletStreamsLayout` (window ≥ 768 dp),
  // `ProviderFilterRow`, `ActiveScrapersStatusBlock`, `StreamList` and `StreamCard`.

  let {
    meta,
    title,
    logo,
    poster,
    background,
    episode,
    startFromBeginning = false,
    manualSelection = false,
    initialPositionMs = null,
    sharedStream = null,
    onClose,
  }: {
    /** The fields the screen reads; Continue Watching opens it without the full details. */
    meta: Pick<MetaDetails, "id" | "type" | "name" | "description" | "logo" | "poster" | "background"> & {
      imdbId?: string | null;
    };
    title: string;
    logo: string | null;
    poster: string | null;
    background: string | null;
    episode: MetaVideo | null;
    /** `startFromBeginning`: no resume banner, start position or stored addon filter. */
    startFromBeginning?: boolean;
    /** `launch.manualSelection`: always show the list (no reuse or auto-play). */
    manualSelection?: boolean;
    /** `launch.resumePositionMs`: the start position when the video has no progress of its own. */
    initialPositionMs?: number | null;
    /** Host-shared party stream, highlighted above the provider sections. */
    sharedStream?: { stream: Record<string, unknown>; label: string } | null;
    onClose: () => void;
  } = $props();

  /** `AddonStreamGroup`. */
  interface AddonStreamGroup {
    addonId: string;
    addonName: string;
    streams: StreamItem[];
    isLoading: boolean;
    error: string | null;
    preferred?: boolean;
  }

  type EmptyStateReason =
    | "NoAddonsInstalled"
    | "NoCompatibleAddons"
    | "NoStreamsFound"
    | "StreamFetchFailed";

  interface StreamSourceRender {
    name: string;
    streams: StreamItem[];
  }

  interface StreamSectionRender {
    group: AddonStreamGroup;
    sources: StreamSourceRender[];
    showSourceHeaders: boolean;
  }

  // `ResponsiveLayout.kt`.
  const STANDARD_ASPECT = 16 / 9;
  const STREAM_RESULTS_WIDE_ASPECT = 26 / 9;
  // `USENET_BADGE_STYLE_LABEL`.
  const LABEL_BADGE_STYLE = "label";

  /** `effectiveVideoId` once resolved from the meta (`StreamDestination.kt:105-156`). */
  let effectiveVideoId = $state<string | null>(null);
  const targetId = $derived(effectiveVideoId ?? episode?.id ?? meta.id);
  const requestId = $derived(`streams:${meta.type}:${targetId}`);
  // `TabletStreamsLayout`: `background ?: poster`.
  const tabletBackdrop = $derived(background ?? poster ?? meta.background ?? meta.poster);
  const infoLogo = $derived((logo ?? meta.logo)?.trim() || null);
  const isEpisode = $derived(
    episode !== null && episode.season !== null && episode.episode !== null,
  );
  const sharedStreamItem = $derived(
    sharedStream ? (sharedStream.stream as unknown as StreamItem) : null,
  );

  // `wideFadeColor`: the backdrop's dominant colour blended over the background
  // (`MetaScreenBackgroundMode.DominantColor`, the default), used past 16:9.
  let wideFadeColor = $state<string | null>(null);
  $effect(() => {
    const url = tabletBackdrop;
    wideFadeColor = null;
    if (!url) return;
    let current = true;
    void dominantBackdropColor(url).then((color) => {
      if (current) wideFadeColor = color;
    });
    return () => {
      current = false;
    };
  });

  let screenWidth = $state(0);
  let screenHeight = $state(0);
  let logoLoadError = $state(false);

  let groups = $state<AddonStreamGroup[]>([]);
  /** True from panel open (or refresh) until initial source groups settle (`StreamsRepository.load`). */
  let preparingSources = $state(true);
  let sourcesEmptyReason = $state<EmptyStateReason | null>(null);
  let selectedFilter = $state<string | null>(null);
  let decoderPriority = $state<"hardwareOnly" | "auto" | "software">("auto");
  let externalPlayerEnabled = $state(false);
  let externalPlayerApp = $state<ExternalPlayerApp | null>(null);
  // The stream context menu's forced player for the selection `play` starts next, then by token.
  let pendingForcedPlayer: "external" | "internal" | null = null;
  const forcedPlayerByToken = new Map<number, "external" | "internal">();
  let rtxSuperResolution = $state(false);
  let rtxHdr = $state(false);
  /** `showPlayerLoadingStatus` (`StreamLoadingScreen(showStatus = ...)`). */
  let showPlayerLoadingStatus = $state(true);
  let showFileSizeBadges = $state(true);
  let showAddonLogo = $state(false);
  let badgePlacement = $state<"TOP" | "BOTTOM">("BOTTOM");
  let debridCanResolve = $state(false);
  let resolvingDebrid = $state(false);
  /** `preparingServerStream`: a media-server stream picked by hand is being prepared. */
  let preparingServerStream = $state(false);
  /** `usenetFallbackMessage`: what a Usenet release being opened shows while it prepares. */
  let usenetFallbackMessage = $state<string | null>(null);
  let activeDebridToken: number | null = null;
  const selection = createSelectionGuard();
  let p2pEnabled = $state(false);
  let p2pAvailable = $state(false);
  /** `pendingP2pStreamOpen`: the torrent waiting on `P2pConsentDialog`. */
  let pendingP2pStream = $state<StreamItem | null>(null);
  let pendingP2pAutoPlay = false;
  let pendingP2pToken: number | null = null;
  let toast = $state("");
  /** `streamActionsTarget`: the stream card context menu (`DesktopStreamActionsMenu`). */
  let streamActions = $state<{ stream: StreamItem; x: number; y: number } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let generation = 0;
  let addonRequestIds: string[] = [];
  let stopBadgeEvents: (() => void) | undefined;
  // The search the matched badges belong to: the id it was sent with (an episode's video id, STR-11).
  let badgeSearch: StreamBadgeSearchKey | null = null;
  let stopOutcomeEvents: (() => void) | undefined;

  // Stream auto-play (`StreamsRepository.load` and `StreamDestination`).
  const UNLIMITED_TIMEOUT = 2147483647;
  let autoPlaySettings: StreamAutoPlaySettings | null = null;
  let persistedBingeGroup: PersistedBingeGroup | null = null;
  let installedAddonNames: string[] = [];
  let installedAddonIds = new Set<string>();
  let autoSelectTriggered = false;
  let timeoutElapsed = false;
  let autoPlayTimers: ReturnType<typeof setTimeout>[] = [];
  let autoPlayQueue: Promise<void> = Promise.resolve();
  let reuseHandled = false;
  let reuseNavigated = false;
  let autoPlayHandled = false;
  /** `isDirectAutoPlayFlow` / `showDirectAutoPlayOverlay` / `overlayMessage`. */
  let isDirectAutoPlayFlow = $state(false);
  let showAutoPlayOverlay = $state(false);
  let overlayMessage = $state<string | null>(null);
  let autoPlayStream = $state<StreamItem | null>(null);
  let autoPlayCandidates: StreamItem[] = [];
  let listElement = $state<HTMLDivElement | null>(null);
  // `resolveStreamResumeState` over the stored progress of `targetId`.
  let resume = $state<StreamResume | null>(null);
  let preferredFilterApplied = false;
  let resumeGeneration = 0;
  let stopProgressEvents: (() => void) | undefined;
  let destroyed = false;
  /**
   * The player, Debrid and P2P preferences, read once per screen. Upstream reads them from its
   * repositories synchronously, so the Reuse Last Link and auto-play decisions wait for them.
   */
  let playerPreferenceLoad: Promise<void> = Promise.resolve();

  // `BoxWithConstraints` in the desktop branch.
  const aspectRatio = $derived(screenHeight > 0 ? screenWidth / screenHeight : STANDARD_ASPECT);
  const isWideLayout = $derived(aspectRatio >= 2);
  const useWideArtworkFrame = $derived(aspectRatio > STANDARD_ASPECT);
  const cropWideArtwork = $derived(aspectRatio > STREAM_RESULTS_WIDE_ASPECT);
  const baseArtworkWidth = $derived(Math.min(screenHeight * STANDARD_ASPECT, screenWidth));
  // `expandingWideArtworkWidthDp(maxWidth, maxHeight, StreamResultsWideArtworkAspectRatio)`.
  const artworkWidth = $derived(
    Math.min(
      screenHeight * STANDARD_ASPECT +
        Math.max(0, screenWidth - screenHeight * STREAM_RESULTS_WIDE_ASPECT),
      screenWidth,
    ),
  );
  const resultsWidth = $derived(Math.min(baseArtworkWidth * 0.6, screenWidth));
  const infoPanelWidth = $derived(isWideLayout ? artworkWidth : screenWidth * 0.4);
  const resultsPanelWidth = $derived(isWideLayout ? resultsWidth : screenWidth * 0.6);
  // `desktopPageHorizontalPaddingForWidth`.
  const pagePadding = $derived(
    screenWidth >= 1440 ? 32 : screenWidth >= 1024 ? 28 : screenWidth >= 768 ? 24 : 16,
  );

  // `ProviderFilterRow`: only addons that returned streams or are still loading.
  const addonGroups = $derived(groups.filter((group) => group.streams.length > 0 || group.isLoading));
  const filteredGroups = $derived(
    selectedFilter === null ? groups : groups.filter((group) => group.addonId === selectedFilter),
  );
  const isAnyLoading = $derived(preparingSources || groups.some((group) => group.isLoading));

  // With prefetching on, the first Usenet release opens once per search while the list is read
  // (`StreamDestination.kt:515-537`). Play claims that session; leaving the screen or the app drops
  // it. Auto-play opens its own pick.
  const usenetPrefetchOwner = `streams-${Math.random().toString(36).slice(2)}`;
  let usenetPrefetchGeneration = -1;
  $effect(() => {
    const canPrefetch =
      groups.length > 0 &&
      !showAutoPlayOverlay &&
      !resolvingDebrid &&
      !preparingServerStream &&
      !isDirectAutoPlayFlow &&
      !groups.some((group) => group.addonId === BUILT_IN_USENET_GROUP_ID && group.isLoading);
    if (!canPrefetch || usenetPrefetchGeneration === generation) return;
    usenetPrefetchGeneration = generation;
    const shown = $state.snapshot(filteredGroups.flatMap((group) => group.streams)) as StreamItem[];
    void usenetPrefetchFirst(usenetPrefetchOwner, shown, episode?.season ?? null, episode?.episode ?? null).catch(
      () => undefined,
    );
  });
  const hasGroups = $derived(filteredGroups.length > 0);
  const hasAnyStreams = $derived(filteredGroups.some((group) => group.streams.length > 0));
  const anyLoading = $derived(filteredGroups.some((group) => group.isLoading));
  // `ActiveScrapersStatusBlock`.
  const activeScrapers = $derived([
    ...new Set(groups.filter((group) => group.isLoading).map((group) => group.addonName)),
  ]);
  // `List<AddonStreamGroup>.toEmptyStateReason`.
  const emptyStateReason = $derived<EmptyStateReason | null>(
    sourcesEmptyReason ??
      (isAnyLoading || groups.some((group) => group.streams.length > 0)
        ? null
        : groups.length > 0 && groups.every((group) => Boolean(group.error?.trim()))
          ? "StreamFetchFailed"
          : "NoStreamsFound"),
  );

  // `buildStreamSectionRenderModels`: sources sorted by name, streams kept in addon order.
  const sections = $derived<StreamSectionRender[]>(
    filteredGroups.map((group) => {
      const bySource = new Map<string, StreamItem[]>();
      for (const stream of group.streams) {
        const name = streamSourceName(stream);
        const list = bySource.get(name);
        if (list) list.push(stream);
        else bySource.set(name, [stream]);
      }
      const names = [...bySource.keys()].sort((left, right) =>
        left.toLowerCase().localeCompare(right.toLowerCase()),
      );
      return {
        group,
        sources: names.map((name) => ({ name, streams: bySource.get(name) ?? [] })),
        showSourceHeaders: names.length > 1,
      };
    }),
  );

  // TST-29: `StreamList` is a `LazyColumn`; the list draws only the rows near the viewport (and the
  // focused one), each at its measured offset, and keeps its first visible row in place by key.
  type ListRow =
    | { key: string; kind: "header"; section: StreamSectionRender }
    | { key: string; kind: "source"; name: string }
    | { key: string; kind: "card"; stream: StreamItem };
  /** Rows drawn above and below the viewport, enough for keyboard and controller moves. */
  const LIST_OVERSCAN_PX = 600;
  /** Rows kept drawn on each side of the focused row. */
  const FOCUS_NEIGHBOURS = 3;
  const listRows = $derived.by<ListRow[]>(() => {
    const rows: ListRow[] = [];
    for (const section of sections) {
      if (section.group.streams.length === 0 && !section.group.isLoading) continue;
      const addonId = section.group.addonId;
      if (selectedFilter === null) rows.push({ key: `h:${addonId}`, kind: "header", section });
      for (const source of section.sources) {
        if (section.showSourceHeaders) rows.push({ key: `s:${addonId}:${source.name}`, kind: "source", name: source.name });
        source.streams.forEach((stream, index) =>
          rows.push({ key: `c:${addonId}:${source.name}:${index}`, kind: "card", stream }),
        );
      }
    }
    return rows;
  });
  const rowHeights = new Map<string, number>();
  let rowHeightsVersion = $state(0);
  const listLayout = $derived.by(() => {
    void rowHeightsVersion;
    let sum = 0;
    let count = 0;
    for (const [key, height] of rowHeights) {
      if (key.startsWith("c:")) {
        sum += height;
        count += 1;
      }
    }
    const card = count > 0 ? sum / count : ESTIMATED_ROW_HEIGHT.card;
    return layoutRows(listRows, rowHeights, (row) => (row.kind === "card" ? card : ESTIMATED_ROW_HEIGHT[row.kind]));
  });
  let rowsElement = $state<HTMLDivElement | null>(null);
  let listScrollTop = $state(0);
  let listViewportHeight = $state(0);
  let focusedRowKey = $state<string | null>(null);
  let listAnchor: ScrollAnchor | null = null;
  const renderedRows = $derived.by(() => {
    const [start, end] = visibleRange(listLayout, listScrollTop, listViewportHeight, LIST_OVERSCAN_PX);
    const indices: number[] = [];
    // The focused row and its neighbours stay drawn after a scroll away, so an arrow key moves on
    // from it to the next card, as with every card drawn.
    const pinned = focusedRowKey === null ? undefined : listLayout.indexOf.get(focusedRowKey);
    const from = pinned === undefined ? start : Math.max(0, pinned - FOCUS_NEIGHBOURS);
    const to = pinned === undefined ? start : Math.min(listRows.length, pinned + FOCUS_NEIGHBOURS + 1);
    for (let index = Math.min(from, start); index < Math.max(to, end); index += 1) {
      if ((index >= start && index < end) || (index >= from && index < to)) indices.push(index);
    }
    // In list order, so a row that stays drawn is never moved in the DOM: WebKitGTK drops the focus
    // of a moved element.
    return indices.map((index) => ({ row: listRows[index], top: listLayout.tops[index] }));
  });

  /** The list's scroll offset inside the rows (the shared stream and the padding sit above them). */
  function rowsScrollTop(): number {
    if (!listElement) return 0;
    return listElement.scrollTop - (rowsElement?.offsetTop ?? 0);
  }

  function onListScroll() {
    if (!listElement) return;
    listScrollTop = rowsScrollTop();
    listViewportHeight = listElement.clientHeight;
    listAnchor = anchorFor(listRows, listLayout, Math.max(0, listScrollTop));
  }

  // `LazyListState` keeps the first visible item by key: rows arriving, moving or changing height
  // above it do not move what is on screen.
  $effect(() => {
    const layout = listLayout;
    untrack(() => {
      const list = listElement;
      if (!list) return;
      const target = anchoredScrollTop(listAnchor, layout);
      const base = rowsElement?.offsetTop ?? 0;
      if (target !== null && Math.abs(list.scrollTop - (target + base)) > 0.5) list.scrollTop = target + base;
      listScrollTop = rowsScrollTop();
      listViewportHeight = list.clientHeight;
      listAnchor = anchorFor(listRows, layout, Math.max(0, listScrollTop));
    });
  });

  let rowObserver: ResizeObserver | null = null;
  function measureRow(node: HTMLElement, key: string) {
    node.dataset.rowKey = key;
    rowObserver ??= new ResizeObserver((entries) => {
      let changed = false;
      for (const entry of entries) {
        const element = entry.target as HTMLElement;
        const rowKey = element.dataset.rowKey;
        const height = element.offsetHeight;
        if (rowKey && height > 0 && rowHeights.get(rowKey) !== height) {
          rowHeights.set(rowKey, height);
          changed = true;
        }
      }
      if (changed) rowHeightsVersion += 1;
    });
    rowObserver.observe(node);
    return {
      update(next: string) {
        node.dataset.rowKey = next;
      },
      destroy() {
        rowObserver?.unobserve(node);
      },
    };
  }

  /** A row taking the keyboard focus stays drawn and comes into view (`preventScroll` moves). */
  function onListFocusIn(event: FocusEvent) {
    const target = event.target as HTMLElement;
    const row = target.closest<HTMLElement>("[data-row-key]");
    focusedRowKey = row?.dataset.rowKey ?? null;
    if (!row || !listElement || !target.matches(":focus-visible")) return;
    const rowBox = row.getBoundingClientRect();
    const listBox = listElement.getBoundingClientRect();
    if (rowBox.top < listBox.top || rowBox.bottom > listBox.bottom) row.scrollIntoView({ block: "nearest" });
  }

  function onListFocusOut(event: FocusEvent) {
    if (!listElement?.contains(event.relatedTarget as Node | null)) focusedRowKey = null;
  }

  const emptyTitle = $derived(
    emptyStateReason === "NoAddonsInstalled" || emptyStateReason === "NoCompatibleAddons"
      ? t("playback_unavailable")
      : emptyStateReason === "StreamFetchFailed"
        ? t("streams_empty_load_failed_title")
        : t("compose_player_no_streams_found"),
  );
  const emptyMessage = $derived(
    emptyStateReason === "NoAddonsInstalled" || emptyStateReason === "NoCompatibleAddons"
      ? t("playback_unavailable_message")
      : emptyStateReason === "StreamFetchFailed"
        ? t("streams_empty_load_failed_message")
        : t("streams_empty_no_streams_message"),
  );

  // A filter whose addon left the row goes back to "All".
  $effect(() => {
    if (selectedFilter !== null && !addonGroups.some((group) => group.addonId === selectedFilter)) {
      selectedFilter = null;
    }
  });

  // The stored progress's addon becomes the filter once its group shows up, once per screen.
  $effect(() => {
    const preferred = resume?.providerAddonId;
    if (preferredFilterApplied || !preferred) return;
    if (groups.some((group) => group.addonId === preferred)) {
      selectedFilter = preferred;
      preferredFilterApplied = true;
    }
  });

  const resumeText = $derived.by(() => {
    const fraction = resume?.progressFraction ?? null;
    if (fraction !== null && fraction > 0) return t("streams_resume_from_percent", Math.round(fraction * 100));
    const position = resume?.positionMs ?? null;
    if (position !== null && position > 0) return t("streams_resume_from_time", playbackClock(position));
    return null;
  });

  /** `(metaUiState.meta ?: playerMeta)?.imdbId` for a media-server title: the player loads the
   *  meta of its parent id whatever screen started playback (`PlayerScreenRuntimeEffects.kt:98-107`),
   *  so a `srv1:` title opened from Continue Watching still scrobbles with the meta's IMDb id
   *  (`snapshotTrackingScrobbleItemInputs`, `PlayerScreenRuntimePlaybackActions.kt:229-234`). */
  let serverMetaImdbId: Promise<string | null> | null = null;
  function playbackImdbId(): Promise<string | null> {
    if (meta.imdbId || !meta.id.startsWith("srv1:")) return Promise.resolve(meta.imdbId ?? null);
    serverMetaImdbId ??= metaFetch(meta.type, meta.id)
      .then((loaded) => (loaded.id === meta.id && loaded.imdbId?.startsWith("tt") ? loaded.imdbId : null))
      .catch(() => null);
    return serverMetaImdbId;
  }

  onMount(() => {
    if (APP_FEATURE_POLICY.usenetEnabled) void ensureUsenetLoaded();
    void playbackImdbId();
    void loadStreamDisplaySettings();
    playerPreferenceLoad = loadPlayerPreference();
    // The search waits for the episode's id (`hasResolvedVideoId`).
    void resolveEffectiveVideoId().then(() => {
      if (destroyed) return;
      void loadResume();
      void load();
    });
    void listen(EVENT_WATCH_PROGRESS, () => void loadResume()).then((stop) => {
      if (destroyed) stop();
      else stopProgressEvents = stop;
    });
    void listen<StreamBadgeMatchPayload>("stream-badges-matched", ({ payload }) => {
      if (!streamBadgeEventMatches(payload, badgeSearch)) return;
      groups = mergeStreamBadgeMatches(groups, payload.addonId ?? null, payload.matched);
    }).then((stop) => {
      if (destroyed) stop();
      else stopBadgeEvents = stop;
    });
    // A release that just failed for good, or played, is relabelled and moved in the list on screen
    // (`StreamsRepository.init`).
    void listen(EVENT_USENET_OUTCOMES, () => void arrangeUsenetOutcomes()).then((stop) => {
      if (destroyed) stop();
      else stopOutcomeEvents = stop;
    });
  });

  /** `UsenetPlayback.arrangeOutcomes(current.groups)`. */
  async function arrangeUsenetOutcomes() {
    const shown = groups.find((group) => group.addonId === BUILT_IN_USENET_GROUP_ID && group.streams.length > 0);
    if (!shown) return;
    const before = shown.streams;
    let arranged: StreamItem[];
    try {
      arranged = await usenetArrangeOutcomes(shown.addonId, $state.snapshot(before) as StreamItem[]);
    } catch {
      return;
    }
    if (destroyed) return;
    groups = groups.map((group) => (group.addonId === BUILT_IN_USENET_GROUP_ID && group.streams === before ? { ...group, streams: arranged } : group));
  }

  onDestroy(() => {
    destroyed = true;
    selection.invalidate();
    activeDebridToken = null;
    resolvingDebrid = false;
    pendingP2pToken = null;
    if (badgeSearch) {
      void streamsBadgesCancel(badgeSearch.kind, badgeSearch.id, badgeSearch.season, badgeSearch.episode);
    }
    stopProgressEvents?.();
    stopBadgeEvents?.();
    stopOutcomeEvents?.();
    void usenetCancelPrefetch(usenetPrefetchOwner).catch(() => undefined);
    generation += 1;
    clearAutoPlayTimers();
    for (const id of addonRequestIds) void cancelRequest(id);
    if (toastTimer) clearTimeout(toastTimer);
  });

  onCloudChange(["settings"], () => void loadStreamDisplaySettings());

  async function loadStreamDisplaySettings() {
    try {
      const settings = await streamBadgeSettingsGet();
      showFileSizeBadges = settings.showFileSizeBadges;
      showAddonLogo = settings.showAddonLogo;
      badgePlacement = settings.badgePlacement;
    } catch (failure) {
      console.warn("stream badge settings failed", failure);
    }
  }

  async function loadPlayerPreference() {
    try {
      const preference = await playerSettingsGet();
      showPlayerLoadingStatus = preference.showPlayerLoadingStatus;
      decoderPriority = preference.decoderPriority;
      rtxSuperResolution = desktopPlatform === "windows" && preference.nvidiaRtxSuperResolutionEnabled;
      rtxHdr = desktopPlatform === "windows" && preference.nvidiaRtxHdrEnabled;
      const players = await externalPlayersList(false);
      const selected =
        players.find((player) => player.id === preference.externalPlayerId) ?? players[0] ?? null;
      externalPlayerApp = selected;
      externalPlayerEnabled =
        APP_FEATURE_POLICY.externalPlayerSupported &&
        preference.externalPlayerEnabled &&
        selected !== null;
    } catch (failure) {
      console.warn("player preference failed", failure);
    }
    try {
      debridCanResolve = (await debridSettingsGet()).settings.canResolvePlayableLinks;
    } catch {
      debridCanResolve = false;
    }
    try {
      const p2pSnap = await p2pSettingsGet();
      p2pAvailable = p2pSnap.engineAvailable;
      p2pEnabled =
        APP_FEATURE_POLICY.p2pEnabled && p2pSnap.engineAvailable && p2pSnap.settings.p2pEnabled;
    } catch {
      p2pAvailable = false;
      p2pEnabled = false;
    }
  }

  async function loadResume() {
    if (startFromBeginning) return;
    const current = ++resumeGeneration;
    try {
      const next = await watchProgressResume(
        targetId,
        meta.id,
        episode?.season ?? null,
        episode?.episode ?? null,
        initialPositionMs,
      );
      if (current === resumeGeneration) resume = next;
    } catch (failure) {
      console.warn("watch progress failed", failure);
    }
  }

  /** `Long.toPlaybackClock`: `h:mm:ss`, or `m:ss` under an hour. */
  function playbackClock(positionMs: number): string {
    const totalSeconds = Math.max(0, Math.floor(positionMs / 1000));
    const hours = Math.floor(totalSeconds / 3600);
    const minutes = Math.floor((totalSeconds % 3600) / 60);
    const seconds = String(totalSeconds % 60).padStart(2, "0");
    return hours > 0
      ? `${hours}:${String(minutes).padStart(2, "0")}:${seconds}`
      : `${minutes}:${seconds}`;
  }

  function streamSourceName(stream: StreamItem): string {
    return stream.sourceName?.trim() || stream.addonName;
  }

  /**
   * `effectiveVideoId`: with a parent, season and episode (a Continue Watching row keeps the id it
   * was saved with), the id of the meta video with that season and episode, else the launch id.
   */
  async function resolveEffectiveVideoId() {
    if (!episode || episode.season === null || episode.episode === null || !meta.id) return;
    try {
      effectiveVideoId = await streamEffectiveVideoId(meta.type, meta.id, episode.season, episode.episode);
    } catch (failure) {
      console.warn("episode video id lookup failed", failure);
    }
  }

  /** `StreamsRepository.load`: loading placeholders first, then each addon as it answers. */
  async function load(forceRefresh = false) {
    if (!targetId) {
      preparingSources = false;
      return;
    }
    const current = ++generation;
    preparingSources = true;
    sourcesEmptyReason = null;
    if (forceRefresh) groups = [];
    const kind = meta.type;
    const id = targetId;
    badgeSearch = { kind, id, season: episode?.season ?? null, episode: episode?.episode ?? null };
    // TST-18: where the time goes from opening the panel to its first streams on screen.
    const timing = createUiTiming(`streams ${kind} ${id}`);
    let firstStreamsShown = false;
    const showResults = async (step: string, count: number) => {
      await tick();
      timing(step, count);
      if (!firstStreamsShown && count > 0) {
        firstStreamsShown = true;
        requestAnimationFrame(() => requestAnimationFrame(() => timing("first streams painted", count)));
      }
    };
    resetAutoPlay();
    if (APP_FEATURE_POLICY.pluginsEnabled) {
      try {
        await ensurePluginsStarted();
      } catch {
        // Plugin state is optional for streaming.
      }
    }
    if (current !== generation) return;
    timing("plugins ready");
    if (!manualSelection && APP_FEATURE_POLICY.downloadsEnabled) {
      const downloaded = await findPlayableDownload(
        meta.id,
        episode?.season ?? null,
        episode?.episode ?? null,
        targetId,
      );
      if (current !== generation) return;
      if (downloaded) {
        const opened = await openDownloadedItem(downloaded, {
          startFromBeginning,
          pauseDescription: episode ? episode.overview : meta.description,
        });
        if (current !== generation) return;
        if (opened) {
          preparingSources = false;
          closePanel();
          return;
        }
      }
    }
    timing("downloads checked");
    // The player preferences settle first: the decisions below read their P2P and Debrid state.
    await playerPreferenceLoad;
    if (current !== generation) return;
    timing("player preferences");
    let context = null;
    try {
      context = await streamAutoPlayContext(meta.id);
    } catch (failure) {
      console.warn("stream auto-play context failed", failure);
    }
    if (current !== generation) return;
    timing("auto-play context");
    autoPlaySettings = context?.settings ?? null;
    // Reuse Last Link, once per screen (`reuseHandled`).
    if (!reuseHandled) {
      reuseHandled = true;
      if (!manualSelection && context?.settings.reuseLastLinkEnabled) {
        let cached: CachedStreamLink | null = null;
        try {
          cached = await streamLinkCacheGet(linkCacheTarget());
        } catch (failure) {
          console.warn("stream link cache failed", failure);
        }
        if (current !== generation) return;
        if (cached && (await openCachedLink(cached))) {
          if (current === generation) preparingSources = false;
          return;
        }
        // A reused torrent that opened has already left the screen (`cancelLoading`).
        if (current !== generation) return;
      }
    }
    // A remembered binge group plays directly even in Manual mode.
    persistedBingeGroup = context?.persistedBingeGroup ?? null;
    const bingeGroupDirectFlow =
      !manualSelection && persistedBingeGroup !== null && context?.settings.mode === "MANUAL";
    isDirectAutoPlayFlow =
      (!manualSelection && Boolean(context?.autoPlayEnabled)) || bingeGroupDirectFlow;
    // A reused torrent keeps the list behind its consent dialog (`LaunchedEffect(reuseNavigated)`).
    showAutoPlayOverlay = isDirectAutoPlayFlow && !reuseNavigated;
    let sources;
    let pluginScrapers: PluginScraper[] = [];
    try {
      [sources] = await Promise.all([
        streamsSources(kind, id, episode?.season ?? null, episode?.episode ?? null, meta.id),
        enabledPluginScrapers(kind)
          .then((scrapers) => {
            pluginScrapers = scrapers;
          })
          .catch(() => {
            pluginScrapers = [];
          }),
      ]);
    } catch (failure) {
      if (current !== generation) return;
      console.warn("stream sources failed", failure);
      groups = [];
      sourcesEmptyReason = "NoAddonsInstalled";
      preparingSources = false;
      return;
    }
    if (current !== generation) return;
    timing("sources", sources.sources.length);
    // `StreamsRepository.kt:161-182`: the meta video's own streams are the only group, with no
    // addon search and no auto-play.
    if (sources.embedded) {
      isDirectAutoPlayFlow = false;
      showAutoPlayOverlay = false;
      sourcesEmptyReason = null;
      installedAddonNames = [];
      installedAddonIds = new Set();
      groups = [
        {
          addonId: "embedded",
          addonName: sources.embedded.addonName,
          streams: sources.embedded.streams,
          isLoading: false,
          error: null,
        },
      ];
      preparingSources = false;
      return;
    }
    const pluginProviderGroups = buildPluginProviderGroups(
      pluginScrapers,
      pluginsStore.state.repositories,
      pluginsStore.state.groupStreamsByRepository,
      t("streams_plugin_repository_fallback"),
    );
    sourcesEmptyReason =
      sources.sources.length === 0 && pluginProviderGroups.length === 0
        ? sources.emptyReason
        : null;
    // `installedAddonOrder`: built-in Usenet sits at its place among the addons, and auto-play
    // counts it as one (`StreamsRepository.kt:246-299`).
    installedAddonNames =
      sources.installedOrder ??
      sources.sources.filter((source) => source.addonId.startsWith("addon:")).map((source) => source.addonName);
    installedAddonIds = new Set(
      sources.sources
        .filter((source) => source.addonId.startsWith("addon:") || source.addonId === BUILT_IN_USENET_GROUP_ID)
        .map((source) => source.addonId),
    );
    groups = orderAddonStreams([
      ...sources.sources.map((source) => ({
        addonId: source.addonId,
        addonName: source.addonName,
        streams: [],
        isLoading: true,
        error: null,
        preferred: source.preferred,
      })),
      ...pluginProviderGroups.map((group) => ({
        addonId: group.addonId,
        addonName: group.addonName,
        streams: [],
        isLoading: true,
        error: null,
      })),
    ]);
    preparingSources = false;
    if (sources.sources.length === 0 && pluginProviderGroups.length === 0) {
      isDirectAutoPlayFlow = false;
      showAutoPlayOverlay = false;
    }
    const searchRequestId = `${requestId}:search`;
    addonRequestIds = [searchRequestId];
    queueAutoPlayUpdate(current);
    startAutoPlayTimeout(current);
    const pluginRuntime = new Map<string, { remaining: number; error: string | null }>();
    for (const group of pluginProviderGroups) {
      pluginRuntime.set(group.addonId, { remaining: group.scrapers.length, error: null });
    }
    // `StreamsRepository.kt:470-525`: a plugin scraper's streams join its group, sorted with
    // `sortedForGroupedDisplay` (`StreamFetchSupport.kt:141-148`); the group loads until every
    // scraper finished.
    const publishPluginGroup = (addonId: string, streams: StreamItem[], error: string | null) => {
      const runtime = pluginRuntime.get(addonId);
      if (!runtime) return;
      runtime.remaining = Math.max(0, runtime.remaining - 1);
      if (error && !runtime.error) runtime.error = error;
      groups = orderAddonStreams(
        groups.map((group) => {
          if (group.addonId !== addonId) return group;
          const merged =
            streams.length === 0
              ? group.streams
              : sortStreamsForGroupedDisplay([...group.streams, ...streams]);
          const stillLoading = runtime.remaining > 0;
          return {
            ...group,
            streams: merged,
            isLoading: stillLoading,
            error: merged.length === 0 && !stillLoading ? runtime.error : null,
          };
        }),
      );
      queueAutoPlayUpdate(current);
    };
    // `StreamSearchSessions.search`: the search shared with the player's panels, the next-episode
    // preload and the source fallback; results already in arrive first, then each new one.
    timing("search started");
    void streamsSearch(
      kind,
      id,
      episode?.season ?? null,
      episode?.episode ?? null,
      searchRequestId,
      forceRefresh,
      (event) => {
        if (current !== generation) return;
        if (event.kind === "addon") {
          publishAddonGroup(
            current,
            event.addonId,
            event.streams,
            event.error === null ? null : (serverFailureText(event.error) ?? shownStreamText(event.error)),
            event.loading,
          );
        } else {
          publishPluginGroup(event.addonId, event.streams, event.error);
        }
        void showResults(
          `results shown ${event.kind}`,
          groups.reduce((total, group) => total + group.streams.length, 0),
        );
      },
      meta.id,
    )
      .catch((failure) => {
        if (current === generation) console.warn("stream search failed", failure);
      })
      .then(() => {
        if (current !== generation) return;
        timing("search done", groups.reduce((total, group) => total + group.streams.length, 0));
        // `withoutPendingGroups`: sources a dropped search never reported stop loading.
        if (groups.some((group) => group.isLoading)) {
          groups = groups.map((group) => (group.isLoading ? { ...group, isLoading: false } : group));
        }
        // `DirectDebridStreamPreparer.prepare` once the search ended, then the final auto-play pick.
        void prepareDebridStreams(current);
        autoPlayQueue = autoPlayQueue.then(async () => {
          if (current !== generation) return;
          if (isDirectAutoPlayFlow && !autoSelectTriggered) settleAutoPlay(current, await evaluateAutoPlay(false));
          clearAutoPlayTimers();
        });
      });
  }

  function publishAddonGroup(
    current: number,
    addonId: string,
    streams: StreamItem[],
    error: string | null,
    loading = false,
  ) {
    if (current !== generation) return;
    groups = orderAddonStreams(
      groups.map((group) =>
        group.addonId === addonId ? { ...group, streams, isLoading: loading, error } : group,
      ),
    );
    queueAutoPlayUpdate(current);
  }

  /** `DirectDebridStreamPreparer`: prepared links replace their streams in the installed-addon groups. */
  async function prepareDebridStreams(current: number) {
    if (current !== generation || !debridCanResolve) return;
    const installed = groups.filter((group) => group.addonId.startsWith("addon:"));
    const flat = installed.flatMap((group) => group.streams);
    if (flat.length === 0) return;
    let prepared: StreamItem[];
    try {
      prepared = await debridPrepareStreams(flat, episode?.season ?? null, episode?.episode ?? null);
    } catch (failure) {
      console.warn("debrid preparation failed", failure);
      return;
    }
    if (current !== generation || prepared.length !== flat.length) return;
    let offset = 0;
    const replacements = new Map<string, StreamItem[]>();
    for (const group of installed) {
      replacements.set(group.addonId, prepared.slice(offset, offset + group.streams.length));
      offset += group.streams.length;
    }
    groups = groups.map((group) => {
      const streams = replacements.get(group.addonId);
      return streams ? { ...group, streams } : group;
    });
    queueAutoPlayUpdate(current);
  }

  // ---- Stream auto-play (`StreamsRepository.load`, `StreamDestination`) ----

  /** `StreamLinkCacheRepository.contentKey` inputs. */
  function linkCacheTarget(): LinkCacheTarget {
    return {
      kind: meta.type,
      videoId: targetId,
      parentMetaId: episode ? meta.id : null,
      season: episode?.season ?? null,
      episode: episode?.episode ?? null,
    };
  }

  function clearAutoPlayTimers() {
    for (const timer of autoPlayTimers) clearTimeout(timer);
    autoPlayTimers = [];
  }

  function resetAutoPlay() {
    clearAutoPlayTimers();
    autoSelectTriggered = false;
    timeoutElapsed = false;
    autoPlayHandled = false;
    isDirectAutoPlayFlow = false;
    showAutoPlayOverlay = false;
    overlayMessage = null;
    autoPlayStream = null;
    autoPlayCandidates = [];
  }

  /**
   * `StreamAutoPlaySelector.orderAddonStreams`: preferred groups first, then direct debrid groups,
   * then installed addons in their order, then the rest.
   */
  function orderAddonStreams(list: AddonStreamGroup[]): AddonStreamGroup[] {
    if (list.length === 0) return list;
    const preferred = list.filter((group) => group.preferred);
    const withoutPreferred = list.filter((group) => !group.preferred);
    const rank = new Map<string, number>();
    installedAddonNames.forEach((name, index) => {
      if (!rank.has(name)) rank.set(name, index);
    });
    const isDirectDebridGroup = (group: AddonStreamGroup) =>
      group.addonId.startsWith("debrid:") ||
      group.streams.some((stream) => streamIsAddonDebridCandidate(stream) && streamIsDirectDebrid(stream));
    const direct = withoutPreferred.filter(isDirectDebridGroup);
    const remaining = withoutPreferred.filter((group) => !isDirectDebridGroup(group));
    if (installedAddonNames.length === 0) return [...preferred, ...direct, ...remaining];
    const addons = remaining
      .filter((group) => rank.has(group.addonName))
      .sort((left, right) => (rank.get(left.addonName) ?? 0) - (rank.get(right.addonName) ?? 0));
    const others = remaining.filter((group) => !rank.has(group.addonName));
    return [...preferred, ...direct, ...addons, ...others];
  }

  function allStreams(): StreamItem[] {
    return groups.flatMap((group) => group.streams);
  }

  async function evaluateAutoPlay(bingeGroupOnly: boolean): Promise<StreamAutoPlayEvaluation> {
    try {
      return await streamAutoPlayEvaluate({
        streams: $state.snapshot(allStreams()) as StreamItem[],
        installedAddonNames,
        preferredBingeGroup: persistedBingeGroup?.bingeGroup ?? null,
        bingeGroupOnly,
      });
    } catch (failure) {
      console.warn("auto-play evaluation failed", failure);
      return { stream: null, readyStreams: [], hasPendingDebridCandidate: false };
    }
  }

  /** `areAutoPlaySourcesLoaded`. */
  function areAutoPlaySourcesLoaded(): boolean {
    const source = autoPlaySettings?.source ?? "ALL_SOURCES";
    return !groups.some(
      (group) =>
        group.isLoading &&
        (source === "ALL_SOURCES" ||
          (source === "INSTALLED_ADDONS_ONLY" && installedAddonIds.has(group.addonId)) ||
          (source === "ENABLED_PLUGINS_ONLY" && !installedAddonIds.has(group.addonId))),
    );
  }

  function settleAutoPlay(current: number, evaluation: StreamAutoPlayEvaluation) {
    if (current !== generation || autoSelectTriggered) return;
    autoSelectTriggered = true;
    if (evaluation.stream === null) {
      autoPlayStream = null;
      autoPlayCandidates = [];
      isDirectAutoPlayFlow = false;
      showAutoPlayOverlay = false;
    } else {
      autoPlayCandidates = evaluation.readyStreams;
      autoPlayStream = evaluation.stream;
    }
  }

  function queueAutoPlayUpdate(current: number) {
    autoPlayQueue = autoPlayQueue
      .then(() => updateAutoPlayAfterStreamsChanged(current))
      .catch((failure) => console.warn("auto-play update failed", failure));
  }

  /** `updateAutoPlayAfterStreamsChanged`. */
  async function updateAutoPlayAfterStreamsChanged(current: number) {
    if (current !== generation || !isDirectAutoPlayFlow || autoSelectTriggered) return;
    // Binge group + file name first (most precise), then binge group + info hash.
    if (persistedBingeGroup && !timeoutElapsed) {
      const streams = $state.snapshot(allStreams()) as StreamItem[];
      const match = await streamAutoPlayBingeMatch(
        streams,
        persistedBingeGroup,
        episode?.season ?? null,
        episode?.episode ?? null,
      ).catch(() => null);
      if (current !== generation) return;
      if (match) {
        settleAutoPlay(current, { stream: match, readyStreams: streams, hasPendingDebridCandidate: false });
        return;
      }
    }
    const early = timeoutElapsed
      ? await evaluateAutoPlay(false)
      : persistedBingeGroup
        ? await evaluateAutoPlay(true)
        : null;
    if (current !== generation) return;
    if (early?.stream) {
      settleAutoPlay(current, early);
      return;
    }
    if (areAutoPlaySourcesLoaded()) settleAutoPlay(current, await evaluateAutoPlay(false));
  }

  /**
   * The selection timeout: 0 picks on each answer; unlimited also does, with a 60 s fallback to
   * the list; 1–30 s waits, then picks unless a debrid check is still pending.
   */
  function startAutoPlayTimeout(current: number) {
    if (!isDirectAutoPlayFlow) return;
    const seconds = autoPlaySettings?.timeoutSeconds ?? 3;
    if (seconds <= 0 || seconds === UNLIMITED_TIMEOUT) {
      timeoutElapsed = true;
      if (seconds === UNLIMITED_TIMEOUT) {
        autoPlayTimers.push(
          setTimeout(() => {
            autoPlayQueue = autoPlayQueue.then(async () => {
              if (current === generation && !autoSelectTriggered) {
                settleAutoPlay(current, await evaluateAutoPlay(false));
              }
            });
          }, 60_000),
        );
      }
      return;
    }
    autoPlayTimers.push(
      setTimeout(() => {
        timeoutElapsed = true;
        autoPlayQueue = autoPlayQueue.then(async () => {
          if (current !== generation || autoSelectTriggered || allStreams().length === 0) return;
          const evaluation = await evaluateAutoPlay(false);
          if (evaluation.stream !== null || !evaluation.hasPendingDebridCandidate) {
            settleAutoPlay(current, evaluation);
          }
        });
      }, seconds * 1000),
    );
  }

  function sameStream(left: StreamItem, right: StreamItem): boolean {
    return JSON.stringify(left) === JSON.stringify(right);
  }

  /** `skipAutoPlayStream`: the next ready candidate, if any. */
  function skipAutoPlayStream(stream: StreamItem): boolean {
    const failedIndex = autoPlayCandidates.findIndex((candidate) => sameStream(candidate, stream));
    const remaining = autoPlayCandidates.slice(failedIndex >= 0 ? failedIndex + 1 : 1);
    autoPlayCandidates = remaining;
    autoPlayStream = remaining[0] ?? null;
    isDirectAutoPlayFlow = remaining.length > 0;
    showAutoPlayOverlay = remaining.length > 0;
    overlayMessage = null;
    return remaining.length > 0;
  }

  /** `consumeAutoPlay`. */
  function consumeAutoPlay() {
    autoPlayStream = null;
    autoPlayCandidates = [];
    isDirectAutoPlayFlow = false;
    showAutoPlayOverlay = false;
  }

  /** `cancelLoading`: stop the remaining addon requests. */
  function cancelLoading() {
    generation += 1;
    preparingSources = false;
    clearAutoPlayTimers();
    for (const id of addonRequestIds) void cancelRequest(id);
    groups = groups.map((group) => (group.isLoading ? { ...group, isLoading: false } : group));
  }

  $effect(() => {
    const stream = autoPlayStream;
    if (stream) void runAutoPlay(stream);
  });

  /** The auto-play `LaunchedEffect` of `StreamDestination`. */
  async function runAutoPlay(selected: StreamItem) {
    if (manualSelection || reuseNavigated || autoPlayHandled) return;
    const token = selection.begin();
    let stream = selected;
    if (debridCanResolve && streamIsAddonDebridCandidate(selected)) {
      overlayMessage = t("debrid_resolving_stream");
      let response: Awaited<ReturnType<typeof debridResolvePlayable>> = null;
      try {
        response = await debridResolvePlayable(
          $state.snapshot(selected) as StreamItem,
          episode?.season ?? null,
          episode?.episode ?? null,
        );
      } catch (failure) {
        if (!selection.isCurrent(token)) return;
        if (!skipAutoPlayStream(selected)) showToast(String(failure));
        return;
      }
      if (autoPlayStream !== selected || !selection.isCurrent(token)) return;
      if (response) {
        if (response.result.status === "success") {
          stream = response.result.stream;
        } else {
          const hasNext = skipAutoPlayStream(selected);
          if (!hasNext && response.toast) showToast(response.toast);
          if (!hasNext && response.result.status === "stale") void load();
          return;
        }
      }
    }
    if (streamIsUsenet(stream)) {
      // `StreamDestination.kt:553-561`: the release opens in the engine; a failure shows only when
      // no other candidate is left.
      overlayMessage = t("usenet_opening");
      try {
        stream = await usenetPrepare(
          $state.snapshot(stream) as StreamItem,
          episode?.season ?? null,
          episode?.episode ?? null,
        );
      } catch (failure) {
        if (autoPlayStream !== selected || !selection.isCurrent(token)) return;
        if (!skipAutoPlayStream(selected)) showToast(usenetFailureMessage(failure));
        return;
      }
      if (autoPlayStream !== selected || !selection.isCurrent(token)) return;
    }
    if (stream.serverTarget) {
      overlayMessage = t("player_loading_preparing");
      let failureMessage: string | null = null;
      const prepared = await prepareServerStream(stream, token, (message) => (failureMessage = message));
      if (autoPlayStream !== selected || !selection.isCurrent(token)) return;
      if (!prepared) {
        // The failure shows only when no other candidate is left (`StreamDestination.kt:563-572`).
        if (!skipAutoPlayStream(selected) && failureMessage) showToast(failureMessage);
        return;
      }
      stream = prepared;
    }
    const sourceUrl = streamIsPlayable(stream) ? (stream.url ?? "").trim() : null;
    if (sourceUrl === null && streamNeedsLocalDebridResolve(stream) && streamP2pInfoHash(stream) !== null) {
      autoPlayHandled = true;
      requestOrOpenP2pStream(stream, true, token);
      consumeAutoPlay();
      return;
    }
    if (sourceUrl === null) {
      if (selection.isCurrent(token)) skipAutoPlayStream(selected);
      return;
    }
    const serverResumeMs = await serverResumePosition(stream, sourceUrl, token);
    if (autoPlayStream !== selected || !selection.isCurrent(token)) return;
    autoPlayHandled = true;
    // An engine link ends with its session, so it is never kept for reuse: the release is kept
    // instead, to open again with today's providers.
    if (streamIsUsenet(selected)) void rememberUsenetForReuse(selected);
    else void saveLinkForReuse(stream, sourceUrl);
    consumeAutoPlay();
    cancelLoading();
    await openInPlayer(
      stream,
      sourceUrl,
      stream.behaviorHints.filename ?? null,
      stream.behaviorHints.videoSize ?? null,
      undefined,
      true,
      serverResumeMs,
      false,
      token,
    );
    if (selection.isCurrent(token)) closePanel();
  }

  /** `UsenetPlayback.rememberForReuse` for the built-in release that opened. */
  async function rememberUsenetForReuse(listed: StreamItem) {
    if (!autoPlaySettings?.reuseLastLinkEnabled) return;
    try {
      await usenetRememberForReuse(linkCacheTarget(), $state.snapshot(listed) as StreamItem);
    } catch (failure) {
      console.warn("usenet link cache save failed", failure);
    }
  }

  /**
   * The Reuse Last Link branch for a kept built-in Usenet release (`StreamDestination.kt:319-386`):
   * it opens again with today's providers, unless it cannot or has failed for good since; the list
   * then shows as usual. The search goes on behind it.
   */
  async function openRestoredUsenet(cached: CachedStreamLink): Promise<void> {
    let restored: StreamItem | null = null;
    try {
      restored = await usenetRestoreForReuse(cached, meta.type.toLowerCase() !== "movie");
    } catch (failure) {
      console.warn("usenet restore failed", failure);
    }
    if (!restored) return;
    reuseNavigated = true;
    preparingServerStream = true;
    usenetFallbackMessage = t("usenet_opening");
    const token = selection.begin();
    let prepared: StreamItem | null = null;
    try {
      prepared = await usenetPrepare(restored, episode?.season ?? null, episode?.episode ?? null);
    } catch (failure) {
      showToast(usenetFailureMessage(failure));
    } finally {
      preparingServerStream = false;
      usenetFallbackMessage = null;
    }
    const sourceUrl = (prepared?.url ?? "").trim();
    if (!prepared || !sourceUrl) {
      void streamLinkCacheRemove(linkCacheTarget()).catch(() => undefined);
      reuseNavigated = false;
      // `LaunchedEffect(..., reuseNavigated)`: auto-play reconsiders the list.
      if (autoPlayStream) void runAutoPlay(autoPlayStream);
      return;
    }
    if (!selection.isCurrent(token)) return;
    void rememberUsenetForReuse(restored);
    cancelLoading();
    // Upstream's launch for a kept release is not marked as from the link cache.
    await openInPlayer(
      prepared,
      sourceUrl,
      prepared.behaviorHints.filename ?? null,
      prepared.behaviorHints.videoSize ?? null,
      undefined,
      true,
      null,
      false,
      token,
    );
    if (selection.isCurrent(token)) closePanel();
  }

  /** `StreamLinkCacheRepository.save` for a stream that opens (not media servers). */
  async function saveLinkForReuse(stream: StreamItem, url: string) {
    if (!autoPlaySettings?.reuseLastLinkEnabled || stream.addonId.startsWith("server:")) return;
    const fileIdx = streamP2pFileIdx(stream);
    try {
      await streamLinkCacheSave(linkCacheTarget(), {
        url,
        // `streamLabel`: the name as given, or the literal "Stream".
        streamName: stream.name && stream.name.trim() ? stream.name : "Stream",
        addonName: stream.addonName,
        addonId: stream.addonId,
        requestHeaders: url ? (stream.behaviorHints.proxyHeaders?.request ?? {}) : {},
        responseHeaders: url ? (stream.behaviorHints.proxyHeaders?.response ?? {}) : {},
        filename: stream.behaviorHints.filename ?? null,
        videoHash: stream.behaviorHints.videoHash ?? null,
        videoSize: stream.behaviorHints.videoSize ?? null,
        infoHash: streamP2pInfoHash(stream),
        fileIdx,
        sources: url ? [] : (stream.sources ?? []),
        bingeGroup: stream.behaviorHints.bingeGroup ?? null,
        streamType: stream.streamType ?? null,
        // `resolveLaunchContentLanguage()`, filled by the shell from the cached meta.
        contentLanguage: null,
        addonLogo: stream.addonLogo,
        streamDescription: stream.description,
        clearKeys: stream.behaviorHints.clearKeys ?? null,
        nzbUrl: null,
        releaseTitle: null,
        publishedAt: null,
        usenetSeason: null,
        usenetEpisode: null,
      });
    } catch (failure) {
      console.warn("stream link cache save failed", failure);
    }
  }

  /**
   * The Reuse Last Link branch of `StreamDestination`: true when a reused link replaced the screen.
   * A reused torrent returns false: the source search goes on behind its consent dialog.
   */
  async function openCachedLink(cached: CachedStreamLink): Promise<boolean> {
    if (cached.nzbUrl?.trim()) {
      await openRestoredUsenet(cached);
      return false;
    }
    const hints = {
      videoHash: cached.videoHash,
      bingeGroup: cached.bingeGroup,
      clearKeys: cached.clearKeys,
      notWebReady: false,
      filename: cached.filename,
      videoSize: cached.videoSize,
      proxyHeaders: null,
    };
    const base = {
      name: cached.streamName,
      title: null,
      description: cached.streamDescription,
      externalUrl: null,
      sourceName: null,
      addonName: cached.addonName,
      addonId: cached.addonId,
      addonLogo: cached.addonLogo,
      badges: [],
      externalSubtitles: [],
    };
    if (!cached.url.trim() && cached.infoHash?.trim()) {
      const stream: StreamItem = {
        ...base,
        url: null,
        infoHash: cached.infoHash,
        fileIdx: cached.fileIdx,
        sources: cached.sources,
        behaviorHints: hints,
      };
      // `StreamDestination.kt:395-423`: the reused torrent asks for P2P consent (or is skipped
      // without P2P) while the source search still runs, so the list shows if it does not open.
      reuseNavigated = true;
      requestOrOpenP2pStream(stream, true, selection.begin());
      return false;
    }
    const stream: StreamItem = {
      ...base,
      url: cached.url,
      infoHash: cached.infoHash,
      fileIdx: cached.fileIdx,
      behaviorHints: {
        ...hints,
        proxyHeaders: {
          request: Object.keys(cached.requestHeaders).length > 0 ? cached.requestHeaders : null,
          response: Object.keys(cached.responseHeaders).length > 0 ? cached.responseHeaders : null,
        },
      },
    };
    reuseNavigated = true;
    const token = selection.begin();
    await openInPlayer(
      stream,
      cached.url,
      cached.filename,
      cached.videoSize,
      undefined,
      true,
      null,
      true,
      token,
    );
    if (selection.isCurrent(token)) closePanel();
    return true;
  }

  function selectFilter(addonId: string | null) {
    // As on TV, picking another addon filter starts at the top of its results.
    if (addonId !== selectedFilter) {
      listAnchor = null;
      listElement?.scrollTo({ top: 0 });
    }
    selectedFilter = addonId;
  }

  function showToast(message: string) {
    toast = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ""), 2500);
  }

  /**
   * `isSelectableForPlayback`: P2P counts when the engine is available (`AppFeaturePolicy.p2pEnabled`),
   * Usenet where `UsenetRepository.isSupported` (`StreamModels.kt:225`).
   */
  function isSelectable(stream: StreamItem): boolean {
    return (
      streamIsPlayable(stream) ||
      (streamIsUsenet(stream) && usenetSupported()) ||
      stream.serverTarget != null ||
      Boolean(stream.externalUrl) ||
      (APP_FEATURE_POLICY.p2pEnabled &&
        p2pAvailable &&
        streamNeedsLocalDebridResolve(stream) &&
        streamP2pInfoHash(stream) !== null) ||
      (debridCanResolve && streamIsAddonDebridCandidate(stream))
    );
  }

  /** The `StreamLoadingScreen` status line. */
  function streamLoadingMessage(): string | null {
    if (!showPlayerLoadingStatus) return null;
    if (resolvingDebrid) return t("debrid_resolving_stream");
    if (preparingServerStream) return usenetFallbackMessage ?? t("player_loading_preparing");
    return overlayMessage ?? (autoPlayStream ? t("player_loading_preparing") : t("streams_finding_source"));
  }

  async function prepareServerStream(
    stream: StreamItem,
    selectionToken: number = selection.current(),
    onFailure: (message: string) => void = showToast,
  ): Promise<StreamItem | null> {
    if (!stream.serverTarget) return stream;
    try {
      const prepared = await serversPrepareStream($state.snapshot(stream) as StreamItem);
      return selection.isCurrent(selectionToken) ? prepared : null;
    } catch (failure) {
      if (selection.isCurrent(selectionToken) && !isCancelledFailure(failure)) {
        onFailure(serverPlaybackFailureText(failure) ?? String(failure));
      }
      return null;
    }
  }

  /** `StreamDestination.serverResumePositionMs`: a newer server position wins over local. */
  async function serverResumePosition(
    stream: StreamItem,
    sourceUrl: string,
    selectionToken: number = selection.current(),
  ): Promise<number | null> {
    if (!stream.serverTarget || startFromBeginning || !sourceUrl) return null;
    try {
      const newer = await serversNewerResumePosition(sourceUrl, resume?.lastUpdatedEpochMs ?? null);
      if (!selection.isCurrent(selectionToken)) return null;
      return newer !== null && newer > 0 ? newer : null;
    } catch (failure) {
      if (selection.isCurrent(selectionToken)) {
        console.warn("server resume position failed", failure);
      }
      return null;
    }
  }


  /** Sanitized request headers in the shape external players accept. */
  function externalHeadersFor(stream: StreamItem): Record<string, string> {
    const result: Record<string, string> = {};
    for (const [rawKey, rawValue] of streamHeaderPairs(stream)) {
      const key = rawKey.trim();
      const value = rawValue.trim();
      if (!key || !value || key.toLowerCase() === "range") continue;
      result[key] = value;
    }
    return result;
  }

  function externalAcceptsHeaders(app: ExternalPlayerApp, headers: Record<string, string>): boolean {
    const entries = Object.entries(headers);
    if (entries.length === 0) return true;
    const supported = new Set(app.supportedHeaders.map((header) => header.toLowerCase()));
    return entries.every(([key, value]) => {
      if (!supported.has(key.toLowerCase())) return false;
      if ([...value].some((ch) => ch.charCodeAt(0) < 32 || ch.charCodeAt(0) === 127)) return false;
      return !(key.toLowerCase() === "origin" && value.includes(","));
    });
  }

  /** The always-external path: the Player Preference is External and the player can open it. */
  function canOpenExternally(stream: StreamItem): boolean {
    return externalPlayerEnabled && externalPlayerUsable(stream);
  }

  /**
   * `externalPlayerSupported && playerSettings.canOpenExternally(headers)` with the stream checks
   * (`StreamDestination.kt:947-950`, `StreamsScreen.kt:1198-1200`), whatever the Player Preference:
   * the selected (or first) installed player accepts the stream's headers.
   */
  function externalPlayerUsable(stream: StreamItem): boolean {
    if (!APP_FEATURE_POLICY.externalPlayerSupported) return false;
    const player = externalPlayerApp;
    if (!player) return false;
    if (stream.serverTarget) return false;
    if (stream.behaviorHints.clearKeys != null) return false;
    if (streamNeedsLocalDebridResolve(stream) && streamP2pInfoHash(stream) !== null) return false;
    return externalAcceptsHeaders(player, externalHeadersFor(stream));
  }

  function externalProgressSession(stream: StreamItem, source: string) {
    return {
      contentType: meta.type,
      parentMetaId: meta.id,
      parentMetaType: meta.type,
      videoId: targetId,
      title: meta.name || title,
      logo: logo ?? meta.logo,
      poster: poster ?? meta.poster,
      background: background ?? meta.background,
      seasonNumber: episode?.season ?? null,
      episodeNumber: episode?.episode ?? null,
      episodeTitle: episode?.title || null,
      episodeThumbnail: episode?.thumbnail ?? null,
      providerName: stream.addonName,
      providerAddonId: stream.addonId,
      lastStreamTitle: stream.name?.trim() || t("stream_default_name"),
      lastStreamSubtitle: stream.description,
      pauseDescription: episode ? episode.overview : meta.description,
      lastSourceUrl: source,
    };
  }

  async function openExternally(
    stream: StreamItem,
    source: string,
    resumeOverrideMs: number | null = null,
    selectionToken: number = selection.current(),
    forceExternal = false,
  ): Promise<boolean> {
    if (!selection.isCurrent(selectionToken)) return false;
    if (!(forceExternal ? externalPlayerUsable(stream) : canOpenExternally(stream)) || !source.trim()) return false;
    const resumePositionMs =
      resumeOverrideMs && resumeOverrideMs > 0
        ? resumeOverrideMs
        : resume?.positionMs && resume.positionMs > 0
          ? resume.positionMs
          : 0;
    // `openExternalPlayback` (`MainAppContent.kt:859-876`): the loading overlay with the subtitle
    // steps while forwarded subtitles are prepared, hidden again once the launch is prepared.
    const overlayMessages: Record<string, () => string> = {
      streams_loading_subtitles: () => t("streams_loading_subtitles"),
      player_external_loading_subtitles: () => t("player_external_loading_subtitles"),
      player_external_downloading_subtitles: () => t("player_external_downloading_subtitles"),
    };
    const stopOverlay = await listen<string | null>(EVENT_EXTERNAL_PLAYER_OVERLAY, ({ payload }) => {
      if (destroyed) return;
      const message = payload ? overlayMessages[payload]?.() : undefined;
      showAutoPlayOverlay = message !== undefined;
      overlayMessage = message ?? null;
    }).catch(() => () => {});
    try {
      const result = await externalPlayerOpen({
        sourceUrl: source,
        title: meta.name || title,
        streamTitle: stream.name ?? stream.title,
        sourceHeaders: externalHeadersFor(stream),
        resumePositionMs,
        subtitles: null,
        behaviorHints: stream.behaviorHints,
        season: episode?.season ?? null,
        episode: episode?.episode ?? null,
        episodeTitle: episode?.title || null,
        skipSegmentsJson: null,
        durationMs: null,
        playbackSession: externalProgressSession(stream, source),
        forceExternal,
      });
      if (!selection.isCurrent(selectionToken)) return false;
      if (result === "opened") return true;
      if (result !== "notConfigured") showToast(t("external_player_failed"));
      return false;
    } catch (failure) {
      if (selection.isCurrent(selectionToken)) showToast(String(failure));
      return false;
    } finally {
      stopOverlay();
      // `StreamsRepository.setOverlayVisible(false)`.
      if (!destroyed) {
        showAutoPlayOverlay = false;
        overlayMessage = null;
      }
    }
  }

  /**
   * `saveForReuse`: `StreamDestination.kt` passes `stream != sharedStream?.stream`, so the stream a
   * Watch Party host shares never becomes this profile's Reuse Last Link entry.
   */
  async function play(stream: StreamItem, saveForReuse = true) {
    if (!isSelectable(stream)) return;
    // `if (preparingServerStream) return` (`StreamDestination.kt:786-788`): the stream being
    // prepared opens; other picks are ignored until it does.
    if (preparingServerStream) return;
    const token = selection.begin();
    forcedPlayerByToken.clear();
    if (pendingForcedPlayer) forcedPlayerByToken.set(token, pendingForcedPlayer);
    pendingForcedPlayer = null;
    activeDebridToken = null;
    resolvingDebrid = false;

    let resolvedUrl = (stream.url ?? "").trim();
    let resolvedFilename = stream.behaviorHints.filename ?? null;
    let resolvedVideoSize = stream.behaviorHints.videoSize ?? null;

    // `openSelectedStream` (`StreamDestination.kt:743-780`): a Usenet release opens in the engine
    // first; its engine link ends with its session, so it is never kept for reuse.
    if (streamIsUsenet(stream)) {
      preparingServerStream = true;
      // With Automatic Usenet fallback on, a release that fails gives way to the next one shown.
      const requestId = `usenet-${token}-${Math.random().toString(36).slice(2)}`;
      const stopAttempts = await listen<UsenetFallbackAttempt>(EVENT_USENET_FALLBACK_ATTEMPT, ({ payload }) => {
        if (payload.requestId === requestId) usenetFallbackMessage = usenetNextReleaseMessage(payload.attempt, payload.reason);
      });
      let opened: { prepared: StreamItem; current: StreamItem };
      try {
        opened = await usenetPrepareWithFallback(
          requestId,
          $state.snapshot(stream) as StreamItem,
          $state.snapshot(filteredGroups.flatMap((group) => group.streams)) as StreamItem[],
          episode?.season ?? null,
          episode?.episode ?? null,
        );
      } catch (failure) {
        if (selection.isCurrent(token)) showToast(usenetFailureMessage(failure));
        return;
      } finally {
        stopAttempts();
        preparingServerStream = false;
        usenetFallbackMessage = null;
      }
      if (!selection.isCurrent(token)) return;
      // The release that opened, which fallback may have chosen in place of the one picked, is kept
      // for reuse, never its engine link.
      if (saveForReuse) void rememberUsenetForReuse(opened.current);
      const prepared = opened.prepared;
      stream = prepared;
      resolvedUrl = (stream.url ?? "").trim();
      resolvedFilename = stream.behaviorHints.filename ?? resolvedFilename;
      resolvedVideoSize = stream.behaviorHints.videoSize ?? resolvedVideoSize;
      saveForReuse = false;
    }

    // `DirectDebridPlaybackResolver.shouldResolveToPlayableStream` first (direct debrid results
    // and, with a resolver account, installed-addon torrents), then P2P for local torrents.
    if (debridCanResolve && streamIsAddonDebridCandidate(stream)) {
      activeDebridToken = token;
      resolvingDebrid = true;
      let response: Awaited<ReturnType<typeof debridResolvePlayable>>;
      try {
        response = await debridResolvePlayable(stream, episode?.season ?? null, episode?.episode ?? null);
      } catch (failure) {
        if (activeDebridToken === token) {
          activeDebridToken = null;
          resolvingDebrid = false;
        }
        if (selection.isCurrent(token)) showToast(String(failure));
        return;
      }
      if (activeDebridToken === token) {
        activeDebridToken = null;
        resolvingDebrid = false;
      }
      if (!selection.isCurrent(token)) return;
      if (response) {
        if (response.result.status === "success") {
          // `openSelectedStream(resolved.stream)` (`StreamDestination.kt:820-826`): the resolved
          // stream is what plays, is kept for reuse and decides the external player.
          stream = response.result.stream;
          resolvedUrl = (stream.url ?? "").trim();
          resolvedFilename = stream.behaviorHints.filename ?? resolvedFilename;
          resolvedVideoSize = stream.behaviorHints.videoSize ?? resolvedVideoSize;
        } else {
          if (response.toast) showToast(response.toast);
          // `StreamsRepository.reload` after a stale link.
          if (response.result.status === "stale") void load();
          return;
        }
      } else if (streamNeedsLocalDebridResolve(stream)) {
        requestOrOpenP2pStream(stream, false, token);
        return;
      }
    } else if (streamNeedsLocalDebridResolve(stream)) {
      requestOrOpenP2pStream(stream, false, token);
      return;
    }

    if (stream.serverTarget) {
      preparingServerStream = true;
      let prepared: StreamItem | null;
      try {
        prepared = await prepareServerStream(stream, token);
      } finally {
        preparingServerStream = false;
      }
      if (!selection.isCurrent(token)) return;
      if (!prepared) return;
      stream = prepared;
      resolvedUrl = (stream.url ?? "").trim();
      resolvedFilename = stream.behaviorHints.filename ?? resolvedFilename;
      resolvedVideoSize = stream.behaviorHints.videoSize ?? resolvedVideoSize;
    }

    const serverResumeMs = await serverResumePosition(stream, resolvedUrl, token);
    if (!selection.isCurrent(token)) return;
    const source = (resolvedUrl || stream.externalUrl || "").trim();
    const playableNow = resolvedUrl.length > 0 && !/^(magnet:|torrent:\/\/)/i.test(resolvedUrl);
    // External-only streams (no playable URL) open through the system handler; playable
    // streams use the configured external player when enabled, otherwise the embedded player.
    if (!playableNow) {
      try {
        await openExternalUrl(source);
      } catch (failure) {
        if (selection.isCurrent(token)) showToast(String(failure));
      }
      if (!selection.isCurrent(token)) return;
      return;
    }
    if (!selection.isCurrent(token)) return;
    if (saveForReuse) void saveLinkForReuse(stream, resolvedUrl);
    await openInPlayer(
      stream,
      resolvedUrl,
      resolvedFilename,
      resolvedVideoSize,
      undefined,
      false,
      serverResumeMs,
      false,
      token,
    );
  }

  async function openInPlayer(
    stream: StreamItem,
    source: string,
    resolvedFilename: string | null,
    resolvedVideoSize: number | null,
    torrent: P2pStreamRequest | undefined,
    sourceAutoSelected = false,
    resumeOverrideMs: number | null = null,
    sourceFromLinkCache = false,
    selectionToken: number = selection.begin(),
  ) {
    if (!selection.isCurrent(selectionToken)) return;
    // `!forceInternal && (forceExternal || externalPlayerEnabled) && canOpenExternally(...)`
    // (`StreamDestination.kt:947-950`): the stream context menu forces either player.
    const forced = forcedPlayerByToken.get(selectionToken) ?? null;
    if (
      !torrent &&
      !/^(magnet:|torrent:\/\/)/i.test(source) &&
      forced !== "internal" &&
      (forced === "external" ? externalPlayerUsable(stream) : canOpenExternally(stream))
    ) {
      const opened = await openExternally(stream, source, resumeOverrideMs, selectionToken, forced === "external");
      if (!selection.isCurrent(selectionToken)) return;
      if (opened) {
        closePanel();
      }
      return;
    }
    if (!selection.isCurrent(selectionToken)) return;
    // `PlayerLaunch(title = launch.title)`: the series name for an episode too; the HUD shows the
    // episode in `episodeText` (`PlayerScreenRuntimeUi.kt:221-230`, TST-04).
    const playerTitle = title;
    const imdbId = await playbackImdbId();
    if (!selection.isCurrent(selectionToken)) return;
    try {
      await playerOpen({
        source,
        title: playerTitle,
        headers: torrent ? [] : streamHeaderPairs(stream),
        behaviorHints: {
          ...stream.behaviorHints,
          filename: resolvedFilename,
          videoSize: resolvedVideoSize,
        },
        externalSubtitles: stream.externalSubtitles,
        decoderPriority,
        rtxSuperResolution,
        rtxHdr,
        torrent,
        stream: $state.snapshot(stream) as StreamItem,
        sourceAutoSelected,
        sourceFromLinkCache,
        startPositionMs:
          resumeOverrideMs && resumeOverrideMs > 0
            ? resumeOverrideMs
            : resume?.positionMs && resume.positionMs > 0
              ? resume.positionMs
              : undefined,
        startProgressFraction:
          !(resumeOverrideMs && resumeOverrideMs > 0) &&
          !(resume?.positionMs && resume.positionMs > 0) &&
          resume?.progressFraction &&
          resume.progressFraction > 0
            ? resume.progressFraction
            : undefined,
        progress: {
          contentType: meta.type,
          parentMetaId: meta.id,
          parentMetaType: meta.type,
          videoId: targetId,
          title: meta.name || title,
          imdbId,
          logo: logo ?? meta.logo,
          poster: poster ?? meta.poster,
          background: background ?? meta.background,
          seasonNumber: episode?.season ?? null,
          episodeNumber: episode?.episode ?? null,
          episodeTitle: episode?.title || null,
          episodeThumbnail: episode?.thumbnail ?? null,
          providerName: stream.addonName,
          providerAddonId: stream.addonId,
          lastStreamTitle: stream.name?.trim() || t("stream_default_name"),
          lastStreamSubtitle: stream.description,
          pauseDescription: episode ? episode.overview : meta.description,
          lastSourceUrl: source,
        },
      });
    } catch (failure) {
      if (selection.isCurrent(selectionToken)) showToast(String(failure));
    }
  }

  /** `requestOrOpenP2pStream`: consent first when P2P is off; auto-play replaces the screen. */
  function requestOrOpenP2pStream(
    stream: StreamItem,
    isAutoPlay = false,
    selectionToken: number = selection.current(),
  ) {
    if (!selection.isCurrent(selectionToken)) return;
    if (streamP2pInfoHash(stream) === null || !p2pAvailable) {
      if (isAutoPlay) skipAutoPlayStream(stream);
      return;
    }
    if (!p2pEnabled) {
      pendingP2pStream = stream;
      pendingP2pAutoPlay = isAutoPlay;
      pendingP2pToken = selectionToken;
      return;
    }
    void openP2pStream(stream, isAutoPlay, selectionToken);
  }

  async function enableP2pAndOpen() {
    const stream = pendingP2pStream;
    const isAutoPlay = pendingP2pAutoPlay;
    const token = pendingP2pToken ?? selection.current();
    pendingP2pStream = null;
    pendingP2pAutoPlay = false;
    pendingP2pToken = null;
    if (!stream || !selection.isCurrent(token)) return;
    try {
      await p2pSettingsUpdate({ p2pEnabled: true });
    } catch (failure) {
      if (selection.isCurrent(token)) showToast(String(failure));
      return;
    }
    if (!selection.isCurrent(token)) return;
    p2pEnabled = true;
    await openP2pStream(stream, isAutoPlay, token);
  }

  /** `P2pConsentDialog.onDismiss`: a declined auto-play torrent gives way (`StreamDestination.kt:1052-1058`). */
  function dismissP2pConsent() {
    const stream = pendingP2pStream;
    const isAutoPlay = pendingP2pAutoPlay;
    pendingP2pStream = null;
    pendingP2pAutoPlay = false;
    pendingP2pToken = null;
    if (stream && isAutoPlay) {
      skipAutoPlayStream(stream);
      consumeAutoPlay();
    }
  }

  /**
   * `openP2pStream`: the player opens on the `torrent://` sentinel and starts the engine itself. The
   * launch has no `sourceAutoSelected` (`StreamDestination.kt:185-265`): a torrent is never an
   * auto-selected source, so neither an error nor the source startup timeout replaces it.
   */
  async function openP2pStream(
    stream: StreamItem,
    replaceStreamRoute = false,
    selectionToken: number = selection.current(),
  ) {
    if (!selection.isCurrent(selectionToken)) return;
    const infoHash = streamP2pInfoHash(stream);
    if (infoHash === null) return;
    const fileIdx = streamP2pFileIdx(stream);
    void saveLinkForReuse(stream, "");
    if (replaceStreamRoute) cancelLoading();
    const sentinel = `torrent://${infoHash}${fileIdx !== null ? `?index=${fileIdx}` : ""}`;
    await openInPlayer(stream, sentinel, stream.behaviorHints.filename ?? null, stream.behaviorHints.videoSize ?? null, {
      infoHash,
      fileIdx,
      filename: stream.behaviorHints.filename ?? null,
      trackers: streamP2pTrackers(stream),
    }, false, null, false, selectionToken);
    if (!selection.isCurrent(selectionToken)) return;
    if (replaceStreamRoute) closePanel();
  }

  function closePanel() {
    selection.invalidate();
    activeDebridToken = null;
    resolvingDebrid = false;
    pendingP2pStream = null;
    pendingP2pToken = null;
    onClose();
  }

  // Escape / controller B leave the panel like popping `StreamRoute`; the stream context menu,
  // when open, is dismissed first.
  useBackHandler(() => true, () => closePanel());
  useBackHandler(() => streamActions !== null, () => (streamActions = null));

  function openStreamActions(stream: StreamItem, event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    streamActions = { stream, x: event.clientX, y: event.clientY };
  }

  /** `positionContextMenuAxis`: the pointer, flipped before the edge, clamped into the window. */
  function contextMenuAxis(pointer: number, popupExtent: number, windowExtent: number, edgeMargin: number): number {
    const minimum = edgeMargin;
    const maximum = Math.max(minimum, windowExtent - popupExtent - edgeMargin);
    const preferred = pointer + popupExtent <= windowExtent - edgeMargin ? pointer : pointer - popupExtent;
    return Math.min(Math.max(preferred, minimum), maximum);
  }

  /** The desktop context menu actions (`Copy stream link`, `Download file`). */
  const streamActionItems = $derived.by(() => {
    const target = streamActions;
    if (!target) return [];
    const stream = target.stream;
    const items: { id: string; label: string; onclick: () => void }[] = [];
    // `StreamsScreen.kt:1198-1213`: shown whenever an installed player can open the stream; it opens
    // the other player than the Player Preference (`onOpen(stream, !externalPlayerEnabled)`).
    if (externalPlayerUsable(stream) && !streamShouldOpenExternally(stream)) {
      items.push({
        id: "external",
        label: t(externalPlayerEnabled ? "streams_open_internal_player" : "streams_open_external_player"),
        onclick: () => void openFromContextMenu(stream),
      });
    }
    items.push({
      id: "copy",
      label: t("streams_copy_link"),
      onclick: () => void copyStreamLink(stream),
    });
    if (APP_FEATURE_POLICY.downloadsEnabled) {
      items.push({
        id: "download",
        label: t("streams_download_file"),
        onclick: () => void downloadStream(stream),
      });
    }
    return items;
  });

  /**
   * `onStreamActionOpen(stream, openExternally = !externalPlayerEnabled)` →
   * `openSelectedStream(forceExternal = openExternally, forceInternal = !openExternally)`: the whole
   * open path (debrid resolve, server preparation, link cache) with the player forced.
   */
  async function openFromContextMenu(stream: StreamItem) {
    pendingForcedPlayer = externalPlayerEnabled ? "internal" : "external";
    const started = play(stream);
    pendingForcedPlayer = null;
    await started;
  }

  /** `StreamItem.shouldOpenExternally`: only an external (web) URL, nothing to play. */
  function streamShouldOpenExternally(stream: StreamItem): boolean {
    return (
      !streamIsUsenet(stream) &&
      !(stream.url ?? "").trim() &&
      !(stream.infoHash ?? "").trim() &&
      stream.clientResolve == null &&
      streamExternalOpenUrl(stream) !== null
    );
  }

  async function downloadStream(stream: StreamItem) {
    if (!APP_FEATURE_POLICY.downloadsEnabled) return;
    const token = selection.begin();
    let target = stream;
    if (target.serverTarget && streamPlayableDirectUrl(target) === null) {
      try {
        target = await serversPrepareDownload($state.snapshot(target) as StreamItem);
      } catch (failure) {
        if (!selection.isCurrent(token)) return;
        const message = serverDownloadFailureText(failure);
        if (message) showToast(message);
        return;
      }
      if (!selection.isCurrent(token)) return;
    } else if (debridCanResolve && streamIsAddonDebridCandidate(target)) {
      let response: Awaited<ReturnType<typeof debridResolvePlayable>>;
      try {
        response = await debridResolvePlayable(
          stream,
          episode?.season ?? null,
          episode?.episode ?? null,
        );
      } catch (failure) {
        if (selection.isCurrent(token)) showToast(String(failure));
        return;
      }
      if (!selection.isCurrent(token)) return;
      if (response) {
        if (response.result.status === "success") {
          target = response.result.stream;
        } else {
          if (response.toast) showToast(response.toast);
          if (response.result.status === "stale") void load();
          return;
        }
      }
    }
    if (!selection.isCurrent(token)) return;
    await enqueueDownload({
      contentType: meta.type,
      videoId: targetId,
      parentMetaId: meta.id,
      parentMetaType: meta.type,
      title: title || meta.name,
      logo: logo ?? meta.logo,
      poster: poster ?? meta.poster,
      background: background ?? meta.background,
      seasonNumber: episode?.season ?? null,
      episodeNumber: episode?.episode ?? null,
      episodeTitle: episode?.title ?? null,
      episodeThumbnail: episode?.thumbnail ?? null,
      stream: $state.snapshot(target) as StreamItem,
    });
    if (!selection.isCurrent(token)) return;
  }

  /** `onCopyLink`: direct URL, else the Debrid-resolved stream; "Stream link copied" toast. */
  async function copyStreamLink(stream: StreamItem) {
    const direct = streamPlayableDirectUrl(stream) ?? streamExternalOpenUrl(stream);
    if (direct !== null) {
      await writeClipboard(direct);
      return;
    }
    let response: Awaited<ReturnType<typeof debridResolvePlayable>>;
    try {
      response = await debridResolvePlayable(stream, episode?.season ?? null, episode?.episode ?? null);
    } catch (failure) {
      showToast(String(failure));
      return;
    }
    if (response) {
      if (response.result.status === "success") {
        const resolved = streamPlayableDirectUrl(response.result.stream);
        if (resolved !== null) await writeClipboard(resolved);
        else showToast(t("streams_no_direct_link"));
      } else if (response.toast) {
        showToast(response.toast);
      }
      return;
    }
    showToast(t("streams_no_direct_link"));
  }

  async function writeClipboard(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      showToast(t("streams_link_copied"));
    } catch (failure) {
      showToast(String(failure));
    }
  }

  /** `toBadgeColorArgbOrNull`: `RRGGBB` or `AARRGGBB` as a CSS colour. */
  function badgeColor(value: string): string | null {
    const hex = value.trim().replace(/^#/, "");
    if (!/^[0-9a-fA-F]+$/.test(hex)) return null;
    if (hex.length === 6) return `#${hex}`;
    if (hex.length === 8) return `#${hex.slice(2)}${hex.slice(0, 2)}`;
    return null;
  }

  function imageBadges(stream: StreamItem): StreamBadge[] {
    return stream.badges.filter((badge) => badge.imageURL.trim() !== "");
  }

  /** `StreamBadge.isLabelBadge`. */
  function labelBadges(stream: StreamItem): StreamBadge[] {
    return stream.badges.filter(
      (badge) => badge.imageURL.trim() === "" && badge.tagStyle === LABEL_BADGE_STYLE,
    );
  }

  /** `StreamFileSizeBadge`: GiB to one decimal from 1 GiB, whole MiB below. */
  function sizeLabel(bytes: number): string {
    const gib = bytes / (1024 * 1024 * 1024);
    if (gib >= 1) return t("streams_size", `${(Math.round(gib * 10) / 10).toFixed(1)} ${t("unit_bytes_gb")}`);
    return t("streams_size", `${Math.round(bytes / (1024 * 1024))} ${t("unit_bytes_mb")}`);
  }

  function hasBadges(stream: StreamItem): boolean {
    return (
      imageBadges(stream).length > 0 ||
      labelBadges(stream).length > 0 ||
      (showFileSizeBadges && stream.behaviorHints.videoSize !== null)
    );
  }
</script>


<div
  class="streams-screen"
  data-compose-route
  role="dialog"
  aria-modal="true"
  use:modalFocus={{ entry: true }}
  aria-label={t("compose_player_panel_streams")}
  bind:clientWidth={screenWidth}
  bind:clientHeight={screenHeight}
  style:--artwork-width="{artworkWidth}px"
  style:--wide-fade={wideFadeColor ?? "var(--nuvio-bg)"}
>
  <!-- Backdrop: a left-aligned artwork frame past 16:9, otherwise the whole screen. -->
  <div class="backdrop" class:wide={useWideArtworkFrame}>
    {#if tabletBackdrop}
      <img
        class="artwork"
        class:fit={useWideArtworkFrame && !cropWideArtwork}
        src={imageUrl(tabletBackdrop, "heroBackdrop")}
        alt=""
      />
    {/if}
    <div class="artwork-scrim" class:wide={useWideArtworkFrame}></div>
  </div>

  <div class="info-panel" style:width="{infoPanelWidth}px">
    <div class="info-inner">
      {#if isEpisode && episode}
        {#if infoLogo && !logoLoadError}
          <img
            class="info-logo"
            src={imageUrl(infoLogo, "logo")}
            alt={title}
            onerror={() => (logoLoadError = true)}
          />
        {:else}
          <h1 class="episode-show-title">{title}</h1>
        {/if}
        <p class="episode-line">
          {t("streams_episode_title_with_name", episode.season ?? "", episode.episode ?? "", episode.title?.trim() || t("streams_episode_fallback_title"))}
        </p>
      {:else if infoLogo && !logoLoadError}
        <img
          class="info-logo"
          src={imageUrl(infoLogo, "logo")}
          alt={title}
          onerror={() => (logoLoadError = true)}
        />
      {:else if title.trim()}
        <h1 class="movie-title">{title}</h1>
      {:else}
        <p class="info-empty">{t("streams_no_metadata")}</p>
      {/if}
    </div>
  </div>

  <div class="results" style:width="{resultsPanelWidth}px">
    <div class="results-panel glass-surface">
      {#if resumeText}
        <div class="resume-banner">{resumeText}</div>
      {/if}
      <div class="provider-row" role="toolbar" aria-label="Stream providers" use:desktopDragScroll>
        <button
          type="button"
          class="chip"
          aria-label={t("streams_refresh")}
          title={t("streams_refresh")}
          onclick={() => load(true)}
        >
          <span class="refresh-icon" class:spinning={isAnyLoading}>
            <Icon name="refresh" size={20} />
          </span>
        </button>
        <button
          type="button"
          class="chip"
          class:selected={selectedFilter === null}
          onclick={() => selectFilter(null)}
        >
          {t("library_type_all")}
        </button>
        {#each addonGroups as group (group.addonId)}
          <button
            type="button"
            class="chip"
            class:selected={selectedFilter === group.addonId}
            onclick={() => selectFilter(group.addonId)}
          >
            {group.addonName}
          </button>
        {/each}
      </div>

      {#if activeScrapers.length > 0}
        <div class="active-scrapers">
          <p class="active-scrapers-title">{t("streams_active_scrapers")}</p>
          <div class="active-scrapers-row" use:desktopDragScroll>
            {#each activeScrapers as name (name)}
              <span class="active-scraper"><span class="shimmer-text">{name}</span></span>
            {/each}
          </div>
        </div>
      {/if}

      <div
        class="stream-list"
        bind:this={listElement}
        onscroll={onListScroll}
        onfocusin={onListFocusIn}
        onfocusout={onListFocusOut}
      >
        {#if sharedStream && sharedStreamItem}
          <div class="section-header">
            <span class="section-title">{sharedStream.label}</span>
          </div>
          <button
            type="button"
            class="stream-card shared-stream"
            disabled={!isSelectable(sharedStreamItem)}
            onclick={() => play(sharedStreamItem, false)}
          >
            <span class="stream-main">
              <span class="stream-name">{composeEmojiPresentation(sharedStreamItem.name?.trim() || t("stream_default_name"))}</span>
              {#if sharedStreamItem.description?.trim()}
                <span class="stream-subtitle">{composeEmojiPresentation(sharedStreamItem.description)}</span>
              {/if}
            </span>
            <span class="stream-addon">
              <span class="stream-addon-name">{sharedStreamItem.addonName}</span>
            </span>
          </button>
          <div class="card-gap"></div>
        {/if}
        {#if (preparingSources || (hasGroups && anyLoading)) && !hasAnyStreams}
          <div class="loading-block">
            <p class="finding-label shimmer-text">{t("streams_finding_streams")}</p>
            {#each Array(4) as _, index (index)}
              <div class="skeleton-card">
                <span class="skeleton-block short"></span>
                <span class="skeleton-block long"></span>
              </div>
            {/each}
          </div>
        {:else if !hasAnyStreams && !isAnyLoading && !sharedStream}
          <div class="empty">
            <span class="empty-icon"><Icon name="searchOff" size={48} /></span>
            <p class="empty-title">{emptyTitle}</p>
            <p class="empty-message">{emptyMessage}</p>
          </div>
        {:else}
          <div class="stream-rows" bind:this={rowsElement} style:height="{listLayout.total}px">
            {#each renderedRows as { row, top } (row.key)}
              <div class="stream-row" style:transform="translateY({top}px)" use:measureRow={row.key}>
                {#if row.kind === "header"}
                  <div class="section-header">
                    <span class="section-title">{row.section.group.addonName}</span>
                    {#if row.section.group.isLoading}
                      <span class="fetching-label shimmer-text">{t("streams_fetching")}</span>
                    {/if}
                  </div>
                {:else if row.kind === "source"}
                  <p class="source-header">{row.name}</p>
                {:else}
                  {@const stream = row.stream}
                  {@const enabled = isSelectable(stream)}
                  <button
                    type="button"
                    class="stream-card"
                    disabled={!enabled}
                    onclick={() => play(stream)}
                    oncontextmenu={(event) => openStreamActions(stream, event)}
                  >
                    <span class="stream-main">
                      <span class="stream-name">{composeEmojiPresentation(stream.name?.trim() || t("stream_default_name"))}</span>
                      {#if stream.description?.trim()}
                        <!-- Built-in Usenet results carry translated wording as `ui_text` markers. -->
                        <span class="stream-subtitle">{composeEmojiPresentation(shownStreamText(stream.description))}</span>
                      {/if}
                      {#if hasBadges(stream)}
                        <span class="badges" class:top={badgePlacement === "TOP"}>
                          {#each labelBadges(stream) as badge, badgeIndex (badgeIndex)}
                            <span
                              class="label-badge"
                              style:background={badgeColor(badge.tagColor) ?? "var(--nuvio-surface-card)"}
                              style:color={badgeColor(badge.textColor) ?? "var(--nuvio-text)"}
                            >
                              {usenetBadgeText(badge.name)}
                            </span>
                          {/each}
                          {#each imageBadges(stream) as badge, badgeIndex (badgeIndex)}
                            {@const fill =
                              badge.tagStyle.toLowerCase() === "filled" ? badgeColor(badge.tagColor) : null}
                            {@const outline = badgeColor(badge.borderColor)}
                            <span
                              class="image-badge"
                              style:background={fill ?? "transparent"}
                              style:box-shadow={outline ? `inset 0 0 0 1px ${outline}` : "none"}
                            >
                              <img src={imageUrl(badge.imageURL, "streamBadge")} alt={badge.name} loading="lazy" />
                            </span>
                          {/each}
                          {#if showFileSizeBadges && stream.behaviorHints.videoSize !== null}
                            <span class="size-badge">{sizeLabel(stream.behaviorHints.videoSize)}</span>
                          {/if}
                        </span>
                      {/if}
                    </span>
                    {#if showAddonLogo}
                      <span class="stream-addon">
                        {#if stream.addonLogo?.trim()}
                          <img
                            class="stream-addon-logo"
                            src={imageUrl(stream.addonLogo, "logo")}
                            alt={stream.addonName}
                            loading="lazy"
                          />
                        {/if}
                        <span class="stream-addon-name">{stream.addonName}</span>
                      </span>
                    {/if}
                  </button>
                  <div class="card-gap"></div>
                {/if}
              </div>
            {/each}
          </div>
          {#if anyLoading}
            <div class="footer-loading">
              <span class="shimmer-text">{t("streams_checking_more_addons")}</span>
            </div>
          {/if}
          <div class="bottom-spacer"></div>
        {/if}
      </div>
    </div>
  </div>

  <!-- `NuvioBackButton` on desktop: 48 dp, black 34 %, page padding, 32 dp from the top. -->
  <button
    type="button"
    class="back"
    aria-label={t("action_back")}
    style:left="{pagePadding}px"
    onclick={closePanel}
  >
    <Icon name="arrowBack" size={24} />
  </button>

  <!-- `NuvioDesktopVerticalScrollbar` over the stream list, 8 dp from its top and bottom. -->
  <NuvioDesktopVerticalScrollbar target={listElement} />

  {#if pendingP2pStream}
    <P2pConsentDialog onEnableP2p={() => void enableP2pAndOpen()} onDismiss={dismissP2pConsent} />
  {/if}

  {#if showAutoPlayOverlay || resolvingDebrid || preparingServerStream}
    <!-- `StreamLoadingScreen` while auto-play decides, a Debrid link resolves or a media-server
         stream is prepared (`StreamDestination.kt:503`, `StreamLoadingScreen.kt:29-38`). -->
    <StreamOpeningOverlay
      artwork={background ?? poster ?? meta.background ?? meta.poster}
      logo={logo ?? meta.logo}
      title={title}
      message={streamLoadingMessage()}
      onBack={closePanel}
    />
  {/if}

  {#if toast}
    <div class="toast" role="status">{toast}</div>
  {/if}

  {#if streamActions}
    {@const menuHeight = streamActionItems.length * 38 + 8}
    <button
      type="button"
      class="actions-scrim"
      aria-label={t("action_close")}
      onclick={() => (streamActions = null)}
      oncontextmenu={(event) => {
        event.preventDefault();
        streamActions = null;
      }}
    ></button>
    <div
      class="stream-actions-menu"
      role="menu"
      style:left="{contextMenuAxis(streamActions.x, 244, window.innerWidth, 8)}px"
      style:top="{contextMenuAxis(streamActions.y, menuHeight, window.innerHeight, 8)}px"
    >
      {#each streamActionItems as action (action.id)}
        <button
          type="button"
          class="stream-action"
          role="menuitem"
          onclick={() => {
            streamActions = null;
            action.onclick();
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path
              d="M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z"
            />
          </svg>
          <span>{action.label}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  /* `animateColorAsState(tween(320))`: the default FastOutSlowIn easing. */
  .streams-screen {
    position: fixed;
    inset: 0;
    z-index: 40;
    overflow: hidden;
    background: var(--nuvio-bg);
    transition: --wide-fade 320ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  /* `background(if (useWideArtworkFrame) wideFadeColor else colorScheme.background)`. */
  .backdrop {
    position: absolute;
    inset: 0;
    background: var(--nuvio-bg);
  }

  .backdrop.wide {
    background: var(--wide-fade);
  }

  .artwork,
  .artwork-scrim {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .backdrop.wide .artwork,
  .artwork-scrim.wide {
    right: auto;
    width: var(--artwork-width);
  }

  /* `BiasAlignment(-0.05f, DesktopBackdropVerticalBias = -0.6f)`. */
  .artwork {
    display: block;
    object-fit: cover;
    object-position: 47.5% 20%;
  }

  .artwork.fit {
    object-fit: contain;
  }

  .artwork-scrim {
    background: linear-gradient(180deg, rgb(0 0 0 / 20%), rgb(0 0 0 / 40%), rgb(0 0 0 / 60%));
  }

  /* Opacity tokens: subtle 0.06, overlayLight 0.35, overlayHeavy 0.82. */
  .artwork-scrim.wide {
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--wide-fade) 6%, transparent) 14%,
      color-mix(in srgb, var(--wide-fade) 35%, transparent) 38%,
      color-mix(in srgb, var(--wide-fade) 82%, transparent) 66%,
      color-mix(in srgb, var(--wide-fade) 98%, transparent) 88%,
      var(--wide-fade) 100%
    );
  }

  .back {
    position: absolute;
    top: 32px;
    z-index: 2;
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

  /* Ripple hover state layer: 8 % of the content colour. */
  :root:not([data-nav-active="true"]) .back:hover {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  .back:focus-visible,
  .chip:focus-visible,
  .stream-card:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  .info-panel {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }

  .info-inner {
    width: 80%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
  }

  .info-logo {
    width: 100%;
    height: 120px;
    object-fit: contain;
  }

  /* `displayLarge` (JetBrains Sans 38 / 42) at 32 sp, Black, -0.5 sp. */
  .movie-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(32px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 900;
    letter-spacing: calc(-0.5px * var(--nuvio-font-scale));
    text-shadow: 0 2px 4px rgb(0 0 0 / 80%);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* Material `displayMedium` (default font, 45 / 52) at 28 sp, Black, -0.5 sp. */
  .episode-show-title {
    margin: 0;
    color: var(--nuvio-text);
    font-family: system-ui, sans-serif;
    font-size: calc(28px * var(--nuvio-font-scale));
    line-height: calc(52px * var(--nuvio-font-scale));
    font-weight: 900;
    letter-spacing: calc(-0.5px * var(--nuvio-font-scale));
    text-shadow: 0 0 4px rgb(0 0 0);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .episode-line {
    margin: 12px 0 0;
    max-width: 100%;
    color: color-mix(in srgb, var(--nuvio-text-muted) 95%, transparent);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    text-shadow: 0 0 4px rgb(0 0 0);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .info-empty {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-style: italic;
  }

  .results {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    padding: 60px 12px 12px 0;
  }

  .results-panel {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    padding: 16px;
    border-radius: 24px;
    background: rgb(0 0 0 / 36%);
    backdrop-filter: blur(56px);
    overflow: hidden;
  }

  /* `ResumeBanner` on the backdrop (`LocalOnBackdrop`): textPrimary at 8 %, labelLarge. */
  .resume-banner {
    align-self: flex-start;
    flex: 0 0 auto;
    margin-bottom: 8px;
    padding: 10px 14px;
    border-radius: 18px;
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .provider-row {
    display: flex;
    flex: 0 0 auto;
    gap: 8px;
    padding: 8px 12px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .provider-row::-webkit-scrollbar {
    display: none;
  }

  /* `FilterChip`: 36 dp, radius 16, 14 dp horizontal padding, no hover indication. */
  .chip {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    height: 36px;
    padding: 0 14px;
    border: 0;
    border-radius: 16px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 60%, transparent);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.1px * var(--nuvio-font-scale));
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color 180ms,
      color 180ms,
      transform 140ms;
  }

  .chip:active {
    transform: scale(0.96);
  }

  .chip.selected {
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font-weight: 700;
  }

  .refresh-icon {
    display: grid;
    place-items: center;
  }

  .refresh-icon.spinning {
    animation: refresh-turn 1000ms linear infinite;
  }

  @keyframes refresh-turn {
    to {
      transform: rotate(360deg);
    }
  }

  .active-scrapers {
    flex: 0 0 auto;
    margin-bottom: 4px;
    padding: 8px 16px;
  }

  /* Material `labelSmall` (default font, 500, 0.5 sp). */
  .active-scrapers-title {
    margin: 0 0 6px;
    color: color-mix(in srgb, var(--nuvio-text-muted) 80%, transparent);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
  }

  .active-scrapers-row {
    display: flex;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .active-scraper {
    flex: 0 0 auto;
    padding: 3px 8px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 45%, transparent);
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 400;
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  .stream-list {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px;
  }

  .loading-block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .finding-label,
  .fetching-label {
    color: var(--nuvio-accent);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
  }

  .finding-label {
    margin: 0;
    padding: 8px 12px;
  }

  /* `StreamCardSkeleton`. */
  .skeleton-card {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 8px;
    min-height: 68px;
    padding: 14px;
    border-radius: 12px;
    background: rgb(255 255 255 / 5%);
  }

  /* `Modifier.skeleton`: a 70 %-of-window band sweeping across in 2.4 s. */
  .skeleton-block {
    display: block;
    border-radius: 4px;
    background-color: var(--nuvio-skeleton);
    background-image: linear-gradient(
      90deg,
      var(--nuvio-skeleton) 0%,
      color-mix(in srgb, var(--nuvio-shimmer) 35%, var(--nuvio-skeleton)) 25%,
      var(--nuvio-shimmer) 50%,
      color-mix(in srgb, var(--nuvio-shimmer) 35%, var(--nuvio-skeleton)) 75%,
      var(--nuvio-skeleton) 100%
    );
    background-size: 70vw 100%;
    background-repeat: no-repeat;
    background-attachment: fixed;
    animation: skeleton-sweep 2400ms linear infinite;
  }

  .skeleton-block.short {
    width: 55%;
    height: 14px;
  }

  .skeleton-block.long {
    width: 85%;
    height: 10px;
  }

  @keyframes skeleton-sweep {
    from {
      background-position-x: -70vw;
    }
    to {
      background-position-x: 100vw;
    }
  }

  /* `Modifier.shimmer`: alpha 35 % outside an 80 %-wide band that peaks at full. */
  .shimmer-text {
    mask-image: linear-gradient(
      90deg,
      rgb(0 0 0 / 35%) 0%,
      rgb(0 0 0 / 35%) 30.77%,
      rgb(0 0 0) 46.15%,
      rgb(0 0 0 / 35%) 61.54%,
      rgb(0 0 0 / 35%) 100%
    );
    mask-size: 260% 100%;
    mask-repeat: no-repeat;
    animation: shimmer-sweep 2400ms linear infinite;
  }

  @keyframes shimmer-sweep {
    from {
      mask-position: 100% 0;
    }
    to {
      mask-position: -12.5% 0;
    }
  }

  .section-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
  }

  .section-title {
    color: color-mix(in srgb, var(--nuvio-text) 90%, transparent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  /* `labelLarge` (JetBrains Sans, line height 18) at 12 sp SemiBold. */
  .source-header {
    margin: 0;
    padding: 6px 12px;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.2px * var(--nuvio-font-scale));
  }

  /* `StreamCard`: min 68 dp, radius 12, white 5 %, 14 dp padding. */
  .stream-card {
    display: flex;
    align-items: center;
    width: 100%;
    min-height: 68px;
    padding: 14px;
    border: 0;
    border-radius: 12px;
    background: rgb(255 255 255 / 5%);
    box-shadow: 0 1px 2px rgb(0 0 0 / 4%);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .stream-card:disabled {
    cursor: default;
  }

  .stream-card.shared-stream {
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 35%);
  }

  :root:not([data-nav-active="true"]) .stream-card:not(:disabled):hover {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  .stream-main {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .stream-name {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: 0;
  }

  /* Material `bodySmall` (default font, 0.4 sp) at 12 / 18. */
  .stream-subtitle {
    margin-top: 2px;
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
    white-space: pre-wrap;
  }

  .badges {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 5px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  /* `StreamBadgePlacement.TOP`: the badge row comes before the name with a 6 dp gap. */
  .badges.top {
    order: -1;
    margin-top: 0;
    margin-bottom: 6px;
  }

  /* The right addon column of `StreamCard` when `showAddonLogo` is on. */
  .stream-addon {
    display: flex;
    flex: 0 0 auto;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    max-width: 96px;
    margin-left: 12px;
  }

  .stream-addon-logo {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    object-fit: contain;
  }

  .stream-addon-name {
    max-width: 100%;
    overflow: hidden;
    color: var(--nuvio-text-muted);
    font-size: calc(10px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .badges::-webkit-scrollbar {
    display: none;
  }

  /* `StreamBadgeChipSize.STREAM`: 20 dp high, radius 6. */
  .label-badge,
  .size-badge {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    height: 20px;
    padding: 0 6px;
    border-radius: 6px;
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: 0;
    white-space: nowrap;
  }

  .size-badge {
    background: var(--nuvio-surface-card);
    box-shadow: inset 0 0 0 1px var(--nuvio-border-subtle);
    color: var(--nuvio-text);
  }

  .image-badge {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    height: 20px;
    padding: 2px 3px;
    border-radius: 6px;
  }

  .image-badge img {
    height: 16px;
    min-width: 34px;
    max-width: 92px;
    object-fit: contain;
    border-radius: 6px;
  }

  .card-gap {
    height: 10px;
  }

  /* TST-29: the drawn rows, each at its offset in a box as tall as every row together. */
  .stream-rows {
    position: relative;
  }
  .stream-row {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
  }

  /* `EmptyStateBlock`. */
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px;
    text-align: center;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    margin-bottom: 8px;
    color: color-mix(in srgb, var(--nuvio-text-muted) 50%, transparent);
  }

  .empty-title {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .empty-message {
    margin: 0;
    color: color-mix(in srgb, var(--nuvio-text-muted) 70%, transparent);
    font-family: system-ui, sans-serif;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .footer-loading {
    display: flex;
    justify-content: center;
    padding: 16px;
    color: var(--nuvio-accent);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .bottom-spacer {
    height: 80px;
  }

  /* `DesktopStreamActionsMenu`: 244 dp, 8 dp corners, surface, outlineVariant at 55 %, 4 dp
   padding; rows 38 dp high, 5 dp corners, 10 dp padding, 17 dp icon, 9 % hover. */
.actions-scrim {
  position: fixed;
  inset: 0;
  z-index: 80;
  border: 0;
  background: transparent;
}

.stream-actions-menu {
  position: fixed;
  z-index: 81;
  width: 244px;
  padding: 4px;
  border: 1px solid color-mix(in srgb, var(--nuvio-outline-variant, var(--nuvio-text-muted)) 55%, transparent);
  border-radius: 8px;
  background: var(--nuvio-surface);
  box-shadow: 0 14px 28px rgb(0 0 0 / 45%);
}

.stream-action {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  height: 38px;
  padding: 0 10px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--nuvio-text);
  font: inherit;
  font-size: calc(14px * var(--nuvio-font-scale));
  line-height: calc(20px * var(--nuvio-font-scale));
  text-align: left;
  cursor: pointer;
}

:root:not([data-nav-active="true"]) .stream-action:hover,
.stream-action:focus-visible {
  background: color-mix(in srgb, var(--nuvio-text) 9%, transparent);
}

.stream-action:focus-visible {
  outline: 2px solid var(--nuvio-focus-ring);
  outline-offset: -2px;
}

.stream-action svg {
  flex: 0 0 auto;
  width: 17px;
  height: 17px;
  fill: var(--nuvio-text-secondary);
}

.stream-action span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.toast {
    position: fixed;
    top: 24px;
    left: 50%;
    z-index: 3;
    transform: translateX(-50%);
    padding: 12px 16px;
    border-radius: 16px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    box-shadow: 0 8px 24px rgb(0 0 0 / 40%);
  }
</style>
