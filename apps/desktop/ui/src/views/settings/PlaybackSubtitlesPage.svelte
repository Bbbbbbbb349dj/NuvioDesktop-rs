<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import LanguageSelectionDialog from "../../lib/settings/LanguageSelectionDialog.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import SubtitleRenderingSection from "./SubtitleRenderingSection.svelte";
  import { effectivePlayerSettings } from "../../lib/externalPlayerSettings";
  import { AVAILABLE_LANGUAGE_OPTIONS } from "../../lib/languageOptions";
  import {
    AUTO_SYNC_TOLERANCE_OPTIONS_MS,
    EVENT_AUDIOSYNC_MODEL,
    audioSyncModelDelete,
    audioSyncModelDownload,
    audioSyncSettingsUpdate,
    audioSyncStateGet,
    autoSyncSettingsGet,
    autoSyncSettingsSet,
    externalPlayersList,
    playerSettingsGet,
    subtitleSettingsGet,
    subtitleSettingsSet,
    type AudioSamplingMode,
    type AudioSyncSettings,
    type AutoSyncPreferences,
    type SpeechModelState,
    type SubtitleSettings,
  } from "../../lib/api";

  // Settings → Playback → Subtitles (`PlaybackSubtitleSettings.kt`): preferred and secondary
  // language, the AutoSync rows (`AutoSyncPlaybackSettingsRows`), Audio Sync fallback rows
  // (`AudioSyncPlaybackSettings.kt`), Strip SDH, Use Forced Subtitles and Show Only Preferred Languages,
  // then "Subtitle rendering" (`SubtitleRenderingSection`).
  let preferences = $state<AutoSyncPreferences | null>(null);
  let subtitles = $state<SubtitleSettings | null>(null);
  let audioSync = $state<AudioSyncSettings | null>(null);
  let speechModel = $state<SpeechModelState | null>(null);
  let externalPlayer = $state(false);
  let forwardSubtitles = $state(false);
  let dialog = $state<"preferred" | "secondary" | "sampling" | null>(null);
  let unlistenModel: UnlistenFn | null = null;
  // Desktop maps a stored OFF to LOW for the label and dialog selection.
  const sampling = $derived(audioSync?.samplingMode === "HIGH" ? "HIGH" : "LOW");

  const SAMPLING_OPTIONS: { value: AudioSamplingMode; labelKey: string; description: string }[] = [
    {
      value: "LOW",
      labelKey: "audio_sync_sampling_low",
      description: "audio_sync_sampling_low_description",
    },
    {
      value: "HIGH",
      labelKey: "audio_sync_sampling_high",
      description: "audio_sync_sampling_high_description",
    },
  ];

  onMount(() => {
    void (async () => {
      try {
        const [loaded, subtitleSettings, storedPlayer, installedPlayers, audioState] = await Promise.all([
          autoSyncSettingsGet(),
          subtitleSettingsGet(),
          playerSettingsGet(),
          externalPlayersList(false),
          audioSyncStateGet(),
        ]);
        // `PlaybackSubtitleSettings.kt:60,68` read the repository's published state.
        const player = effectivePlayerSettings(storedPlayer, installedPlayers);
        preferences = loaded;
        subtitles = subtitleSettings;
        audioSync = audioState.settings;
        speechModel = audioState.model;
        externalPlayer = player.externalPlayerEnabled;
        forwardSubtitles = player.externalPlayerForwardSubtitles;
      } catch (failure) {
        console.warn("subtitle settings failed", failure);
      }
    })();
    void listen<SpeechModelState>(EVENT_AUDIOSYNC_MODEL, (ev) => {
      speechModel = ev.payload;
    }).then((fn) => {
      unlistenModel = fn;
    });
  });

  onDestroy(() => {
    unlistenModel?.();
    unlistenModel = null;
  });

  async function updateAudioSync(patch: Partial<AudioSyncSettings>) {
    try {
      const next = await audioSyncSettingsUpdate(patch);
      audioSync = next.settings;
      speechModel = next.model;
    } catch (failure) {
      console.warn("audio sync settings update failed", failure);
    }
  }

  async function handleModelAction() {
    if (!speechModel || speechModel.downloading) return;
    if (!speechModel.supported && !speechModel.downloaded) return;
    try {
      speechModel = speechModel.downloaded
        ? await audioSyncModelDelete()
        : await audioSyncModelDownload();
    } catch (failure) {
      console.warn("speech model action failed", failure);
    }
  }

  async function update(change: Partial<AutoSyncPreferences>) {
    if (!preferences) return;
    try {
      preferences = await autoSyncSettingsSet({ ...preferences, ...change });
    } catch (failure) {
      console.warn("auto sync settings update failed", failure);
    }
  }

  async function updateSubtitles(change: Partial<SubtitleSettings>) {
    if (!subtitles) return;
    try {
      subtitles = await subtitleSettingsSet({ ...subtitles, ...change });
    } catch (failure) {
      console.warn("subtitle settings update failed", failure);
    }
  }

  // Tapping cycles through the tolerance options, like upstream.
  function nextTolerance(current: number): number {
    const options = AUTO_SYNC_TOLERANCE_OPTIONS_MS;
    return options[(options.indexOf(current) + 1) % options.length];
  }

  // `languageLabelForCode`.
  function languageLabel(code: string | null): string {
    if (!code || code === "none") return t("settings_playback_option_none");
    if (code === "forced") return t("settings_playback_option_forced");
    if (code === "device") return t("settings_playback_option_device_language");
    return AVAILABLE_LANGUAGE_OPTIONS.find((option) => option.code === code)?.label ?? t("subtitle_language_unknown");
  }

  const languageOptions = AVAILABLE_LANGUAGE_OPTIONS.map((option) => ({ value: option.code, label: option.label }));
  // Preferred and secondary language stay available when subtitles go to the external player.
  const languageRowsEnabled = $derived(!externalPlayer || forwardSubtitles);
