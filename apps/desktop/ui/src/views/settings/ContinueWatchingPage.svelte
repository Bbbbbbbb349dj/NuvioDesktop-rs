<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import Icon from "../../lib/Icon.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    continueWatchingPreferencesGet,
    continueWatchingPreferencesSet,
    type ContinueWatchingClickAction,
    type ContinueWatchingPreferences,
    type ContinueWatchingSectionStyle,
    type ContinueWatchingSortMode,
  } from "../../lib/api";

  // Settings → Layout → Continue Watching (`continueWatchingSettingsContent`). "Show Premieres
  // in Continue Watching" is ported and persisted/synced; the library premiere items it gates
  // arrive with `features/calendar` (M4).

  let preferences = $state<ContinueWatchingPreferences | null>(null);
  let dialog = $state<"clickAction" | "sortMode" | null>(null);

  const STYLES: { id: ContinueWatchingSectionStyle; labelKey: string; descriptionKey: string }[] = [
    {
      id: "Card",
      labelKey: "settings_continue_watching_style_card",
      descriptionKey: "settings_continue_watching_style_card_description",
    },
    {
      id: "Wide",
      labelKey: "settings_continue_watching_style_wide",
      descriptionKey: "settings_continue_watching_style_wide_description",
    },
    {
      id: "Poster",
      labelKey: "settings_continue_watching_style_poster",
      descriptionKey: "settings_continue_watching_style_poster_description",
    },
  ];

  const CLICK_ACTIONS: { id: ContinueWatchingClickAction; labelKey: string; descriptionKey: string }[] = [
    {
      id: "STREAM",
      labelKey: "settings_continue_watching_click_action_stream",
      descriptionKey: "settings_continue_watching_click_action_stream_desc",
    },
    {
      id: "DETAILS",
      labelKey: "settings_continue_watching_click_action_details",
      descriptionKey: "settings_continue_watching_click_action_details_desc",
    },
    {
      id: "DETAILS_FOR_UPCOMING",
      labelKey: "settings_continue_watching_click_action_details_upcoming",
      descriptionKey: "settings_continue_watching_click_action_details_upcoming_desc",
    },
  ];

  const SORT_MODES: { id: ContinueWatchingSortMode; labelKey: string; descriptionKey: string }[] = [
    {
      id: "DEFAULT",
      labelKey: "settings_continue_watching_sort_mode_default",
      descriptionKey: "settings_continue_watching_sort_mode_default_desc",
    },
    {
      id: "STREAMING_STYLE",
      labelKey: "settings_continue_watching_sort_mode_streaming",
      descriptionKey: "settings_continue_watching_sort_mode_streaming_desc",
    },
    {
      id: "SPLIT_UPCOMING",
      labelKey: "settings_continue_watching_sort_mode_split_upcoming",
      descriptionKey: "settings_continue_watching_sort_mode_split_upcoming_desc",
    },
  ];

  // `ContinueWatchingSectionStyle.Poster` cards show no episode thumbnails, so the thumbnail
  // and blur switches then speak of the calendar.
  const episodeThumbnailsApply = $derived(preferences?.style !== "Poster");

  onCloudChange(["settings"], () => void load());
  onMount(() => void load());

  async function load() {
    try {
      preferences = await continueWatchingPreferencesGet();
    } catch (failure) {
      console.warn("continue watching preferences failed", failure);
    }
  }

  async function update(change: Partial<ContinueWatchingPreferences>) {
    if (!preferences) return;
    const previous = preferences;
    preferences = { ...preferences, ...change };
    try {
      preferences = await continueWatchingPreferencesSet(preferences);
    } catch (failure) {
      preferences = previous;
      console.warn("continue watching preference not stored", failure);
    }
  }

  function choose(change: Partial<ContinueWatchingPreferences>) {
    dialog = null;
    void update(change);
  }

  function clickActionLabel(id: ContinueWatchingClickAction | undefined): string {
    const action = CLICK_ACTIONS.find((entry) => entry.id === id);
    return action ? t(action.labelKey) : "";
  }

  function sortModeLabel(id: ContinueWatchingSortMode | undefined): string {
    const mode = SORT_MODES.find((entry) => entry.id === id);
    return mode ? t(mode.labelKey) : "";
  }
