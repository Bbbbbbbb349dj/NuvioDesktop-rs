import type { IconName } from "./icons";
import { t as translate } from "./i18n.svelte";
import { APP_FEATURE_POLICY } from "./appFeaturePolicy";

// Port of `SettingsSearch.kt` (`settingsSearchEntries`, `settingsSearchResults`) for the desktop
// build: `isTablet=true`, `isDesktop=true`, `isIos=false`, plugins/supporters/p2p enabled,
// notifications/accountDeletion/externalPlayer/liquidGlass/posterNavigationMotion disabled.

export type SettingsPageId =
  | "root"
  | "account"
  | "appearance"
  | "layout"
  | "homeLayout"
  | "catalogs"
  | "collections"
  | "continueWatching"
  | "poster"
  | "hoverPreview"
  | "streams"
  | "metaScreen"
  | "contentDiscovery"
  | "addons"
  | "plugins"
  | "mediaServers"
  | "mediaServer"
  | "playback"
  | "playbackPlayer"
  | "playbackStreamSelection"
  | "playbackUpNext"
  | "playbackSkipSegments"
  | "playbackInterface"
  | "playbackAudio"
  | "playbackSubtitles"
  | "playbackVideo"
  | "playbackBuffer"
  | "playbackP2p"
  | "integrations"
  | "debrid"
  | "usenet"
  | "usenetSorting"
  | "usenetDiagnostics"
  | "usenetStats"
  | "tmdb"
  | "mdblistRatings"
  | "tracking"
  | "notifications"
  | "advanced"
  | "about"
  | "supporters"
  | "licenses";

export type SettingsSearchTarget =
  | { type: "page"; page: SettingsPageId }
  | { type: "switchProfile" }
  | { type: "collections" };

export interface SettingsSearchEntry {
  key: string;
  title: string;
  description: string;
  page: string;
  section: string;
  category: string;
  icon: IconName;
  target: SettingsSearchTarget;
  searchableText: string;
  contextLabel: string;
}

const PAGE_TITLE_RES: Partial<Record<SettingsPageId, string>> = {
  root: "compose_settings_page_root",
  account: "compose_settings_page_account",
  appearance: "settings_appearance_title",
  layout: "compose_settings_page_layout",
  homeLayout: "compose_settings_page_homescreen",
  catalogs: "compose_settings_page_catalogs",
  collections: "collections_header",
  continueWatching: "compose_settings_page_continue_watching",
  poster: "compose_settings_page_poster_customization",
  hoverPreview: "compose_settings_page_hover_preview",
  streams: "compose_settings_page_streams",
  metaScreen: "compose_settings_page_meta_screen",
  contentDiscovery: "compose_settings_page_content_discovery",
  addons: "compose_settings_page_addons",
  plugins: "compose_settings_page_plugins",
  mediaServers: "compose_settings_page_media_servers",
  mediaServer: "compose_settings_page_media_server",
  playback: "compose_settings_page_playback",
  playbackPlayer: "settings_playback_page_player",
  playbackStreamSelection: "settings_playback_page_stream_selection",
  playbackUpNext: "settings_playback_page_up_next",
  playbackSkipSegments: "settings_playback_page_skip",
  playbackInterface: "settings_playback_page_interface",
  playbackAudio: "settings_playback_page_audio",
  playbackSubtitles: "settings_playback_page_subtitles",
  playbackVideo: "settings_playback_page_video",
  playbackBuffer: "settings_playback_page_buffer",
  playbackP2p: "settings_playback_page_p2p",
  integrations: "compose_settings_page_integrations",
  debrid: "compose_settings_page_debrid",
  usenet: "compose_settings_page_usenet",
  usenetSorting: "compose_settings_page_usenet_sorting",
  usenetDiagnostics: "compose_settings_page_usenet_diagnostics",
  usenetStats: "compose_settings_page_usenet_stats",
  tmdb: "compose_settings_page_tmdb_enrichment",
  mdblistRatings: "compose_settings_page_mdblist_ratings",
  tracking: "compose_settings_page_tracking",
  notifications: "compose_settings_page_notifications",
  advanced: "compose_settings_page_advanced",
  about: "compose_settings_category_about",
  supporters: "compose_settings_page_supporters_contributors",
  licenses: "compose_settings_page_licenses_attributions",
};

export function settingsPageTitle(page: SettingsPageId): string {
  const resource = PAGE_TITLE_RES[page] ?? page;
  return translate(resource);
}

