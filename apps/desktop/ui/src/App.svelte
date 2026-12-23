<script lang="ts">
  import { syncLibraryBadgeSetting } from "./lib/libraryMembership.svelte";
  import { resolveOpenMetaTarget } from "./lib/openPreviewNavigation";
  import type { EpisodeFocus } from "./lib/details/episodeFocus";
  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { t } from "./lib/i18n.svelte";
  import { showsTabNavigation } from "./lib/appChrome";
  import { APP_FEATURE_POLICY } from "./lib/appFeaturePolicy";
  import { playerExitPip } from "./lib/bridge";
  import { nativePlayerState, pipPlaceholderVisible, playerBackdropVisible } from "./lib/pipOverlay";
  import PipPlaceholder from "./lib/PipPlaceholder.svelte";
  import NuvioFloatingPrompt from "./lib/NuvioFloatingPrompt.svelte";
  import NavBar from "./lib/NavBar.svelte";
  import { homeHeroSetting } from "./lib/home/homeHeroEnabled.svelte";
  import NuvioDesktopVerticalScrollbar from "./lib/NuvioDesktopVerticalScrollbar.svelte";
  import Sidebar, { SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH } from "./lib/Sidebar.svelte";
  import type { Route } from "./lib/routes";
  import { resolveRootTabClick } from "./lib/tabReselect";
  import { loadTheme, type ThemeTokens } from "./lib/theme";
  import { onCloudChange } from "./lib/cloud.svelte";
  import { reloadCustomPosterSettings } from "./lib/customPosterSettings.svelte";
  import { reloadCardDepthSettings } from "./lib/cardDepth.svelte";
  import { ensureMembershipStarted, membership } from "./lib/membership.svelte";