</script>

{#if preferences}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_continue_watching_section_visibility")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_continue_watching_show_title")}
        description={t("settings_continue_watching_show_description")}
        checked={preferences.isVisible}
        onchange={(isVisible) => void update({ isVisible })}
      />
    </div>
  </section>
  <section class="settings-section">
    <h3 class="section-label">{t("settings_continue_watching_section_card_style")}</h3>
    <!-- `ContinueWatchingStyleSelector`: three equal options 12 dp apart. -->
    <div class="styles" role="radiogroup" aria-label={t("compose_settings_page_poster_customization")}>
      {#each STYLES as option (option.id)}
        {@const selected = preferences.style === option.id}
        <button
          type="button"
          class="style-option"
          class:selected
          role="radio"
          aria-checked={selected}
          onclick={() => void update({ style: option.id })}
        >
          <span class="style-check" class:visible={selected}><Icon name="checkCircle" size={24} /></span>
          <span class="style-preview-box">
            <!-- `ContinueWatchingStylePreview`. -->
            <span class="style-preview" class:selected>
              {#if option.id === "Card"}
                <span class="pv-card">
                  <span class="pv-card-shade"></span>
                  <span class="pv-card-badge"></span>
                  <span class="pv-card-lines">
                    <span class="pv-line" style="width: 28px; height: 5px; background: rgb(255 255 255 / 55%)"></span>
                    <span class="pv-line" style="width: 58px; height: 7px; background: rgb(255 255 255 / 75%)"></span>
                  </span>
                  <span class="pv-bar pv-card-bar"><span style="width: 55%"></span></span>
                </span>
              {:else if option.id === "Wide"}
                <span class="pv-wide">
                  <span class="pv-wide-strip"></span>
                  <span class="pv-wide-body">
                    <span class="pv-line" style="width: 70%; height: 8px; background: rgb(245 247 248 / 20%)"></span>
                    <span class="pv-line" style="width: 50%; height: 6px; background: rgb(245 247 248 / 14%)"></span>
                    <span class="pv-bar pv-tint" style="height: 4px"><span style="width: 60%"></span></span>
                  </span>
                </span>
              {:else}
                <span class="pv-poster">
                  <span class="pv-poster-frame">
                    <span class="pv-poster-pill">
                      <span class="pv-bar pv-tint" style="width: 40px; height: 4px"><span style="width: 45%"></span></span>
                    </span>
                  </span>
                  <span class="pv-poster-copy">
                    <span class="pv-poster-lines">
                      <span class="pv-line" style="width: 85%; height: 7px; background: rgb(245 247 248 / 18%)"></span>
                      <span class="pv-line" style="width: 55%; height: 6px; background: rgb(245 247 248 / 12%)"></span>
                    </span>
                    <span class="pv-line pv-poster-code"></span>
                  </span>
                </span>
              {/if}
            </span>
          </span>
          <span class="style-label">{t(option.labelKey)}</span>
          <span class="style-description">{t(option.descriptionKey)}</span>
        </button>
      {/each}
    </div>
  </section>
  <section class="settings-section">
    <h3 class="section-label">{t("settings_continue_watching_section_up_next_behavior")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={episodeThumbnailsApply
          ? t("settings_continue_watching_use_episode_thumbnails_title")
          : t("settings_continue_watching_use_episode_thumbnails_calendar_title")}
        description={episodeThumbnailsApply
          ? t("settings_continue_watching_use_episode_thumbnails_description")
          : t("settings_continue_watching_calendar_only_description")}
        checked={preferences.use_episode_thumbnails_in_cw}
        onchange={(value) => void update({ use_episode_thumbnails_in_cw: value })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_continue_watching_up_next_title")}
        description={t("settings_continue_watching_up_next_description")}
        checked={preferences.upNextFromFurthestEpisode}
        onchange={(upNextFromFurthestEpisode) => void update({ upNextFromFurthestEpisode })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_continue_watching_show_unaired_next_up_title")}
        description={t("settings_continue_watching_show_unaired_next_up_description")}
        checked={preferences.show_unaired_next_up}
        onchange={(value) => void update({ show_unaired_next_up: value })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_continue_watching_show_premieres_title")}
        description={t("settings_continue_watching_show_premieres_description")}
        checked={preferences.show_premieres_in_cw}
        onchange={(show_premieres_in_cw) => void update({ show_premieres_in_cw })}
      />
      {#if preferences.use_episode_thumbnails_in_cw}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={episodeThumbnailsApply
            ? t("settings_continue_watching_blur_next_up_title")
            : t("settings_continue_watching_blur_calendar_title")}
          description={episodeThumbnailsApply
            ? t("settings_continue_watching_blur_next_up_description")
            : t("settings_continue_watching_calendar_only_description")}
          checked={preferences.blur_continue_watching_next_up}
          onchange={(value) => void update({ blur_continue_watching_next_up: value })}
        />
      {/if}
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_continue_watching_click_action_title")}
        description={clickActionLabel(preferences?.click_action)}
        onclick={() => (dialog = "clickAction")}
      />
    </div>
  </section>
  <section class="settings-section">
    <h3 class="section-label">{t("settings_continue_watching_section_on_launch")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_continue_watching_resume_prompt_title")}
        description={t("settings_continue_watching_resume_prompt_description")}
        checked={preferences.showResumePromptOnLaunch}
        onchange={(showResumePromptOnLaunch) => void update({ showResumePromptOnLaunch })}
      />
    </div>
  </section>
  <section class="settings-section">
    <h3 class="section-label">{t("settings_continue_watching_section_sort_order")}</h3>
    <div class="group">
      <SettingsRow
        title={t("settings_continue_watching_sort_mode_title")}
        description={sortModeLabel(preferences?.sort_mode)}
        onclick={() => (dialog = "sortMode")}
      />
    </div>
  </section>
{/if}

{#if dialog && preferences}
  {@const options = dialog === "clickAction" ? CLICK_ACTIONS : SORT_MODES}
  {@const current = dialog === "clickAction" ? preferences.click_action : preferences.sort_mode}
  <!-- `ContinueWatchingClickActionDialog` / `ContinueWatchingSortModeDialog`: `DialogOption`s
       8 dp apart; picking one stores it and closes. -->
  <DialogSurface title={dialog === "clickAction"
      ? t("settings_continue_watching_click_action_title")
      : t("settings_continue_watching_sort_mode_title")} onDismissRequest={() => (dialog = null)}>
    <div class="options" role="radiogroup">
      {#each options as option (option.id)}
        {@const selected = option.id === current}
        <button
          type="button"
          class="option"
          class:selected
          role="radio"
          aria-checked={selected}
          onclick={() =>
            choose(
              dialog === "clickAction"
                ? { click_action: option.id as ContinueWatchingClickAction }
                : { sort_mode: option.id as ContinueWatchingSortMode },
            )}
        >
          <span class="option-text">
            <span class="option-label">{t(option.labelKey)}</span>
            <span class="option-description">{t(option.descriptionKey)}</span>
          </span>
          {#if selected}<Icon name="roundedCheck" size={20} />{/if}
        </button>
      {/each}
    </div>
  </DialogSurface>
{/if}

<style>
  .styles {
    display: flex;
    gap: 12px;
  }

  /* `ContinueWatchingStyleOption` (tablet): surface (primary at 8 % when selected), 12 dp
     corners, 12 × 14 dp, centred items 8 dp apart. */
  .style-option {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 14px 12px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface);
    color: var(--nuvio-text);
    font: inherit;
    cursor: pointer;
  }

  .style-option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }

  .style-check {
    align-self: flex-end;
    display: flex;
    padding-bottom: 4px;
    color: var(--nuvio-accent);
    opacity: 0;
  }

  .style-check.visible {
    opacity: 1;
  }

  .style-preview-box {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 96px;
  }

  /* bodyMedium SemiBold (primary when selected), one line. */
  .style-label {
    max-width: 100%;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .style-option.selected .style-label {
    color: var(--nuvio-accent);
  }

  /* bodySmall, onSurfaceVariant, two lines. */
  .style-description {
    display: -webkit-box;
    overflow: hidden;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    text-align: center;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  /* `ContinueWatchingStylePreview`: 12 dp corners, surface (primary at 10 % when selected),
     12 × 16 dp. Placeholder shapes use outlineVariant (#49454F) at 65 %. */
  .style-preview {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px 12px;
    border-radius: 12px;
    background: var(--nuvio-surface);
  }

  .style-preview.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 10%, transparent);
  }

  .pv-line {
    display: block;
    border-radius: 2px;
  }

  .pv-bar {
    display: block;
    overflow: hidden;
    border-radius: 999px;
    background: rgb(0 0 0 / 30%);
  }

  .pv-bar > span {
    display: block;
    height: 100%;
    background: var(--nuvio-accent);
  }

  .pv-tint {
    width: 100%;
    background: color-mix(in srgb, var(--nuvio-accent) 16%, transparent);
  }

  .pv-card {
    position: relative;
    display: block;
    width: 100px;
    height: 56px;
    overflow: hidden;
    border-radius: 6px;
    background: rgb(73 69 79 / 65%);
  }

  .pv-card-shade {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      transparent 0%,
      color-mix(in srgb, var(--nuvio-bg) 45%, transparent) 60%,
      color-mix(in srgb, var(--nuvio-bg) 90%, transparent) 100%
    );
  }

  .pv-card-badge {
    position: absolute;
    top: 5px;
    right: 5px;
    width: 26px;
    height: 9px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--nuvio-bg) 80%, transparent);
  }

  .pv-card-lines {
    position: absolute;
    left: 7px;
    bottom: 7px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .pv-card-bar {
    position: absolute;
    left: 5px;
    right: 5px;
    bottom: 3px;
    height: 3px;
  }

  .pv-wide {
    display: flex;
    width: 100px;
    height: 60px;
    overflow: hidden;
    border-radius: 6px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 80%, transparent);
  }

  .pv-wide-strip {
    width: 40px;
    height: 100%;
    background: rgb(73 69 79 / 65%);
  }

  .pv-wide-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: space-between;
    padding: 4px;
  }

  /* Inside the 96 dp box the preview keeps 64 dp after its padding: Compose coerces the 90 dp
     frame to that height and leaves no room for the lines below it. */
  .pv-poster {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 60px;
    height: 64px;
    overflow: hidden;
  }

  .pv-poster-frame {
    position: relative;
    display: block;
    flex: none;
    height: 64px;
    border-radius: 8px;
    background: rgb(73 69 79 / 65%);
  }

  .pv-poster-pill {
    position: absolute;
    left: 50%;
    bottom: 6px;
    padding: 4px;
    transform: translateX(-50%);
    border-radius: 999px;
    background: var(--nuvio-surface);
  }

  .pv-poster-copy {
    display: flex;
    justify-content: space-between;
  }

  .pv-poster-lines {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
  }

  .pv-poster-code {
    width: 16px;
    height: 7px;
    margin: 1px 0 0 6px;
    background: rgb(245 247 248 / 16%);
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  /* `DialogOption`: `compactCard` 12 dp, 14 × 12 dp, 12 dp gap; textPrimary at `subtle` 6 %,
     accent at `selected` 15 % when selected. */
  .option {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 0;
    border-radius: 12px;
    background: rgb(245 247 248 / 6%);
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
  }

  .option :global(svg) {
    flex: none;
    color: var(--nuvio-accent);
  }

  /* Label `bodyLarge` (SemiBold when selected) over a `bodySmall` textMuted description, 2 dp
     apart. */
  .option-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .option-label {
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
  }

  .option.selected .option-label {
    font-weight: 600;
  }

  .option-description {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
</style>
