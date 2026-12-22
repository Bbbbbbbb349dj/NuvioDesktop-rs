<script lang="ts">
  import { t } from "../i18n.svelte";

  import Icon from "../Icon.svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";
  import type { SeasonWatchedActions } from "../api";

  // `SeasonWatchedActionSheet`: the season title, a divider, the season toggle and, while a
  // previous season has unwatched episodes, "Mark previous seasons as watched".
  let {
    seasonLabel,
    actions,
    onDismiss,
    onToggleSeasonWatched,
    onMarkPreviousSeasonsWatched,
  }: {
    seasonLabel: string;
    actions: SeasonWatchedActions;
    onDismiss: () => void;
    onToggleSeasonWatched: () => void;
    onMarkPreviousSeasonsWatched: () => void;
  } = $props();

  function run(action: () => void) {
    action();
    onDismiss();
  }
</script>

<NuvioModalBottomSheet label={seasonLabel} onDismissRequest={onDismiss}>
  <div class="sheet">
    <span class="season-title">{seasonLabel}</span>
    <div class="divider"></div>
    <button type="button" class="action" onclick={() => run(onToggleSeasonWatched)}>
      <span class="action-icon"><Icon name="playlistAddCheckCircle" size={24} /></span>
      <span class="action-title"
        >{actions.seasonWatched
          ? t("episode_mark_season_unwatched", seasonLabel)
          : t("episode_mark_season_watched", seasonLabel)}</span
      >
    </button>
    {#if actions.canMarkPreviousSeasons}
      <button type="button" class="action" onclick={() => run(onMarkPreviousSeasonsWatched)}>
        <span class="action-icon"><Icon name="doneAll" size={24} /></span>
        <span class="action-title">{t("episode_mark_previous_seasons_watched")}</span>
      </button>
    {/if}
  </div>
</NuvioModalBottomSheet>

<style>
  .sheet {
    display: flex;
    flex-direction: column;
    padding-bottom: 16px;
  }

  /* `titleLarge` SemiBold, one line, 16 × 14 dp padding. */
  .season-title {
    padding: 14px 16px;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* `NuvioBottomSheetDivider`. */
  .divider {
    height: 1px;
    margin: 0 16px;
    background: var(--nuvio-border);
  }

  /* `NuvioBottomSheetActionRow`. */
  .action {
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

  :root:not([data-nav-active="true"]) .action:hover {
    background: var(--nuvio-overlay-hover);
  }

  .action:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .action-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
    color: var(--nuvio-accent);
  }

  .action-title {
    flex: 1;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
