<script lang="ts">
  import { localeTag, localizeMessage, t } from "../../lib/i18n.svelte";

  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import Icon from "../../lib/Icon.svelte";
  import NuvioLoadingIndicator from "../../lib/NuvioLoadingIndicator.svelte";
  import CompletionThresholdRow from "../../lib/settings/CompletionThresholdRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import {
    mdblistAuthState,
    mdblistCancelConnect,
    mdblistConnect,
    mdblistDisconnect,
    mdblistLibraryLists,
    mdblistLibraryPrepare,
    mdblistResumeAuthorization,
    mdblistSetListVisible,
    mdblistSyncNow,
    openExternalUrl,
    simklAuthState,
    simklCancelConnect,
    simklConnect,
    simklResumeAuthorization,
    simklSyncNow,
    simklDisconnect,
    simklRewatchModeSelectable,
    trackingSettingsGet,
    trackingSettingsSet,
    traktAuthState,
    traktCancelConnect,
    traktCommentsSet,
    traktConnect,
    traktDisconnect,
    traktSyncNow,
    type LibrarySourceMode,
    type MdbListAuthUiState,
    type MdbListLibraryListOption,
    type MdbListLibraryListsUi,
    type MoreLikeThisSource,
    type SimklAnimeIdPreference,
    type SimklAuthError,
    type SimklAuthUiState,
    type SimklRewatchMode,
    type TrackingProviderId,
    type TrackingSettingsUiState,
    type TraktAuthUiState,
    type WatchProgressSource,
    watchSourceEnsureStarted,
  } from "../../lib/api";

  // 1:1 port of `TrackingSettingsPage.kt` + `TrackingProviderCards.kt` (`upstream/Dev` @ `3bc13a527`).
  let trakt = $state<TraktAuthUiState | null>(null);
  let simkl = $state<SimklAuthUiState | null>(null);
  let showSimklSyncInfo = $state(false);
  let mdblist = $state<MdbListAuthUiState | null>(null);
  let tracking = $state<TrackingSettingsUiState | null>(null);
  let activePicker = $state<
    | "LIBRARY"
    | "WATCH_PROGRESS"
    | "MORE_LIKE_THIS"
    | "CW_WINDOW"
    | "RATINGS"
    | "SIMKL_ANIME_ID"
    | "SIMKL_REWATCH"
    | null
  >(null);
  /** `SimklRewatchUpgradeDialog`: the plan does not record rewatches. */
  let rewatchUpgradeOpen = $state(false);
  let rewatchUpgradeBrowserError = $state(false);
  let confirmDisconnect = $state<TrackingProviderId | null>(null);
  const simklConnected = $derived(simkl?.mode === "CONNECTED");
  const mdblistConnected = $derived(mdblist?.mode === "CONNECTED");
  /** `MdbListLibraryListsSection`: the Library lists picker (`MdbListLibraryListsPicker`). */
  let mdbListLists = $state<MdbListLibraryListsUi>({ options: [], isLoading: false });
  let mdbListListsOpen = $state(false);
  let mdbListListPendingKey = $state<string | null>(null);
  let mdbListListsError = $state<string | null>(null);
  const mdbListListsSummary = $derived.by(() => {
    if (mdbListLists.options.length === 0) return mdbListLists.isLoading ? "Loading…" : "";
    const shown = mdbListLists.options.filter((option) => option.visible).length;
    return t("settings_mdblist_library_lists_summary", shown, mdbListLists.options.length);
  });

  async function loadMdbListLists() {
    if (!mdblistConnected) return;
    try {
      mdbListLists = await mdblistLibraryLists();
    } catch (failure) {
      console.warn("mdblist library lists failed", failure);
    }
  }

  async function openMdbListLists() {
    mdbListListsError = null;
    mdbListListsOpen = true;
    try {
      await mdblistLibraryPrepare();
    } catch (failure) {
      console.warn("mdblist library prepare failed", failure);
    }
    await loadMdbListLists();
  }

  async function toggleMdbListList(option: MdbListLibraryListOption) {
    // Changes save one at a time; the other switches stay usable once it finishes.
    if (mdbListListPendingKey !== null) return;
    mdbListListPendingKey = option.key;
    mdbListListsError = null;
    try {
      await mdblistSetListVisible(option.key, !option.visible);
      await loadMdbListLists();
    } catch (failure) {
      mdbListListsError = String(failure);
    } finally {
      mdbListListPendingKey = null;
    }
  }

  $effect(() => {
    if (mdblistConnected) void loadMdbListLists();
    else mdbListLists = { options: [], isLoading: false };
  });
  onCloudChange(["library"], () => void loadMdbListLists());
  // A pulled profile settings blob may change the tracking sources and Trakt comments
  // (`trakt_settings_payload`, `trakt_comments_settings`).
  onCloudChange(["settings"], () => {
    refreshTrackingSettings();
    void traktAuthState()
      .then((next) => (trakt = next))
      .catch((failure) => console.warn("trakt auth state failed", failure));
  });
  let copiedCode = $state<string | null>(null);

  function openBrowser(url: string | null | undefined) {
    if (!url) return;
    void openExternalUrl(url).catch((failure) => console.warn("openExternalUrl failed", failure));
  }

  function copyCode(code: string | null | undefined) {
    if (!code) return;
    void navigator.clipboard?.writeText(code).then(() => {
      copiedCode = code;
      setTimeout(() => {
        if (copiedCode === code) copiedCode = null;
      }, 2000);
    });
  }

  const PROGRESS_SOURCES: { value: WatchProgressSource; labelKey: string; descKey: string }[] = [
    { value: "NUVIO_SYNC", labelKey: "trakt_watch_progress_source_nuvio", descKey: "settings_tracking_nuvio_progress_description" },
    { value: "TRAKT", labelKey: "trakt_watch_progress_source_trakt", descKey: "settings_tracking_trakt_progress_description" },
    { value: "SIMKL", labelKey: "tracking_source_simkl", descKey: "settings_tracking_simkl_progress_description" },
    { value: "MDBLIST", labelKey: "tracking_source_mdblist", descKey: "settings_mdblist_progress_description" },
  ];

  const LIBRARY_SOURCES: { value: LibrarySourceMode; labelKey: string; descKey: string }[] = [
    { value: "LOCAL", labelKey: "trakt_library_source_nuvio", descKey: "settings_tracking_nuvio_library_description" },
    { value: "TRAKT", labelKey: "trakt_library_source_trakt", descKey: "settings_tracking_trakt_library_description" },
    { value: "SIMKL", labelKey: "tracking_source_simkl", descKey: "settings_tracking_simkl_library_description" },
    { value: "MDBLIST", labelKey: "tracking_source_mdblist", descKey: "settings_mdblist_library_description" },
  ];

  const MORE_LIKE_THIS_SOURCES: { value: MoreLikeThisSource; labelKey: string; descKey: string }[] = [
    { value: "TRAKT", labelKey: "trakt_more_like_this_source_trakt", descKey: "settings_tracking_trakt_recommendations_description" },
    { value: "TMDB", labelKey: "trakt_more_like_this_source_tmdb", descKey: "settings_tracking_tmdb_recommendations_description" },
    { value: "SIMKL", labelKey: "trakt_more_like_this_source_simkl", descKey: "settings_tracking_simkl_recommendations_description" },
  ];

  const ANIME_IDS: { value: SimklAnimeIdPreference; labelKey: string; descKey: string }[] = [
    { value: "IMDB", labelKey: "settings_tracking_anime_id_imdb", descKey: "settings_tracking_anime_id_imdb_description" },
    { value: "MAL", labelKey: "settings_tracking_anime_id_mal", descKey: "settings_tracking_anime_id_mal_description" },
    { value: "KITSU", labelKey: "settings_tracking_anime_id_kitsu", descKey: "settings_tracking_anime_id_kitsu_description" },
    { value: "TVDB", labelKey: "settings_tracking_anime_id_tvdb", descKey: "settings_tracking_anime_id_tvdb_description" },
  ];

  const REWATCH_MODES: { value: SimklRewatchMode; labelKey: string; descKey: string }[] = [
    { value: "OFF", labelKey: "settings_tracking_rewatch_off", descKey: "settings_tracking_rewatch_off_description" },
    { value: "SEMI_AUTOMATIC", labelKey: "settings_tracking_rewatch_semi_automatic", descKey: "settings_tracking_rewatch_semi_automatic_description" },
    { value: "AUTOMATIC", labelKey: "settings_tracking_rewatch_automatic", descKey: "settings_tracking_rewatch_automatic_description" },
  ];

  const animeIdLabel = (preference: SimklAnimeIdPreference) =>
    t(ANIME_IDS.find((option) => option.value === preference)?.labelKey ?? "settings_tracking_anime_id_imdb");
  const rewatchLabel = (mode: SimklRewatchMode) =>
    t(REWATCH_MODES.find((option) => option.value === mode)?.labelKey ?? "settings_tracking_rewatch_off");

  /** Simkl records rewatches only for Pro and VIP, so the plan is read when the user turns them on. */
  async function selectRewatchMode(mode: SimklRewatchMode) {
    try {
      if (mode === "OFF" || (await simklRewatchModeSelectable(mode))) {
        await updateTracking({ simklRewatchMode: mode });
      } else {
        rewatchUpgradeBrowserError = false;
        rewatchUpgradeOpen = true;
      }
    } catch (failure) {
      console.warn("simkl plan check failed", failure);
    }
  }

  function openSimklVip() {
    rewatchUpgradeBrowserError = false;
    void openExternalUrl("https://simkl.com/vip/").catch((failure) => {
      console.warn("openExternalUrl failed", failure);
      rewatchUpgradeBrowserError = true;
    });
  }

  const DAYS_OPTIONS = [14, 30, 60, 90, 180, 365, 0];

  function refreshTrackingSettings() {
    void trackingSettingsGet()
      .then((next) => (tracking = next))
      .catch((failure) => console.warn("tracking settings load failed", failure));
  }

  onMount(() => {
    // `WatchProgressSourceCoordinator.ensureStarted()` in `TrackingSettingsPage`.
    void watchSourceEnsureStarted().catch(() => undefined);
    void traktAuthState()
      .then((next) => (trakt = next))
      .catch((failure) => console.warn("trakt auth state failed", failure));
    void simklAuthState()
      .then((next) => (simkl = next))
      .catch((failure) => console.warn("simkl auth state failed", failure));
    void mdblistAuthState()
      .then((next) => (mdblist = next))
      .catch((failure) => console.warn("mdblist auth state failed", failure));
    refreshTrackingSettings();

    const unlistenTrakt = listen<TraktAuthUiState>("trakt-auth-changed", ({ payload }) => {
      trakt = payload;
      refreshTrackingSettings();
    });
    const unlistenSimkl = listen<SimklAuthUiState>("simkl-auth-changed", ({ payload }) => {
      simkl = payload;
      refreshTrackingSettings();
    });
    const unlistenMdbList = listen<MdbListAuthUiState>("mdblist-auth-changed", ({ payload }) => {
      mdblist = payload;
      refreshTrackingSettings();
    });

    return () => {
      void unlistenTrakt.then((unlisten) => unlisten());
      void unlistenSimkl.then((unlisten) => unlisten());
      void unlistenMdbList.then((unlisten) => unlisten());
    };
  });

  async function updateTracking(patch: Partial<TrackingSettingsUiState>) {
    if (!tracking) return;
    try {
      tracking = await trackingSettingsSet(patch);
    } catch (failure) {
      console.warn("tracking settings update failed", failure);
    }
  }

  async function onTraktConnect() {
    try {
      trakt = await traktConnect();
    } catch (failure) {
      console.warn("trakt connect failed", failure);
    }
  }

  async function onTraktCancel() {
    try {
      trakt = await traktCancelConnect();
    } catch (failure) {
      console.warn("trakt cancel failed", failure);
    }
  }

  async function onTraktDisconnect() {
    confirmDisconnect = null;
    try {
      trakt = await traktDisconnect();
    } catch (failure) {
      console.warn("trakt disconnect failed", failure);
    }
  }

  async function onTraktSyncNow() {
    try {
      trakt = await traktSyncNow();
    } catch (failure) {
      console.warn("trakt sync failed", failure);
    }
  }

  async function onCommentsToggle(enabled: boolean) {
    try {
      trakt = await traktCommentsSet(enabled);
    } catch (failure) {
      console.warn("trakt comments update failed", failure);
    }
  }

  async function onSimklConnect() {
    try {
      const url = await simklConnect();
      if (url) openBrowser(url);
    } catch (failure) {
      console.warn("simkl connect failed", failure);
    }
  }

  async function onSimklResume() {
    try {
      const url = await simklResumeAuthorization();
      if (url) openBrowser(url);
    } catch (failure) {
      console.warn("simkl resume failed", failure);
    }
  }

  /** `simklErrorMessage`. */
  function simklErrorMessage(error: SimklAuthError | null): string | null {
    switch (error) {
      case "INVALID_CALLBACK":
      case "INVALID_CALLBACK_STATE":
        return t("settings_simkl_invalid_callback");
      case "AUTHORIZATION_EXPIRED":
        return t("settings_simkl_authorization_expired");
      case "TOKEN_EXCHANGE_FAILED":
      case "INVALID_TOKEN_RESPONSE":
        return t("settings_simkl_sign_in_failed");
      case "AUTHORIZATION_REVOKED":
        return t("settings_simkl_authorization_revoked");
      default:
        return null;
    }
  }

  async function onSimklSyncNow() {
    try {
      simkl = await simklSyncNow();
    } catch (failure) {
      console.warn("simkl sync failed", failure);
    }
  }

  async function onSimklCancel() {
    try {
      simkl = await simklCancelConnect();
    } catch (failure) {
      console.warn("simkl cancel failed", failure);
    }
  }

  async function onSimklDisconnect() {
    confirmDisconnect = null;
    try {
      simkl = await simklDisconnect();
    } catch (failure) {
      console.warn("simkl disconnect failed", failure);
    }
  }

  async function onMdbListConnect() {
    try {
      const url = await mdblistConnect();
      if (url) openBrowser(url);
    } catch (failure) {
      console.warn("mdblist connect failed", failure);
    }
  }

  async function onMdbListSyncNow() {
    try {
      mdblist = await mdblistSyncNow();
    } catch (failure) {
      console.warn("mdblist sync failed", failure);
    }
  }

  /** `MdbListProviderCard.statusMessage`. */
  function mdblistStatus(state: MdbListAuthUiState): string | null {
    if (state.isSyncing) return t("settings_mdblist_syncing");
    if (state.mode === "CONNECTED" && state.lastSyncedAtEpochMs != null) {
      const at = new Date(state.lastSyncedAtEpochMs).toLocaleString(localeTag(), {
        dateStyle: "short",
        timeStyle: "short",
      });
      return t("settings_mdblist_last_synced", at);
    }
    return null;
  }

  async function onMdbListResume() {
    try {
      const url = await mdblistResumeAuthorization();
      if (url) openBrowser(url);
    } catch (failure) {
      console.warn("mdblist resume failed", failure);
    }
  }

  async function onMdbListCancel() {
    try {
      mdblist = await mdblistCancelConnect();
    } catch (failure) {
      console.warn("mdblist cancel failed", failure);
    }
  }

  async function onMdbListDisconnect() {
    confirmDisconnect = null;
    try {
      mdblist = await mdblistDisconnect();
    } catch (failure) {
      console.warn("mdblist disconnect failed", failure);
    }
  }

  function providerLabel(id: TrackingProviderId): string {
    return id === "TRAKT"
      ? t("source_trakt")
      : id === "SIMKL"
        ? t("tracking_source_simkl")
        : t("tracking_source_mdblist");
  }

  function libraryLabel(mode: LibrarySourceMode): string {
    const found = LIBRARY_SOURCES.find((s) => s.value === mode);
    return t(found?.labelKey ?? "trakt_library_source_nuvio");
  }

  /** `ratingSourceLabel`: the provider's display name, or "Off". */
  function ratingSourceLabel(source: TrackingProviderId | null): string {
    if (source === "SIMKL") return t("tracking_source_simkl");
    if (source === "MDBLIST") return t("tracking_source_mdblist");
    if (source === "TRAKT") return t("source_trakt");
    return t("compose_action_off");
  }

  function moreLikeThisLabel(source: MoreLikeThisSource): string {
    const found = MORE_LIKE_THIS_SOURCES.find((s) => s.value === source);
    return t(found?.labelKey ?? "trakt_more_like_this_source_trakt");
  }

  function progressLabel(source: WatchProgressSource): string {
    const found = PROGRESS_SOURCES.find((s) => s.value === source);
    return t(found?.labelKey ?? "trakt_watch_progress_source_nuvio");
  }

  function daysLabel(days: number): string {
    return days === 0 ? t("trakt_all_history") : t("trakt_days_format", days);
  }
