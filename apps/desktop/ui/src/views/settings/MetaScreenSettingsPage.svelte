<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";

  import { onMount } from "svelte";
  import { slide } from "svelte/transition";
  import {
    metaScreenSettingsGet,
    metaScreenSettingsUpdate,
    type MetaEpisodeCardStyle,
    type MetaScreenSectionKey,
    type MetaScreenSettings,
    type MetaScreenSettingsChange,
  } from "../../lib/api";
  import Icon from "../../lib/Icon.svelte";
  import { startPointerReorder } from "../../lib/pointerReorder";
  import NuvioChip from "../../lib/NuvioChip.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { showToast } from "../../lib/toast/toast.svelte";
  import {
    shuffleProfileGet,
    shuffleSetAvailable,
    type EpisodeShuffleProfile,
  } from "../../lib/api";
  import {
    BACKGROUND_MODES,
    EPISODE_CARD_STYLES,
    EPISODE_RATINGS_VISIBILITIES,
    META_SECTION_LABELS,
    canBeTabbed,
    isDesktopHeroOwned,
  } from "../../lib/details/metaScreenSettings";

  // Settings → Layout → Detail Page (`MetaScreenSettingsPage.kt` `metaScreenSettingsContent`,
  // `isTablet = true`, desktop). Poster Transition is hidden (`supportsPosterNavigationMotion` is
  // false on desktop); Hero Trailer Playback shows, as desktop plays YouTube trailers in the app.
  let settings = $state<MetaScreenSettings | null>(null);
  const showHeroTrailerPlaybackSetting = $derived(
    APP_FEATURE_POLICY.heroTrailerPlaybackSupported &&
      APP_FEATURE_POLICY.trailerPlaybackMode === "IN_APP",
  );
  let shuffleProfile = $state<EpisodeShuffleProfile | null>(null);

  onMount(() => {
    void metaScreenSettingsGet()
      .then((loaded) => (settings = loaded))
      .catch((failure) => console.warn("meta screen settings failed", failure));
    void shuffleProfileGet()
      .then((loaded) => (shuffleProfile = loaded))
      .catch((failure) => console.warn("shuffle profile failed", failure));
  });

  async function setShuffleAvailable(available: boolean) {
    try {
      const saved = await shuffleSetAvailable(available);
      if (!saved) {
        showToast(t("shuffle_save_failed"));
        return;
      }
      shuffleProfile = await shuffleProfileGet();
    } catch (failure) {
      console.warn("shuffle availability failed", failure);
      showToast(t("shuffle_save_failed"));
    }
  }

  async function update(change: MetaScreenSettingsChange) {
    try {
      settings = await metaScreenSettingsUpdate(change);
    } catch (failure) {
      console.warn("meta screen settings update failed", failure);
    }
  }

  // `visibleMetaSectionSettingsItems`: desktop leaves out the hero-owned sections.
  const sectionItems = $derived(settings?.items.filter((item) => !isDesktopHeroOwned(item.key)) ?? []);
  // `groupCounts`: members per tab group, only with the tab layout on.
  const groupCounts = $derived.by(() => {
    const counts = new Map<number, number>();
    if (!settings?.tabLayout) return counts;
    for (const item of sectionItems) {
      if (item.tabGroup !== null) counts.set(item.tabGroup, (counts.get(item.tabGroup) ?? 0) + 1);
    }
    return counts;
  });
  const backgroundDescription = $derived(
    BACKGROUND_MODES.find((entry) => entry.mode === settings?.backgroundMode)?.description ?? "",
  );

  // The drag handle moves a section onto the row it is dropped on (`moveByKey(from, to)`).
  let sectionListEl = $state<HTMLDivElement | null>(null);
  let dragFrom = $state<MetaScreenSectionKey | null>(null);
  let dragOver = $state<MetaScreenSectionKey | null>(null);
  function startSectionDrag(event: PointerEvent, index: number) {
    const fromItem = sectionItems[index];
    if (!fromItem) return;
    startPointerReorder({
      event,
      listEl: sectionListEl,
      itemSelector: ".section-row",
      startIndex: index,
      onStart: () => {
        dragFrom = fromItem.key;
      },
      onOverChange: (targetIndex) => {
        dragOver = targetIndex !== null ? (sectionItems[targetIndex]?.key ?? null) : null;
      },
      onCommit: (fromIdx, toIdx) => {
        const fromKey = sectionItems[fromIdx]?.key;
        const toKey = sectionItems[toIdx]?.key;
        if (fromKey && toKey && fromKey !== toKey) {
          const previous = settings;
          if (previous) {
            const items = [...previous.items];
            const fullFrom = items.findIndex((item) => item.key === fromKey);
            const fullTo = items.findIndex((item) => item.key === toKey);
            if (fullFrom !== -1 && fullTo !== -1) {
              const [moved] = items.splice(fullFrom, 1);
              items.splice(fullTo, 0, moved);
              settings = { ...previous, items };
            }
          }
          void metaScreenSettingsUpdate({ op: "move", from: fromKey, to: toKey })
            .then((loaded) => (settings = loaded))
            .catch((failure) => {
              if (previous) settings = previous;
              console.warn("meta screen settings update failed", failure);
            });
        }
      },
      onEnd: () => {
        dragFrom = null;
        dragOver = null;
      },
    });
  }