const PAGE_ICON: Partial<Record<SettingsPageId, IconName>> = {
  root: "settings",
  account: "person",
  appearance: "palette",
  layout: "grid",
  homeLayout: "dashboard",
  catalogs: "grid",
  collections: "style",
  continueWatching: "history",
  poster: "roundedCorner",
  hoverPreview: "style",
  streams: "viewList",
  metaScreen: "description",
  contentDiscovery: "explore",
  addons: "extension",
  plugins: "power",
  mediaServers: "dns",
  mediaServer: "dns",
  playback: "play",
  playbackPlayer: "smartDisplay",
  playbackStreamSelection: "playlistPlay",
  playbackUpNext: "queuePlayNext",
  playbackSkipSegments: "fastForward",
  playbackInterface: "layers",
  playbackAudio: "volumeUp",
  playbackSubtitles: "subtitles",
  playbackVideo: "videoSettings",
  playbackBuffer: "networkCheck",
  playbackP2p: "hub",
  integrations: "link",
  debrid: "link",
  usenet: "dns",
  usenetSorting: "dns",
  usenetDiagnostics: "dns",
  usenetStats: "dns",
  tmdb: "link",
  mdblistRatings: "link",
  tracking: "sync",
  notifications: "notifications",
  advanced: "build",
  about: "info",
  supporters: "favorite",
  licenses: "info",
};

const PAGE_CATEGORY: Partial<Record<SettingsPageId, string>> = {
  root: "look",
  account: "you",
  appearance: "look",
  layout: "look",
  homeLayout: "look",
  catalogs: "look",
  collections: "look",
  continueWatching: "look",
  poster: "look",
  hoverPreview: "look",
  streams: "look",
  metaScreen: "look",
  contentDiscovery: "watch",
  addons: "watch",
  plugins: "watch",
  mediaServers: "watch",
  mediaServer: "watch",
  playback: "watch",
  playbackPlayer: "watch",
  playbackStreamSelection: "watch",
  playbackUpNext: "watch",
  playbackSkipSegments: "watch",
  playbackInterface: "watch",
  playbackAudio: "watch",
  playbackSubtitles: "watch",
  playbackVideo: "watch",
  playbackBuffer: "watch",
  playbackP2p: "watch",
  integrations: "services",
  debrid: "services",
  usenet: "services",
  usenetSorting: "watch",
  usenetDiagnostics: "watch",
  usenetStats: "watch",
  tmdb: "services",
  mdblistRatings: "services",
  tracking: "services",
  notifications: "system",
  advanced: "system",
  about: "system",
  supporters: "system",
  licenses: "system",
};

function t(resource: string): string {
  return translate(resource);
}

function pageTitle(page: SettingsPageId): string {
  return t(PAGE_TITLE_RES[page] ?? resourceForPage(page));
}

function resourceForPage(page: SettingsPageId): string {
  return PAGE_TITLE_RES[page] ?? "";
}

const CATEGORY_LABEL: Record<string, string> = {
  you: "settings_group_you",
  look: "settings_group_look",
  watch: "settings_group_watch",
  services: "settings_group_services",
  system: "settings_group_system",
};

function categoryLabel(category: string): string {
  return t(CATEGORY_LABEL[category] ?? "settings_group_look");
}

function makeEntry(
  key: string,
  title: string,
  description: string,
  page: string,
  section: string,
  icon: IconName,
  target: SettingsSearchTarget,
  categoryKey: string,
): SettingsSearchEntry {
  const category = categoryLabel(categoryKey);
  const searchableText = [title, description, page, section, category].join(" ").toLowerCase();
  const contextLabel = [page, section].filter((part) => part.trim()).filter((part, i, all) => all.indexOf(part) === i).join(" - ");
  return { key, title, description, page, section, category, icon, target, searchableText, contextLabel };
}