</script>

<!-- `TrackingBrandPrimaryButton(showSyncIcon = true)`: the 18 dp sync icon, or the loading indicator
     while syncing, 8 dp before the label, which stays the sync label (WIN-03). -->
{#snippet syncGlyph(syncing: boolean)}
  <span class="sync-glyph" aria-hidden="true">
    {#if syncing}
      <NuvioLoadingIndicator size={18} colorVar="--tracking-button-ink" />
    {:else}
      <Icon name="sync" size={18} />
    {/if}
  </span>
{/snippet}

<section class="settings-section">
  <h3 class="section-label accounts-label">{t("settings_tracking_services")}</h3>
  <div class="brand-cards">
    <!-- Trakt branded card (`TrackingProviderCards.kt`) -->
    {#if trakt}
      <div class="brand-card trakt" class:connected={trakt.mode === "CONNECTED"}>
        <img class="watermark" src="/images/trakt_tv_favicon.svg" alt="" aria-hidden="true" />
        <div class="brand-body">
          <img class="wordmark trakt-wordmark" src="/images/trakt_logo_wordmark.svg" alt={t("source_trakt")} />

          {#if trakt.mode === "CONNECTED"}
            <div class="connected-block">
              <span class="connected-title">
                {t("settings_trakt_connected_as", trakt.username ?? t("settings_trakt_default_user"))}
              </span>
              <span class="connected-desc">
                {t("settings_trakt_save_actions_description")}
              </span>
            </div>
            <button
              type="button"
              class="pill-btn primary"
              disabled={trakt.isLoading || trakt.isSyncing}
              onclick={onTraktSyncNow}
            >
              {@render syncGlyph(trakt.isSyncing)}
              {t("settings_trakt_sync_now")}
            </button>
          {:else if trakt.mode === "AWAITING_APPROVAL"}
            <span class="connected-title">{t("settings_trakt_device_finish_sign_in")}</span>
            <span class="brand-desc">
              {t("settings_trakt_device_instructions")}
            </span>
            {#if trakt.pendingDeviceUserCode}
              <button
                type="button"
                class="code-box"
                onclick={() => copyCode(trakt?.pendingDeviceUserCode)}
                title="Click to copy code"
              >
                <span class="device-code">{trakt.pendingDeviceUserCode}</span>
                <span class="device-url">
                  {copiedCode === trakt.pendingDeviceUserCode
                    ? t("servers_code_copied")
                    : (trakt.pendingDeviceVerificationUrl ?? "https://trakt.tv/activate")}
                </span>
              </button>
            {/if}
            <button
              type="button"
              class="pill-btn primary"
              onclick={() =>
                openBrowser(trakt?.pendingDeviceVerificationUrl ?? "https://trakt.tv/activate")}
            >
              {t("settings_trakt_open_activation")}
            </button>
            <button type="button" class="pill-btn ghost" onclick={onTraktCancel}>{t("action_cancel")}</button>
          {:else}
            <span class="brand-desc">
              {t("settings_trakt_intro_description")}
            </span>
            <button
              type="button"
              class="pill-btn primary"
              disabled={trakt.isLoading}
              onclick={onTraktConnect}
            >
              {trakt.isLoading ? t("servers_connecting") : t("settings_trakt_connect")}
            </button>
          {/if}

          {#if trakt.statusMessage && trakt.mode !== "CONNECTED"}
            <div class="status-strip">{t(trakt.statusMessage)}</div>
          {/if}
          {#if trakt.errorMessage}
            <div class="status-strip error">{t(trakt.errorMessage)}</div>
          {:else if trakt.syncErrorMessage}
            <div class="status-strip error">{trakt.syncErrorMessage}</div>
          {/if}
          <!-- The footer row: Trakt has no website action, so a connected card shows Disconnect alone
               at its own width (WIN-03). -->
          {#if trakt.mode === "CONNECTED"}
            <div class="card-actions">
              <button
                type="button"
                class="visit-link disconnect"
                disabled={trakt.isLoading}
                onclick={() => (confirmDisconnect = "TRAKT")}
              >
                {t("settings_trakt_disconnect")}
              </button>
            </div>
          {/if}
        </div>
      </div>
    {/if}

    <!-- Simkl branded card (`SimklProviderCard` / `TrackingProviderCard`) -->
    {#if simkl}
      <div class="brand-card simkl" class:connected={simkl.mode === "CONNECTED"}>
        <img class="watermark" src="/images/simkl_logo_glyph.svg" alt="" aria-hidden="true" />
        <div class="brand-body">
          <img class="wordmark simkl-wordmark" src="/images/simkl_logo_wordmark.svg" alt={t("tracking_source_simkl")} />

          {#if simkl.mode === "CONNECTED"}
            <div class="connected-block">
              <span class="connected-title">{t("settings_simkl_connected_as", simkl.username ?? t("settings_simkl_default_user"))}</span>
              <span class="connected-desc">
                {t("settings_simkl_connected_description")}
              </span>
            </div>
            <button
              type="button"
              class="pill-btn primary"
              disabled={simkl.isLoading || simkl.isSyncing}
              onclick={onSimklSyncNow}
            >
              {@render syncGlyph(simkl.isSyncing)}
              {t("settings_simkl_sync_now")}
            </button>
          {:else if simkl.mode === "AWAITING_APPROVAL"}
            <span class="connected-title">{t("settings_simkl_pin_finish_sign_in")}</span>
            <span class="brand-desc">
              {t("settings_simkl_pin_instructions")}
            </span>
            {#if simkl.pendingPinUserCode}
              <button
                type="button"
                class="code-box"
                onclick={() => copyCode(simkl?.pendingPinUserCode)}
                title="Click to copy code"
              >
                <span class="device-code">{simkl.pendingPinUserCode}</span>
                {#if simkl.pendingPinVerificationUrl}
                  <span class="device-url">{simkl.pendingPinVerificationUrl}</span>
                {/if}
              </button>
            {/if}
            <button
              type="button"
              class="pill-btn primary"
              disabled={simkl.isLoading}
              onclick={onSimklResume}
            >
              {t("settings_simkl_open_pin")}
            </button>
            <button type="button" class="pill-btn ghost" disabled={simkl.isLoading} onclick={onSimklCancel}>
              {t("action_cancel")}
            </button>
          {:else}
            <span class="brand-desc">
              {t("settings_simkl_sign_in_description")}
            </span>
            <button
              type="button"
              class="pill-btn primary"
              disabled={!simkl.credentialsConfigured || simkl.isLoading}
              onclick={onSimklConnect}
            >
              {simkl.isLoading ? t("servers_connecting") : t("settings_simkl_connect")}
            </button>
            {#if !simkl.credentialsConfigured}
              <div class="status-strip error">{t("settings_simkl_missing_credentials")}</div>
            {/if}
          {/if}

          {#if simkl.pendingPinUserCode && copiedCode === simkl.pendingPinUserCode}
            <div class="status-strip">{t("settings_simkl_pin_code_copied")}</div>
          {/if}
          {#if simklErrorMessage(simkl.error) ?? simkl.syncErrorMessage}
            <div class="status-strip error">{simklErrorMessage(simkl.error) ?? simkl.syncErrorMessage}</div>
          {/if}

          <div class="card-actions" class:weighted={simkl.mode === "CONNECTED"}>
            <button type="button" class="visit-link website" onclick={() => openBrowser("https://simkl.com")}>
              {t("settings_simkl_visit")}
            </button>
            {#if simkl.mode === "CONNECTED"}
              <button
                type="button"
                class="visit-link disconnect"
                disabled={simkl.isLoading || simkl.isSyncing}
                onclick={() => (confirmDisconnect = "SIMKL")}
              >
                {t("settings_simkl_disconnect")}
              </button>
              <button type="button" class="visit-link info" onclick={() => (showSimklSyncInfo = true)}>
                {t("settings_simkl_sync_info_action")}
              </button>
            {/if}
          </div>
        </div>
      </div>
    {/if}

    <!-- MDBList branded card (`MdbListProviderCard.kt`) -->
    {#if mdblist}
      <div class="brand-card mdblist" class:connected={mdblist.mode === "CONNECTED"}>
        <img class="watermark" src="/images/mdblist_logo.svg" alt="" aria-hidden="true" />
        <div class="brand-body">
          <img class="wordmark mdblist-wordmark" src="/images/mdblist_logo.svg" alt={t("tracking_source_mdblist")} />

          {#if mdblist.mode === "CONNECTED"}
            <div class="connected-block">
              <span class="connected-title">{t("settings_mdblist_connected_as", mdblist.username ?? t("settings_mdblist_account_fallback"))}</span>
              <span class="connected-desc">{t("settings_mdblist_connected_description")}</span>
            </div>
            <button
              type="button"
              class="pill-btn primary"
              disabled={mdblist.isLoading || mdblist.isSyncing}
              onclick={onMdbListSyncNow}
            >
              {@render syncGlyph(mdblist.isSyncing)}
              {t("settings_mdblist_sync_now")}
            </button>
          {:else if mdblist.mode === "AWAITING_APPROVAL"}
            <span class="connected-title">{t("settings_mdblist_finish_sign_in")}</span>
            <span class="brand-desc">{t("settings_mdblist_approval_description")}</span>
            {#if mdblist.userCode}
              <button
                type="button"
                class="code-box"
                onclick={() => copyCode(mdblist?.userCode)}
                title="Click to copy code"
              >
                <span class="device-code">{mdblist.userCode}</span>
              </button>
            {/if}
            <button
              type="button"
              class="pill-btn primary"
              disabled={mdblist.isLoading}
              onclick={onMdbListResume}
            >
              {t("settings_mdblist_open_login")}
            </button>
            <button type="button" class="pill-btn ghost" disabled={mdblist.isLoading} onclick={onMdbListCancel}>
              {t("action_cancel")}
            </button>
          {:else}
            <span class="brand-desc">{t("settings_mdblist_sign_in_description")}</span>
            <button
              type="button"
              class="pill-btn primary"
              disabled={!mdblist.credentialsConfigured || mdblist.isLoading}
              onclick={onMdbListConnect}
            >
              {mdblist.isLoading ? t("servers_connecting") : t("settings_mdblist_connect")}
            </button>
            {#if !mdblist.credentialsConfigured}
              <div class="status-strip error">{t("settings_mdblist_missing_credentials")}</div>
            {/if}
          {/if}

          {#if mdblistStatus(mdblist)}
            <div class="status-strip">{mdblistStatus(mdblist)}</div>
          {/if}
          {#if mdblist.errorMessage}
            <div class="status-strip error">{localizeMessage(mdblist.errorMessage)}</div>
          {/if}

          <div class="card-actions" class:weighted={mdblist.mode === "CONNECTED"}>
            <button type="button" class="visit-link website" onclick={() => openBrowser("https://mdblist.com")}>
              {t("settings_mdblist_visit")}
            </button>
            {#if mdblist.mode === "CONNECTED"}
              <button
                type="button"
                class="visit-link disconnect"
                disabled={mdblist.isLoading || mdblist.isSyncing}
                onclick={() => (confirmDisconnect = "MDBLIST")}
              >
                {t("settings_mdblist_disconnect")}
              </button>
            {/if}
          </div>
        </div>
      </div>
    {/if}
  </div>
</section>

{#if tracking}
  <section class="settings-section">
    <h3 class="section-label accounts-label">{t("settings_tracking_data_sources")}</h3>
    <div class="group">
      <button type="button" class="pref-row" onclick={() => (activePicker = "LIBRARY")}>
        <span class="pref-copy">
          <span class="pref-title">{t("trakt_library_source_title")}</span>
          <span class="pref-desc">{t("trakt_library_source_subtitle")}</span>
          {#if tracking.effectiveLibrarySourceMode !== tracking.librarySourceMode}
            <span class="pref-fallback">
              {t(
                "settings_tracking_source_fallback",
                libraryLabel(tracking.librarySourceMode),
                libraryLabel(tracking.effectiveLibrarySourceMode),
              )}
            </span>
          {/if}
        </span>
        <span class="pref-value">{libraryLabel(tracking.effectiveLibrarySourceMode)}</span>
      </button>

      <div class="divider"></div>
      <button type="button" class="pref-row" onclick={() => (activePicker = "WATCH_PROGRESS")}>
        <span class="pref-copy">
          <span class="pref-title">{t("trakt_watch_progress_title")}</span>
          <span class="pref-desc">{t("trakt_watch_progress_subtitle")}</span>
          {#if tracking.effectiveWatchProgressSource !== tracking.watchProgressSource}
            <span class="pref-fallback">
              {t(
                "settings_tracking_source_fallback",
                progressLabel(tracking.watchProgressSource),
                progressLabel(tracking.effectiveWatchProgressSource),
              )}
            </span>
          {/if}
        </span>
        <span class="pref-value">{progressLabel(tracking.effectiveWatchProgressSource)}</span>
      </button>

      <div class="divider"></div>
      <button type="button" class="pref-row" onclick={() => (activePicker = "MORE_LIKE_THIS")}>
        <span class="pref-copy">
          <span class="pref-title">{t("trakt_more_like_this_source_title")}</span>
          <span class="pref-desc">{t("trakt_more_like_this_source_subtitle")}</span>
        </span>
        <span class="pref-value">{moreLikeThisLabel(tracking.moreLikeThisSource)}</span>
      </button>

      {#if simklConnected || mdblistConnected}
        <!-- `settings_tracking_ratings`: shown once Simkl or MDBList is connected. -->
        {@const effectiveRatingSource =
          tracking.ratingSource && tracking.connectedProviders.includes(tracking.ratingSource)
            ? tracking.ratingSource
            : null}
        <div class="divider"></div>
        <button type="button" class="pref-row" onclick={() => (activePicker = "RATINGS")}>
          <span class="pref-copy">
            <span class="pref-title">{t("settings_tracking_ratings")}</span>
            <span class="pref-desc">{t("settings_tracking_ratings_description")}</span>
            {#if tracking.ratingSource && !effectiveRatingSource}
              <span class="pref-fallback">
                {t(
                  "settings_tracking_source_fallback",
                  ratingSourceLabel(tracking.ratingSource),
                  ratingSourceLabel(null),
                )}
              </span>
            {/if}
          </span>
          <span class="pref-value">{ratingSourceLabel(effectiveRatingSource)}</span>
        </button>
      {/if}

    </div>
  </section>
{/if}

{#if trakt && trakt.mode === "CONNECTED" && tracking}
  {@const cwEnabled = tracking.effectiveWatchProgressSource === "TRAKT"}
  <section class="settings-section">
    <h3 class="section-label accounts-label">{t("settings_tracking_viewing_discovery")}</h3>
    <div class="group">
      <button
        type="button"
        class="pref-row"
        class:disabled={!cwEnabled}
        disabled={!cwEnabled}
        onclick={() => (activePicker = "CW_WINDOW")}
      >
        <span class="pref-copy">
          <span class="pref-title">{t("trakt_continue_watching_window")}</span>
          <span class="pref-desc">
            {cwEnabled
              ? t("trakt_continue_watching_subtitle")
              : t("settings_tracking_trakt_progress_required")}
          </span>
        </span>
        <span class="pref-value">{daysLabel(tracking.continueWatchingDaysCap)}</span>
      </button>

      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_trakt_comments")}
        description={t("settings_trakt_comments_description")}
        checked={trakt.commentsEnabled}
        onchange={(checked) => void onCommentsToggle(checked)}
      />
    </div>
  </section>
{/if}

{#if simklConnected && tracking}
  <!-- `settings_tracking_anime_section`: `SimklFeaturesSection`. -->
  <section class="settings-section">
    <h3 class="section-label accounts-label">{t("settings_tracking_anime_section")}</h3>
    <div class="group">
      <button type="button" class="pref-row" onclick={() => (activePicker = "SIMKL_ANIME_ID")}>
        <span class="pref-copy">
          <span class="pref-title">{t("settings_tracking_anime_id_title")}</span>
          <span class="pref-desc">{t("settings_tracking_anime_id_subtitle")}</span>
        </span>
        <span class="pref-value">{animeIdLabel(tracking.simklAnimeIdPreference)}</span>
      </button>
      <div class="divider"></div>
      <CompletionThresholdRow
        percent={tracking.simklWatchedThresholdPercent}
        onCommit={(simklWatchedThresholdPercent) => void updateTracking({ simklWatchedThresholdPercent })}
      />
      <div class="divider"></div>
      <button type="button" class="pref-row" onclick={() => (activePicker = "SIMKL_REWATCH")}>
        <span class="pref-copy">
          <span class="pref-title">{t("settings_tracking_rewatch_title")}</span>
          <span class="pref-desc">{t("settings_tracking_rewatch_subtitle")}</span>
        </span>
        <span class="pref-value">{rewatchLabel(tracking.simklRewatchMode)}</span>
      </button>
    </div>
  </section>
{/if}

{#if mdblistConnected}
  <!-- `settings_tracking_mdblist_section`: `MdbListLibraryListsSection`. -->
  <section class="settings-section">
    <h3 class="section-label accounts-label">{t("settings_tracking_mdblist_section")}</h3>
    <div class="group">
      <button type="button" class="pref-row" onclick={() => void openMdbListLists()}>
        <span class="pref-copy">
          <span class="pref-title">{t("settings_mdblist_library_lists")}</span>
          <span class="pref-desc">
            {t("settings_mdblist_library_lists_description")}
          </span>
        </span>
        <span class="pref-value">{mdbListListsSummary}</span>
      </button>
      {#if tracking}
        <div class="divider"></div>
        <CompletionThresholdRow
          percent={tracking.mdbListWatchedThresholdPercent}
          onCommit={(mdbListWatchedThresholdPercent) => void updateTracking({ mdbListWatchedThresholdPercent })}
        />
      {/if}
    </div>
  </section>
{/if}

{#if mdbListListsOpen}
  <DialogSurface onDismissRequest={() => (mdbListListsOpen = false)}>
    <h3 class="dialog-title">{t("settings_mdblist_library_lists")}</h3>
    <p class="dialog-sub">
      {t("settings_mdblist_library_lists_description")}
    </p>
    {#if mdbListListsError}
      <p class="dialog-sub error">{mdbListListsError}</p>
    {/if}
    {#if mdbListLists.options.length > 0}
      <div class="picker-list">
        {#each mdbListLists.options as option (option.key)}
          <SettingsSwitchRow
            title={option.name}
            checked={option.visible}
            enabled={mdbListListPendingKey === null}
            onchange={() => void toggleMdbListList(option)}
          />
        {/each}
      </div>
    {:else if mdbListLists.isLoading}
      <div class="lists-loading"><NuvioLoadingIndicator size={24} /></div>
    {:else}
      <p class="dialog-sub">{t("settings_mdblist_library_lists_empty")}</p>
    {/if}
    <DialogButtons>
      <DialogButton text={t("action_close")} onclick={() => (mdbListListsOpen = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if activePicker === "SIMKL_ANIME_ID" && tracking}
  <DialogSurface onDismissRequest={() => (activePicker = null)}>
    <h3 class="dialog-title">{t("settings_tracking_anime_id_dialog_title")}</h3>
    <p class="dialog-sub">{t("settings_tracking_anime_id_dialog_subtitle")}</p>
    <div class="picker-list">
      {#each ANIME_IDS as option (option.value)}
        <button
          type="button"
          class="picker-item"
          class:selected={tracking.simklAnimeIdPreference === option.value}
          onclick={() => {
            void updateTracking({ simklAnimeIdPreference: option.value });
            activePicker = null;
          }}
        >
          <span class="picker-title">{t(option.labelKey)}</span>
          <span class="picker-desc">{t(option.descKey)}</span>
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (activePicker = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if activePicker === "SIMKL_REWATCH" && tracking}
  <DialogSurface onDismissRequest={() => (activePicker = null)}>
    <h3 class="dialog-title">{t("settings_tracking_rewatch_dialog_title")}</h3>
    <p class="dialog-sub">{t("settings_tracking_rewatch_dialog_subtitle")}</p>
    <div class="picker-list">
      {#each REWATCH_MODES as option (option.value)}
        <button
          type="button"
          class="picker-item"
          class:selected={tracking.simklRewatchMode === option.value}
          onclick={() => {
            void selectRewatchMode(option.value);
            activePicker = null;
          }}
        >
          <span class="picker-title">{t(option.labelKey)}</span>
          <span class="picker-desc">{t(option.descKey)}</span>
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (activePicker = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if rewatchUpgradeOpen}
  <DialogSurface
    title={t("settings_tracking_rewatch_pro_title")}
    message={t("settings_tracking_rewatch_pro_description")}
    onDismissRequest={() => (rewatchUpgradeOpen = false)}
  >
    {#if rewatchUpgradeBrowserError}
      <p class="dialog-sub error">{t("settings_trakt_failed_open_browser")}</p>
    {/if}
    <DialogButtons>
      <DialogButton text={t("settings_tracking_rewatch_pro_not_now")} onclick={() => (rewatchUpgradeOpen = false)} />
      <DialogButton text={t("settings_tracking_rewatch_pro_upgrade")} style="primary" onclick={openSimklVip} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if activePicker === "MORE_LIKE_THIS" && tracking}
  <DialogSurface onDismissRequest={() => (activePicker = null)}>
    <h3 class="dialog-title">{t("trakt_more_like_this_source_dialog_title")}</h3>
    <p class="dialog-sub">{t("trakt_more_like_this_source_dialog_subtitle")}</p>
    <div class="picker-list">
      {#each MORE_LIKE_THIS_SOURCES as option}
        <button
          type="button"
          class="picker-item"
          class:selected={tracking.moreLikeThisSource === option.value}
          onclick={() => {
            void updateTracking({ moreLikeThisSource: option.value });
            activePicker = null;
          }}
        >
          <span class="picker-title">{t(option.labelKey)}</span>
          <span class="picker-desc">{t(option.descKey)}</span>
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (activePicker = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if activePicker === "RATINGS" && tracking}
  {@const options = [
    { value: null, desc: t("settings_tracking_ratings_off_description"), enabled: true, brand: "" },
    {
      value: "TRAKT" as const,
      desc: t("settings_tracking_ratings_trakt_description"),
      enabled: trakt?.mode === "CONNECTED",
      brand: t("source_trakt"),
    },
    {
      value: "SIMKL" as const,
      desc: t("settings_tracking_ratings_simkl_description"),
      enabled: simklConnected,
      brand: t("tracking_source_simkl"),
    },
    {
      value: "MDBLIST" as const,
      desc: t("settings_tracking_ratings_mdblist_description"),
      enabled: mdblistConnected,
      brand: t("tracking_source_mdblist"),
    },
  ]}
  {@const selectedRating =
    tracking.ratingSource && tracking.connectedProviders.includes(tracking.ratingSource) ? tracking.ratingSource : null}
  <DialogSurface onDismissRequest={() => (activePicker = null)}>
    <h3 class="dialog-title">{t("settings_tracking_ratings")}</h3>
    <p class="dialog-sub">
      {t("settings_tracking_ratings_picker_subtitle")}
    </p>
    <div class="picker-list">
      {#each options as option (option.value ?? "off")}
        <button
          type="button"
          class="picker-item"
          class:selected={selectedRating === option.value}
          class:unavailable={!option.enabled}
          disabled={!option.enabled}
          onclick={() => {
            void updateTracking({ ratingSource: option.value });
            activePicker = null;
          }}
        >
          <span class="picker-title">{ratingSourceLabel(option.value)}</span>
          <span class="picker-desc">{option.desc}</span>
          {#if !option.enabled}
            <span class="picker-desc">{t("settings_tracking_connect_first", option.brand)}</span>
          {/if}
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (activePicker = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if activePicker === "LIBRARY" && tracking}
  <DialogSurface onDismissRequest={() => (activePicker = null)}>
    <h3 class="dialog-title">{t("trakt_library_source_dialog_title")}</h3>
    <p class="dialog-sub">{t("trakt_library_source_dialog_subtitle")}</p>
    <div class="picker-list">
      {#each LIBRARY_SOURCES as option}
        <button
          type="button"
          class="picker-item"
          class:selected={tracking.librarySourceMode === option.value}
          onclick={() => {
            void updateTracking({ librarySourceMode: option.value });
            activePicker = null;
          }}
        >
          <span class="picker-title">{t(option.labelKey)}</span>
          <span class="picker-desc">{t(option.descKey)}</span>
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (activePicker = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if activePicker === "WATCH_PROGRESS" && tracking}
  <DialogSurface onDismissRequest={() => (activePicker = null)}>
    <h3 class="dialog-title">{t("trakt_watch_progress_dialog_title")}</h3>
    <p class="dialog-sub">{t("tracking_watch_progress_dialog_subtitle")}</p>
    <div class="picker-list">
      {#each PROGRESS_SOURCES as option}
        <button
          type="button"
          class="picker-item"
          class:selected={tracking.watchProgressSource === option.value}
          onclick={() => {
            void updateTracking({ watchProgressSource: option.value });
            activePicker = null;
          }}
        >
          <span class="picker-title">{t(option.labelKey)}</span>
          <span class="picker-desc">{t(option.descKey)}</span>
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (activePicker = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if activePicker === "CW_WINDOW" && tracking}
  <DialogSurface onDismissRequest={() => (activePicker = null)}>
    <h3 class="dialog-title">{t("trakt_cw_window_title")}</h3>
    <p class="dialog-sub">{t("trakt_cw_window_subtitle")}</p>
    <div class="picker-list">
      {#each DAYS_OPTIONS as days}
        <button
          type="button"
          class="picker-item"
          class:selected={tracking.continueWatchingDaysCap === days}
          onclick={() => {
            void updateTracking({ continueWatchingDaysCap: days });
            activePicker = null;
          }}
        >
          <span class="picker-title">{daysLabel(days)}</span>
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (activePicker = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if showSimklSyncInfo}
  <!-- `SimklSyncInfoDialog` -->
  <DialogSurface onDismissRequest={() => (showSimklSyncInfo = false)}>
    <h3 class="dialog-title">{t("settings_simkl_sync_info_title")}</h3>
    <p class="dialog-sub">
      {t("settings_simkl_sync_info_description", 15)}
    </p>
    <p class="dialog-sub">
      {t("settings_simkl_sync_info_activity")}
    </p>
    <p class="dialog-sub">
      {t("settings_simkl_sync_info_manual")}
    </p>
    <p class="dialog-sub">
      {t("settings_simkl_sync_info_library_statuses")}
    </p>
    <DialogButtons>
      <DialogButton
        text={t("settings_simkl_sync_info_docs")}
        onclick={() => openBrowser("https://api.simkl.org/guides/sync")}
      />
      <DialogButton text={t("action_close")} style="primary" onclick={() => (showSimklSyncInfo = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if confirmDisconnect}
  {@const target = confirmDisconnect}
  <DialogSurface onDismissRequest={() => (confirmDisconnect = null)}>
    <h3 class="dialog-title">{t("settings_tracking_disconnect_title", providerLabel(target))}</h3>
    <p class="dialog-sub">
      {target === "TRAKT"
        ? t("settings_trakt_disconnect_description")
        : target === "SIMKL"
          ? t("settings_simkl_disconnect_description")
          : t("settings_mdblist_disconnect_description")}
    </p>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (confirmDisconnect = null)} />
      <DialogButton
        text={t("settings_trakt_disconnect")}
        style="destructive"
        onclick={() => {
          if (target === "TRAKT") void onTraktDisconnect();
          else if (target === "SIMKL") void onSimklDisconnect();
          else void onMdbListDisconnect();
        }}
      />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  .accounts-label {
    text-transform: none;
    letter-spacing: 0;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .brand-cards {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  /* The card is a `Box` that also holds the 150 dp watermark with 12 dp padding, so it is never
     shorter than 174 dp (LXV-34). */
  .brand-card {
    position: relative;
    overflow: hidden;
    min-height: 174px;
    border-radius: 20px;
    border: 1px solid rgb(255 255 255 / 20%);
  }

  .brand-card.trakt {
    background: linear-gradient(135deg, #7d279b 0%, #d61f56 50%, #f22125 100%);
  }

  .brand-card.simkl {
    background: linear-gradient(135deg, #050505 0%, #292929 50%, #111111 100%);
  }

  .brand-card.mdblist {
    background: linear-gradient(135deg, #173d69 0%, #225c97 50%, #16385d 100%);
  }

  .watermark {
    position: absolute;
    right: 12px;
    bottom: 12px;
    width: 150px;
    height: 150px;
    object-fit: contain;
    opacity: 0.08;
    pointer-events: none;
    user-select: none;
  }

  .brand-body {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 18px;
  }

  .brand-card.connected .brand-body {
    padding: 20px;
  }

  .wordmark {
    display: block;
    object-fit: contain;
    object-position: left center;
  }

  .trakt-wordmark {
    width: 86px;
    height: 38px;
  }

  .simkl-wordmark {
    width: 124px;
    height: 30px;
  }

  .mdblist-wordmark {
    width: 32px;
    height: 32px;
  }

  .connected-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* `TrackingConnectedIdentity`: the label in bodyLarge (15 / 22) SemiBold white, the description in
     Material's bodySmall (12 / 16, 0.4 sp, default family) white at 76 %, 4 dp apart (WIN-03). */
  .connected-title {
    color: #ffffff;
    font-size: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .connected-desc {
    color: rgb(255 255 255 / 76%);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .brand-desc {
    color: rgb(255 255 255 / 82%);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* The footer row of `TrackingProviderCard`: M3 `TextButton`s 2 dp apart, each taking the 48 dp
     minimum interactive height (LXV-34). */
  .card-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 48px;
  }

  /* `TrackingBrandPrimaryButton`: an M3 `Button` at least 48 dp tall, 24 dp side padding,
     labelLarge 14 / 18 SemiBold (LXV-34). */
  .pill-btn {
    width: 100%;
    height: 48px;
    padding: 0 24px;
    border: 0;
    border-radius: 999px;
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
    transition: opacity 140ms ease;
  }

  .pill-btn.primary {
    --tracking-button-ink: #171717;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: #ffffff;
    color: #171717;
  }

  .sync-glyph {
    display: inline-flex;
    flex: none;
    margin-right: 8px;
  }

  .pill-btn.ghost {
    background: transparent;
    color: #ffffff;
    border: 1px solid rgb(255 255 255 / 45%);
  }

  .pill-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  /* `TextButton` with 2 dp side padding, labelMedium 12 / 14 SemiBold, 0.8 sp tracking. */
  .visit-link {
    padding: 0 2px;
    border: 0;
    background: transparent;
    color: #ffffff;
    font: inherit;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
    text-decoration: none;
  }

  /* With more than one action each `TextButton` takes a weight (website 0.95, Disconnect 1.05,
     info 1.55) and centres its label; a single action keeps its own width (WIN-03). */
  .card-actions.weighted .visit-link {
    min-width: 0;
    overflow: hidden;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card-actions.weighted .website {
    flex: 0.95 1 0;
  }

  .card-actions.weighted .disconnect {
    flex: 1.05 1 0;
  }

  .card-actions.weighted .info {
    flex: 1.55 1 0;
  }

  /* Disconnect: white at 84 %, 38 % while disabled. */
  .visit-link.disconnect {
    color: rgb(255 255 255 / 84%);
  }

  .visit-link:disabled {
    color: rgb(255 255 255 / 38%);
    cursor: default;
  }

  :root:not([data-nav-active="true"]) .visit-link:hover {
    text-decoration: underline;
  }

  .code-box {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    width: 100%;
    padding: 16px 18px;
    border: 0;
    border-radius: 12px;
    background: rgb(255 255 255 / 12%);
    text-align: left;
    font: inherit;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .code-box:hover {
    background: rgb(255 255 255 / 16%);
  }

  .device-code {
    color: #ffffff;
    font-size: calc(26px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(1px * var(--nuvio-font-scale));
  }

  .device-url {
    color: rgb(255 255 255 / 78%);
    font-size: calc(13px * var(--nuvio-font-scale));
  }

  .status-strip {
    padding: 10px 14px;
    border-radius: 12px;
    background: rgb(255 255 255 / 14%);
    border: 1px solid rgb(255 255 255 / 16%);
    color: rgb(255 255 255 / 90%);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  .status-strip.error {
    color: #ffdad6;
    background: rgb(0 0 0 / 24%);
  }

  .pref-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    width: 100%;
    padding: 16px 18px;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    font: inherit;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .pref-row:hover {
    background: rgb(255 255 255 / 4%);
  }

  .pref-row.disabled {
    opacity: 0.45;
    cursor: default;
  }

  :root:not([data-nav-active="true"]) .pref-row.disabled:hover {
    background: transparent;
  }

  .pref-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .pref-title {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .pref-desc {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .pref-fallback {
    color: var(--nuvio-accent);
    font-size: calc(12px * var(--nuvio-font-scale));
    margin-top: 2px;
  }

  .pref-value {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
  }

  .dialog-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* `NuvioLoadingIndicator(24.dp)`, centred with 24 dp vertical padding. */
  .lists-loading {
    display: flex;
    justify-content: center;
    padding: 24px 0;
  }

  .dialog-sub {
    margin: 4px 0 12px;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .picker-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 14px;
  }

  .picker-item {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    padding: 12px 14px;
    border: 1px solid rgb(245 247 248 / 12%);
    border-radius: 14px;
    background: rgb(245 247 248 / 4%);
    color: inherit;
    text-align: left;
    font: inherit;
    cursor: pointer;
  }

  .picker-item.unavailable {
    opacity: 0.38;
    cursor: default;
  }

  .picker-item.selected {
    border-color: var(--nuvio-accent);
    background: rgb(245 247 248 / 10%);
  }

  .picker-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .picker-desc {
    color: var(--nuvio-text-secondary);
    font-size: calc(13px * var(--nuvio-font-scale));
  }
</style>
