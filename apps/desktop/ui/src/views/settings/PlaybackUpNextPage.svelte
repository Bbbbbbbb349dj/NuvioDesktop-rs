<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import LanguageSelectionDialog from "../../lib/settings/LanguageSelectionDialog.svelte";
  import NuvioSlider from "../../lib/settings/NuvioSlider.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    streamAutoPlaySettingsGet,
    streamAutoPlaySettingsSet,
    type StreamAutoPlaySettings,
    upNextSettingsGet,
    upNextSettingsSet,
    type NextEpisodeThresholdMode,
    type UpNextSettings,
  } from "../../lib/api";

  // Settings → Media → Playback → Up Next (`PlaybackUpNextSettings.kt`).
  let settings = $state<UpNextSettings | null>(null);
  // The binge group rows and the manual-mode gate read the stream auto-play settings.
  let streamSettings = $state<StreamAutoPlaySettings | null>(null);
  let showModeDialog = $state(false);
  let stillWatchingSlider = $state(3);
  let percentSlider = $state(99);
  let minutesSlider = $state(2);

  onMount(() => {
    void (async () => {
      try {
        const loaded = await upNextSettingsGet();
        settings = loaded;
        stillWatchingSlider = loaded.stillWatchingEpisodeThreshold;
        percentSlider = loaded.thresholdPercent;
        minutesSlider = loaded.thresholdMinutesBeforeEnd;
      } catch (failure) {
        console.warn("up next settings failed", failure);
      }
      try {
        streamSettings = await streamAutoPlaySettingsGet();
      } catch (failure) {
        console.warn("stream auto-play settings failed", failure);
      }
    })();
  });

  async function update(change: Partial<UpNextSettings>) {
    if (!settings) return;
    try {
      const next = await upNextSettingsSet({ ...settings, ...change });
      settings = next;
      stillWatchingSlider = next.stillWatchingEpisodeThreshold;
      percentSlider = next.thresholdPercent;
      minutesSlider = next.thresholdMinutesBeforeEnd;
    } catch (failure) {
      console.warn("up next settings update failed", failure);
    }
  }

  async function updateStream(change: Partial<StreamAutoPlaySettings>) {
    if (!streamSettings) return;
    try {
      streamSettings = await streamAutoPlaySettingsSet({ ...streamSettings, ...change });
    } catch (failure) {
      console.warn("stream auto-play settings update failed", failure);
    }
  }

  function formatStep(value: number): string {
    const rounded = Math.round(value * 10) / 10;
    return Number.isInteger(rounded) ? `${rounded}` : rounded.toFixed(1);
  }

  function modeLabel(mode: NextEpisodeThresholdMode): string {
    return mode === "MINUTES_BEFORE_END"
      ? t("settings_playback_threshold_mode_minutes_before_end")
      : t("settings_playback_threshold_mode_percentage");
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_section_next_episode")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_playback_auto_play_next_episode")}
        description={t("settings_playback_auto_play_next_episode_description")}
        checked={settings.autoPlayNextEpisodeEnabled}
        onchange={(autoPlayNextEpisodeEnabled) => void update({ autoPlayNextEpisodeEnabled })}
      />
      {#if settings.autoPlayNextEpisodeEnabled && (streamSettings?.mode ?? "MANUAL") === "MANUAL"}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("settings_playback_auto_play_next_episode_fallback")}
          description={t("settings_playback_auto_play_next_episode_fallback_description")}
          checked={settings.autoPlayNextEpisodeFallbackEnabled}
          onchange={(autoPlayNextEpisodeFallbackEnabled) =>
            void update({ autoPlayNextEpisodeFallbackEnabled })}
        />
      {/if}
      {#if settings.autoPlayNextEpisodeEnabled}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("settings_playback_still_watching")}
          description={t("settings_playback_still_watching_description")}
          checked={settings.stillWatchingEnabled}
          onchange={(stillWatchingEnabled) => void update({ stillWatchingEnabled })}
        />
        {#if settings.stillWatchingEnabled}
          <div class="divider"></div>
          <div class="slider-row">
            <div class="slider-head">
              <span class="slider-title">{t("settings_playback_still_watching_threshold")}</span>
              <span class="value-box">{Math.round(stillWatchingSlider)}</span>
            </div>
            <NuvioSlider
              value={stillWatchingSlider}
              min={2}
              max={6}
              step={1}
              label={t("settings_playback_still_watching_threshold")}
              oninput={(next) => (stillWatchingSlider = Math.round(next))}
              onchange={() =>
                void update({ stillWatchingEpisodeThreshold: Math.round(stillWatchingSlider) })}
            />
          </div>
        {/if}
      {/if}
      {#if streamSettings}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("settings_playback_prefer_binge_group")}
          description={t("settings_playback_prefer_binge_group_description")}
          checked={streamSettings.preferBingeGroup}
          onchange={(preferBingeGroup) => void updateStream({ preferBingeGroup })}
        />
        {#if streamSettings.preferBingeGroup}
          <div class="divider"></div>
          <SettingsSwitchRow
            title={t("settings_playback_reuse_binge_group")}
            description={t("settings_playback_reuse_binge_group_description")}
            checked={streamSettings.reuseBingeGroup}
            onchange={(reuseBingeGroup) => void updateStream({ reuseBingeGroup })}
          />
        {/if}
      {/if}
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_preload_next_episode")}
        description={t("settings_playback_preload_next_episode_description")}
        checked={settings.preloadNextEpisodeSources}
        onchange={(preloadNextEpisodeSources) => void update({ preloadNextEpisodeSources })}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_playback_threshold_mode")}
        description={modeLabel(settings.thresholdMode)}
        onclick={() => (showModeDialog = true)}
      />
      <div class="divider"></div>
      {#if settings.thresholdMode === "PERCENTAGE"}
        <div class="slider-row">
          <div class="slider-head">
            <span class="slider-title">{t("settings_playback_threshold_percentage")}</span>
            <span class="value-box">{t("settings_playback_threshold_percentage_value", formatStep(percentSlider))}</span>
          </div>
          <span class="slider-desc">{t("settings_playback_threshold_percentage_description")}</span>
          <NuvioSlider
            value={percentSlider}
            min={97}
            max={100}
            step={0.5}
            label={t("settings_playback_threshold_percentage")}
            oninput={(next) => (percentSlider = next)}
            onchange={() => void update({ thresholdPercent: percentSlider })}
          />
        </div>
      {:else}
        <div class="slider-row">
          <div class="slider-head">
            <span class="slider-title">{t("settings_playback_threshold_minutes")}</span>
            <span class="value-box">{t("settings_playback_minutes_value", formatStep(minutesSlider))}</span>
          </div>
          <span class="slider-desc">{t("settings_playback_minutes_before_end_description")}</span>
          <NuvioSlider
            value={minutesSlider}
            min={0}
            max={3.5}
            step={0.5}
            label={t("settings_playback_threshold_minutes")}
            oninput={(next) => (minutesSlider = next)}
            onchange={() => void update({ thresholdMinutesBeforeEnd: minutesSlider })}
          />
        </div>
      {/if}
    </div>
  </section>
{/if}

{#if settings && showModeDialog}
  <LanguageSelectionDialog
    title={t("settings_playback_threshold_mode")}
    options={[
      { value: "PERCENTAGE", label: t("settings_playback_threshold_mode_percentage") },
      { value: "MINUTES_BEFORE_END", label: t("settings_playback_threshold_mode_minutes_before_end") },
    ]}
    selectedValue={settings.thresholdMode}
    onSelect={(value) => {
      showModeDialog = false;
      const mode: NextEpisodeThresholdMode =
        value === "MINUTES_BEFORE_END" ? "MINUTES_BEFORE_END" : "PERCENTAGE";
      void update({ thresholdMode: mode });
    }}
    onDismiss={() => (showModeDialog = false)}
  />
{/if}

<style>
  /* The slider rows (`PlaybackStreamSettings.kt`, `PlaybackUpNextSettings.kt`, tablet): a column
     with 18 × 10 dp padding, the title row, then the Nuvio `Slider` (LXV-22). */
  .slider-row {
    display: flex;
    flex-direction: column;
    padding: 10px 18px;
  }

  .slider-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .slider-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .slider-desc {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `ValueBox`: bodyMedium SemiBold in primary, no box. */
  .value-box {
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
  }
</style>
