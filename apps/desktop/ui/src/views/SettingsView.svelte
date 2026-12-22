<script module lang="ts">
  // `rememberSaveable` for `currentPage`/`selectedCategory`: the Svelte route unmounts this
  // component on tab switches, so keep them for the app session.
  let savedCategory = "look";
  let savedPage = "root";
  let savedSearchQuery = "";
  let savedSearchVisible = true;
</script>

<script lang="ts">
  import { composeEmojiPresentation } from "../lib/desktopPlatform";
  import { desktopVerticalDragScroll } from "../lib/desktopDragScroll";
  import { useBackHandler } from "../lib/backHandler.svelte";
  import { t } from "../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../lib/appFeaturePolicy";
  import { untrack } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import Icon from "../lib/Icon.svelte";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import NuvioDesktopVerticalScrollbar from "../lib/NuvioDesktopVerticalScrollbar.svelte";
  import NuvioModalBottomSheet from "../lib/NuvioModalBottomSheet.svelte";
  import DialogSurface from "../lib/dialog/DialogSurface.svelte";
  import DialogButtons from "../lib/dialog/DialogButtons.svelte";
  import DialogButton from "../lib/dialog/DialogButton.svelte";
  import NuvioStatusModal from "../lib/dialog/NuvioStatusModal.svelte";
  import {
    collectionsExportJson,
    collectionsImportJson,
    collectionsValidateJson,
  } from "../lib/api";
  import SettingsRow from "../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../lib/settings/SettingsSwitchRow.svelte";
  import { openExternalUrl, searchHistoryEnabled, setSearchHistoryEnabled } from "../lib/api";
  import AddonsPage from "./settings/AddonsPage.svelte";
  import PluginsSettingsPage from "./settings/PluginsSettingsPage.svelte";
  import AccountPage from "./settings/AccountPage.svelte";
  import { requestProfileSelection } from "../lib/profiles.svelte";
  import MemberBrandWordmark from "../lib/MemberBrandWordmark.svelte";
  import { ensureAppIconLoaded, wordmarkSrc as brandingWordmarkSrc } from "../lib/branding.svelte";
  import { session } from "../lib/session.svelte";
  import AdvancedPage from "./settings/AdvancedPage.svelte";
  import AppearancePage from "./settings/AppearancePage.svelte";
  import ContinueWatchingPage from "./settings/ContinueWatchingPage.svelte";
  import CollectionsPage from "./settings/CollectionsPage.svelte";
  import HomeLayoutPage from "./settings/HomeLayoutPage.svelte";
  import PlaybackAudioPage from "./settings/PlaybackAudioPage.svelte";
  import PlaybackInterfacePage from "./settings/PlaybackInterfacePage.svelte";
  import PlaybackPlayerPage from "./settings/PlaybackPlayerPage.svelte";
  import PlaybackSkipPage from "./settings/PlaybackSkipPage.svelte";
  import PlaybackSubtitlesPage from "./settings/PlaybackSubtitlesPage.svelte";
  import PlaybackVideoPage from "./settings/PlaybackVideoPage.svelte";
  import PlaybackStreamsPage from "./settings/PlaybackStreamsPage.svelte";
  import StreamsSettingsPage from "./settings/StreamsSettingsPage.svelte";
  import PlaybackUpNextPage from "./settings/PlaybackUpNextPage.svelte";
  import PlaybackP2pPage from "./settings/PlaybackP2pPage.svelte";
  import PosterCardStylePage from "./settings/PosterCardStylePage.svelte";
  import HoverPreviewSettingsPage from "./settings/HoverPreviewSettingsPage.svelte";
  import MetaScreenSettingsPage from "./settings/MetaScreenSettingsPage.svelte";
  import SupportersContributorsPage from "./settings/SupportersContributorsPage.svelte";
  import LicensesAttributionsPage from "./settings/LicensesAttributionsPage.svelte";
  import TmdbSettingsPage from "./settings/TmdbSettingsPage.svelte";
  import MdbListRatingsPage from "./settings/MdbListRatingsPage.svelte";
  import DebridSettingsPage from "./settings/DebridSettingsPage.svelte";
  import UsenetDiagnosticsPage from "./settings/usenet/UsenetDiagnosticsPage.svelte";
  import UsenetSettingsPage from "./settings/usenet/UsenetSettingsPage.svelte";
  import UsenetSortingPage from "./settings/usenet/UsenetSortingPage.svelte";
  import UsenetStatsPage from "./settings/usenet/UsenetStatsPage.svelte";
  import { ensureUsenetLoaded, usenetSupported } from "../lib/usenet/usenet.svelte";
  import MediaServerPage from "./settings/MediaServerPage.svelte";
  import MediaServersPage from "./settings/MediaServersPage.svelte";
  import TrackingSettingsPage from "./settings/TrackingSettingsPage.svelte";
  import {
    DESKTOP_NAVIGATION_LAYOUT_LABELS,
    DESKTOP_NAV_BAR_STYLES,
    NAV_BAR_STYLE_LABELS,
    setNavBarStyle,
    setNavigationLayout,
    type DesktopNavigationLayout,
    type NavBarStyleKey,
    type ThemeTokens,
  } from "../lib/theme";
  import type { IconName } from "../lib/icons";
  import { partyStore } from "../lib/party.svelte";
  import {
    settingsPageTitle,
    settingsSearchEntries,
    settingsSearchResultDescription,
    settingsSearchResults,
    type SettingsPageId,
    type SettingsSearchTarget,
  } from "../lib/settingsSearch";
  import { desktopTray } from "../lib/desktopTray.svelte";
  import { resolveSettingsRootAction } from "../lib/tabReselect";

  let {
    tokens,
    initialPage = null,
    rootActionCount = 0,
    onTheme,
    onOpenParty,
    collectionsOpen = false,
    onOpenCollections,
    onCloseCollections,
  }: {
    tokens: ThemeTokens | null;
    /** `initialPageName`: a page requested by another screen (`Connected Services` → Debrid). */
    initialPage?: string | null;
    /** `settingsRootActionRequests` (`SettingsScreen.kt:409-417`): bumped on Settings tab reselect. */
    rootActionCount?: number;
    onTheme: (tokens: ThemeTokens) => void;
    onOpenParty: () => void;
    /** `CollectionsRoute` / `CollectionEditorRoute` pushed over Settings. */
    collectionsOpen?: boolean;
    onOpenCollections: () => void;
    onCloseCollections: () => void;
  } = $props();

  // `SettingsCategory` (SettingsModels.kt).
  type Category = "you" | "look" | "watch" | "services" | "system";

  const categories: { id: Category; labelKey: string; icon: IconName }[] = [
    { id: "you", labelKey: "settings_group_you", icon: "person" },
    { id: "look", labelKey: "settings_group_look", icon: "palette" },
    { id: "watch", labelKey: "settings_group_watch", icon: "play" },
    { id: "services", labelKey: "settings_group_services", icon: "link" },
    { id: "system", labelKey: "settings_group_system", icon: "settings" },
  ];

  // `SettingsPage` (SettingsModels.kt). Only the rows the desktop build shows are listed.
  type PageId = SettingsPageId;

  interface PageDef {
    id: PageId;
    titleKey: string;
    category: Category;
    parent: PageId | null;
    icon: IconName;
  }

  const pages: PageDef[] = [
    { id: "account", titleKey: "compose_settings_page_account", category: "you", parent: "root", icon: "person" },
    { id: "appearance", titleKey: "settings_appearance_title", category: "look", parent: "root", icon: "palette" },
    { id: "layout", titleKey: "compose_settings_page_layout", category: "look", parent: "root", icon: "grid" },
    { id: "homeLayout", titleKey: "compose_settings_page_homescreen", category: "look", parent: "layout", icon: "dashboard" },
    { id: "catalogs", titleKey: "compose_settings_page_catalogs", category: "watch", parent: "contentDiscovery", icon: "grid" },
    {
      id: "continueWatching",
      titleKey: "compose_settings_page_continue_watching",
      category: "look",
      parent: "layout",
      icon: "history",
    },
    {
      id: "poster",
      titleKey: "compose_settings_page_poster_customization",
      category: "look",
      parent: "layout",
      icon: "roundedCorner",
    },
    {
      id: "hoverPreview",
      titleKey: "compose_settings_page_hover_preview",
      category: "look",
      parent: "layout",
      icon: "style",
    },
    { id: "streams", titleKey: "compose_settings_page_streams", category: "look", parent: "layout", icon: "viewList" },
    {
      id: "metaScreen",
      titleKey: "compose_settings_page_meta_screen",
      category: "look",
      parent: "layout",
      icon: "description",
    },
    {
      id: "contentDiscovery",
      titleKey: "compose_settings_page_content_discovery",
      category: "watch",
      parent: "root",
      icon: "explore",
    },
    { id: "addons", titleKey: "compose_settings_page_addons", category: "watch", parent: "contentDiscovery", icon: "extension" },
    { id: "plugins", titleKey: "compose_settings_page_plugins", category: "watch", parent: "contentDiscovery", icon: "power" },
    {
      id: "mediaServers",
      titleKey: "compose_settings_page_media_servers",
      category: "watch",
      parent: "contentDiscovery",
      icon: "dns",
    },
    {
      id: "mediaServer",
      titleKey: "compose_settings_page_media_server",
      category: "watch",
      parent: "mediaServers",
      icon: "dns",
    },
    { id: "playback", titleKey: "compose_settings_page_playback", category: "watch", parent: "root", icon: "play" },
    {
      id: "playbackPlayer",
      titleKey: "settings_playback_page_player",
      category: "watch",
      parent: "playback",
      icon: "smartDisplay",
    },
    {
      id: "playbackStreamSelection",
      titleKey: "settings_playback_page_stream_selection",
      category: "watch",
      parent: "playback",
      icon: "playlistPlay",
    },
    {
      id: "playbackUpNext",
      titleKey: "settings_playback_page_up_next",
      category: "watch",
      parent: "playback",
      icon: "queuePlayNext",
    },
    {
      id: "playbackSkipSegments",
      titleKey: "settings_playback_page_skip",
      category: "watch",
      parent: "playback",
      icon: "fastForward",
    },
    {
      id: "playbackInterface",
      titleKey: "settings_playback_page_interface",
      category: "watch",
      parent: "playback",
      icon: "layers",
    },
    {
      id: "playbackAudio",
      titleKey: "settings_playback_page_audio",
      category: "watch",
      parent: "playback",
      icon: "volumeUp",
    },
    {
      id: "playbackSubtitles",
      titleKey: "settings_playback_page_subtitles",
      category: "watch",
      parent: "playback",
      icon: "subtitles",
    },
    {
      id: "playbackVideo",
      titleKey: "settings_playback_page_video",
      category: "watch",
      parent: "playback",
      icon: "videoSettings",
    },
    {
      id: "playbackBuffer",
      titleKey: "settings_playback_page_buffer",
      category: "watch",
      parent: "playback",
      icon: "networkCheck",
    },
    {
      id: "playbackP2p",
      titleKey: "settings_playback_page_p2p",
      category: "watch",
      parent: "playback",
      icon: "hub",
    },
    {
      id: "integrations",
      titleKey: "compose_settings_page_integrations",
      category: "services",
      parent: "root",
      icon: "link",
    },
    {
      id: "debrid",
      titleKey: "compose_settings_page_debrid",
      category: "services",
      parent: "integrations",
      icon: "link",
    },
    // `SettingsPage.Usenet` (`SettingsModels.kt:265`), shown where an engine runs.
    {
      id: "usenet",
      titleKey: "compose_settings_page_usenet",
      category: "services",
      parent: "integrations",
      icon: "dns",
    },
    // `SettingsPage.UsenetSorting`, `UsenetDiagnostics` and `UsenetStats` (`SettingsModels.kt:270-284`).
    {
      id: "usenetSorting",
      titleKey: "compose_settings_page_usenet_sorting",
      category: "watch",
      parent: "usenet",
      icon: "dns",
    },
    {
      id: "usenetDiagnostics",
      titleKey: "compose_settings_page_usenet_diagnostics",
      category: "watch",
      parent: "usenet",
      icon: "dns",
    },
    {
      id: "usenetStats",
      titleKey: "compose_settings_page_usenet_stats",
      category: "watch",
      parent: "usenet",
      icon: "dns",
    },
    { id: "tmdb", titleKey: "compose_settings_page_tmdb_enrichment", category: "services", parent: "integrations", icon: "link" },
    {
      id: "mdblistRatings",
      titleKey: "compose_settings_page_mdblist_ratings",
      category: "services",
      parent: "integrations",
      icon: "link",
    },
    { id: "tracking", titleKey: "compose_settings_page_tracking", category: "services", parent: "root", icon: "sync" },
    {
      id: "notifications",
      titleKey: "compose_settings_page_notifications",
      category: "system",
      parent: "root",
      icon: "notifications",
    },
    { id: "advanced", titleKey: "compose_settings_page_advanced", category: "system", parent: "root", icon: "build" },
    { id: "about", titleKey: "compose_settings_category_about", category: "system", parent: "root", icon: "info" },
    {
      id: "supporters",
      titleKey: "compose_settings_page_supporters_contributors",
      category: "system",
      parent: "about",
      icon: "favorite",
    },
    {
      id: "licenses",
      titleKey: "compose_settings_page_licenses_attributions",
      category: "system",
      parent: "about",
      icon: "info",
    },
  ];

  const pageById = new Map(pages.map((page) => [page.id, page]));
  const profilesAvailable = $derived(Boolean(session.status?.configured && session.status.user));
  const partyAvailable = $derived(Boolean(partyStore.state?.available));

  // `settingsRootContent` rows per `SettingsCategory`.
  const rootRows: Record<Category, { page: PageId; descriptionKey: string }[]> = {
    you: [{ page: "account", descriptionKey: "compose_settings_root_account_description" }],
    look: [
      { page: "appearance", descriptionKey: "settings_appearance_description" },
      { page: "layout", descriptionKey: "compose_settings_root_layout_description" },
    ],
    watch: [
      {
        page: "contentDiscovery",
        descriptionKey: "compose_settings_root_content_discovery_description",
      },
      { page: "playback", descriptionKey: "settings_playback_subtitle" },
    ],
    services: [
      { page: "integrations", descriptionKey: "compose_settings_root_integrations_description" },
      {
        page: "tracking",
        descriptionKey: "compose_settings_root_tracking_description",
      },
    ],
    system: [
      ...(APP_FEATURE_POLICY.notificationsEnabled
        ? [{ page: "notifications" as PageId, descriptionKey: "compose_settings_root_notifications_description" }]
        : []),
      { page: "advanced", descriptionKey: "compose_settings_root_advanced_description" },
      { page: "about", descriptionKey: "compose_settings_root_about_description" },
    ],
  };

  // `layoutSettingsContent` sections.
  const homeRows: { page: PageId; descriptionKey: string }[] = [
    {
      page: "homeLayout",
      descriptionKey: "settings_content_discovery_homescreen_description",
    },
    {
      page: "continueWatching",
      descriptionKey: "settings_appearance_continue_watching_description",
    },
    {
      page: "poster",
      descriptionKey: "settings_appearance_poster_customization_description",
    },
    {
      page: "hoverPreview",
      descriptionKey: "settings_appearance_hover_preview_description",
    },
  ];

  const detailRows: { page: PageId; descriptionKey: string }[] = [
    {
      page: "metaScreen",
      descriptionKey: "settings_content_discovery_meta_screen_description",
    },
  ];

  // `visiblePlaybackSections` for desktop: Buffer is hidden, P2P is not visible without the engine.
  const playbackRows: { page: PageId; descriptionKey: string }[] = [
    { page: "playbackPlayer", descriptionKey: "settings_playback_page_player_description" },
    {
      page: "playbackStreamSelection",
      descriptionKey: "settings_playback_page_stream_selection_description",
    },
    {
      page: "playbackUpNext",
      descriptionKey: "settings_playback_page_up_next_description",
    },
    {
      page: "playbackSkipSegments",
      descriptionKey: "settings_playback_page_skip_description",
    },
    {
      page: "playbackInterface",
      descriptionKey: "settings_playback_page_interface_description",
    },
    {
      page: "playbackAudio",
      descriptionKey: "settings_playback_page_audio_description",
    },
    {
      page: "playbackSubtitles",
      descriptionKey: "settings_playback_page_subtitles_description",
    },
    {
      page: "playbackVideo",
      descriptionKey: "settings_playback_page_video_description",
    },
    ...(APP_FEATURE_POLICY.p2pEnabled
      ? [{ page: "playbackP2p" as PageId, descriptionKey: "settings_playback_page_p2p_description" }]
      : []),
  ];

  // `AppTheme.wordmarkResource(state.selected)`: brand themes override the selected app icon.
  ensureAppIconLoaded();
  let appVersion = $state("");
  void getVersion()
    .then((version) => (appVersion = version))
    .catch(() => undefined);

  const requestedInitialPage = untrack(() =>
    initialPage && pages.some((entry) => entry.id === initialPage)
      ? (initialPage as PageId)
      : null,
  );
  let category = $state<Category>(
    requestedInitialPage
      ? (pageById.get(requestedInitialPage)?.category ?? "look")
      : ["you", "look", "watch", "services", "system"].includes(savedCategory)
        ? (savedCategory as Category)
        : "look",
  );
  let page = $state<PageId>(
    requestedInitialPage ??
      (pages.some((entry) => entry.id === savedPage) ? (savedPage as PageId) : "root"),
  );
  // A later `initialPage` (e.g. a deep-linked addon install while Settings is already open)
  // updates the page once, without snapping back when the user navigates away.
  let lastRequestedInitialPage: string | null = requestedInitialPage;
  $effect(() => {
    const requested = initialPage;
    if (!requested) {
      lastRequestedInitialPage = null;
      return;
    }
    if (requested === lastRequestedInitialPage) return;
    lastRequestedInitialPage = requested;
    untrack(() => {
      const target = pageById.get(requested as PageId);
      if (!target) return;
      category = target.category;
      page = target.id;
    });
  });
  $effect(() => {
    savedCategory = category;
    savedPage = page;
  });
  // `SettingsSearch`: saved query and pull-to-reveal search field on the root page.
  let searchQuery = $state(savedSearchQuery);
  let searchResultPage = $state<string | null>(null);
  let rootSearchVisible = $state(savedSearchVisible);
  let rootSearchRevealAnimating = $state(false);
  let searchPullDistance = 0;
  let searchRevealTimeout: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    savedSearchQuery = searchQuery;
    savedSearchVisible = rootSearchVisible;
  });
  let recentSearchesEnabled = $state(true);
  let recentSearchesLoaded = false;

  async function loadRecentSearchesEnabled() {
    if (recentSearchesLoaded) return;
    recentSearchesLoaded = true;
    try {
      recentSearchesEnabled = await searchHistoryEnabled();
    } catch (failure) {
      recentSearchesLoaded = false;
      console.warn("recent searches setting failed", failure);
    }
  }

  async function toggleRecentSearches(enabled: boolean) {
    const previous = recentSearchesEnabled;
    recentSearchesEnabled = enabled;
    try {
      recentSearchesEnabled = await setSearchHistoryEnabled(enabled);
    } catch (failure) {
      recentSearchesEnabled = previous;
      console.warn("recent searches update failed", failure);
    }
  }

  $effect(() => {
    if (page === "contentDiscovery") void loadRecentSearchesEnabled();
  });
  // `settings_appearance_sidebar_style` / `settings_appearance_top_bar_style`.
  const navStyleTitle = $derived(
    (tokens?.navigationLayout ?? "Sidebar") === "Sidebar" ? t("settings_appearance_sidebar_style") : t("settings_appearance_top_bar_style"),
  );
  let modal = $state<"navLayout" | "navStyle" | null>(null);
  let paneElement = $state<HTMLElement | null>(null);
  let collectionsPane = $state<HTMLElement | null>(null);
  // The collection editor covers the Collections route (`CollectionEditorRoute` replaces it
  // upstream): its header must not stay an arrow-key target under the editor (RCOL-06).
  let collectionsEditorOpen = $state(false);
  let showImportDialog = $state(false);
  let importText = $state("");
  let importError = $state<string | null>(null);
  let showCopyError = $state(false);

  async function copyCollectionsJson() {
    try {
      const json = await collectionsExportJson();
      await navigator.clipboard.writeText(json);
      showCopyError = false;
    } catch {
      showCopyError = true;
    }
  }

  function openImportDialog() {
    showImportDialog = true;
    importText = "";
    importError = null;
  }

  async function confirmImportDialog() {
    if (!importText.trim()) return;
    const validation = await collectionsValidateJson(importText);
    if (validation.valid) {
      try {
        await collectionsImportJson(importText);
        showImportDialog = false;
        importText = "";
        importError = null;
      } catch (failure) {
        importError = String(failure);
      }
    } else {
      importError = validation.error ?? "";
    }
  }

  function dismissImportDialog() {
    showImportDialog = false;
    importText = "";
    importError = null;
  }

  const currentPage = $derived(page === "root" ? null : (pageById.get(page) ?? null));
  const headerTitle = $derived(
    currentPage
      ? settingsPageTitle(currentPage.id)
      : searchQuery.trim()
        ? t("compose_settings_page_root")
        : t(categories.find((entry) => entry.id === category)?.labelKey ?? "settings_group_look"),
  );
  // `UsenetRepository.isSupported` gates the Integrations row, the pages and the search entry
  // (`IntegrationsSettingsPage.kt:53`, `SettingsScreen.kt:140`, `SettingsSearch.kt:961`).
  const usenetAvailable = $derived(usenetSupported());
  $effect(() => {
    if (APP_FEATURE_POLICY.usenetEnabled) void ensureUsenetLoaded();
  });
  const searchEntries = $derived(
    settingsSearchEntries({
      switchProfileAvailable: profilesAvailable,
      usenetSupported: usenetAvailable,
      closeToTraySupported: desktopTray.supported,
      signOutAvailable: session.status?.configured !== false,
    }),
  );
  const searchResults = $derived(
    searchQuery.trim() ? settingsSearchResults(searchQuery, searchEntries) : [],
  );

  function onPaneWheel(event: WheelEvent) {
    if (page !== "root" || rootSearchVisible || searchQuery.trim()) return;
    const pane = event.currentTarget as HTMLElement;
    if (pane.scrollTop > 0 || event.deltaY >= 0) {
      searchPullDistance = 0;
      return;
    }
    searchPullDistance += -event.deltaY;
    if (searchPullDistance >= 28) {
      searchPullDistance = 0;
      rootSearchVisible = true;
      rootSearchRevealAnimating = true;
      clearTimeout(searchRevealTimeout);
      searchRevealTimeout = setTimeout(() => (rootSearchRevealAnimating = false), 240);
    }
  }

  // ---- navigation ----

  function openPage(target: PageId) {
    if (page === "root" && searchQuery.trim() && target !== "root") searchResultPage = target;
    if (
      (!APP_FEATURE_POLICY.notificationsEnabled && target === "notifications") ||
      (!APP_FEATURE_POLICY.supportersContributorsPageEnabled && target === "supporters") ||
      (!APP_FEATURE_POLICY.p2pEnabled && target === "playbackP2p") ||
      (!usenetAvailable &&
        (target === "usenet" || target === "usenetSorting" || target === "usenetDiagnostics" || target === "usenetStats"))
    ) {
      return;
    }
    const definition = pageById.get(target);
    if (!definition) return;
    category = definition.category;
    page = target;
    modal = null;
    document.querySelector(".settings-pane")?.scrollTo({ top: 0 });
  }

  function openSearchTarget(target: SettingsSearchTarget) {
    if (target.type === "switchProfile") {
      requestProfileSelection();
      return;
    }
    if (target.type === "collections") {
      onOpenCollections();
      return;
    }
    openPage(target.page);
  }

  // Compose on Linux draws the credits' "❤️" with a monochrome text glyph; WebKitGTK picks the
  // colour emoji font for the emoji variation selector. Ask for the text presentation there
  // (LXV-18); other platforms keep the string as it is.
  function footerCredits(text: string): string {
    return composeEmojiPresentation(text);
  }

  function goBack() {
    if (page === "root" && searchQuery !== "") {
      searchQuery = "";
      return;
    }
    if (page !== "root" && searchResultPage === page) {
      page = "root";
      searchResultPage = null;
      document.querySelector(".settings-pane")?.scrollTo({ top: 0 });
      return;
    }
    page = currentPage?.parent ?? "root";
    document.querySelector(".settings-pane")?.scrollTo({ top: 0 });
  }

  function selectCategory(next: Category) {
    category = next;
    page = "root";
    searchQuery = "";
    document.querySelector(".settings-pane")?.scrollTo({ top: 0 });
  }

  function closeModal() {
    modal = null;
  }

  // `SettingsScreen.kt:409-417, 1109-1113`: re-selecting the Settings tab navigates back out of
  // sub-pages / active search, or smoothly scrolls the root settings pane back to the top.
  let handledRootActionCount = untrack(() => rootActionCount);
  $effect(() => {
    const count = rootActionCount;
    if (count === handledRootActionCount) return;
    handledRootActionCount = count;
    untrack(() => {
      if (collectionsOpen) return;
      if (resolveSettingsRootAction(page, searchQuery) === "back") {
        goBack();
      } else {
        paneElement?.scrollTo({ top: 0, behavior: "smooth" });
      }
    });
  });

  // `SettingsScreen.kt:434-440` + `:344-355`: Escape / controller B clear the settings search or
  // leave the current sub-page before the app-level back runs. The modal sheets dismiss
  // themselves (`NuvioModalBottomSheet`).
