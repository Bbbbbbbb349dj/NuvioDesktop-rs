<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { desktopPlatform } from "../../lib/desktopPlatform";
  import P2pConsentDialog from "../../lib/p2p/P2pConsentDialog.svelte";
  import LanguageSelectionDialog from "../../lib/settings/LanguageSelectionDialog.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    EVENT_P2P_STATE,
    p2pClearCache,
    p2pSettingsGet,
    p2pSettingsUpdate,
    type P2pCacheClearResult,
    type P2pCacheSize,
    type P2pCacheState,
    type P2pSettings,
    type P2pSettingsPatch,
    type P2pStreamingState,
    type P2pTorrentProfile,
    type P2pUiSnapshot,
  } from "../../lib/api";

  const PROFILES: { value: P2pTorrentProfile; labelKey: string; descriptionKey: string }[] = [
    {
      value: "SOFT",
      labelKey: "settings_p2p_profile_soft",
      descriptionKey: "settings_p2p_profile_soft_description",
    },
    {
      value: "BALANCED",
      labelKey: "settings_p2p_profile_balanced",
      descriptionKey: "settings_p2p_profile_balanced_description",
    },
    {
      value: "FAST",
      labelKey: "settings_p2p_profile_fast",
      descriptionKey: "settings_p2p_profile_fast_description",
    },
  ];

  const CACHE_SIZES: { value: P2pCacheSize; labelKey: string; descriptionKey?: string }[] = [
    {
      value: "MEMORY_ONLY",
      labelKey: "settings_p2p_cache_memory_only",
      descriptionKey: "settings_p2p_cache_memory_only_description",
    },
    { value: "NONE", labelKey: "settings_p2p_cache_none" },
    { value: "GB_2", labelKey: "settings_p2p_cache_2_gb" },
    { value: "GB_5", labelKey: "settings_p2p_cache_5_gb" },
    { value: "GB_10", labelKey: "settings_p2p_cache_10_gb" },
  ];

  let settings = $state<P2pSettings | null>(null);
  let engineAvailable = $state(false);
  let engineError = $state<string | undefined>();
  let cacheState = $state<P2pCacheState>({
    usedBytes: 0,
    protectedBytes: 0,
    isClearing: false,
    hasMeasurement: false,
  });
  let streamingState = $state<P2pStreamingState>({ kind: "idle" });

  let showConsentDialog = $state(false);
  let showProfileDialog = $state(false);
  let showCacheSizeDialog = $state(false);
  let clearResult = $state<P2pCacheClearResult | null>(null);
  let clearFailed = $state(false);
  let unlisten: UnlistenFn | null = null;

  const playbackActive = $derived(
    streamingState.kind === "connecting" || streamingState.kind === "streaming",
  );
  // Clearing the cache starts the optional engine. Never offer it when
  // Linux has no engine or the user hasn't opted into P2P.
  const cacheEnabled = $derived(
    desktopPlatform !== "linux" || (engineAvailable && settings?.p2pEnabled === true),
  );
  const cacheClearAvailable = $derived(cacheEnabled && !cacheState.isClearing && !playbackActive);

  const clearCacheDescription = $derived.by(() => {
    if (!cacheEnabled) return null;
    if (cacheState.isClearing) return t("settings_p2p_clear_cache_clearing");
    if (playbackActive) return t("settings_p2p_clear_cache_playback_active");
    if (clearFailed) return t("settings_p2p_clear_cache_failed");
    if (clearResult) return t("settings_p2p_clear_cache_done", formatBytes(clearResult.reclaimedBytes));
    if (!cacheState.hasMeasurement) {
      return t("settings_p2p_clear_cache_usage_pending");
    }
    return t("settings_p2p_clear_cache_usage", formatBytes(cacheState.usedBytes));
  });

  onMount(() => {
    void load();
    void listen<{ streamingState: P2pStreamingState; cacheState: P2pCacheState }>(
      EVENT_P2P_STATE,
      (ev) => {
        streamingState = ev.payload.streamingState;
        cacheState = ev.payload.cacheState;
      },
    ).then((fn) => {
      unlisten = fn;
    });
  });

  onDestroy(() => {
    unlisten?.();
    unlisten = null;
  });

  function applySnapshot(snap: P2pUiSnapshot) {
    settings = snap.settings;
    cacheState = snap.cacheState;
    streamingState = snap.streamingState;
    engineAvailable = snap.engineAvailable;
    engineError = snap.engineError;
  }

  async function load() {
    try {
      applySnapshot(await p2pSettingsGet());
    } catch (failure) {
      console.warn("p2p settings failed", failure);
    }
  }

  async function update(patch: P2pSettingsPatch) {
    if (!settings) return;
    try {
      applySnapshot(await p2pSettingsUpdate(patch));
    } catch (failure) {
      if (desktopPlatform === "linux" && patch.p2pEnabled === true) engineError = String(failure);
      console.warn("p2p settings update failed", failure);
    }
  }

  function handleToggleP2p(checked: boolean) {
    if (checked && !settings?.p2pEnabled) {
      showConsentDialog = true;
    } else {
      void update({ p2pEnabled: checked });
    }
  }

  async function handleClearCache() {
    if (!cacheClearAvailable) return;
    clearResult = null;
    clearFailed = false;
    try {
      clearResult = await p2pClearCache();
    } catch {
      clearFailed = true;
    }
  }

  function profileLabel(profile: P2pTorrentProfile): string {
    const found = PROFILES.find((p) => p.value === profile);
    return t(found?.labelKey ?? "settings_p2p_profile_balanced");
  }

  function cacheSizeLabel(size: P2pCacheSize): string {
    const found = CACHE_SIZES.find((s) => s.value === size);
    return t(found?.labelKey ?? "settings_p2p_cache_2_gb");
  }

  function formatBytes(bytes: number): string {
    const gib = 1024 * 1024 * 1024;
    const mib = 1024 * 1024;
    if (bytes >= gib) {
      return `${(Math.round((bytes / gib) * 10) / 10).toFixed(1)} GB`;
    }
    return `${(Math.round((bytes / mib) * 10) / 10).toFixed(1)} MB`;
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_section_p2p")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_p2p_title")}
        description={engineError ?? t("settings_p2p_subtitle")}
        enabled={desktopPlatform !== "linux" || engineAvailable || settings.p2pEnabled}
        checked={settings.p2pEnabled}
        onchange={handleToggleP2p}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_p2p_hide_stats_title")}
        description={t("settings_p2p_hide_stats_subtitle")}
        checked={settings.hideTorrentStats}
        onchange={(checked) => void update({ hideTorrentStats: checked })}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_p2p_profile_title")}
        description={profileLabel(settings.torrentProfile)}
        onclick={() => (showProfileDialog = true)}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_p2p_cache_size_title")}
        description={cacheSizeLabel(settings.cacheSize)}
        onclick={() => (showCacheSizeDialog = true)}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_p2p_clear_cache_title")}
        description={clearCacheDescription}
        enabled={cacheClearAvailable}
        onclick={() => void handleClearCache()}
      />
    </div>
  </section>
{/if}

