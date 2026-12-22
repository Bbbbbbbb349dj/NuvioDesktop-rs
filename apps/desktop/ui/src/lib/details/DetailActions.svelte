<script lang="ts">
  import { onDestroy } from "svelte";
  import { t } from "../i18n.svelte";
  import { controllerState } from "../controller.svelte";
  import {
    DETAIL_TOOLTIP_DELAY_MS,
    detailTooltipVisible,
    nextDetailTooltip,
    tooltipPlacement,
  } from "../desktopUiBehavior";

  import Icon from "../Icon.svelte";
  import { posterLongPress } from "../posterLongPress";

  // `DetailActionButtons.kt` / `DetailActions` (`isTablet = true`), with the Play surface and the
  // expandable secondary actions (Watched, then Save). `DetailIconAction` rotates the More icon 90°.
  let {
    playLabel,
    playEnabled,
    isSaved,
    isWatched,
    shuffleEnabled = false,
    onShuffleClick = undefined,
    onPlay,
    onPlayLongClick = undefined,
    onToggleWatched,
    onToggleSaved,
    onChooseList,
    onBackdrop = true,
  }: {
    playLabel: string;
    playEnabled: boolean;
    isSaved: boolean;
    isWatched: boolean;
    shuffleEnabled?: boolean;
    onShuffleClick?: () => void;
    onPlay: () => void;
    onPlayLongClick?: () => void;
    onToggleWatched: () => void;
    onToggleSaved: () => void;
    onChooseList: () => void;
    /** `LocalOnBackdrop` (`backgroundMode.usesBackdropBackground`) for `backdropControlColor`. */
    onBackdrop?: boolean;
  } = $props();

  let expanded = $state(false);
  let hoveredLabel = $state<string | null>(null);
  let tooltipEl = $state<HTMLElement | null>(null);
  let tooltipStyle = $state("left:0px;top:0px");
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  let hoveredElement: HTMLElement | null = null;

  const shuffleLabel = $derived(shuffleEnabled ? t("shuffle_stop") : t("random_episode_title"));
  const watchedLabel = $derived(isWatched ? t("hero_mark_unwatched") : t("hero_mark_watched"));
  const savedLabel = $derived(isSaved ? t("hero_remove_from_library") : t("hero_add_to_library"));
  const menuLabel = $derived(t("details_actions_menu_label"));
  // `pinnedAction = shuffleAction?.takeIf { shuffleEnabled }`: an active shuffle sits next to
  // Play, outside the menu (`DesktopDetailHero.kt:385-399`).
  const shufflePinned = $derived(!!onShuffleClick && shuffleEnabled);
  const secondaryCount = $derived((onShuffleClick && !shuffleEnabled ? 1 : 0) + 2);
  const secondaryWidth = $derived(secondaryCount * 56 + (secondaryCount - 1) * 12);

  function cancelTooltip() {
    if (hoverTimer !== undefined) {
      clearTimeout(hoverTimer);
      hoverTimer = undefined;
    }
    hoveredLabel = null;
    hoveredElement = null;
  }

  function hideTooltip() {
    cancelTooltip();
  }

  async function positionTooltip() {
    const anchor = hoveredElement;
    const tooltip = tooltipEl;
    if (!anchor || !tooltip) return;
    const a = anchor.getBoundingClientRect();
    const tip = tooltip.getBoundingClientRect();
    const placement = tooltipPlacement(
      { left: a.left, right: a.right, top: a.top, bottom: a.bottom, width: a.width },
      { width: tip.width, height: tip.height },
      { width: window.innerWidth, height: window.innerHeight },
    );
    tooltipStyle = `left:${placement.left}px;top:${placement.top}px`;
  }

  function scheduleTooltip(event: PointerEvent, label: string) {
    if (!detailTooltipVisible(controllerState.isNavigationActive)) return;
    cancelTooltip();
    hoveredElement = event.currentTarget as HTMLElement;
    hoverTimer = setTimeout(() => {
      hoverTimer = undefined;
      if (!hoveredElement || !detailTooltipVisible(controllerState.isNavigationActive)) return;
      hoveredLabel = nextDetailTooltip(null, label, controllerState.isNavigationActive);
      void Promise.resolve().then(positionTooltip);
    }, DETAIL_TOOLTIP_DELAY_MS);
  }

  $effect(() => {
    if (controllerState.isNavigationActive && hoveredLabel) cancelTooltip();
  });

  onDestroy(() => {
    if (hoverTimer !== undefined) clearTimeout(hoverTimer);
  });

  const PLAY_PATH =
    "M21.4086 9.35258C23.5305 10.5065 23.5305 13.4935 21.4086 14.6474L8.59662 21.6145C6.53435 22.736 4 21.2763 4 18.9671L4 5.0329C4 2.72368 6.53435 1.26402 8.59661 2.38548L21.4086 9.35258Z";
  const ADD_PATH = "M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z";
  // `Icons.Default.Check` (the desktop hero's saved icon, `DesktopDetailHero.kt:420-424`).
  const CHECK_PATH = "M9 16.17 4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41z";
  const MORE_PATH =
    "M6 10c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2zm12 0c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2zm-6 0c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2z";
</script>