</script>

{#snippet chipRow(title: string, description: string, footer: string | null, chips: import("svelte").Snippet)}
  <!-- `SettingsChipRow` (tablet): 20 × 16 dp, 10 dp apart; title bodyLarge Medium, description
       bodyMedium textMuted 4 dp under it; chips 8 dp apart; footer bodySmall textMuted. -->
  <div class="chip-row">
    <div class="chip-row-text">
      <span class="row-title">{title}</span>
      <span class="row-desc">{description}</span>
    </div>
    <div class="chips">{@render chips()}</div>
    {#if footer !== null}<span class="footer">{footer}</span>{/if}
  </div>
{/snippet}

{#snippet episodeStylePreview(style: MetaEpisodeCardStyle)}
  <!-- `MetaEpisodeCardStylePreview`: radius 12 in surface, 12 × 16 dp padding. -->
  <span class="preview">
    {#if style === "Horizontal"}
      <!-- 128 × 80 dp, radius 8, surfaceVariant at 0.85; a 26 dp scrim band (0.36) at the bottom.
           The two text bars pad inside their own size: the top one draws 36 × 1 dp at 6, 6 and
           the bottom one (6 dp tall, 8 dp bottom padding) draws nothing. -->
      <span class="preview-horizontal">
        <span class="preview-band"></span>
        <span class="preview-top-bar"></span>
      </span>
    {:else}
      <!-- 132 × 78 dp, radius 8, surfaceVariant at 0.78: a 48 dp outlineVariant (0.65) still and
           three bars (82 % × 8, 52 % × 6, 100 % × 4 in primary at 0.55), 6 dp padding, 5 dp apart. -->
      <span class="preview-list">
        <span class="preview-still"></span>
        <span class="preview-lines">
          <span class="line line-title"></span>
          <span class="line line-subtitle"></span>
          <span class="line line-progress"></span>
        </span>
      </span>
    {/if}
  </span>
{/snippet}

{#if settings}
  {@const current = settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_meta_section_appearance")}</h3>
    <div class="group">
      {#snippet backgroundChips()}
        {#each BACKGROUND_MODES as entry (entry.mode)}
          <NuvioChip
            label={entry.label}
            selected={current.backgroundMode === entry.mode}
            onclick={() => void update({ op: "backgroundMode", mode: entry.mode })}
          />
        {/each}
      {/snippet}
      {@render chipRow(
        t("settings_meta_background_mode"),
        t("settings_meta_background_mode_description"),
        backgroundDescription,
        backgroundChips,
      )}
      {#if showHeroTrailerPlaybackSetting}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("settings_meta_hero_trailer_playback")}
          description={t(
            APP_FEATURE_POLICY.youTubeTrailerPlaybackEnabled
              ? "settings_meta_hero_trailer_playback_description"
              : "settings_meta_hero_trailer_playback_description_direct_only",
          )}
          checked={current.heroTrailerPlayback}
          onchange={(enabled) => void update({ op: "heroTrailerPlayback", enabled })}
        />
      {/if}
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_meta_tab_layout")}
        description={t("settings_meta_tab_layout_description")}
        checked={current.tabLayout}
        onchange={(enabled) => void update({ op: "tabLayout", enabled })}
      />
      <div class="divider"></div>
      <!-- `RatingsSettings` -->
      <SettingsSwitchRow
        title={t("layout_overall_ratings")}
        description={current.showOverallRatings
          ? t("layout_overall_ratings_sub_on")
          : t("layout_overall_ratings_sub_off")}
        checked={current.showOverallRatings}
        onchange={(enabled) => void update({ op: "showOverallRatings", enabled })}
      />
      <div class="divider"></div>
      {#snippet ratingChips()}
        {#each EPISODE_RATINGS_VISIBILITIES as entry (entry.visibility)}
          <NuvioChip
            label={entry.label}
            selected={current.episodeRatingsVisibility === entry.visibility}
            onclick={() => void update({ op: "episodeRatingsVisibility", visibility: entry.visibility })}
          />
        {/each}
      {/snippet}
      {@render chipRow(
        t("layout_episode_ratings"),
        t("layout_episode_ratings_sub"),
        null,
        ratingChips,
      )}
      <div class="divider"></div>
      <!-- `MetaEpisodeCardStyleSelector`: 20 × 18 dp, 12 dp apart. -->
      <div class="style-selector">
        <span class="row-title semibold">{t("settings_meta_episode_cards")}</span>
        <span class="row-desc">{t("settings_meta_episode_cards_description")}</span>
        <div class="style-options">
          {#each EPISODE_CARD_STYLES as entry (entry.style)}
            {@const selected = current.episodeCardStyle === entry.style}
            <!-- `MetaEpisodeCardStyleOption`: radius 12, primary at 0.08 when selected (surface
                 otherwise), 12 × 16 dp, 8 dp apart; a 148 dp preview with a 24 dp check. -->
            <button
              type="button"
              class="style-option"
              class:selected
              role="radio"
              aria-checked={selected}
              onclick={() => void update({ op: "episodeCardStyle", style: entry.style })}
            >
              <span class="style-preview">
                {@render episodeStylePreview(entry.style)}
                {#if selected}
                  <span class="style-check"><Icon name="roundedCheckCircle" size={24} /></span>
                {/if}
              </span>
              <span class="style-label">{entry.label}</span>
              <span class="style-desc">{entry.description}</span>
            </button>
          {/each}
        </div>
      </div>
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("random_episode_title")}
        description={t("layout_random_episode_sub")}
        checked={shuffleProfile?.available ?? false}
        onchange={(enabled) => void setShuffleAvailable(enabled)}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_meta_blur_unwatched_episodes")}
        description={t("settings_meta_blur_unwatched_episodes_description")}
        checked={current.blurUnwatchedEpisodes}
        onchange={(enabled) => void update({ op: "blurUnwatchedEpisodes", enabled })}
      />
    </div>
  </section>

  <section class="settings-section">
    <div class="section-head">
      <h3 class="section-label">{t("settings_meta_section_sections")}</h3>
      <button type="button" class="action" onclick={() => void update({ op: "reset" })}>
        {t("action_reset")}
      </button>
    </div>
    <!-- `MetaSectionReorderableList`: at most 820 dp tall, scrolling inside. -->
    <div class="group section-list" bind:this={sectionListEl}>
      {#each sectionItems as item, index (item.key)}
        {@const labels = META_SECTION_LABELS[item.key]}
        {#if index > 0}<div class="divider"></div>{/if}
        <div
          class="section-row"
          role="listitem"
          aria-label={labels.title}
          class:drag-over={dragOver === item.key && dragFrom !== item.key}
        >
          <div class="section-row-head">
            <div class="section-text">
              <span class="section-title">{labels.title}</span>
              <span class="row-desc">{labels.description}</span>
              <span class="section-status">
                <span>{item.enabled ? t("settings_homescreen_visible") : t("settings_homescreen_hidden")}</span>
                {#if current.tabLayout && item.tabGroup !== null}
                  <span class="status-dot"></span>
                  <span class="status-group">{t("settings_meta_tab_group_format", item.tabGroup)}</span>
                {/if}
              </span>
            </div>
            <!-- Material 3 `Switch`: onPrimary / primary checked, onSurfaceVariant thumb on an
                 `outlineVariant` track unchecked. -->
            <button
              type="button"
              class="inline-switch"
              class:on={item.enabled}
              style:background={item.enabled ? null : "#49454f"}
              role="switch"
              aria-checked={item.enabled}
              aria-label={`${item.enabled ? t("layout_ratings_hide") : t("layout_ratings_show")} ${labels.title}`}
              onclick={() => void update({ op: "enabled", key: item.key, enabled: !item.enabled })}
            >
              <span class="inline-thumb"></span>
            </button>
            <button
              type="button"
              class="drag"
              aria-label={t("action_reorder")}
              data-drag-scroll-ignore
              onpointerdown={(event) => startSectionDrag(event, index)}
            >
              <Icon name="dragHandle" size={24} />
            </button>
          </div>
          {#if current.tabLayout && item.enabled && canBeTabbed(item.key)}
            <!-- `AnimatedVisibility(expandVertically / shrinkVertically)`: None and Group 1–3, a
                 full group (3 members) disabled for the others; 8 dp apart, 8 dp above. -->
            <div class="group-chips" transition:slide>
              <NuvioChip
                label={t("settings_meta_none")}
                selected={item.tabGroup === null}
                onclick={() => void update({ op: "tabGroup", key: item.key, group: null })}
              />
              {#each [1, 2, 3] as groupId (groupId)}
                {@const isSelected = item.tabGroup === groupId}
                <NuvioChip
                  label={t("settings_meta_group_label", groupId)}
                  selected={isSelected}
                  enabled={isSelected || (groupCounts.get(groupId) ?? 0) < 3}
                  onclick={() => void update({ op: "tabGroup", key: item.key, group: groupId })}
                />
              {/each}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  .chip-row {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 20px;
  }

  .chip-row-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* `bodyLarge` (15 / 22) Medium, textPrimary. */
  .row-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .row-title.semibold {
    font-weight: 600;
  }

  /* `bodyMedium` (14 / 20), textMuted. */
  .row-desc {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  /* Material `bodySmall` (default font, 12 / 16, 0.4 sp), textMuted. */
  .footer,
  .section-status,
  .style-desc {
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .style-selector {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px 20px;
  }

  .style-options {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .style-option {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 16px 12px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface);
    color: inherit;
    font: inherit;
    text-align: center;
    cursor: pointer;
  }

  .style-option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, var(--nuvio-surface));
  }

  .style-option:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .style-preview {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    height: 148px;
  }

  .style-check {
    position: absolute;
    top: 0;
    right: 0;
    display: flex;
    color: var(--nuvio-accent);
  }

  /* `bodyMedium` SemiBold: primary when selected, onSurface otherwise. */
  .style-label {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .style-option.selected .style-label {
    color: var(--nuvio-accent);
  }

  .preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 16px 12px;
    border-radius: 12px;
    background: var(--nuvio-surface);
  }

  .preview-horizontal {
    position: relative;
    width: 128px;
    height: 80px;
    overflow: hidden;
    border-radius: 8px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 85%, transparent);
  }

  .preview-band {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    height: 26px;
    background: rgb(0 0 0 / 36%);
  }

  .preview-top-bar {
    position: absolute;
    top: 6px;
    left: 6px;
    width: 36px;
    height: 1px;
    background: color-mix(in srgb, var(--nuvio-text) 26%, transparent);
  }

  .preview-list {
    display: flex;
    width: 132px;
    height: 78px;
    overflow: hidden;
    border-radius: 8px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 78%, transparent);
  }

  .preview-still {
    flex: 0 0 48px;
    height: 78px;
    background: rgb(73 69 79 / 65%);
  }

  .preview-lines {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 5px;
    padding: 6px;
  }

  .line {
    display: block;
  }

  .line-title {
    width: 82%;
    height: 8px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--nuvio-text) 20%, transparent);
  }

  .line-subtitle {
    width: 52%;
    height: 6px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--nuvio-text) 16%, transparent);
  }

  .line-progress {
    width: 100%;
    height: 4px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--nuvio-accent) 55%, transparent);
  }

  .section-list {
    max-height: 820px;
    overflow-y: auto;
  }

  /* `MetaSectionRow`: 20 × 18 dp. */
  .section-row {
    padding: 18px 20px;
  }

  .section-row.drag-over {
    outline: 2px dashed var(--nuvio-accent);
    outline-offset: -2px;
  }

  .section-row-head {
    display: flex;
    align-items: center;
  }

  /* `weight(1f).padding(end = 12.dp)`, 4 dp apart. */
  .section-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding-right: 12px;
  }

  /* `bodyLarge` SemiBold, onSurface, one line. */
  .section-title {
    overflow: hidden;
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .section-status {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  /* 4 dp, radius 2, onSurfaceVariant at 0.4. */
  .status-dot {
    width: 4px;
    height: 4px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--nuvio-text-muted) 40%, transparent);
  }

  /* bodySmall Medium in primary. */
  .status-group {
    color: var(--nuvio-accent);
    font-weight: 500;
  }

  .group-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding-top: 8px;
  }
</style>