{#if showConsentDialog}
  <P2pConsentDialog
    onEnableP2p={() => {
      showConsentDialog = false;
      void update({ p2pEnabled: true });
    }}
    onDismiss={() => (showConsentDialog = false)}
  />
{/if}

<!-- `SettingsChoiceDialog`: picking an option saves it and closes the dialog. -->
{#if showProfileDialog && settings}
  <LanguageSelectionDialog
    title={t("settings_p2p_profile_title")}
    options={PROFILES.map((option) => ({
      value: option.value,
      label: t(option.labelKey),
      description: t(option.descriptionKey),
    }))}
    selectedValue={settings.torrentProfile}
    onSelect={(value) => {
      void update({ torrentProfile: value as P2pTorrentProfile });
      showProfileDialog = false;
    }}
    onDismiss={() => (showProfileDialog = false)}
  />
{/if}

{#if showCacheSizeDialog && settings}
  <LanguageSelectionDialog
    title={t("settings_p2p_cache_size_title")}
    options={CACHE_SIZES.map((option) => ({
      value: option.value,
      label: t(option.labelKey),
      ...(option.descriptionKey ? { description: t(option.descriptionKey) } : {}),
    }))}
    selectedValue={settings.cacheSize}
    onSelect={(value) => {
      void update({ cacheSize: value as P2pCacheSize });
      clearResult = null;
      showCacheSizeDialog = false;
    }}
    onDismiss={() => (showCacheSizeDialog = false)}
  />
{/if}