<div class="actions" class:on-backdrop={onBackdrop}>
  <button
    type="button"
    class="play"
    class:disabled={!playEnabled}
    disabled={!playEnabled}
    onclick={onPlay}
    use:posterLongPress={onPlayLongClick}
  >
    <svg class="play-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d={PLAY_PATH} />
    </svg>
    <span>{playLabel}</span>
  </button>

  {#if shufflePinned}
    <button
      type="button"
      class="icon-action pinned active"
      aria-label={shuffleLabel}
      onclick={() => { hideTooltip(); onShuffleClick?.(); }}
      onpointerenter={(event) => scheduleTooltip(event, shuffleLabel)}
      onpointerleave={hideTooltip}
      onpointerdown={hideTooltip}
    >
      <Icon name="shuffle" size={21} />
    </button>
  {/if}

  <div class="secondary" class:expanded style:width={expanded ? `${secondaryWidth}px` : undefined}>
    {#if onShuffleClick && !shuffleEnabled}
      <button
        type="button"
        class="icon-action"
        aria-label={shuffleLabel}
        onclick={() => { hideTooltip(); onShuffleClick?.(); }}
        onpointerenter={(event) => scheduleTooltip(event, shuffleLabel)}
        onpointerleave={hideTooltip}
        onpointerdown={hideTooltip}
      >
        <Icon name="shuffle" size={21} />
      </button>
    {/if}
    <button
      type="button"
      class="icon-action"
      class:active={isWatched}
      aria-label={watchedLabel}
      onclick={() => { hideTooltip(); onToggleWatched(); }}
      onpointerenter={(event) => scheduleTooltip(event, watchedLabel)}
      onpointerleave={hideTooltip}
      onpointerdown={hideTooltip}
    >
      <Icon name={isWatched ? "checkCircle" : "checkCircleOutline"} size={21} />
    </button>
    <button
      type="button"
      class="icon-action"
      class:active={isSaved}
      aria-label={savedLabel}
      onclick={() => { hideTooltip(); onToggleSaved(); }}
      onpointerenter={(event) => scheduleTooltip(event, savedLabel)}
      onpointerleave={hideTooltip}
      onpointerdown={hideTooltip}
      use:posterLongPress={onChooseList}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d={isSaved ? CHECK_PATH : ADD_PATH} />
      </svg>
    </button>
  </div>

  <button
    type="button"
    class="more"
    class:expanded
    aria-label={menuLabel}
    aria-expanded={expanded}
    onclick={() => { hideTooltip(); expanded = !expanded; }}
    onpointerenter={(event) => scheduleTooltip(event, menuLabel)}
    onpointerleave={hideTooltip}
    onpointerdown={hideTooltip}
  >
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d={MORE_PATH} />
    </svg>
  </button>
</div>
{#if hoveredLabel}
  <div class="action-tooltip" role="tooltip" bind:this={tooltipEl} style={tooltipStyle}>{hoveredLabel}</div>
{/if}

<style>
  .actions {
    display: flex;
    align-items: center;
    width: 100%;
    max-width: 520px;
    height: 56px;
  }

  /* `Surface` with `onBackground` / `background`, 56 dp high, 40 dp corners. */
  .play {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 56px;
    border: 0;
    border-radius: 40px;
    background: var(--nuvio-text);
    color: var(--nuvio-bg);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .play.disabled,
  .play:disabled {
    background: var(--nuvio-surface-card);
    color: color-mix(in srgb, var(--nuvio-text) 38%, transparent);
    cursor: default;
  }

  .play-icon {
    width: 20px;
    height: 20px;
    fill: currentColor;
  }

  .play:focus-visible,
  .more:focus-visible,
  .icon-action:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  /* The secondary actions grow from width 0 (menuProgress), 12 dp apart and before More, after
     the fixed `Spacer(12.dp)` that follows Play (`DetailActionButtons.kt:182-183`). */
  .secondary {
    margin-left: 12px;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 0;
    height: 56px;
    overflow: hidden;
    transition:
      width 240ms cubic-bezier(0.4, 0, 0.2, 1),
      margin-right 240ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .secondary.expanded {
    margin-right: 12px;
    overflow: visible;
  }

  /* `backdropControlColor(surfaceVariant)`: on the Dominant and Cinematic backgrounds
     (`LocalOnBackdrop`) the inactive circle is textPrimary at the hover opacity (8%); the Normal
     background keeps surfaceVariant (the More button at 0.82). */
  .icon-action,
  .more {
    position: relative;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 56px;
    height: 56px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
    color: var(--nuvio-text);
    cursor: pointer;
    transition:
      background 180ms ease,
      color 180ms ease;
  }

  .action-tooltip {
    position: fixed;
    z-index: 2000;
    max-width: calc(100vw - 16px);
    padding: 4px 8px;
    border-radius: 4px;
    background: #322f35;
    color: #f5f7f8;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
    box-shadow: 0 2px 8px rgb(0 0 0 / 35%);
  }

  .icon-action {
    opacity: 0;
    transform: scale(0.86);
    transition:
      opacity 240ms ease,
      transform 240ms ease,
      background 180ms ease,
      color 180ms ease;
  }

  .secondary.expanded .icon-action {
    opacity: 1;
    transform: scale(1);
  }

  .actions:not(.on-backdrop) .icon-action {
    background: var(--nuvio-surface-card);
  }

  .actions:not(.on-backdrop) .more {
    background: color-mix(in srgb, var(--nuvio-surface-card) 82%, transparent);
  }

  /* `pinnedAction`: 12 dp after Play, always shown (`progress = 1f`). */
  .icon-action.pinned {
    margin-left: 12px;
    opacity: 1;
    transform: none;
  }

  .actions .icon-action.active,
  .actions .more.expanded {
    background: var(--nuvio-text);
    color: var(--nuvio-bg);
  }

  .icon-action svg {
    width: 21px;
    height: 21px;
    fill: currentColor;
  }

  .more svg {
    width: 24px;
    height: 24px;
    fill: currentColor;
    transition: transform 240ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .more.expanded svg {
    transform: rotate(90deg);
  }
</style>