useBackHandler(
  () => !collectionsOpen && (page !== "root" || searchQuery !== ""),
  () => goBack(),
);

  // `DesktopNavigationLayoutBottomSheet` → `ThemeSettingsRepository.setDesktopNavigationLayout`.
  async function chooseNavigationLayout(layout: DesktopNavigationLayout) {
    try {
      onTheme(await setNavigationLayout(layout));
      modal = null;
    } catch (failure) {
      console.warn("navigation layout failed", failure);
    }
  }

  async function chooseNavBarStyle(style: NavBarStyleKey) {
    try {
      onTheme(await setNavBarStyle(style));
      modal = null;
    } catch (failure) {
      console.warn("nav bar style failed", failure);
    }
  }

  // ---- poster card style ----

  // ---- addons (M1 manager; the Compose page look lands with the M3 addon work) ----

</script>


<!-- Compose-driven screen: focus is revealed with the 48 dp edge margin (`App.kt:146`). -->
<div class="settings-root" data-compose-route>
<div class="settings-screen" style:display={collectionsOpen ? "none" : null}>
  <aside class="settings-sidebar" data-focus-column>
    <h1>{t("compose_settings_page_root")}</h1>
    <div class="sidebar-divider"></div>
    <nav class="category-list" aria-label={t("compose_settings_page_root")}>
      {#each categories as entry (entry.id)}
        <button
          type="button"
          class="category"
          class:selected={entry.id === category}
          aria-current={entry.id === category ? "page" : undefined}
          onclick={() => selectCategory(entry.id)}
        >
          <span class="category-icon"><Icon name={entry.icon} size={24} /></span>
          <span class="category-label">{t(entry.labelKey)}</span>
        </button>
      {/each}
    </nav>
  </aside>

  <!-- TST-10/11: `SettingsScreen.kt:1116-1123`, the pane's `nuvioDesktopDragScroll`. -->
  <section
    class="settings-pane"
    use:desktopVerticalDragScroll
    data-focus-entry
    aria-label={headerTitle}
    bind:this={paneElement}
    onwheel={onPaneWheel}
  >
    <div class="pane-inner">
      <header class="page-header">
        {#if currentPage}
          <button type="button" class="back" aria-label={t("action_back")} onclick={goBack}>
            <Icon name="arrowBack" size={20} />
          </button>
        {/if}
        <h2>{headerTitle}</h2>
      </header>

      {#if page === "root"}
        {#if rootSearchVisible || searchQuery.trim()}
          <div class="settings-search-field" class:revealing={rootSearchRevealAnimating}>
            <span class="search-leading"><Icon name="search" size={24} /></span>
            <input
              type="text"
              placeholder={t("settings_search_placeholder")}
              aria-label={t("settings_search_placeholder")}
              bind:value={searchQuery}
            />
            {#if searchQuery.trim()}
              <button
                type="button"
                class="search-clear"
                aria-label={t("compose_search_clear")}
                onclick={() => (searchQuery = "")}
              >
                <Icon name="roundedClose" size={24} />
              </button>
            {/if}
          </div>
        {/if}
        {#if searchQuery.trim()}
          <section class="settings-section">
            <h3 class="section-label">{t("settings_search_results_section")}</h3>
            {#if searchResults.length === 0}
              <div class="group">
                <p class="settings-search-empty">{t("settings_search_empty")}</p>
              </div>
            {:else}
              <div class="group">
                {#each searchResults as entry, index (entry.key)}
                  {#if index > 0}<div class="divider"></div>{/if}
                  <SettingsRow
                    title={entry.title}
                    description={settingsSearchResultDescription(entry)}
                    icon={entry.icon}
                    onclick={() => openSearchTarget(entry.target)}
                  />
                {/each}
              </div>
            {/if}
          </section>
        {:else}
        {#each [category] as activeCategory (activeCategory)}
          <section class="settings-section">
            <div class="group">
              {#each rootRows[activeCategory] as row, index (row.page)}
                {#if index > 0}<div class="divider"></div>{/if}
                <SettingsRow
                  title={settingsPageTitle(row.page)}
                  description={t(row.descriptionKey)}
                  icon={pageById.get(row.page)?.icon ?? null}
                  onclick={() => openPage(row.page)}
                />
                {#if row.page === "account" && profilesAvailable}
                  <!-- `onSwitchProfileClick`: only while an account session owns profiles. -->
                  <div class="divider"></div>
                  <SettingsRow
                    title={t("compose_settings_root_switch_profile_title")}
                    description={t("compose_settings_root_switch_profile_description")}
                    icon="people"
                    onclick={requestProfileSelection}
                  />
                {/if}
                {#if row.page === "account" && partyAvailable}
                  <div class="divider"></div>
                  <SettingsRow
                    title={t("party_title")}
                    description={t("party_settings_description")}
                    icon="groups"
                    onclick={onOpenParty}
                  />
                {/if}
              {/each}
            </div>
          </section>
        {/each}
        {@render settingsFooter()}
        {/if}
      {:else if page === "account"}
        <AccountPage />
      {:else if page === "about"}
        <section class="settings-section">
          <h3 class="section-label">{t("compose_settings_root_about_section")}</h3>
          <div class="group">
            {#if APP_FEATURE_POLICY.supportersContributorsPageEnabled}
              <SettingsRow
                title={t("compose_settings_page_supporters_contributors")}
                description={t("about_supporters_contributors_subtitle")}
                icon="favorite"
                onclick={() => openPage("supporters")}
              />
              <div class="divider"></div>
            {/if}
            <SettingsRow
              title={t("compose_settings_page_privacy_policy")}
              description={t("compose_settings_root_privacy_policy_description")}
              icon="policy"
              onclick={() => void openExternalUrl("https://nuvio.tv/privacy-policy")}
            />
            <div class="divider"></div>
            <SettingsRow
              title={t("compose_settings_page_licenses_attributions")}
              description={t("about_licenses_attributions_subtitle")}
              icon="info"
              onclick={() => openPage("licenses")}
            />
          </div>
        </section>
        <!-- `aboutSettingsContent` ends with `settingsFooterContent` too. -->
        {@render settingsFooter()}
      {:else if page === "supporters" && APP_FEATURE_POLICY.supportersContributorsPageEnabled}
        <SupportersContributorsPage />
      {:else if page === "licenses"}
        <LicensesAttributionsPage />
      {:else if page === "appearance"}
        <AppearancePage {tokens} {onTheme} />
      {:else if page === "layout"}
        <section class="settings-section">
          <h3 class="section-label">{t("settings_appearance_section_home")}</h3>
          <div class="group">
            {#each homeRows as row, index (row.page)}
              {#if index > 0}<div class="divider"></div>{/if}
              <SettingsRow
                title={settingsPageTitle(row.page)}
                description={t(row.descriptionKey)}
                onclick={() => openPage(row.page)}
              />
            {/each}
          </div>
        </section>
        <section class="settings-section">
          <h3 class="section-label">{t("settings_appearance_section_streams")}</h3>
          <div class="group">
            <SettingsRow
              title={t("compose_settings_page_streams")}
              description={t("compose_settings_root_streams_description")}
              onclick={() => openPage("streams")}
            />
          </div>
        </section>
        <section class="settings-section">
          <h3 class="section-label">{t("settings_appearance_section_detail_page")}</h3>
          <div class="group">
            {#each detailRows as row (row.page)}
              <SettingsRow
                title={settingsPageTitle(row.page)}
                description={t(row.descriptionKey)}
                onclick={() => openPage(row.page)}
              />
            {/each}
          </div>
        </section>
        <section class="settings-section">
          <h3 class="section-label">{t("settings_appearance_nav_bar_style")}</h3>
          <div class="group">
            <SettingsRow
              title={t("settings_appearance_desktop_navigation")}
              description={DESKTOP_NAVIGATION_LAYOUT_LABELS[tokens?.navigationLayout ?? "Sidebar"]}
              onclick={() => (modal = "navLayout")}
            />
            <div class="divider"></div>
            <SettingsRow
              title={(tokens?.navigationLayout ?? "Sidebar") === "Sidebar" ? t("settings_appearance_sidebar_style") : t("settings_appearance_top_bar_style")}
              description={NAV_BAR_STYLE_LABELS[tokens?.navBarStyle ?? "adaptive"]}
              onclick={() => (modal = "navStyle")}
            />
          </div>
        </section>
      {:else if page === "integrations"}
        <section class="settings-section">
          <h3 class="section-label">{t("settings_integrations_section_title")}</h3>
          <div class="group">
            <SettingsRow
              title={t("compose_settings_page_tmdb_enrichment")}
              description={t("settings_integrations_tmdb_description")}
              iconSrc="/images/rating_tmdb.png"
              onclick={() => openPage("tmdb")}
            />
            <div class="divider"></div>
            <SettingsRow
              title={t("compose_settings_page_mdblist_ratings")}
              description={t("settings_integrations_mdblist_description")}
              iconSrc="/images/mdblist_logo.svg"
              onclick={() => openPage("mdblistRatings")}
            />
            <div class="divider"></div>
            <SettingsRow
              title={t("compose_settings_page_debrid")}
              description={t("settings_integrations_debrid_description")}
              onclick={() => openPage("debrid")}
            />
            <!-- Directly after Debrid, where NuvioTV lists it (`IntegrationsSettingsPage.kt:52`). -->
            {#if usenetAvailable}
              <div class="divider"></div>
              <SettingsRow
                title={t("compose_settings_page_usenet")}
                description={t("settings_integrations_usenet_description")}
                onclick={() => openPage("usenet")}
              />
            {/if}
          </div>
        </section>
      {:else if page === "debrid"}
        <DebridSettingsPage />
      {:else if page === "usenet" && usenetAvailable}
        <UsenetSettingsPage
          onSortingClick={() => openPage("usenetSorting")}
          onDiagnosticsClick={() => openPage("usenetDiagnostics")}
          onStatsClick={() => openPage("usenetStats")}
        />
      {:else if page === "usenetSorting" && usenetAvailable}
        <UsenetSortingPage />
      {:else if page === "usenetDiagnostics" && usenetAvailable}
        <UsenetDiagnosticsPage />
      {:else if page === "usenetStats" && usenetAvailable}
        <UsenetStatsPage />
      {:else if page === "tmdb"}
        <TmdbSettingsPage />
      {:else if page === "mdblistRatings"}
        <MdbListRatingsPage />
      {:else if page === "tracking"}
        <TrackingSettingsPage />
      {:else if page === "continueWatching"}
        <ContinueWatchingPage />
      {:else if page === "poster" && tokens}
        <PosterCardStylePage {tokens} {onTheme} />
      {:else if page === "metaScreen"}
        <MetaScreenSettingsPage />
      {:else if page === "hoverPreview" && tokens}
        <HoverPreviewSettingsPage {tokens} {onTheme} />
      {:else if page === "contentDiscovery"}
        <!-- `ContentDiscoverySettingsPage.kt`: SEARCH, SOURCES, then HOME (LXV-16); its groups have no
             dividers (LXV-29). -->
        <section class="settings-section">
          <h3 class="section-label">{t("settings_content_discovery_section_search")}</h3>
          <div class="group">
            <SettingsSwitchRow
              title={t("settings_content_discovery_recent_searches")}
              description={t("settings_content_discovery_recent_searches_description")}
              checked={recentSearchesEnabled}
              onchange={(checked) => void toggleRecentSearches(checked)}
            />
          </div>
        </section>
        <section class="settings-section">
          <h3 class="section-label">{t("settings_content_discovery_section_sources")}</h3>
          <div class="group">
            <SettingsRow
              title={t("compose_settings_page_addons")}
              description={t(
                APP_FEATURE_POLICY.personalMediaAddonCopyEnabled
                  ? "settings_content_discovery_addons_description_appstore"
                  : "settings_content_discovery_addons_description",
              )}
              onclick={() => openPage("addons")}
            />
            <SettingsRow
              title={t("compose_settings_page_media_servers")}
              description={t("settings_content_discovery_media_servers_description")}
              onclick={() => openPage("mediaServers")}
            />
            <SettingsRow
              title={t("compose_settings_page_plugins")}
              description={t("settings_content_discovery_plugins_description")}
              onclick={() => openPage("plugins")}
            />
          </div>
        </section>
        <section class="settings-section">
          <h3 class="section-label">{t("settings_content_discovery_section_home")}</h3>
          <div class="group">
            <SettingsRow
              title={t("compose_settings_page_catalogs")}
              description={t("settings_content_discovery_catalogs_description")}
              onclick={() => openPage("catalogs")}
            />
            <SettingsRow
              title={t("collections_header")}
              description={t("settings_content_discovery_collections_description")}
              onclick={onOpenCollections}
            />
          </div>
        </section>
      {:else if page === "mediaServers"}
        <MediaServersPage onServerClick={() => openPage("mediaServer")} />
      {:else if page === "mediaServer"}
        <MediaServerPage onBack={goBack} />
      {:else if page === "addons"}
        <AddonsPage />
      {:else if page === "plugins"}
        <PluginsSettingsPage />
      {:else if page === "homeLayout"}
        <HomeLayoutPage {onTheme} />
      {:else if page === "catalogs"}
        <HomeLayoutPage catalogsOnly />
      {:else if page === "streams"}
        <StreamsSettingsPage />
      {:else if page === "playback"}
        <section class="settings-section">
          <div class="group">
            {#each playbackRows as row, index (row.page)}
              {#if index > 0}<div class="divider"></div>{/if}
              <SettingsRow
                title={settingsPageTitle(row.page)}
                description={t(row.descriptionKey)}
                onclick={() => openPage(row.page)}
              />
            {/each}
          </div>
        </section>
      {:else if page === "playbackPlayer"}
        <PlaybackPlayerPage />
      {:else if page === "playbackStreamSelection"}
        <PlaybackStreamsPage />
      {:else if page === "playbackUpNext"}
        <PlaybackUpNextPage />
      {:else if page === "playbackSkipSegments"}
        <PlaybackSkipPage />
      {:else if page === "playbackInterface"}
        <PlaybackInterfacePage />
      {:else if page === "playbackAudio"}
        <PlaybackAudioPage />
      {:else if page === "playbackSubtitles"}
        <PlaybackSubtitlesPage />
      {:else if page === "playbackVideo"}
        <PlaybackVideoPage />
      {:else if page === "playbackP2p" && APP_FEATURE_POLICY.p2pEnabled}
        <PlaybackP2pPage />
      {:else if page === "advanced"}
        <AdvancedPage {onTheme} />
      {/if}
    </div>
  </section>
</div>

{#snippet settingsFooter()}
  <!-- `settingsFooterContent`: the brand wordmark, credits and the version. -->
  <div class="settings-footer">
    <MemberBrandWordmark src={brandingWordmarkSrc()} height={30} alt="" />
    <p>{footerCredits(t("compose_about_made_with"))}</p>
    <p>Version {appVersion}</p>
  </div>
{/snippet}

{#if collectionsOpen}
  <!-- Pushed `CollectionsRoute` / `CollectionEditorRoute` (`SettingsDestinations.kt:67-147`):
       full-screen over the tab host, sidebar/top bar hidden and Back returns to the Settings page
       that opened it. `CollectionsPage` keeps its management + editor sheets unchanged. -->
  <div class="collections-route" data-compose-route>
    <header class="collections-header" style:visibility={collectionsEditorOpen ? "hidden" : null}>
      <div class="collections-leading">
        <button
          type="button"
          class="collections-back"
          aria-label={t("action_back")}
          title={t("action_back")}
          onclick={onCloseCollections}
        >
          <Icon name="arrowBack" size={24} />
        </button>
        <h1>{t("collections_header")}</h1>
      </div>
      <div class="collections-actions">
        <FullscreenActionButton size={48} iconSize={24} />
        <button
          type="button"
          class="collections-action"
          aria-label={t("collections_copy_json")}
          title={t("collections_copy_json")}
          onclick={() => void copyCollectionsJson()}
        >
          <Icon name="contentCopy" size={24} />
        </button>
        <button
          type="button"
          class="collections-action"
          aria-label={t("collections_import")}
          title={t("collections_import")}
          onclick={openImportDialog}
        >
          <Icon name="contentPaste" size={24} />
        </button>
      </div>
    </header>
    <div class="collections-pane" bind:this={collectionsPane}>
      <div class="collections-inner" class:editor-open={collectionsEditorOpen}>
        <CollectionsPage onEditorOpenChange={(open) => (collectionsEditorOpen = open)} />
      </div>
    </div>
    {#if !collectionsEditorOpen}
      <NuvioDesktopVerticalScrollbar target={collectionsPane} top={0} />
    {/if}
  </div>
{/if}

{#if showImportDialog}
  <DialogSurface
    title={t("collections_import_header")}
    message={t("collections_import_paste_description")}
    onDismissRequest={dismissImportDialog}
  >
    <textarea
      class="collections-import-field"
      rows="7"
      placeholder={t("collections_import_json_placeholder")}
      bind:value={importText}
      oninput={() => (importError = null)}
    ></textarea>
    {#if importError}
      <p class="collections-import-error">{importError}</p>
    {/if}
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={dismissImportDialog} />
      <DialogButton
        text={t("action_import")}
        onclick={() => void confirmImportDialog()}
        enabled={importText.trim().length > 0}
        style="primary"
      />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if showCopyError}
  <NuvioStatusModal
    title={t("collections_copy_json")}
    message={t("collections_copy_json_error")}
    onConfirm={() => (showCopyError = false)}
    onDismiss={() => (showCopyError = false)}
  />
{/if}

<!-- The pane's `NuvioDesktopVerticalScrollbar`: `topOffset` (112 dp) from the top, 8 dp from the
     bottom, 4 dp from the right. -->
{#if !collectionsOpen}
  <NuvioDesktopVerticalScrollbar target={paneElement} top={112} />
{/if}

{#if modal}
  <!-- `DesktopNavigationLayoutBottomSheet` / `NavBarStyleBottomSheet` (`LayoutSettingsPage.kt`). -->
  <NuvioModalBottomSheet
    label={modal === "navLayout" ? t("settings_appearance_desktop_navigation_sheet_title") : navStyleTitle}
    onDismissRequest={closeModal}
  >
    <div class="sheet-list">
      <h3 class="sheet-title">
        {modal === "navLayout" ? t("settings_appearance_desktop_navigation_sheet_title") : navStyleTitle}
      </h3>
      {#if modal === "navLayout"}
        {#each ["Sidebar", "TopBar"] as const as layout, index (layout)}
          {#if index > 0}<div class="sheet-divider"></div>{/if}
          <button type="button" class="sheet-row" onclick={() => chooseNavigationLayout(layout)}>
            <span class="sheet-row-title">{DESKTOP_NAVIGATION_LAYOUT_LABELS[layout]}</span>
            {#if (tokens?.navigationLayout ?? "Sidebar") === layout}
              <span class="sheet-check"><Icon name="check" size={24} /></span>
            {/if}
          </button>
        {/each}
      {:else}
        {#each DESKTOP_NAV_BAR_STYLES as style, index (style)}
          {#if index > 0}<div class="sheet-divider"></div>{/if}
          <button type="button" class="sheet-row" onclick={() => chooseNavBarStyle(style)}>
            <span class="sheet-row-title">{NAV_BAR_STYLE_LABELS[style]}</span>
            {#if (tokens?.navBarStyle ?? "adaptive") === style}
              <span class="sheet-check"><Icon name="check" size={24} /></span>
            {/if}
          </button>
        {/each}
      {/if}
    </div>
  </NuvioModalBottomSheet>
{/if}

</div>

<style>
  /* Page components render inside `.settings-root`, so the shared settings styles reach them. */
  .settings-root {
    display: contents;
  }

  .collections-route {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: flex;
    flex-direction: column;
    height: 100vh;
    box-sizing: border-box;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
  }

  .collections-header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex: none;
    width: 100%;
    box-sizing: border-box;
    padding: 10px 16px 4px;
  }

  .collections-leading {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .collections-back {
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

  :root:not([data-nav-active="true"]) .collections-back:hover {
    background: rgb(245 247 248 / 8%);
  }

  .collections-leading h1 {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .collections-actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .collections-action {
    display: grid;
    place-items: center;
    flex: none;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text-muted);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .collections-action:hover {
    background: rgb(245 247 248 / 8%);
  }

  .collections-import-field {
    width: 100%;
    min-height: 160px;
    box-sizing: border-box;
    resize: vertical;
    padding: 12px 14px;
    border: 1px solid var(--nuvio-outline, rgb(255 255 255 / 20%));
    border-radius: 14px;
    background: var(--nuvio-surface-variant, rgb(255 255 255 / 6%));
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(21px * var(--nuvio-font-scale));
  }

  .collections-import-error {
    margin: 0;
    color: var(--nuvio-error, #ff6b6b);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  .collections-pane {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .collections-inner {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 8px 16px 24px;
  }

  /* `CollectionManagementScreen` is a `NuvioScreen`: `listGap` 12 dp under the sticky header and
     `screenBottom` 18 dp (LXV-33). */
  .collections-inner:not(.editor-open) {
    padding: 12px 16px 18px;
  }

  .settings-root :global {
    /*
     * `TabletSettingsScreen`: the sidebar and the content pane fill the window from y = 0 and both
     * start at `topOffset` (112 dp with either navigation); the top bar is an overlay above them.
     */
    .settings-screen {
      display: grid;
      grid-template-columns: 280px minmax(0, 1fr);
      height: 100vh;
    }

    /* `topOffset = topChromePadding ?: max(statusBar + 24, 48) + 64` = 112 dp on desktop. */
    .settings-sidebar {
      height: 100vh;
      overflow-y: auto;
      padding-top: 112px;
      background: var(--nuvio-surface);
    }

    .settings-sidebar h1 {
      margin: 0;
      padding: 0 24px 20px;
      color: var(--nuvio-text);
      font-size: calc(38px * var(--nuvio-font-scale));
      line-height: calc(42px * var(--nuvio-font-scale));
      font-weight: 700;
      letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
    }

    /* `HorizontalDivider(color = outlineVariant)`: Material's dark default, 1 dp. */
    .sidebar-divider {
      height: 1px;
      background: #49454f;
    }

    .category-list {
      display: flex;
      flex-direction: column;
      padding-top: 10px;
    }

    .category {
      display: flex;
      align-items: center;
      gap: 12px;
      margin: 2px 12px;
      padding: 12px 16px;
      border: 0;
      border-radius: 10px;
      background: transparent;
      color: var(--nuvio-text-muted);
      font: inherit;
      font-size: calc(15px * var(--nuvio-font-scale));
      line-height: calc(22px * var(--nuvio-font-scale));
      font-weight: 500;
      text-align: left;
      cursor: pointer;
    }

    .category.selected {
      background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
      color: var(--nuvio-text);
      font-weight: 600;
    }

    .category:focus-visible {
      outline: 3px solid var(--nuvio-focus-ring);
      outline-offset: -3px;
    }

    .category-icon {
      display: grid;
      place-items: center;
      width: 32px;
      height: 32px;
      flex: 0 0 auto;
      border-radius: 8px;
      color: inherit;
    }

    .category.selected .category-icon {
      background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
      color: var(--nuvio-accent);
    }

    .settings-pane {
      height: 100vh;
      overflow-y: auto;
      background: var(--nuvio-bg);
    }

    .pane-inner {
      display: flex;
      flex-direction: column;
      gap: 18px;
      padding: 112px 40px 40px;
    }

    .page-header {
      display: flex;
      align-items: center;
      gap: 12px;
    }

    .page-header h2 {
      margin: 0;
      color: var(--nuvio-text);
      font-size: calc(26px * var(--nuvio-font-scale));
      line-height: calc(30px * var(--nuvio-font-scale));
      font-weight: 600;
      letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    }

    .back {
      display: grid;
      place-items: center;
      width: 36px;
      height: 36px;
      padding: 0;
      border: 0;
      border-radius: 12px;
      /* `NuvioBackButton` drops its `containerColor` on desktop unless `showContainerOnDesktop`
         is set, which `TabletPageHeader` does not do (LXV-30). */
      background: transparent;
      color: var(--nuvio-text);
      cursor: pointer;
    }

    :root:not([data-nav-active="true"]) .back:hover {
      background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
    }

    .settings-section {
      display: flex;
      flex-direction: column;
      gap: 12px;
    }

    .section-label {
      margin: 0;
      padding: 0 24px;
      color: var(--nuvio-text-muted);
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(14px * var(--nuvio-font-scale));
      font-weight: 700;
      letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    }

    /* `AddonsPageHeader` uses the bare `NuvioSectionLabel`, without the card-radius inset. */
    .section-label.bare {
      padding: 0;
    }

    .section-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
    }

    .section-head .section-label {
      padding: 0 24px;
    }

    .action {
      border: 0;
      background: transparent;
      color: var(--nuvio-accent);
      font: inherit;
      font-size: calc(16px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
      font-weight: 600;
      cursor: pointer;
    }

    .group {
      position: relative;
      border: 0.5px solid var(--nuvio-border-subtle);
      border-radius: 24px;
      background: var(--nuvio-surface);
      overflow: hidden;
    }

    .divider {
      height: 0.5px;
      margin-left: 78px;
      background: var(--nuvio-border-subtle);
    }

    /* WebKitGTK snaps a 0.5 px tall box to 0 or 1 device pixel depending on where it lands, so
       some group dividers vanished. A hairline border always paints one device pixel, like
       Compose's antialiased `borders.hairline` (LXV-25). */
    :root[data-platform="linux"] & .divider {
      height: 0;
      border-top: 0.5px solid var(--nuvio-border-subtle);
      background: none;
    }

    /* `settingsFooterContent` (tablet): 20 dp padding, 30 dp wordmark, 10 dp, bodySmall lines. */
    .settings-footer {
      display: flex;
      flex-direction: column;
      align-items: center;
      padding: 20px;
    }

    /* The 10 dp `Spacer` under the wordmark; the rule had targeted a class the wordmark never had,
       so the credits sat 14 px closer than in the official app (WIN-05). */
    .settings-footer > .member-wordmark {
      margin-bottom: 10px;
    }

    .settings-footer p {
      margin: 0;
      color: var(--nuvio-text-muted);
      font-family: system-ui, sans-serif;
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(16px * var(--nuvio-font-scale));
      letter-spacing: calc(0.4px * var(--nuvio-font-scale));
      text-align: center;
    }

    /* ---- Appearance theme picker (AppearanceThemePicker.kt) ---- */

    .theme-picker {
      display: grid;
      grid-template-columns: repeat(var(--theme-columns, 4), minmax(0, 1fr));
      gap: 16px;
      padding: 18px 20px;
    }

    .theme-chip {
      display: flex;
      flex-direction: column;
      align-items: center;
      padding: 8px 4px;
      border: 0;
      border-radius: 12px;
      background: transparent;
      color: inherit;
      font: inherit;
      cursor: pointer;
    }

    .theme-chip:focus-visible {
      outline: 2px solid var(--nuvio-focus-ring);
      outline-offset: 2px;
    }

    .theme-ring {
      display: grid;
      place-items: center;
      width: 56px;
      height: 56px;
      border: 2px solid transparent;
      border-radius: 50%;
    }

    .theme-swatch {
      display: grid;
      place-items: center;
      width: 44px;
      height: 44px;
      border-radius: 50%;
    }

    .theme-swatch-icon {
      display: grid;
      place-items: center;
    }

    .theme-label {
      margin-top: 6px;
      color: var(--nuvio-text-secondary);
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(14px * var(--nuvio-font-scale));
      font-weight: 500;
      letter-spacing: calc(0.8px * var(--nuvio-font-scale));
      text-align: center;
      overflow: hidden;
      display: -webkit-box;
      -webkit-line-clamp: 2;
      line-clamp: 2;
      -webkit-box-orient: vertical;
      word-break: break-word;
    }

    .theme-label.selected {
      color: var(--nuvio-text);
      font-weight: 600;
    }

    /* ---- Poster Card Style (PosterCustomizationSettingsPage.kt) ---- */

    .poster-controls {
      display: flex;
      flex-direction: column;
      gap: 14px;
      padding: 18px 20px;
    }

    .hint {
      margin: 0;
      color: var(--nuvio-text-muted);
      font-size: calc(14px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
    }

    .preview-title {
      color: var(--nuvio-text);
      font-size: calc(15px * var(--nuvio-font-scale));
      line-height: calc(22px * var(--nuvio-font-scale));
      font-weight: 600;
    }

    .poster-preview {
      display: flex;
      align-items: flex-start;
      gap: 14px;
    }

    .poster-preview-frame {
      width: 140px;
      height: 210px;
      flex: 0 0 auto;
    }

    .poster-preview-card {
      background: color-mix(in srgb, var(--nuvio-surface-card) 45%, transparent);
      border: 1px solid #49454f;
      transition:
        width 280ms ease,
        height 280ms ease,
        border-radius 220ms ease;
    }

    .poster-preview-meta {
      display: flex;
      flex-direction: column;
      gap: 4px;
      color: var(--nuvio-text);
      font-size: calc(14px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
    }

    .poster-preview-meta .muted {
      color: var(--nuvio-text-muted);
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(16px * var(--nuvio-font-scale));
    }

    /* `outlineVariant` at 50 %. */
    .preview-divider {
      height: 1px;
      background: rgb(73 69 79 / 50%);
    }

    .option-row {
      display: flex;
      flex-direction: column;
      gap: 8px;
    }

    .option-title {
      color: var(--nuvio-text);
      font-size: calc(15px * var(--nuvio-font-scale));
      line-height: calc(22px * var(--nuvio-font-scale));
      font-weight: 600;
    }

    .chips {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
    }

    /* Material 3 `FilterChip` with `primaryContainer` = palette.focusBackground. */
    .chip {
      height: 32px;
      padding: 0 14px;
      border: 1px solid #49454f;
      border-radius: 8px;
      background: transparent;
      color: var(--nuvio-text-muted);
      font: inherit;
      font-size: calc(14px * var(--nuvio-font-scale));
      line-height: calc(18px * var(--nuvio-font-scale));
      font-weight: 600;
      cursor: pointer;
    }

    .chip.selected {
      border-color: transparent;
      background: var(--nuvio-focus-bg);
      color: var(--nuvio-text);
    }

    .chip:focus-visible {
      outline: 2px solid var(--nuvio-focus-ring);
      outline-offset: 2px;
    }

    /* ---- Shared controls (Home Layout, Advanced) ---- */

    /* `NuvioDragHandle`: a Material 3 `IconButton` (40 dp state layer in a 48 dp target) with the
       Menu icon in textMuted; hover lays the tint over it at 8 %. */
    .drag {
      display: grid;
      place-items: center;
      width: 48px;
      height: 48px;
      padding: 4px;
      border: 0;
      border-radius: 50%;
      background: transparent;
      background-clip: content-box;
      color: var(--nuvio-text-muted);
      cursor: grab;
      touch-action: none;
    }

    .drag:active {
      cursor: grabbing;
    }

    :root:not([data-nav-active="true"]) .drag:hover {
      background-color: color-mix(in srgb, currentColor 8%, transparent);
    }

    /* `HomescreenCatalogRow`'s Material 3 `Switch`: onAccent / accent checked, textMuted thumb on a
       `borderDefault` track (and its default 2 dp `outline` border, the same colour) unchecked. */
    .inline-switch {
      position: relative;
      flex: 0 0 auto;
      width: 52px;
      height: 32px;
      padding: 0;
      border: 0;
      border-radius: 16px;
      background: var(--nuvio-border);
      cursor: pointer;
      transition: background 150ms ease;
    }

    .inline-switch.on {
      background: var(--nuvio-accent);
    }

    .inline-thumb {
      position: absolute;
      top: 8px;
      left: 8px;
      width: 16px;
      height: 16px;
      border-radius: 50%;
      background: var(--nuvio-text-muted);
      transition:
        width 150ms ease,
        height 150ms ease,
        top 150ms ease,
        left 150ms ease,
        background 150ms ease;
    }

    .inline-switch.on .inline-thumb {
      top: 4px;
      left: 24px;
      width: 24px;
      height: 24px;
      background: var(--nuvio-on-accent);
    }

    .inline-switch:focus-visible {
      outline: 2px solid var(--nuvio-focus-ring);
      outline-offset: 2px;
    }

    .secondary {
      border: 1px solid var(--nuvio-border);
      background: transparent;
      color: var(--nuvio-text-secondary);
      border-radius: 8px;
      padding: 6px 10px;
      font: inherit;
      font-size: calc(12px * var(--nuvio-font-scale));
      cursor: pointer;
    }

    :root:not([data-nav-active="true"]) .secondary:hover {
      color: var(--nuvio-text);
      background: var(--nuvio-overlay-hover);
    }

    .error-text {
      margin: 0;
      color: var(--nuvio-danger);
      font-size: calc(13px * var(--nuvio-font-scale));
    }

    /* ---- Home Layout (`HomescreenSettingsPage.kt`) ---- */

    /* `HomescreenSummaryCard`: 16 dp padding, 6 dp apart; titleMedium, bodyMedium and bodySmall. */
    .layout-summary {
      display: flex;
      flex-direction: column;
      gap: 6px;
      padding: 16px;
    }

    .layout-summary h3 {
      margin: 0;
      color: var(--nuvio-text);
      font-size: calc(16px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
      font-weight: 600;
    }

    .layout-summary p {
      margin: 0;
      color: var(--nuvio-text-muted);
      font-size: calc(14px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
    }

    .layout-summary span {
      color: var(--nuvio-text-muted);
      font-family: system-ui, sans-serif;
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(16px * var(--nuvio-font-scale));
      letter-spacing: calc(0.4px * var(--nuvio-font-scale));
    }

    /* `HeroSourcesDropdown` header row: 16 × 14 dp, bodyLarge Medium count, bodySmall names. */
    .hero-sources-toggle {
      display: flex;
      align-items: flex-start;
      justify-content: space-between;
      width: 100%;
      padding: 14px 16px;
      border: 0;
      background: transparent;
      color: inherit;
      font: inherit;
      text-align: left;
      cursor: pointer;
    }

    .hero-sources-copy {
      display: flex;
      flex: 1;
      flex-direction: column;
      gap: 4px;
      min-width: 0;
    }

    .hero-sources-copy strong {
      color: var(--nuvio-text);
      font-size: calc(15px * var(--nuvio-font-scale));
      line-height: calc(22px * var(--nuvio-font-scale));
      font-weight: 500;
    }

    .hero-sources-copy span {
      color: var(--nuvio-text-muted);
      font-family: system-ui, sans-serif;
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(16px * var(--nuvio-font-scale));
      letter-spacing: calc(0.4px * var(--nuvio-font-scale));
    }

    .hero-sources-arrow {
      flex: none;
      width: 24px;
      height: 24px;
      fill: var(--nuvio-text-muted);
    }

    /* `HomescreenCatalogRow` (tablet): 20 × 18 dp, the whole row toggles the title editor. */
    .home-row {
      padding: 18px 20px;
    }

    :root:not([data-nav-active="true"]) .home-row:hover {
      background: var(--nuvio-overlay-hover);
    }

    .home-row.drag-over {
      outline: 2px dashed var(--nuvio-accent);
      outline-offset: -2px;
    }

    .home-row-head {
      display: flex;
      align-items: flex-start;
      gap: 12px;
      cursor: pointer;
    }

    .home-row-head:focus-visible {
      outline: 2px solid var(--nuvio-focus-ring);
      outline-offset: 4px;
      border-radius: 12px;
    }

    .home-row-text {
      flex: 1;
      min-width: 0;
    }

    /* `weight(1f).padding(end = 12.dp).widthIn(max = 560.dp)`: the switch and handle sit at the
       row's end. The cap has no effect after `weight(1f)`, which fixes the width (LXV-23). */
    .home-row-text {
      padding-right: 12px;
    }

    .home-row-text h4 {
      margin: 0;
      overflow: hidden;
      color: var(--nuvio-text);
      font-size: calc(15px * var(--nuvio-font-scale));
      line-height: calc(22px * var(--nuvio-font-scale));
      font-weight: 600;
      display: -webkit-box;
      -webkit-line-clamp: 2;
      line-clamp: 2;
      -webkit-box-orient: vertical;
    }

    .home-row-text p {
      margin: 4px 0 0;
      color: var(--nuvio-text-muted);
      font-size: calc(14px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
    }

    /* bodySmall (default font, 0.4 sp). */
    .home-row-text span {
      display: block;
      margin-top: 4px;
      color: var(--nuvio-text-muted);
      font-family: system-ui, sans-serif;
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(16px * var(--nuvio-font-scale));
      letter-spacing: calc(0.4px * var(--nuvio-font-scale));
    }

    .home-row-actions {
      display: flex;
      align-items: center;
      gap: 8px;
    }

    .home-row-actions .inline-switch {
      margin-left: 0;
    }

    /* `OutlinedTextField` with the "Display Name" label on its outline: 56 dp, 4 dp corners,
       surface, borderDefault at 52 %, borderFocus at 75 % (2 dp) when focused. */
    .home-title-field {
      position: relative;
      display: block;
      margin-top: 12px;
    }

    .home-title-label {
      position: absolute;
      top: -8px;
      left: 12px;
      padding: 0 4px;
      background: var(--nuvio-surface);
      color: var(--nuvio-text-muted);
      font-size: calc(12px * var(--nuvio-font-scale));
      line-height: calc(16px * var(--nuvio-font-scale));
    }

    .home-title-field:focus-within .home-title-label {
      color: color-mix(in srgb, var(--nuvio-focus-ring) 75%, transparent);
    }

    .home-title-field input {
      width: 100%;
      height: 56px;
      border: 1px solid rgb(37 42 42 / 52%);
      border-radius: 4px;
      background: var(--nuvio-surface);
      color: var(--nuvio-text);
      padding: 0 16px;
      font: inherit;
      font-size: calc(15px * var(--nuvio-font-scale));
      line-height: calc(22px * var(--nuvio-font-scale));
      outline: none;
    }

    .home-title-field input:focus {
      border: 2px solid color-mix(in srgb, var(--nuvio-focus-ring) 75%, transparent);
      padding: 0 15px;
    }

    .harness {
      display: flex;
      flex-direction: column;
      align-items: flex-start;
      gap: 14px;
      padding: 18px 20px;
    }

    .import-actions {
      display: flex;
      align-items: center;
      gap: 8px;
    }

    .secondary:disabled {
      opacity: 0.5;
      cursor: not-allowed;
    }

    .diagnostics {
      display: grid;
      grid-template-columns: 160px 1fr;
      gap: 6px 12px;
      margin: 0;
      padding: 18px 20px;
      font-size: calc(14px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
    }

    .diagnostics dt {
      color: var(--nuvio-text-muted);
    }

    .diagnostics dd {
      margin: 0;
      color: var(--nuvio-text);
    }

    .path {
      font-family: var(--nuvio-font-mono, ui-monospace, monospace);
      font-size: calc(12px * var(--nuvio-font-scale));
      word-break: break-all;
    }

    /* ---- Bottom sheet lists (`LayoutSettingsPage.kt`) ---- */

    /* A `LazyColumn` with 16 dp below; the title is titleLarge SemiBold in onSurface, 16 × 14 dp. */
    .sheet-list {
      display: flex;
      flex-direction: column;
      min-height: 0;
      padding-bottom: 16px;
      overflow-y: auto;
    }

    .sheet-title {
      margin: 0;
      padding: 14px 16px;
      color: var(--nuvio-text);
      font-size: calc(18px * var(--nuvio-font-scale));
      line-height: calc(24px * var(--nuvio-font-scale));
      font-weight: 600;
    }

    /* `NuvioBottomSheetDivider`: 0.5 dp `borderDefault`, inset by `screenHorizontal` 16 dp. */
    .sheet-divider {
      flex: 0 0 auto;
      height: 0.5px;
      margin: 0 16px;
      background: var(--nuvio-border);
    }

    /* `NuvioBottomSheetActionRow`: 8 dp side inset, at least 56 dp, a 12 dp-radius clickable with
       8 dp padding and 14 dp gaps; bodyLarge title on one line, the trailing primary check. */
    .sheet-row {
      display: flex;
      align-items: center;
      gap: 14px;
      min-height: 56px;
      margin: 0 8px;
      padding: 8px;
      border: 0;
      border-radius: 12px;
      background: transparent;
      color: var(--nuvio-text);
      font: inherit;
      text-align: left;
      cursor: pointer;
    }

    :root:not([data-nav-active="true"]) .sheet-row:hover {
      background: rgb(245 247 248 / 8%);
    }

    .sheet-row:focus-visible {
      outline: 2px solid var(--nuvio-focus-ring);
      outline-offset: 0;
    }

    .sheet-row-title {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      font-size: calc(15px * var(--nuvio-font-scale));
      line-height: calc(22px * var(--nuvio-font-scale));
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .sheet-check {
      display: flex;
      color: var(--nuvio-accent);
    }
  }

  /* `SettingsSearchField`: an `OutlinedTextField` (56 dp) with `Radius.xl` (16 dp) corners,
     `surfaceCard` container, 1 dp `borderDefault` / 2 dp `borderFocus` outline, the leading
     icon 12 dp in and the text at 52 dp (LXV-20). */
  .settings-search-field {
    display: flex;
    align-items: center;
    gap: 16px;
    height: 56px;
    /* No margin: the next list item follows after the settings list's own spacing, as in the
       official app (a 4 px margin left the first group 4 px low, WIN-06). The outline is drawn
       inside the field in Compose, so the padding gives way to it and the leading icon stays
       12 dp in; the 1 dp outline paints Compose's device pixel count on Linux and Windows
       (LXV-28, WIN-02). */
    padding: 0 calc(12px - var(--nuvio-border-1dp, 1px));
    border: var(--nuvio-border-1dp, 1px) solid var(--nuvio-border, rgb(73 69 79 / 42%));
    border-radius: 16px;
    background: var(--nuvio-surface-card);
  }

  .settings-search-field.revealing {
    animation: settings-search-reveal 240ms cubic-bezier(0.2, 0, 0, 1);
  }

  .settings-search-field:focus-within {
    border: 2px solid var(--nuvio-focus-ring);
    padding: 0 10px;
  }

  .search-leading {
    display: flex;
    flex: none;
    color: var(--nuvio-text-muted);
  }

  .settings-search-field input {
    flex: 1 1 auto;
    min-width: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .settings-search-field input::placeholder {
    color: var(--nuvio-text-muted);
  }

  .search-clear {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    margin-right: -12px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text-muted);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .search-clear:hover,
  .search-clear:focus-visible {
    background: var(--nuvio-overlay-hover);
  }

  .settings-search-empty {
    margin: 0;
    padding: 18px 20px;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  @keyframes settings-search-reveal {
    from {
      opacity: 0;
      transform: translateY(-14px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
</style>