</script>

{#if preferences && subtitles}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_page_subtitles")}</h3>
    <div class="group">
      <SettingsRow
        title={t("settings_playback_preferred_subtitle_language")}
        description={languageLabel(subtitles.preferredLanguage)}
        enabled={languageRowsEnabled}
        onclick={() => (dialog = "preferred")}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_playback_secondary_subtitle_language")}
        description={languageLabel(subtitles.secondaryLanguage)}
        enabled={languageRowsEnabled}
        onclick={() => (dialog = "secondary")}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_subtitle_auto_sync")}
        description={t("settings_playback_subtitle_auto_sync_description")}
        checked={preferences.enabled}
        enabled={!externalPlayer}
        onchange={(enabled) => void update({ enabled })}
      />
      {#if preferences.enabled}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={preferences.aggressive
            ? t("settings_playback_auto_sync_mode_aggressive")
            : t("settings_playback_auto_sync_mode_passive")}
          description={preferences.aggressive
            ? t("settings_playback_auto_sync_mode_aggressive_description")
            : t("settings_playback_auto_sync_mode_passive_description")}
          checked={preferences.aggressive}
          enabled={!externalPlayer}
          onchange={(aggressive) => void update({ aggressive })}
        />
        <div class="divider"></div>
        <SettingsRow
          title={t(
            "settings_playback_auto_sync_tolerance",
            preferences.toleranceMs > 0
              ? t("settings_playback_auto_sync_tolerance_value", preferences.toleranceMs)
              : t("settings_playback_auto_sync_tolerance_off"),
          )}
          description={t("settings_playback_auto_sync_tolerance_description")}
          enabled={!externalPlayer}
          onclick={() => {
            if (!externalPlayer && preferences) void update({ toleranceMs: nextTolerance(preferences.toleranceMs) });
          }}
        />
      {/if}
      {#if audioSync && speechModel}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("audio_sync_setting_title")}
          description={t("audio_sync_setting_description")}
          checked={audioSync.fallbackEnabled}
          enabled={!externalPlayer && preferences.enabled}
          onchange={(fallbackEnabled) => void updateAudioSync({ fallbackEnabled })}
        />
        <!-- Only speech recognition needs Sherpa. Keep voice detection and sampling usable,
             and don't strand a downloaded model if the optional runtime is removed. -->
        {#if (preferences.enabled && audioSync.fallbackEnabled) || (!speechModel.supported && speechModel.downloaded)}
          <div class="divider"></div>
          <SettingsRow
            title={t("audio_sync_model_title", speechModel.sizeMb)}
            description={!speechModel.supported
              ? speechModel.error || t("addons_badge_unavailable")
              : speechModel.downloading
                ? t("audio_sync_model_downloading", Math.trunc(speechModel.progress * 100))
                : speechModel.downloaded
                  ? t("audio_sync_model_ready")
                  : speechModel.error != null
                    ? t("audio_sync_model_failed")
                    : t("audio_sync_model_description")}
            value={speechModel.downloaded
              ? t("audio_sync_model_delete")
              : t("audio_sync_model_download")}
            enabled={!speechModel.downloading && (speechModel.supported ? !externalPlayer : speechModel.downloaded)}
            onclick={() => void handleModelAction()}
          />
        {/if}
        {#if preferences.enabled && audioSync.fallbackEnabled}
          <div class="divider"></div>
          <SettingsRow
            title={t("audio_sync_sampling_title")}
            description={t("audio_sync_sampling_description")}
            value={sampling === "HIGH" ? t("audio_sync_sampling_high") : t("audio_sync_sampling_low")}
            enabled={!externalPlayer}
            onclick={() => (dialog = "sampling")}
          />
        {/if}
      {/if}
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_subtitle_strip_sdh")}
        description={t("settings_playback_subtitle_strip_sdh_description")}
        checked={subtitles.stripSdh}
        enabled={!externalPlayer}
        onchange={(stripSdh) => void updateSubtitles({ stripSdh })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_subtitle_use_forced")}
        description={t("settings_playback_subtitle_use_forced_description")}
        checked={subtitles.useForcedSubtitles}
        enabled={!externalPlayer}
        onchange={(useForcedSubtitles) => void updateSubtitles({ useForcedSubtitles })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_subtitle_show_preferred_only")}
        description={subtitles.hasPreferredLanguage
          ? t("settings_playback_subtitle_show_preferred_only_description")
          : t("settings_playback_subtitle_show_preferred_only_needs_language")}
        checked={subtitles.showOnlyPreferredLanguages && subtitles.hasPreferredLanguage}
        enabled={!externalPlayer && subtitles.hasPreferredLanguage}
        onchange={(showOnlyPreferredLanguages) => void updateSubtitles({ showOnlyPreferredLanguages })}
      />
    </div>
  </section>
  <SubtitleRenderingSection {externalPlayer} />
{/if}

{#if dialog === "preferred" && subtitles}
  <LanguageSelectionDialog
    title={t("settings_playback_preferred_subtitle_language")}
    options={[
      { value: "none", label: t("settings_playback_option_none") },
      { value: "device", label: t("settings_playback_option_device_language") },
      { value: "forced", label: t("settings_playback_option_forced") },
      ...languageOptions,
    ]}
    selectedValue={subtitles.preferredLanguage}
    onSelect={(value) => {
      dialog = null;
      void updateSubtitles({ preferredLanguage: value ?? "none" });
    }}
    onDismiss={() => (dialog = null)}
  />
{:else if dialog === "secondary" && subtitles}
  <LanguageSelectionDialog
    title={t("settings_playback_secondary_subtitle_language")}
    options={[
      { value: null, label: t("settings_playback_option_none") },
      { value: "forced", label: t("settings_playback_option_forced") },
      ...languageOptions,
    ]}
    selectedValue={subtitles.secondaryLanguage}
    onSelect={(value) => {
      dialog = null;
      void updateSubtitles({ secondaryLanguage: value });
    }}
    onDismiss={() => (dialog = null)}
  />
{:else if dialog === "sampling" && audioSync}
  <DialogSurface
    title={t("audio_sync_sampling_title")}
    message={t("audio_sync_sampling_description")}
    onDismissRequest={() => (dialog = null)}
  >
    {#each SAMPLING_OPTIONS as opt (opt.value)}
      <DialogOption
        text={t(opt.labelKey)}
        description={t(opt.description)}
        selected={sampling === opt.value}
        onclick={() => {
          void updateAudioSync({ samplingMode: opt.value });
          dialog = null;
        }}
      />
    {/each}
    <DialogButtons>
      <DialogButton text={t("action_done")} onclick={() => (dialog = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
</style>