import { appIconSelect, appIconState, playerClose } from "./lib/api";
  import {
    applyAppIconState,
    ensureAppIconLoaded,
  } from "./lib/branding.svelte";
  import {
    registerControllerShellHandlers,
    updateControllerScreenContext,
    type ControllerScreenContext,
  } from "./lib/controller.svelte";
  import ControllerHintToolbar from "./lib/ControllerHintToolbar.svelte";
  import { registerEscapeBase, unregisterEscapeBase } from "./lib/escapeShortcut";
  import { focusNavigationZone, onRouteChanged } from "./lib/desktopSpatialNav";
  import { startWatchedPosters } from "./lib/watched.svelte";
  import RewatchPromptHost from "./lib/RewatchPromptHost.svelte";
  import TrackingMembershipRemovalConfirmationHost from "./lib/TrackingMembershipRemovalConfirmationHost.svelte";
  import TrackingListPickerDialog from "./lib/TrackingListPickerDialog.svelte";
  import PosterActionsHost from "./lib/PosterActionsHost.svelte";
  import HomePosterHoverPreview from "./lib/home/HomePosterHoverPreview.svelte";
  import { posterHoverSettings } from "./lib/home/posterHoverPreview.svelte";
  import {
    ensureNetworkStatusStarted,
    requestForegroundNetworkRefresh,
  } from "./lib/networkStatus.svelte";
  import {
    addonInitialize,
    discordPresencePublish,
    libraryStatusEnsureStarted,
    metaFetch,
    metaOpenId,
    serversCollectionTarget,
    watchProgressResume,
    type AddonCatalog,
    type CollectionSource,
    type CloudLibraryFile,
    type CloudLibraryItem,
    type ContinueWatchingItem,
    type DiscordPresenceSnapshot,
    type MetaPreview,
  } from "./lib/api";
  import { installAddonFromDeepLink, type AppDeepLink } from "./lib/deepLinks.svelte";
  import { cloudLibraryPlaybackVideoId } from "./lib/cloudLibrary.svelte";
  import { launchCloudLibraryFile, playCloudContinueWatching } from "./lib/cloudLibraryPlayback";
  import { showToast } from "./lib/toast/toast.svelte";
  import CatalogView from "./views/CatalogView.svelte";
  import FolderDetailView from "./views/FolderDetailView.svelte";
  import DetailsView from "./views/DetailsView.svelte";
  import PersonView, { type PersonRoute } from "./views/PersonView.svelte";
  import EntityBrowseView, { type EntityBrowseRoute } from "./views/EntityBrowseView.svelte";
  import HomeView from "./views/HomeView.svelte";
  import CalendarScreen from "./lib/calendar/CalendarScreen.svelte";
  import LibraryView from "./views/LibraryView.svelte";
  import PlayerView from "./views/PlayerView.svelte";
  import SearchView, { requestSearchFocus } from "./views/SearchView.svelte";
  import SettingsView from "./views/SettingsView.svelte";
  import StreamsPanel from "./views/StreamsPanel.svelte";
  import { continueWatchingStreamLaunch, partyStreamLaunch } from "./lib/streams/streamLaunch";
  import PartyView from "./views/PartyView.svelte";
  import DownloadsView from "./views/DownloadsView.svelte";
  import {
    ensureDownloadsStarted,
    openDownloadedItem,
    type DownloadItem,
  } from "./lib/downloads.svelte";
  import {
    partyExpectedPosition,
    partySharedStream,
    partyStore,
    partyWatchRequest,
    refreshPartyOnForeground,
    startParty,
    type PartyMedia,
  } from "./lib/party.svelte";

  interface CatalogTarget {
    manifestUrl: string;
    catalog: AddonCatalog;
    subtitle: string;
    title: string;
    /** `CatalogTarget.Library`: the section's items, already sorted. */
    items?: MetaPreview[];
    /** `CatalogTarget.Library.sectionType`: the list key the section came from. */
    sectionType?: string;
    /** `Collection` folders open their catalog with the Collections poster pattern. */
    posterScreen?: "home" | "library" | "collections";
    /** `CatalogTarget.Addon.genre`. */
    genre?: string | null;
    /** `CatalogTarget.CollectionSource`: a TMDB or Trakt folder source. */
    collectionSource?: CollectionSource;
  }

  let { onInitialContentRendered = undefined }: { onInitialContentRendered?: () => void } = $props();

  let route = $state<Route>("home");
  let settingsInitialPage = $state<string | null>(null);
  let settingsRootActionCount = $state(0);
  let tokens = $state<ThemeTokens | null>(null);
  let themeError = $state("");
  let selected = $state<MetaPreview | null>(null);
  let detailsEpisodeFocus = $state<EpisodeFocus | null>(null);
  // Details, person and entity browse pages opened from Details (rails, cast, production chips)
  // or from one another stack over the first details page: Back returns to the previous one.
  // `selected` stays set underneath a person or entity page so the details layout remains active.
  type DetailScreen =
    | { kind: "details"; item: MetaPreview; scrollY: number }
    | { kind: "person"; route: PersonRoute }
    | { kind: "entity"; route: EntityBrowseRoute };
  let person = $state<PersonRoute | null>(null);
  let entity = $state<EntityBrowseRoute | null>(null);
  let detailsHistory = $state<DetailScreen[]>([]);
  // The scroll offset a details page had when another page was pushed over it, restored on Back
  // (upstream keeps the `LazyListState` in the back stack, DET-09).
  let detailsRestoreScrollY = $state<number | null>(null);

  function pushCurrentScreen() {
    const current: DetailScreen | null = person
      ? { kind: "person", route: person }
      : entity
        ? { kind: "entity", route: entity }
        : selected
        ? { kind: "details", item: selected, scrollY: window.scrollY }
        : null;
    detailsRestoreScrollY = null;
    if (current) detailsHistory = [...detailsHistory, current];
  }

  /** `NuvioNavigator.openPreview`: collection cards open their contents as a catalog. */
  async function openPreview(item: MetaPreview) {
    // `isShowingDetailFor`: reopening the current detail must not push an equal route and spend Back.
    if (item.type !== "collection" && selected && selected.type === item.type && selected.id === item.id) return;
    detailsRestoreScrollY = null;
    detailsEpisodeFocus = item.type === "collection" ? null : ((item as MetaPreview & { episodeFocus?: EpisodeFocus }).episodeFocus ?? null);
    if (item.type === "collection") {
      try {
        const target = await serversCollectionTarget(item.id, item.type);
        if (target) {
          selected = null;
          detailsHistory = [];
          person = null;
          entity = null;
          catalog = {
            manifestUrl: `server:${target.connectionId}`,
            catalog: {
              type: "collection",
              id: target.collectionId,
              name: item.name,
              extra: [{ name: "skip", isRequired: false, options: [], optionsLimit: null }],
            },
            title: item.name,
            subtitle: target.subtitle,
            posterScreen: "collections",
          };
          return;
        }
      } catch (failure) {
        console.warn("collection target failed", failure);
      }
    }
    if (item.type === "collection") detailsEpisodeFocus = null;
    selected = item;
  }

  // `rememberOpenMeta`: a `tmdb:` poster opens under its IMDb id when TMDB knows it.
  async function openRelatedDetails(item: MetaPreview) {
    if (item.type === "collection") {
      void openPreview(item);
      return;
    }
    const resolved = await resolveOpenMetaTarget(selected, item, async (tmdbId, mediaType) => {
      try {
        return await metaOpenId(`tmdb:${tmdbId}`, mediaType);
      } catch (failure) {
        console.warn("open id failed", failure);
        return null;
      }
    });
    if (!resolved) return;
    detailsEpisodeFocus = null;
    pushCurrentScreen();
    person = null;
    entity = null;
    selected = resolved;
  }

  function openPerson(route: PersonRoute) {
    pushCurrentScreen();
    entity = null;
    person = route;
  }

  function openEntity(route: EntityBrowseRoute) {
    pushCurrentScreen();
    person = null;
    entity = route;
  }

  function closeDetails() {
    detailsEpisodeFocus = null;
    const previous = detailsHistory.at(-1);
    detailsHistory = detailsHistory.slice(0, -1);
    person = null;
    entity = null;
    if (!previous) {
      selected = null;
    } else if (previous.kind === "person") {
      person = previous.route;
    } else if (previous.kind === "entity") {
      entity = previous.route;
    } else {
      selected = previous.item;
      detailsRestoreScrollY = previous.scrollY;
    }
  }

  const detailScreenKey = $derived(
    person
      ? `${detailsHistory.length}:person:${person.personId}`
      : entity
        ? `${detailsHistory.length}:entity:${entity.entityKind}:${entity.entityId}`
        : selected
        ? `${detailsHistory.length}:${selected.type}:${selected.id}`
        : "",
  );
  let catalog = $state<CatalogTarget | null>(null);
  /** `FolderDetailRoute(collectionId, folderId, title)`, pushed from a Home collection row. */
  let folder = $state<{ collectionId: string; folderId: string; title: string } | null>(null);
  let playerOpen = $state(false);
  let nativePlayerOpen = $state(false);
  let nativePlayerInPip = $state(false);
  let partyOpen = $state<{ initialCode: string } | null>(null);
  /** The party title being opened, with the party's position in it. */
  let partyWatch = $state.raw<{ media: PartyMedia; positionMs: number | null } | null>(null);
  let downloadsOpen = $state<{ showId: string | null } | null>(null);
  /** `CollectionsRoute` / `CollectionEditorRoute`: full-screen pushed routes over Settings. */
  let collectionsOpen = $state(false);
  const partyShared = $derived(partySharedStream());
  let handledPartyWatchRequest = 0;
  $effect(() => {
    const token = partyWatchRequest.token;
    if (token === 0 || token === handledPartyWatchRequest) return;
    handledPartyWatchRequest = token;
    const media = partyStore.state?.party?.media ?? null;
    if (media) void openPartyMedia(media);
  });

  /** `openPartyMedia` (`MainAppContent.kt:1104`). */
  async function openPartyMedia(media: PartyMedia) {
    const positionMs = await partyExpectedPosition(media).catch((failure) => {
      console.warn("party position failed", failure);
      return null;
    });
    partyOpen = null;
    partyWatch = { media, positionMs };
  }

  // `AppPresenceState.publish` (`MainAppContent.kt`): Details when a detail screen is on top,
  // otherwise the selected tab. The player presence is published from the Rust player host.
  const DISCORD_TABS: Record<Route, "Home" | "Search" | "Library" | "Settings"> = {
    home: "Home",
    search: "Search",
    library: "Library",
    calendar: "Library",
    settings: "Settings",
  };
  const discordBaseSnapshot = $derived.by((): DiscordPresenceSnapshot => {
    if (selected) {
      const title = selected.name?.trim();
      if (title) return { kind: "Details", title };
    }
    return { kind: "Tab", tab: DISCORD_TABS[route] ?? "Home" };
  });
  let lastDiscordSnapshot = "";
  $effect(() => {
    const snapshot = discordBaseSnapshot;
    const json = JSON.stringify(snapshot);
    if (json === lastDiscordSnapshot) return;
    lastDiscordSnapshot = json;
    void discordPresencePublish(snapshot).catch((failure) =>
      console.warn("discord presence publish failed", failure),
    );
  });
  // `openContinueWatching`: the streams route opened from Continue Watching.
  let continueWatching = $state<{
    item: ContinueWatchingItem;
    startFromBeginning: boolean;
    manualSelection?: boolean;
  } | null>(
    null,
  );

  // `MainTabsDestination`: the sidebar is the desktop default; content is padded by the
  // collapsed width (the hover-expanded sidebar overlays it) or the expanded width when the
  // style is "Always Expanded".
  $effect(() => {
    syncLibraryBadgeSetting(tokens?.posterStyle.showLibraryBadge ?? true);
  });

  const useSidebar = $derived((tokens?.navigationLayout ?? "Sidebar") === "Sidebar");
  // Details, Catalog and Calendar are their own routes outside `MainTabsDestination`
  // (`DetailRoute`, `CatalogRoute`, `CalendarRoute`), so they cover the window without the
  // tab navigation; the sidebar/top bar is not rendered and the navigation zone disappears.
  const onTabsRoute = $derived(
    showsTabNavigation({
      detailsSelected: selected !== null,
      catalogOpen: catalog !== null || folder !== null,
      route,
      collectionsOpen,
    }),
  );
  const contentStart = $derived(
    onTabsRoute && useSidebar
      ? tokens?.navBarStyle === "expanded"
        ? SIDEBAR_EXPANDED_WIDTH
        : SIDEBAR_COLLAPSED_WIDTH
      : 0,
  );

  // The screens share the window's scroll, while each Compose screen has its own list state: a
  // tab keeps its position (`rememberSaveable` per tab, and the back stack when returning from
  // Details or Catalog), Details opens at the top, and Catalog restores its own (`CatalogView`).
  const screenKey = $derived(
    selected
      ? `details:${detailScreenKey}`
      : catalog
        ? "catalog"
        : folder
          ? `folder:${folder.collectionId}:${folder.folderId}`
          : route,
  );
  const scrollByScreen = new Map<string, number>();
  let shownScreen = "home";
  let restoreFrame = 0;
  $effect.pre(() => {
    const key = screenKey;
    untrack(() => {
      if (key === shownScreen) return;
      scrollByScreen.set(shownScreen, window.scrollY);
      shownScreen = key;
    });
  });
  $effect(() => {
    const key = screenKey;
    untrack(() => {
      cancelAnimationFrame(restoreFrame);
      if (key === "catalog") return;
      // A details page opens at the top, or where it was when Back returns to it (DET-09).
      const target = key.startsWith("details:") ? (detailsRestoreScrollY ?? 0) : (scrollByScreen.get(key) ?? 0);
      // The screen reloads its rows, so keep applying the position until the page is tall
      // enough (at most 2 s), unless the user scrolls first.
      const started = performance.now();
      let userScrolled = false;
      const stop = () => (userScrolled = true);
      window.addEventListener("wheel", stop, { once: true, passive: true });
      const apply = () => {
        if (userScrolled) return;
        window.scrollTo({ top: target });
        if (Math.abs(window.scrollY - target) > 1 && performance.now() - started < 2000) {
          restoreFrame = requestAnimationFrame(apply);
        } else {
          window.removeEventListener("wheel", stop);
        }
      };
      apply();
    });
  });

  // Popping `FolderDetailRoute` drops its saved scroll with the rest of its state
  // (`FolderDetailRepository.clear()`), so opening the folder again starts at the top.
  $effect(() => {
    if (folder !== null) return;
    untrack(() => {
      for (const key of [...scrollByScreen.keys()]) {
        if (key.startsWith("folder:")) scrollByScreen.delete(key);
      }
    });
  });

  // `NetworkStatusRepository.ensureStarted()` in `MainAppContent`, and
  // `requestForegroundRefresh()` whenever the window becomes active (`AppForegroundMonitor`).
  onMount(() => {
    ensureNetworkStatusStarted();
    // `LibraryStatusAutomation.ensureStarted()`: here and not at launch, so no status is written
    // before a profile is chosen.
    void libraryStatusEnsureStarted().catch((failure) => console.warn("library statuses not started", failure));
    // `MainAppContent`: `remember { AddonRepository.initialize() }`.
    void addonInitialize().catch((failure) => console.warn("addon initialize failed", failure));
    void reloadCustomPosterSettings();
    void reloadCardDepthSettings();
    void startParty();
    void ensureDownloadsStarted();
    const onFocus = () => {
      requestForegroundNetworkRefresh();
      refreshPartyOnForeground();
    };
    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        requestForegroundNetworkRefresh();
        refreshPartyOnForeground();
      }
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    if (document.visibilityState !== "hidden") {
      requestForegroundNetworkRefresh();
    }
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  });

  // `WatchedRepository` state the poster rails badge from (follows the active profile).
  startWatchedPosters();

  // `rememberPosterCardStyleUiState()` for the poster hover previews.
  $effect(() => {
    const style = tokens?.posterStyle;
    posterHoverSettings.enabled = style?.hoverPreviewEnabled ?? true;
    posterHoverSettings.openDelayMillis = style?.hoverPreviewOpenDelayMillis ?? 2_000;
    posterHoverSettings.trailerEnabled =
      APP_FEATURE_POLICY.trailerPlaybackMode === "IN_APP" &&
      (style?.hoverPreviewTrailerEnabled ?? false);
    posterHoverSettings.trailerSoundEnabled = style?.hoverPreviewTrailerSoundEnabled ?? false;
    posterHoverSettings.trailerStartSeconds = style?.hoverPreviewTrailerStartSeconds ?? 0;
  });

  // A pulled settings blob can change the theme, navigation and poster style.
  onCloudChange(["settings"], () => {
    void loadTheme()
      .then((next) => (tokens = next))
      .catch((failure) => console.error("theme failed", failure));
    void reloadCustomPosterSettings();
    void reloadCardDepthSettings();
  });

  onMount(async () => {
    ensureMembershipStarted();
    ensureAppIconLoaded();
    try {
      tokens = await loadTheme();
    } catch (failure) {
      themeError = String(failure);
      console.error("theme failed", failure);
    }
  });

  // `ThemeSettingsRepository.observeMembership`: membership access changes re-resolve the theme.
  const membershipThemeKey = $derived(
    `${membership.access.tier ?? ""}:${membership.access.entitlements.join(",")}`,
  );
  let lastMembershipThemeKey = "";
  $effect(() => {
    const key = membershipThemeKey;
    if (key === lastMembershipThemeKey) return;
    lastMembershipThemeKey = key;
    if (!tokens) return;
    void loadTheme()
      .then((next) => (tokens = next))
      .catch((failure) => console.warn("membership theme refresh failed", failure));
  });

  // `AppIconRepository.revertWhenEntitlementLost`: only a verified access loss arms the revert,
  // and it runs once the window moves to the background (never mid-use).
  let pendingAppIconRevert = false;
  const verifiedAccessKey = $derived(
    membership.verifiedAccess
      ? `${membership.verifiedAccess.tier ?? ""}:${membership.verifiedAccess.entitlements.join(",")}`
      : "",
  );
  let lastVerifiedAccessKey = "";
  $effect(() => {
    const key = verifiedAccessKey;
    if (key === lastVerifiedAccessKey) return;
    lastVerifiedAccessKey = key;
    const verified = membership.verifiedAccess;
    if (!verified) return;
    if (verified.entitlements.includes("GOLD_THEME")) {
      pendingAppIconRevert = false;
      return;
    }
    void appIconState()
      .then((state) => {
        if (state.supported && state.selected === "gold") pendingAppIconRevert = true;
      })
      .catch((failure) => console.warn("app icon entitlement check failed", failure));
  });
  const maybeRevertAppIcon = () => {
    if (!pendingAppIconRevert) return;
    pendingAppIconRevert = false;
    void appIconState()
      .then((state) => {
        if (state.supported && state.selected === "gold") return appIconSelect("original");
        return undefined;
      })
      .then((state) => {
        if (state) applyAppIconState(state);
      })
      .catch((failure) => console.warn("app icon entitlement revert failed", failure));
  };
  const onAppVisibility = () => {
    if (document.visibilityState === "hidden") maybeRevertAppIcon();
  };
  const onWindowBlur = () => maybeRevertAppIcon();
  onMount(() => {
    document.addEventListener("visibilitychange", onAppVisibility);
    window.addEventListener("blur", onWindowBlur);
    return () => {
      document.removeEventListener("visibilitychange", onAppVisibility);
      window.removeEventListener("blur", onWindowBlur);
    };
  });

  // `resumePromptItem`: once the shell is up, `consumeResumePrompt` offers the title the app
  // was closed in; entering the playback flow drops it (`openContinueWatching`).
  let resumePromptItem = $state<ContinueWatchingItem | null>(null);

  async function playCloudFile(item: CloudLibraryItem, file: CloudLibraryFile) {
    let resume: { positionMs: number | null; progressFraction: number | null } | null = null;
    try {
      resume = await watchProgressResume(
        cloudLibraryPlaybackVideoId(item, file),
        item.id,
        null,
        null,
      );
    } catch (failure) {
      console.warn("cloud library progress lookup failed", failure);
    }
    const launched = await launchCloudLibraryFile(item, file, {
      resumePositionMs: resume?.positionMs,
      resumeProgressFraction: resume?.progressFraction,
    });
    if (!launched) showToast(t("cloud_library_play_failed"));
  }
  onMount(() => {
    // `PlatformEscapeShortcut(navigateBack)` (`MainAppContent.kt:1433`): the base Escape / B handler.
    const escapeBase = () => void controllerBack();
    registerEscapeBase(escapeBase);
    let disposed = false;
    let stopPlayerState: (() => void) | null = null;
    void listen<{ open: boolean; inPip?: boolean; reason?: string }>("player://state", (event) => {
      const player = nativePlayerState(event.payload);
      nativePlayerOpen = player.open;
      nativePlayerInPip = player.inPip;
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else stopPlayerState = unlisten;
      })
      .catch((failure) => console.warn("player state listener failed", failure));
    registerControllerShellHandlers({
      onBumperLeft: () => switchControllerTab(-1),
      onBumperRight: () => switchControllerTab(1),
      // `onOpenNavigation` (`MainAppContent.kt:1469-1480`): focus the selected tab in the rail.
      onMenuButton: () => focusNavigationZone(),
      // `MainAppContent.kt:1460-1467` (`onSearch`): on a tab route, activate Search and request
      // the field's focus; elsewhere the shortcut does nothing.
      onActionY: () => {
        if (!onTabsRoute) return false;
        requestSearchFocus();
        if (route !== "search") navigate("search");
        return true;
      },
    });
    void invoke<ContinueWatchingItem | null>("resume_prompt_consume")
      .then((item) => {
        if (item && !continueWatching && !playerOpen) resumePromptItem = item;
      })
      .catch((failure) => console.warn("resume prompt failed", failure));

    return () => {
      disposed = true;
      stopPlayerState?.();
      unregisterEscapeBase(escapeBase);
      registerControllerShellHandlers({});
    };
  });
  $effect(() => {
    if (continueWatching || playerOpen) resumePromptItem = null;
  });

  /** `localizedContinueWatchingSubtitle`. */
  function resumeSubtitle(item: ContinueWatchingItem): string {
    const base =
      item.seasonNumber !== null && item.episodeNumber !== null
        ? `S${item.seasonNumber} E${item.episodeNumber}`
        : item.parentMetaType.toLowerCase() === "cloud"
          ? t("library_source_cloud")
          : t("media_movie");
    const title = item.episodeTitle?.trim();
    if (!title) return base;
    const generic = /^episode\s+(\d+)$/i.exec(title);
    return `${base} • ${generic ? `${t("streams_episode_fallback_title")} ${generic[1]}` : title}`;
  }

  function navigate(next: Route) {
    selected = null;
    detailsHistory = [];
    person = null;
    entity = null;
    catalog = null;
    folder = null;
    partyOpen = null;
    downloadsOpen = null;
    collectionsOpen = false;
    if (next !== "settings") settingsInitialPage = null;
    route = next;
  }

  /**
   * `handleRootTabClick` (`MainAppContent.kt:450-465`): re-selecting Home, Search or Library
   * smoothly scrolls its list back to the top (`animateScrollToItem(0)` in `HomeScreen.kt:202-208`,
   * `SearchScreen.kt:147-152`, `LibraryScreen.kt:286-291`), Search also focuses its field, and
   * Settings triggers `settingsRootActionRequests` (`SettingsScreen.kt:409-417`).
   */
  function navigateTab(next: Route) {
    const tabsActive = onTabsRoute && !continueWatching && !partyWatch;
    const action = resolveRootTabClick(route, next, tabsActive);
    if (action === "homeScrollToTop" || action === "libraryScrollToTop") {
      window.scrollTo({ top: 0, behavior: "smooth" });
      return;
    }
    if (action === "searchReselect") {
      requestSearchFocus();
      window.scrollTo({ top: 0, behavior: "smooth" });
      return;
    }
    if (action === "settingsRootAction") {
      settingsRootActionCount += 1;
      return;
    }
    navigate(next);
  }

  function openSettings(page: string | null = null) {
    settingsInitialPage = page;
    navigate("settings");
  }

  /** `AppScreenTab.entries` (`AppScreenTab.kt:5-10`); Calendar is a pushed route upstream. */
  const CONTROLLER_TABS: Route[] = ["home", "search", "library", "settings"];

  function controllerBack(): boolean {
    // `MainAppContent.kt:1416-1433` + `PlayerBackReleaseGuard`: on the player route, Back exits
    // the player and never pops the app route behind it (PiP placeholder included).
    if (nativePlayerOpen) {
      void playerClose();
      return true;
    }
    if (collectionsOpen) {
      // `CollectionsRoute` / `CollectionEditorRoute` pop back to Settings (the editor sheet
      // consumes Back first through the modal stack, then this closes management).
      collectionsOpen = false;
      return true;
    }
    if (downloadsOpen) {
      downloadsOpen = null;
      return true;
    }
    if (partyOpen) {
      partyOpen = null;
      return true;
    }
    if (continueWatching) {
      continueWatching = null;
      return true;
    }
    if (catalog) {
      catalog = null;
      return true;
    }
    if (person || entity || selected) {
      closeDetails();
      return true;
    }
    if (folder) {
      folder = null;
      return true;
    }
    // `CalendarRoute` is pushed from the Library screen (`MainAppContent.kt:1600`), so popping it
    // returns there; a top-level tab with nothing to pop returns to Home (`:1425-1428`).
    if (route === "calendar") {
      navigate("library");
      return true;
    }
    if (route !== "home") {
      navigate("home");
      return true;
    }
    return false;
  }

  // `ControllerNavigationHost.kt:41-63`: every route or tab change goes through
  // `onRouteOrTabChanged`, which saves the left route's focus and restores or seeds the new one.
  const routeIdentities = new WeakMap<object, number>();
  let nextRouteIdentity = 1;
  function routeIdentity(value: object | null): number {
    if (value === null) return 0;
    let id = routeIdentities.get(value);
    if (id === undefined) {
      id = nextRouteIdentity++;
      routeIdentities.set(value, id);
    }
    return id;
  }
  $effect(() => {
    const key = [
      route,
      ...[selected, person, entity, catalog, folder, continueWatching, partyOpen, partyWatch, downloadsOpen].map(routeIdentity),
      collectionsOpen ? "collections" : "",
    ].join(":");
    untrack(() => onRouteChanged(key));
  });

  function switchControllerTab(delta: -1 | 1): boolean {
    if (!onTabsRoute || continueWatching || playerOpen || partyOpen || downloadsOpen) return false;
    const index = CONTROLLER_TABS.indexOf(route);
    if (index < 0) return false;
    const next = CONTROLLER_TABS[(index + delta + CONTROLLER_TABS.length) % CONTROLLER_TABS.length];
    navigate(next);
    return true;
  }

  $effect(() => {
    let context: ControllerScreenContext;
    if (downloadsOpen) {
      context = { screenType: "Downloads", selectLabel: "Select", backLabel: t("action_back"), rightStickLabel: "Scroll", canNavigateBack: true };
    } else if (collectionsOpen) {
      context = { screenType: "Settings", selectLabel: "Select", backLabel: t("action_back"), rightStickLabel: "Scroll", canNavigateBack: true };
    } else if (partyOpen) {
      context = { screenType: "WatchParty", selectLabel: "Select", backLabel: t("action_back"), rightStickLabel: "Scroll", canNavigateBack: true };
    } else if (playerOpen || nativePlayerOpen) {
      context = { screenType: "Player", selectLabel: "Play / Pause", backLabel: "Exit Player" };
    } else if (continueWatching) {
      context = { screenType: "Streams", selectLabel: "Play Stream", backLabel: "Back" };
    } else if (person || entity || selected) {
      context = {
        screenType: "Details",
        selectLabel: "Select",
        backLabel: "Back",
        rightStickLabel: "Scroll",
        hasSeasonsOrTabs: selected?.type === "series",
        seasonsOrTabsLabel: "Season",
        canNavigateBack: true,
      };
    } else if (catalog || folder) {
      context = {
        screenType: "Catalog",
        selectLabel: "Open",
        backLabel: "Back",
        rightStickLabel: "Scroll",
        canNavigateBack: true,
      };
    } else if (route === "home") {
      context = { screenType: "Home", selectLabel: "Open", backLabel: "Exit", rightStickLabel: "Scroll" };
    } else if (route === "search") {
      context = { screenType: "Search", selectLabel: "Select", backLabel: "Home", rightStickLabel: "Scroll", canNavigateBack: true };
    } else if (route === "library") {
      context = { screenType: "Library", selectLabel: "Open", backLabel: "Home", rightStickLabel: "Scroll", canNavigateBack: true };
    } else if (route === "settings") {
      context = { screenType: "Settings", selectLabel: "Select", backLabel: "Home", rightStickLabel: "Scroll", canNavigateBack: true };
    } else {
      context = { screenType: "Settings", selectLabel: "Select", backLabel: "Back", rightStickLabel: "Scroll", canNavigateBack: true };
    }
    updateControllerScreenContext(context);
  });

  function deepLinkMetaPreview(mediaType: string, id: string, name: string): MetaPreview {
    return {
      id,
      type: mediaType,
      name,
      poster: null,
      banner: null,
      logo: null,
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
  }

  // `MainAppContent` deep link collector (`AppDeepLinkRepository.pendingDeepLink`).
  async function handleDeepLink(link: AppDeepLink) {
    if (link.kind === "meta") {
      navigate("home");
      const fallbackTitle = t("meta_section_details_title");
      let title = fallbackTitle;
      try {
        const details = await metaFetch(link.type, link.id, undefined, false);
        title = details.name.trim() || fallbackTitle;
      } catch {
        // The details screen still loads and reports its own failure.
      }
      selected = deepLinkMetaPreview(link.type, link.id, title);
      detailsHistory = [];
      person = null;
      entity = null;
      catalog = null;
      folder = null;
    } else if (link.kind === "addonInstall") {
      openSettings("addons");
      void installAddonFromDeepLink(link.manifestUrl);
    } else if (link.kind === "party") {
      navigate("home");
      partyOpen = { initialCode: link.code };
    } else if (link.kind === "downloads") {
      if (!APP_FEATURE_POLICY.downloadsEnabled) return;
      navigate("home");
      downloadsOpen = { showId: null };
    }
  }

  let deepLinkDraining = false;
  let deepLinkDrainAgain = false;
  async function drainDeepLinks() {
    if (deepLinkDraining) {
      deepLinkDrainAgain = true;
      return;
    }
    deepLinkDraining = true;
    try {
      do {
        deepLinkDrainAgain = false;
        for (;;) {
          let link: AppDeepLink | null = null;
          try {
            link = await invoke<AppDeepLink | null>("app_deep_link_take_pending");
          } catch (failure) {
            console.warn("deep link take failed", failure);
            break;
          }
          if (!link) break;
          await handleDeepLink(link);
        }
      } while (deepLinkDrainAgain);
    } finally {
      deepLinkDraining = false;
    }
  }

  onMount(() => {
    let disposed = false;
    let stop: (() => void) | null = null;
    void listen("app-deep-link", () => void drainDeepLinks())
      .then((unlisten) => {
        if (disposed) unlisten();
        else {
          stop = unlisten;
          void drainDeepLinks();
        }
      })
      .catch((failure) => console.warn("deep link listener failed", failure));
    return () => {
      disposed = true;
      stop?.();
    };
  });

  onMount(() => {
    if (!navigator.userAgent.includes("Macintosh")) {
      return;
    }
    const appWindow = getCurrentWindow();
    let disposed = false;
    let stop: (() => void) | null = null;
    const updateTitleBarTop = async () => {
      try {
        const fullscreen = await appWindow.isFullscreen();
        document.documentElement.style.setProperty(
          "--title-bar-top",
          fullscreen ? "0px" : "28px",
        );
      } catch {
        document.documentElement.style.setProperty("--title-bar-top", "28px");
      }
    };
    void updateTitleBarTop();
    void appWindow
      .onResized(() => void updateTitleBarTop())
      .then((unlisten) => {
        if (disposed) unlisten();
        else stop = unlisten;
      })
      .catch((failure) => console.warn("title bar listener failed", failure));
    return () => {
      disposed = true;
      stop?.();
    };
  });

  async function titleBarDoubleClick(event: MouseEvent) {
    if (event.clientY > 28 || event.clientX < 80) {
      return;
    }
    const appWindow = getCurrentWindow();
    try {
      if (await appWindow.isFullscreen()) {
        return;
      }
      const action = await invoke<number>("macos_title_bar_double_click_action");
      if (action === 2) {
        await appWindow.minimize();
      } else if (action === 1) {
        await appWindow.toggleMaximize();
      }
    } catch {
      // Ignore platforms without macOS window actions.
    }
  }

  async function restoreFromPip() {
    try {
      await playerExitPip();
    } catch (failure) {
      console.warn("PiP restore failed", failure);
    }
  }
  </script>

{#if pipPlaceholderVisible(nativePlayerOpen, nativePlayerInPip)}
  <PipPlaceholder
    title={t("compose_player_pip_placeholder_title")}
    restoreLabel={t("compose_player_pip_restore")}
    onRestore={() => void restoreFromPip()}
  />
{:else if playerBackdropVisible(nativePlayerOpen, nativePlayerInPip)}
  <div class="player-backdrop" aria-hidden="true"></div>
{/if}
{#if playerOpen}
  <div class="player-route">
    <button type="button" class="back-to-app" onclick={() => (playerOpen = false)}>
      ← Back to Nuvio
    </button>
    <PlayerView />
  </div>
{:else if partyOpen}
  <PartyView
    initialCode={partyOpen.initialCode}
    onBack={() => (partyOpen = null)}
    onWatch={(media) => void openPartyMedia(media)}
  />
{:else if downloadsOpen}
  <DownloadsView
    initialShowId={downloadsOpen.showId}
    posterStyle={tokens?.posterStyle ?? null}
    onBack={() => (downloadsOpen = null)}
    onOpenDownload={(item: DownloadItem) => {
      void openDownloadedItem(item).then((opened) => {
        if (opened) downloadsOpen = null;
      });
    }}
    onOpenDetails={(item: DownloadItem) => {
      downloadsOpen = null;
      navigate("home");
      selected = deepLinkMetaPreview(item.parentMetaType, item.parentMetaId, item.title);
      detailsHistory = [];
      person = null;
      entity = null;
      catalog = null;
      folder = null;
    }}
  />
{:else}
  <div
    class="shell"
    class:sidebar-layout={useSidebar}
    style:padding-left="{contentStart}px"
    style:--content-start="{contentStart}px"
  >
    <div
      class="titlebar-drag"
      data-tauri-drag-region
      aria-hidden="true"
      ondblclick={(event) => void titleBarDoubleClick(event)}
    ></div>
    {#if !onTabsRoute}
      <!-- No tab navigation on the Details / Catalog routes. -->
    {:else if useSidebar}
      <Sidebar current={route} onNavigate={navigateTab} style={tokens?.navBarStyle ?? "adaptive"} />
    {:else}
      <NavBar
        current={route}
        onNavigate={navigateTab}
        style={tokens?.navBarStyle ?? "adaptive"}
        glow={tokens?.navBarGlow ?? true}
        heroEnabled={homeHeroSetting.enabled}
      />
    {/if}
    {#if themeError}
      <p class="theme-error">Theme could not be loaded: {themeError}</p>
    {/if}
    <main
      class="content"
      class:settings-content={route === "settings"}
      class:home-content={route === "home" ||
        route === "search" ||
        route === "library" ||
        route === "calendar" ||
        catalog !== null ||
        folder !== null ||
        selected !== null}
    >
      <!-- `RootTabHost` keeps visited tabs composed: Home stays mounted across tab switches
           so returning to it does not reload rows/hero. -->
      <div
        class="home-persist"
        data-home-screen
        class:hidden={selected !== null || catalog !== null || folder !== null || route !== "home"}
      >
        <HomeView
          onInitialContentRendered={onInitialContentRendered}
          posterStyle={tokens?.posterStyle ?? null}
          topChromePadding={useSidebar ? null : 112}
          screenActive={continueWatching === null &&
            selected === null &&
            catalog === null &&
            folder === null &&
            route === "home"}
          onOpen={(item) => void openPreview(item)}
          onSeeAll={(target) => (catalog = target)}
          onOpenFolder={(target) => (folder = target)}
          onPlayContinueWatching={(item, startFromBeginning, manualSelection = false) => {
            if (item.parentMetaType.toLowerCase() === "cloud") {
              void playCloudContinueWatching(item, startFromBeginning);
            } else {
              continueWatching = { item, startFromBeginning, manualSelection };
            }
          }}
        />
      </div>
      {#if folder}
        <!-- `FolderDetailRoute` stays in the back stack under Details and Catalog, so its tabs,
             loaded pages and scroll survive them; popping it drops its state. -->
        <div class="folder-persist" class:hidden={selected !== null || catalog !== null}>
          {#key `${folder.collectionId}:${folder.folderId}`}
            <FolderDetailView
              collectionId={folder.collectionId}
              folderId={folder.folderId}
              posterStyle={tokens?.posterStyle ?? null}
              onBack={() => (folder = null)}
              onOpen={(item) => void openPreview(item)}
              onCatalogClick={(target) =>
                (catalog = target.collectionSource ? { ...target, posterScreen: "collections" } : target)}
            />
          {/key}
        </div>
      {/if}
      {#if selected}
        {#key detailScreenKey}
          {#if person}
            <PersonView
              route={person}
              posterStyle={tokens?.posterStyle ?? null}
              onBack={closeDetails}
              onOpenMeta={(item) => void openRelatedDetails(item)}
            />
          {:else if entity}
            <EntityBrowseView
              route={entity}
              posterStyle={tokens?.posterStyle ?? null}
              onBack={closeDetails}
              onOpenMeta={(item) => void openRelatedDetails(item)}
            />
          {:else}
            <DetailsView
              item={selected}
              posterStyle={tokens?.posterStyle ?? null}
          episodeFocus={detailsEpisodeFocus}
              onBack={closeDetails}
              onOpenMeta={(item) => void openRelatedDetails(item)}
              onOpenPerson={openPerson}
              onOpenEntity={openEntity}
            />
          {/if}
        {/key}
      {:else if catalog}
        <CatalogView
          manifestUrl={catalog.manifestUrl}
          catalog={catalog.catalog}
          title={catalog.title}
          subtitle={catalog.subtitle}
          staticItems={catalog.items ?? null}
          libraryListKey={catalog.sectionType ?? null}
          posterScreen={catalog.posterScreen ?? null}
          genre={catalog.genre ?? null}
          collectionSource={catalog.collectionSource ?? null}
          posterStyle={tokens?.posterStyle ?? null}
          onBack={() => (catalog = null)}
          onOpen={(item) => void openPreview(item)}
        />
      {:else if folder}
        <!-- The folder screen below stays mounted while Details or a catalog covers it. -->
      {:else if route === "search"}
        <SearchView
          posterStyle={tokens?.posterStyle ?? null}
          topChromePadding={useSidebar ? null : 112}
          onOpen={(item) => void openPreview(item)}
        />
      {:else if route === "library"}
        <LibraryView
          posterStyle={tokens?.posterStyle ?? null}
          topChromePadding={useSidebar ? null : 112}
          onOpen={(item) => void openPreview(item)}
          onSectionViewAll={({ title, subtitle, items, sectionType }) =>
            (catalog = {
              manifestUrl: "",
              catalog: { type: items[0]?.type ?? "movie", id: "library", name: title, extra: [] },
              title,
              subtitle,
              items,
              sectionType,
            })}
          onOpenSettings={() => openSettings("debrid")}
  onOpenCalendar={() => navigate("calendar")}
  onOpenDownloads={() => {
    if (APP_FEATURE_POLICY.downloadsEnabled) downloadsOpen = { showId: null };
  }}
          onServerCatalogOpen={(section) =>
            (catalog = {
              manifestUrl: section.manifestUrl,
              catalog: {
                type: section.kind,
                id: section.libraryId,
                name: section.title,
                extra: [{ name: "skip", isRequired: false, options: [], optionsLimit: null }],
              },
              title: section.title,
              subtitle: section.subtitle,
            })}
          onCloudFilePlay={(item, file) => void playCloudFile(item, file)}
        />
      {:else if route === "calendar"}
        <CalendarScreen
          posterStyle={tokens?.posterStyle ?? null}
          onBack={() => navigate("library")}
          onOpenSeries={(entry) =>
            void openPreview({
              id: entry.contentId,
              type: entry.contentType,
              name: entry.name,
              poster: entry.poster,
              banner: entry.background,
              logo: null,
              posterShape: "Poster",
            } as unknown as MetaPreview)}
        />
      {:else if route === "settings"}
        <SettingsView
          {tokens}
          initialPage={settingsInitialPage}
          rootActionCount={settingsRootActionCount}
          onTheme={(next) => (tokens = next)}
          onOpenParty={() => (partyOpen = { initialCode: "" })}
          {collectionsOpen}
          onOpenCollections={() => (collectionsOpen = true)}
          onCloseCollections={() => (collectionsOpen = false)}
        />
      {/if}
    </main>
    <!-- `NuvioScreen` (Home, Search, Library) and `CatalogScreen` overlay the scrollbar 8 dp from
         the top and bottom and 4 dp from the right; Details and Settings place their own. -->
    {#if !selected && (catalog !== null || folder !== null || route === "home" || route === "search" || route === "library")}
      <NuvioDesktopVerticalScrollbar />
    {/if}
    {#if continueWatching}
      {@const { item, startFromBeginning, manualSelection } = continueWatching}
      <!-- `StreamRoute` from a Continue Watching item: its title, artwork and episode. -->
      {#key `${item.videoId}:${startFromBeginning}:${manualSelection ?? false}`}
        <StreamsPanel
          {...continueWatchingStreamLaunch(item, startFromBeginning, manualSelection ?? false)}
          onClose={() => (continueWatching = null)}
        />
      {/key}
    {/if}
    {#if partyWatch}
      <!-- Each launch is a new `StreamRoute`: the panel of the party's previous title goes away. -->
      {#key partyWatch}
        <StreamsPanel
          {...partyStreamLaunch(partyWatch.media, partyWatch.positionMs)}
          sharedStream={partyShared}
          onClose={() => (partyWatch = null)}
        />
      {/key}
    {/if}
    <NuvioFloatingPrompt
      visible={resumePromptItem !== null}
      imageUrl={resumePromptItem?.poster ?? resumePromptItem?.imageUrl ?? null}
      title={resumePromptItem?.title ?? ""}
      subtitle={resumePromptItem ? resumeSubtitle(resumePromptItem) : ""}
      progressFraction={resumePromptItem?.progressFraction ?? 0}
      actionLabel={t("resume_prompt_action")}
      onAction={() => {
        const item = resumePromptItem;
        resumePromptItem = null;
        if (item) {
          if (item.parentMetaType.toLowerCase() === "cloud") {
            void playCloudContinueWatching(item, false);
          } else {
            continueWatching = { item, startFromBeginning: false };
          }
        }
      }}
      onDismiss={() => (resumePromptItem = null)}
    />
    <HomePosterHoverPreview />
    <PosterActionsHost />
    <!-- `TrackingListPickerDialog` then `TrackingMembershipRemovalConfirmationHost`, so the
         confirmation draws over the picker (`MetaDetailsScreen.kt:1927-1994`). -->
    <TrackingListPickerDialog />
    <TrackingMembershipRemovalConfirmationHost />
    <RewatchPromptHost />
    <ControllerHintToolbar />
  </div>
{/if}

<style>
  /* Each screen pads its own bottom (`NuvioScreen`: 18 dp), so the shell adds none. */
.shell {
  min-height: calc(100vh - var(--title-bar-top, 0px));
  padding-top: var(--title-bar-top, 0px);
  box-sizing: border-box;
}

.titlebar-drag {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  height: var(--title-bar-top, 0px);
  z-index: 100;
}

  .content {
    max-width: 1360px;
    margin: 0 auto;
    padding: 18px 32px 0;
  }

  .content.home-content {
    max-width: none;
    margin: 0;
    padding: 0;
  }

  .content.settings-content {
    max-width: none;
    margin: 0;
    padding: 0;
  }

  .folder-persist.hidden,
  .home-persist.hidden {
    display: none;
  }

  .player-route {
    position: relative;
    min-height: 100vh;
  }

  /* Over every app layer, the navigation focus ring (`app.css`) included. */
  .player-backdrop {
    position: fixed;
    inset: 0;
    z-index: 2147483647;
    background: #000;
  }

  :global(body:has(.player-backdrop) > .nuvio-navigation-focus-ring) {
    visibility: hidden;
  }

  .back-to-app {
    position: fixed;
    top: 14px;
    left: 14px;
    z-index: 50;
    border: 1px solid var(--nuvio-border);
    border-radius: 999px;
    background: color-mix(in srgb, var(--nuvio-bg-elevated) 90%, transparent);
    color: var(--nuvio-text);
    padding: 8px 14px;
    font: inherit;
    font-size: calc(13px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  .theme-error {
    max-width: 1360px;
    margin: 0 auto;
    padding: 0 32px;
    color: var(--nuvio-danger);
    font-size: calc(13px * var(--nuvio-font-scale));
  }
</style>
