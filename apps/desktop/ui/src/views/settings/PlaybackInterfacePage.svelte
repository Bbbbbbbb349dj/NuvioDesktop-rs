<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import Icon from "../../lib/Icon.svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { playerSettingsGet, playerSettingsSet, type PlayerSettings } from "../../lib/api";

  // Settings → Playback → Player interface (`PlaybackInterfaceSettings.kt`). The upstream page
  // also has the mobile-only Legacy layout and Touch Gestures switches; the desktop port shows
  // the switches that apply to the desktop player.
  let settings = $state<PlayerSettings | null>(null);
  let externalPlayer = $state(false);
  let showHoldSpeedDialog = $state(false);

  const HOLD_SPEED_OPTIONS = [1.25, 1.5, 1.75, 2, 2.5, 3];

  onCloudChange(["settings"], () => void load());
  onMount(() => {
    void load();
  });

  async function load() {
    try {
      settings = await playerSettingsGet();
      externalPlayer = settings.externalPlayerEnabled;
    } catch (failure) {
      console.warn("player interface settings failed", failure);
    }
  }

  async function update(change: Partial<PlayerSettings>) {
    if (!settings) return;
    try {
      settings = await playerSettingsSet({ ...settings, ...change });
    } catch (failure) {
      console.warn("player interface settings update failed", failure);
    }
  }

  // `formatPlaybackSpeedLabel`: `speed.toString().trimEnd('0').trimEnd('.') + "x"`.
  function formatSpeedLabel(speed: number): string {
    return `${Number(speed)}x`;
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_page_interface")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_playback_show_loading_overlay")}
        description={t("settings_playback_show_loading_overlay_description")}
        checked={settings.showLoadingOverlay}
        onchange={(showLoadingOverlay) => void update({ showLoadingOverlay })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("playback_show_loading_status")}
        description={t("playback_show_loading_status_sub")}
        checked={settings.showPlayerLoadingStatus}
        onchange={(showPlayerLoadingStatus) => void update({ showPlayerLoadingStatus })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_pause_overlay")}
        description={t("settings_playback_pause_overlay_description")}
        checked={settings.pauseOverlayEnabled}
        onchange={(pauseOverlayEnabled) => void update({ pauseOverlayEnabled })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_parental_guide")}
        description={t("settings_playback_parental_guide_description")}
        checked={settings.showParentalGuide}
        onchange={(showParentalGuide) => void update({ showParentalGuide })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_hold_to_speed")}
        description={t("settings_playback_hold_to_speed_description")}
        checked={settings.holdToSpeedEnabled}
        enabled={!externalPlayer}
        onchange={(holdToSpeedEnabled) => void update({ holdToSpeedEnabled })}
      />
      {#if settings.holdToSpeedEnabled && !externalPlayer}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_hold_speed")}
          description={formatSpeedLabel(settings.holdToSpeedValue)}
          onclick={() => (showHoldSpeedDialog = true)}
        />
      {/if}
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_exo_chapters")}
        description={t("settings_playback_chapters_description")}
        checked={settings.androidExoChaptersEnabled}
        enabled={!externalPlayer}
        onchange={(androidExoChaptersEnabled) => void update({ androidExoChaptersEnabled })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_chapter_title")}
        description={t("settings_playback_chapter_title_description")}
        checked={settings.chapterTitleEnabled}
        enabled={!externalPlayer && settings.androidExoChaptersEnabled}
        onchange={(chapterTitleEnabled) => void update({ chapterTitleEnabled })}
      />
    </div>
  </section>
{/if}

{#if settings && showHoldSpeedDialog}
  <!-- `HoldToSpeedValueDialog`: `DialogSurface` with the six speeds and Done. -->
  <DialogSurface
    title={t("settings_playback_hold_speed")}
    onDismissRequest={() => (showHoldSpeedDialog = false)}
  >
    <div class="options" role="radiogroup" aria-label={t("settings_playback_hold_speed")}>
      {#each HOLD_SPEED_OPTIONS as speed (speed)}
        {@const selected = speed === settings.holdToSpeedValue}
        <button
          type="button"
          class="option"
          class:selected
          role="radio"
          aria-checked={selected}
          onclick={() => {
            showHoldSpeedDialog = false;
            void update({ holdToSpeedValue: speed });
          }}
        >
          <span class="option-copy">
            <span class="option-label">{formatSpeedLabel(speed)}</span>
          </span>
          {#if selected}<Icon name="roundedCheck" size={20} />{/if}
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_done")} onclick={() => (showHoldSpeedDialog = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 420px;
    overflow-y: auto;
  }

  /* `DialogOption`: radius 12, 14 × 12 dp, textPrimary at 6 % (accent at 15 % when selected). */
  .option {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 0;
    border-radius: 12px;
    background: rgb(245 247 248 / 6%);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }

  .option-copy {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
    font-weight: 600;
  }

  .option :global(svg) {
    color: var(--nuvio-accent);
  }

  .option:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }
</style>