export function settingsSearchEntries(options: {
  switchProfileAvailable: boolean;
  /** `UsenetRepository.isSupported` (`usenetSupported()`). */
  usenetSupported: boolean;
  /** `DesktopTraySettings.isSupported`. */
  closeToTraySupported: boolean;
  /** Port-only: false in local mode (no account service), where the page has no Sign Out. */
  signOutAvailable: boolean;
}): SettingsSearchEntry[] {
  const entries: SettingsSearchEntry[] = [];

  function addPage(page: SettingsPageId, key: string, title: string, description: string): void {
    entries.push(
      makeEntry(
        key,
        title,
        description,
        title,
        "",
        PAGE_ICON[page] ?? "info",
        { type: "page", page },
        PAGE_CATEGORY[page] ?? "look",
      ),
    );
  }

  function addRow(
    page: SettingsPageId,
    key: string,
    title: string,
    description: string,
    pageLabel: string,
    section: string,
  ): void {
    const isPlaybackChild = page.startsWith("playback") && page !== "playback";
    entries.push(
      makeEntry(
        key,
        title,
        description,
        isPlaybackChild ? pageTitle("playback") : pageLabel,
        isPlaybackChild ? pageTitle(page) : section,
        PAGE_ICON[page] ?? "info",
        { type: "page", page },
        PAGE_CATEGORY[page] ?? "look",
      ),
    );
  }

  function add(
    key: string,
    title: string,
    description: string,
    page: string,
    section: string,
    icon: IconName,
    target: SettingsSearchTarget,
    categoryKey: string,
  ): void {
    entries.push(makeEntry(key, title, description, page, section, icon, target, categoryKey));
  }

  if (options.switchProfileAvailable) {
    add(
      "switch-profile",
      t("compose_settings_root_switch_profile_title"),
      t("compose_settings_root_switch_profile_description"),
      pageTitle("account"),
      t("compose_settings_root_account_section"),
      "people",
      { type: "switchProfile" },
      "you",
    );
  }

  addPage("account", "account", pageTitle("account"), t("compose_settings_root_account_description"));
  addPage("tracking", "tracking", pageTitle("tracking"), t("compose_settings_root_tracking_description"));
  addPage("appearance", "appearance", pageTitle("appearance"), t("settings_appearance_description"));
  addPage("layout", "layout", pageTitle("layout"), t("compose_settings_root_layout_description"));
  addPage("about", "about", pageTitle("about"), t("compose_settings_root_about_description"));

  const playbackSections: { page: SettingsPageId; name: string; descriptionRes: string }[] = [
    { page: "playbackPlayer", name: "Player", descriptionRes: "settings_playback_page_player_description" },
    {
      page: "playbackStreamSelection",
      name: "StreamSelection",
      descriptionRes: "settings_playback_page_stream_selection_description",
    },
    { page: "playbackUpNext", name: "UpNext", descriptionRes: "settings_playback_page_up_next_description" },
    {
      page: "playbackSkipSegments",
      name: "SkipSegments",
      descriptionRes: "settings_playback_page_skip_description",
    },
    {
      page: "playbackInterface",
      name: "Interface",
      descriptionRes: "settings_playback_page_interface_description",
    },
    { page: "playbackAudio", name: "Audio", descriptionRes: "settings_playback_page_audio_description" },
    {
      page: "playbackSubtitles",
      name: "Subtitles",
      descriptionRes: "settings_playback_page_subtitles_description",
    },
    { page: "playbackVideo", name: "Video", descriptionRes: "settings_playback_page_video_description" },
    ...(APP_FEATURE_POLICY.p2pEnabled
      ? [{ page: "playbackP2p" as SettingsPageId, name: "P2p", descriptionRes: "settings_playback_page_p2p_description" }]
      : []),
  ];
  for (const section of playbackSections) {
    addRow(
      section.page,
      `playback-page-${section.name}`,
      pageTitle(section.page),
      t(section.descriptionRes),
      pageTitle("playback"),
      pageTitle(section.page),
    );
  }

  addPage("advanced", "advanced", pageTitle("advanced"), t("compose_settings_root_advanced_description"));
  addPage(
    "contentDiscovery",
    "content-discovery",
    pageTitle("contentDiscovery"),
    t("compose_settings_root_content_discovery_description"),
  );
  addRow(
    "contentDiscovery",
    "recent-searches",
    t("settings_content_discovery_recent_searches"),
    t("settings_content_discovery_recent_searches_description"),
    pageTitle("contentDiscovery"),
    t("settings_content_discovery_section_search"),
  );
  addPage("playback", "playback", pageTitle("playback"), t("settings_playback_subtitle"));
  addPage("streams", "streams", pageTitle("streams"), t("compose_settings_root_streams_description"));
  addPage(
    "integrations",
    "integrations",
    pageTitle("integrations"),
    t("compose_settings_root_integrations_description"),
  );
  if (APP_FEATURE_POLICY.notificationsEnabled) {
    addPage("notifications", "notifications", pageTitle("notifications"), t("compose_settings_root_notifications_description"));
  }
  if (APP_FEATURE_POLICY.supportersContributorsPageEnabled) {
    addPage(
      "supporters",
      "supporters",
      pageTitle("supporters"),
      t("about_supporters_contributors_subtitle"),
    );
  }
  addPage(
    "licenses",
    "licenses-attributions",
    pageTitle("licenses"),
    t("about_licenses_attributions_subtitle"),
  );

  for (const row of [
    ["nuvio-license", "settings_licenses_attributions_nuvio_title", "settings_licenses_attributions_nuvio_license"],
    ["tmdb-attribution", "settings_licenses_attributions_tmdb_title", "settings_licenses_attributions_tmdb_body"],
    ["trakt-attribution", "settings_licenses_attributions_trakt_title", "settings_licenses_attributions_trakt_body"],
    ["simkl-attribution", "settings_licenses_attributions_simkl_title", "settings_licenses_attributions_simkl_body"],
    ["premiumize-attribution", "settings_licenses_attributions_premiumize_title", "settings_licenses_attributions_premiumize_body"],
    ["torbox-attribution", "settings_licenses_attributions_torbox_title", "settings_licenses_attributions_torbox_body"],
    ["mdblist-attribution", "settings_licenses_attributions_mdblist_title", "settings_licenses_attributions_mdblist_body"],
    ["introdb-attribution", "settings_licenses_attributions_introdb_title", "settings_licenses_attributions_introdb_body"],
    ["imdb-datasets", "settings_licenses_attributions_imdb_title", "settings_licenses_attributions_imdb_body"],
    ["exoplayer-license", "settings_licenses_attributions_exoplayer_title", "settings_licenses_attributions_exoplayer_license"],
  ] as const) {
    addRow(
      "licenses",
      row[0],
      t(row[1]),
      t(row[2]),
      pageTitle("licenses"),
      t("compose_settings_root_about_section"),
    );
  }

  addRow("account", "account-status", t("settings_account_status"), "", pageTitle("account"), pageTitle("account"));
  if (options.signOutAvailable) {
    addRow("account", "account-sign-out", t("settings_account_sign_out"), "", pageTitle("account"), pageTitle("account"));
  }
  if (APP_FEATURE_POLICY.accountDeletionEnabled) {
    addRow(
      "account",
      "account-delete",
      t("settings_account_delete_account"),
      t("settings_account_delete_account_description"),
      pageTitle("account"),
      pageTitle("account"),
    );
  }
  addRow("appearance", "theme", t("settings_appearance_section_theme"), "", pageTitle("appearance"), t("settings_appearance_section_theme"));
  addRow(
    "appearance",
    "amoled",
    t("settings_appearance_amoled_black"),
    t("settings_appearance_amoled_description"),
    pageTitle("appearance"),
    t("settings_appearance_section_display"),
  );
  addRow(
    "appearance",
    "app-icon",
    t("settings_appearance_app_icon"),
    "",
    pageTitle("appearance"),
    t("settings_appearance_section_display"),
  );
  addRow(
    "layout",
    "navigation-bar",
    t("settings_appearance_nav_bar_style"),
    "",
    pageTitle("layout"),
    t("settings_appearance_nav_bar_style"),
  );
  addRow(
    "appearance",
    "app-language",
    t("settings_appearance_app_language"),
    "",
    pageTitle("appearance"),
    t("settings_appearance_section_display"),
  );
  addRow(
    "advanced",
    "remember-last-profile",
    t("settings_advanced_remember_last_profile"),
    t("settings_advanced_remember_last_profile_description"),
    pageTitle("advanced"),
    t("settings_advanced_section_startup"),
  );
  if (options.closeToTraySupported) {
    addRow(
      "advanced",
      "desktop-close-to-tray",
      t("settings_advanced_close_to_tray"),
      t("settings_advanced_close_to_tray_description"),
      pageTitle("advanced"),
      t("settings_advanced_section_window_behavior"),
    );
  }
  addRow(
    "advanced",
    "controller-input",
    t("settings_advanced_controller_input"),
    t("settings_advanced_controller_input_description"),
    pageTitle("advanced"),
    t("settings_advanced_section_controller"),
  );
  addRow(
    "advanced",
    "controller-sounds",
    t("settings_advanced_controller_sounds"),
    t("settings_advanced_controller_sounds_description"),
    pageTitle("advanced"),
    t("settings_advanced_section_controller"),
  );
  addRow(
    "advanced",
    "clear-cw-cache",
    t("settings_advanced_clear_cw_cache"),
    t("settings_advanced_clear_cw_cache_subtitle"),
    pageTitle("advanced"),
    t("settings_advanced_section_cache"),
  );

  addPage(
    "continueWatching",
    "continue-watching",
    pageTitle("continueWatching"),
    t("settings_appearance_continue_watching_description"),
  );
  addPage(
    "poster",
    "poster-card-style",
    pageTitle("poster"),
    t("settings_appearance_poster_customization_description"),
  );
  addRow(
    "homeLayout",
    "home-background-mode",
    `${t("settings_meta_background_mode_normal")} · ${t("settings_meta_background_mode_cinematic")} · ${t("settings_meta_background_mode_dominant")}`,
    t("settings_homescreen_background_mode_description"),
    pageTitle("homeLayout"),
    t("settings_homescreen_section_hero"),
  );
  addRow(
    "poster",
    "show-library-badge",
    t("settings_poster_show_library_badge"),
    t("settings_appearance_poster_customization_description"),
    pageTitle("poster"),
    t("settings_appearance_section_home"),
  );
  addPage(
    "hoverPreview",
    "hover-preview",
    pageTitle("hoverPreview"),
    t("settings_appearance_hover_preview_description"),
  );
  addPage("addons", "addons", pageTitle("addons"), t("settings_content_discovery_addons_description"));
  addPage(
    "mediaServers",
    "media-servers",
    pageTitle("mediaServers"),
    t("settings_content_discovery_media_servers_description"),
  );
  if (APP_FEATURE_POLICY.pluginsEnabled) {
    addPage("plugins", "plugins", pageTitle("plugins"), t("settings_content_discovery_plugins_description"));
  }
  addPage(
    "homeLayout",
    "home-layout",
    pageTitle("homeLayout"),
    t("settings_content_discovery_homescreen_description"),
  );
  addPage(
    "metaScreen",
    "detail-page",
    pageTitle("metaScreen"),
    t("settings_content_discovery_meta_screen_description"),
  );
  add(
    "catalogs",
    t("compose_settings_page_catalogs"),
    t("settings_content_discovery_catalogs_description"),
    pageTitle("layout"),
    t("settings_content_discovery_section_home"),
    "grid",
    { type: "page", page: "catalogs" },
    "look",
  );
  add(
    "collections",
    t("collections_header"),
    t("settings_content_discovery_collections_description"),
    pageTitle("layout"),
    t("settings_appearance_section_home"),
    "style",
    { type: "collections" },
    "look",
  );

  addRow(
    "streams",
    "stream-addon-logo",
    t("settings_stream_addon_logo_title"),
    t("settings_stream_addon_logo_description"),
    pageTitle("streams"),
    t("settings_stream_display_section"),
  );
  addRow(
    "streams",
    "stream-size-badges",
    t("settings_stream_size_badges_title"),
    t("settings_stream_size_badges_description"),
    pageTitle("streams"),
    t("settings_stream_badges_section"),
  );
  addRow(
    "streams",
    "stream-badge-position",
    t("settings_stream_badge_position_title"),
    t("settings_stream_badge_position_description"),
    pageTitle("streams"),
    t("settings_stream_badges_section"),
  );
  addRow(
    "streams",
    "stream-badge-urls",
    t("settings_stream_badge_urls_title"),
    t("settings_stream_badge_urls_search_description"),
    pageTitle("streams"),
    t("settings_stream_badges_section"),
  );

  const playbackPlayer = t("settings_playback_section_player");
  const playbackSubtitleAudio = t("settings_playback_section_subtitle_audio");
  const playbackStreamSelection = t("settings_playback_section_stream_selection");
  const playbackDecoder = t("settings_playback_section_decoder");
  const playbackSkipSegments = t("settings_playback_section_skip_segments");
  const playbackNextEpisode = t("settings_playback_section_next_episode");

  function addPlaybackRows(
    page: SettingsPageId,
    section: string,
    rows: { key: string; title: string; description?: string; page?: SettingsPageId }[],
  ): void {
    for (const row of rows) {
      addRow(
        row.page ?? page,
        `playback-${row.key}`,
        row.title,
        row.description ?? "",
        pageTitle("playback"),
        section,
      );
    }
  }

  addPlaybackRows("playbackInterface", playbackPlayer, [
    { key: "loading-overlay", title: t("settings_playback_show_loading_overlay"), description: t("settings_playback_show_loading_overlay_description") },
    { key: "pause-overlay", title: t("settings_playback_pause_overlay"), description: t("settings_playback_pause_overlay_description") },
    { key: "exo-chapters", title: t("settings_playback_exo_chapters"), description: t("settings_playback_chapters_description") },
    { key: "chapter-title", title: t("settings_playback_chapter_title"), description: t("settings_playback_chapter_title_description") },
  ]);
  addPlaybackRows("playbackSubtitles", playbackSubtitleAudio, [
    { key: "preferred-audio", title: t("settings_playback_preferred_audio_language"), page: "playbackAudio" },
    { key: "secondary-audio", title: t("settings_playback_secondary_audio_language"), page: "playbackAudio" },
    { key: "subtitle-font", title: t("subtitle_font"), description: t("subtitle_font_import_hint") },
    { key: "subtitle-background-opacity", title: t("subtitle_background_opacity") },
    { key: "subtitle-background-roundness", title: t("subtitle_background_roundness") },
    { key: "subtitle-shadow", title: t("subtitle_shadow"), description: t("subtitle_shadow_description") },
    { key: "preferred-subtitles", title: t("settings_playback_preferred_subtitle_language") },
    { key: "secondary-subtitles", title: t("settings_playback_secondary_subtitle_language") },
  ]);
  addPlaybackRows("playbackStreamSelection", playbackStreamSelection, [
    { key: "reuse-last-link", title: t("settings_playback_reuse_last_link"), description: t("settings_playback_reuse_last_link_description") },
    { key: "last-link-cache", title: t("settings_playback_last_link_cache_duration") },
    { key: "stream-mode", title: t("settings_playback_stream_selection_mode") },
    { key: "regex-pattern", title: t("settings_playback_regex_pattern") },
    { key: "stream-timeout", title: t("settings_playback_stream_timeout"), description: t("settings_playback_stream_timeout_description") },
    { key: "source-scope", title: t("settings_playback_source_scope") },
    { key: "allowed-addons", title: t("settings_playback_allowed_addons") },
    ...(APP_FEATURE_POLICY.pluginsEnabled
      ? [{ key: "allowed-plugins", title: t("settings_playback_allowed_plugins") }]
      : []),
  ]);
  addPlaybackRows("playbackVideo", playbackDecoder, [
    { key: "decoder-priority", title: t("settings_playback_decoder_priority") },
    { key: "remember-audio-delay", title: t("settings_playback_remember_audio_delay"), description: t("settings_playback_remember_audio_delay_description"), page: "playbackAudio" },
    { key: "downmix", title: t("settings_playback_downmix"), description: t("settings_playback_downmix_description"), page: "playbackAudio" },
  ]);
  addPlaybackRows("playbackSkipSegments", playbackSkipSegments, [
    { key: "skip-intro", title: t("settings_playback_skip_intro_outro_recap"), description: t("settings_playback_skip_intro_outro_recap_description") },
    { key: "anime-skip", title: t("settings_playback_anime_skip"), description: t("settings_playback_anime_skip_description") },
    { key: "anime-skip-client", title: t("settings_playback_anime_skip_client_id"), description: t("settings_playback_anime_skip_client_id_description") },
    { key: "intro-submit", title: t("settings_playback_intro_submit_enabled"), description: t("settings_playback_intro_submit_enabled_description") },
    { key: "introdb-key", title: t("settings_playback_introdb_api_key"), description: t("settings_playback_introdb_api_key_description") },
  ]);
  addPlaybackRows("playbackUpNext", playbackNextEpisode, [
    { key: "auto-play-next", title: t("settings_playback_auto_play_next_episode"), description: t("settings_playback_auto_play_next_episode_description") },
    { key: "still-watching", title: t("settings_playback_still_watching"), description: t("settings_playback_still_watching_description") },
    { key: "still-watching-threshold", title: t("settings_playback_still_watching_threshold") },
    { key: "prefer-binge", title: t("settings_playback_prefer_binge_group"), description: t("settings_playback_prefer_binge_group_description") },
    { key: "threshold-mode", title: t("settings_playback_threshold_mode") },
    { key: "threshold-percent", title: t("settings_playback_threshold_percentage"), description: t("settings_playback_threshold_percentage_description") },
    { key: "threshold-minutes", title: t("settings_playback_minutes_before_end"), description: t("settings_playback_minutes_before_end_description") },
  ]);

  const continueWatchingRows: { section: string; rows: { key: string; title: string; description: string }[] }[] = [
    {
      section: t("settings_continue_watching_section_visibility"),
      rows: [
        { key: "show-continue-watching", title: t("settings_continue_watching_show_title"), description: t("settings_continue_watching_show_description") },
      ],
    },
    {
      section: t("settings_continue_watching_section_up_next_behavior"),
      rows: [
        { key: "episode-thumbnails", title: t("settings_continue_watching_use_episode_thumbnails_title"), description: t("settings_continue_watching_use_episode_thumbnails_description") },
        { key: "up-next", title: t("settings_continue_watching_up_next_title"), description: t("settings_continue_watching_up_next_description") },
        { key: "unaired-next-up", title: t("settings_continue_watching_show_unaired_next_up_title"), description: t("settings_continue_watching_show_unaired_next_up_description") },
        { key: "blur-next-up", title: t("settings_continue_watching_blur_next_up_title"), description: t("settings_continue_watching_blur_next_up_description") },
        { key: "click-action", title: t("settings_continue_watching_click_action_title"), description: t("settings_continue_watching_click_action_description") },
      ],
    },
    {
      section: t("settings_continue_watching_section_on_launch"),
      rows: [
        { key: "resume-prompt", title: t("settings_continue_watching_resume_prompt_title"), description: t("settings_continue_watching_resume_prompt_description") },
      ],
    },
  ];
  for (const group of continueWatchingRows) {
    for (const row of group.rows) {
      addRow(
        "continueWatching",
        `continue-watching-${row.key}`,
        row.title,
        row.description,
        pageTitle("continueWatching"),
        group.section,
      );
    }
  }

  const posterSection = t("settings_poster_card_style");
  for (const row of [
    ["poster-width", "settings_poster_card_width"],
    ["poster-radius", "settings_poster_card_radius"],
    ["poster-landscape", "settings_poster_landscape_mode"],
    ["poster-hide-labels", "settings_poster_hide_labels"],
  ] as const) {
    addRow("poster", `poster-${row[0]}`, t(row[1]), "", pageTitle("poster"), posterSection);
  }
  const cardDepthSection = t("settings_card_depth_title");
  for (const row of [
    ["card-depth-effect", cardDepthSection, "settings_card_depth_description"],
    ["card-depth-edge", "settings_card_depth_edge", ""],
    ["card-depth-sheen", "settings_card_depth_sheen", ""],
  ] as const) {
    addRow(
      "poster",
      `poster-${row[0]}`,
      t(row[1]),
      row[2] ? t(row[2]) : "",
      pageTitle("poster"),
      cardDepthSection,
    );
  }

  const homeLayoutSection = t("settings_homescreen_section_hero");
  for (const row of [
    ["home-hero", "settings_homescreen_show_hero", "settings_homescreen_show_hero_description"],
    ["home-catalog-type", "layout_catalog_type", "layout_catalog_type_sub"],
    ["home-hide-unreleased", "layout_hide_unreleased", "layout_hide_unreleased_sub"],
    ["home-hero-sources", "settings_homescreen_section_hero_sources", ""],
    ["home-catalogs", "settings_homescreen_section_catalogs", ""],
  ] as const) {
    addRow(
      "homeLayout",
      row[0],
      t(row[1]),
      row[2] ? t(row[2]) : "",
      pageTitle("homeLayout"),
      homeLayoutSection,
    );
  }

  const detailAppearanceSection = t("settings_meta_section_appearance");
  for (const row of [
    ["meta-background-mode", "settings_meta_background_mode", "settings_meta_background_mode_description"],
    ["meta-tabs", "settings_meta_tab_layout", "settings_meta_tab_layout_description"],
    [
      "meta-overall-ratings",
      "layout_overall_ratings",
      `${t("layout_overall_ratings_sub_on")} ${t("layout_overall_ratings_sub_off")}`,
    ],
    [
      "meta-episode-ratings",
      "layout_episode_ratings",
      [
        t("layout_episode_ratings_sub"),
        t("layout_ratings_show"),
        t("layout_ratings_hide"),
        t("layout_ratings_hide_unwatched"),
      ].join(" "),
    ],
    ["meta-episode-cards", "settings_meta_episode_cards", "settings_meta_episode_cards_description"],
    ["meta-shuffle", "random_episode_title", "layout_random_episode_sub"],
    ["meta-blur-episodes", "settings_meta_blur_unwatched_episodes", "settings_meta_blur_unwatched_episodes_description"],
  ] as const) {
    addRow(
      "metaScreen",
      row[0],
      t(row[1]),
      row[2] ? t(row[2]) : "",
      pageTitle("metaScreen"),
      detailAppearanceSection,
    );
  }
  const detailSectionsSection = t("settings_meta_section_sections");
  for (const row of [
    ["meta-overview", "settings_meta_overview"],
    ["meta-actions", "settings_meta_actions"],
    ["meta-details", "settings_meta_details"],
    ["meta-trailers", "settings_meta_trailers"],
    ["meta-cast", "settings_meta_cast"],
    ["meta-episodes", "settings_meta_episodes"],
    ["meta-production", "settings_meta_production"],
    ["meta-more-like-this", "settings_meta_more_like_this"],
    ["meta-collection", "settings_meta_collection"],
    ["meta-comments", "settings_meta_comments"],
  ] as const) {
    addRow(
      "metaScreen",
      row[0],
      t(row[1]),
      t(`${row[1]}_description`),
      pageTitle("metaScreen"),
      detailSectionsSection,
    );
  }

  addPage("tmdb", "tmdb", pageTitle("tmdb"), t("settings_integrations_tmdb_description"));
  addPage("mdblistRatings", "mdblist", pageTitle("mdblistRatings"), t("settings_integrations_mdblist_description"));
  // `SettingsSearch.kt:961`: only where built-in Usenet runs (`UsenetRepository.isSupported`).
  if (APP_FEATURE_POLICY.usenetEnabled && options.usenetSupported) {
    addPage("usenet", "usenet", pageTitle("usenet"), t("settings_integrations_usenet_description"));
  }
  const tmdbModulesSection = t("settings_tmdb_section_modules");
  const tmdbRows: [string, string, string, string | null][] = [
    ["tmdb-enable", "settings_tmdb_enable_enrichment", "settings_tmdb_enable_enrichment_description", "settings_tmdb_section_title"],
    ["tmdb-api-key", "settings_tmdb_personal_api_key", "settings_tmdb_api_key_override_description", "settings_tmdb_section_title"],
    ["tmdb-language", "settings_tmdb_preferred_language", "settings_tmdb_preferred_language_description", "settings_tmdb_section_localization"],
    ["tmdb-trailers", "settings_tmdb_module_trailers", "settings_tmdb_module_trailers_description", null],
    ["tmdb-artwork", "settings_tmdb_module_artwork", "settings_tmdb_module_artwork_description", null],
    ["tmdb-basic-info", "settings_tmdb_module_basic_info", "settings_tmdb_module_basic_info_description", null],
    ["tmdb-details", "settings_tmdb_module_details", "settings_tmdb_module_details_description", null],
    ["tmdb-credits", "settings_tmdb_module_credits", "settings_tmdb_module_credits_description", null],
    ["tmdb-companies", "settings_tmdb_module_production_companies", "settings_tmdb_module_production_companies_description", null],
    ["tmdb-networks", "settings_tmdb_module_networks", "settings_tmdb_module_networks_description", null],
    ["tmdb-episodes", "settings_tmdb_module_episodes", "settings_tmdb_module_episodes_description", null],
    ["tmdb-season-posters", "settings_tmdb_module_season_posters", "settings_tmdb_module_season_posters_description", null],
    ["tmdb-more-like-this", "settings_tmdb_module_more_like_this", "settings_tmdb_module_more_like_this_description", null],
    ["tmdb-collections", "settings_tmdb_module_collections", "settings_tmdb_module_collections_description", null],
  ];
  for (const row of tmdbRows) {
    addRow(
      "tmdb",
      row[0],
      t(row[1]),
      t(row[2]),
      pageTitle("tmdb"),
      row[3] ? t(row[3]) : tmdbModulesSection,
    );
  }

  const mdbRows: [string, string, string, string | null][] = [
    ["mdb-enable", "settings_mdb_enable_ratings", "settings_mdb_enable_ratings_description", "settings_mdb_section_title"],
    ["mdb-show-on-hero", "settings_mdb_show_on_hero", "settings_mdb_show_on_hero_description", "settings_mdb_section_title"],
    ["mdb-api-key", "settings_mdb_api_key_title", "settings_mdb_api_key_description", "settings_mdb_section_api_key"],
    ["mdb-imdb", "source_imdb", "", "settings_mdb_section_rating_providers"],
    ["mdb-tmdb", "source_tmdb", "", "settings_mdb_section_rating_providers"],
    ["mdb-tomatoes", "source_rotten_tomatoes", "", "settings_mdb_section_rating_providers"],
    ["mdb-metacritic", "source_metacritic", "", "settings_mdb_section_rating_providers"],
    ["mdb-trakt", "source_trakt", "", "settings_mdb_section_rating_providers"],
    ["mdb-letterboxd", "source_letterboxd", "", "settings_mdb_section_rating_providers"],
    ["mdb-audience", "source_audience_score", "", "settings_mdb_section_rating_providers"],
  ];
  for (const row of mdbRows) {
    addRow(
      "mdblistRatings",
      row[0],
      t(row[1]),
      row[2] ? t(row[2]) : "",
      pageTitle("mdblistRatings"),
      row[3] ? t(row[3]) : t("settings_mdb_section_title"),
    );
  }

  const trackingServices = t("settings_tracking_services");
  addRow(
    "tracking",
    "trakt-authentication",
    t("trakt_library_source_trakt"),
    t("settings_trakt_intro_description"),
    pageTitle("tracking"),
    trackingServices,
  );
  addRow(
    "tracking",
    "simkl-authentication",
    t("tracking_source_simkl"),
    t("settings_simkl_sign_in_description"),
    pageTitle("tracking"),
    trackingServices,
  );
  addRow(
    "tracking",
    "mdblist-authentication",
    t("tracking_source_mdblist"),
    t("settings_mdblist_sign_in_description"),
    pageTitle("tracking"),
    trackingServices,
  );
  const trackingFeatures = t("settings_tracking_features");
  for (const row of [
    ["trakt-library-source", "trakt_library_source_title", "trakt_library_source_subtitle"],
    ["trakt-watch-progress", "trakt_watch_progress_title", "trakt_watch_progress_subtitle"],
    ["trakt-continue-watching-window", "trakt_continue_watching_window", "trakt_continue_watching_subtitle"],
    ["trakt-comments", "settings_trakt_comments", "settings_trakt_comments_description"],
    ["trakt-more-like-this-source", "trakt_more_like_this_source_title", "trakt_more_like_this_source_subtitle"],
  ] as const) {
    addRow(
      "tracking",
      row[0],
      t(row[1]),
      t(row[2]),
      pageTitle("tracking"),
      trackingFeatures,
    );
  }

  return entries;
}

export function settingsSearchResults(
  query: string,
  entries: SettingsSearchEntry[],
): SettingsSearchEntry[] {
  const terms = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter((term) => term.length > 0);
  if (terms.length === 0) return [];
  return entries.filter((entry) => terms.every((term) => entry.searchableText.includes(term)));
}

export function settingsSearchResultDescription(entry: SettingsSearchEntry): string {
  return entry.description.trim() || entry.contextLabel;
}
