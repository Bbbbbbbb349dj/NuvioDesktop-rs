<script lang="ts">
  import { t } from ".//i18n.svelte";

  import { fade, fly } from "svelte/transition";
  import { imageUrl as proxiedImageUrl } from "./api";
  import Icon from "./Icon.svelte";

  // `NuvioFloatingPrompt`: a card at the bottom centre (at most `sheetMaxWidth` 520 dp, 72 dp
  // above the bottom, `screenHorizontal` 16 dp in) that slides up in 400 ms and out in 300 ms,
  // dismisses itself after 15 s and when dragged down more than 80 px (both slide it away over
  // 220 ms first).
  let {
    visible,
    imageUrl,
    title,
    subtitle,
    progressFraction,
    actionLabel,
    onAction,
    onDismiss,
  }: {
    visible: boolean;
    imageUrl: string | null;
    title: string;
    subtitle: string;
    progressFraction: number;
    actionLabel: string;
    onAction: () => void;
    onDismiss: () => void;
  } = $props();

  const AUTO_DISMISS_MS = 15_000;
  const SWIPE_DISMISS_THRESHOLD = 80;
  const NORMAL_MS = 220;
  const FAST_MS = 150;

  let offset = $state(0);
  let animating = $state<number | null>(null);
  let height = $state(0);
  let dragStart: number | null = null;

  /** `sectionGap` 24 dp past the card, at least 160 dp. */
  function dismissDistance() {
    return Math.max(height + 24, 160);
  }

  function slideTo(target: number, duration: number, then?: () => void) {
    animating = duration;
    offset = target;
    window.setTimeout(() => {
      animating = null;
      then?.();
    }, duration);
  }

  $effect(() => {
    if (!visible) return;
    offset = 0;
    const timer = window.setTimeout(() => slideTo(dismissDistance(), NORMAL_MS, onDismiss), AUTO_DISMISS_MS);
    return () => clearTimeout(timer);
  });

  function onPointerDown(event: PointerEvent) {
    if ((event.target as HTMLElement).closest("button")) return;
    dragStart = event.clientY - offset;
    (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
  }

  function onPointerMove(event: PointerEvent) {
    if (dragStart === null) return;
    offset = Math.max(0, event.clientY - dragStart);
  }

  function onPointerUp() {
    if (dragStart === null) return;
    dragStart = null;
    if (offset > SWIPE_DISMISS_THRESHOLD) slideTo(dismissDistance(), NORMAL_MS, onDismiss);
    else slideTo(0, FAST_MS);
  }
</script>

{#if visible}
  <div
    class="prompt-host"
    in:fly={{ y: 120, duration: 400 }}
    out:fade={{ duration: 300 }}
  >
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="prompt"
      role="dialog"
      aria-label={t("floating_prompt_continue_where_left_off")}
      tabindex="-1"
      bind:clientHeight={height}
      style:transform="translateY({offset}px)"
      style:transition={animating !== null ? `transform ${animating}ms ease` : "none"}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
    >
      <div class="row">
        <!-- 54 × 78 dp on surfaceCard with `compactCard` 12 dp corners. -->
        <span class="art">
          {#if imageUrl}<img src={proxiedImageUrl(imageUrl, "catalogPoster")} alt="" />{/if}
        </span>
        <span class="copy">
          <span class="eyebrow">{t("floating_prompt_continue_where_left_off")}</span>
          <span class="title">{title}</span>
          <span class="subtitle">{subtitle}</span>
        </span>
        <!-- `FilledIconButton`: 42 dp circle, primary, the 20 dp rounded play icon. -->
        <button type="button" class="action" aria-label={actionLabel} onclick={onAction}>
          <Icon name="play" size={20} />
        </button>
      </div>
      <!-- 8 dp chip track (timeline track) with a 1 dp inset 6 dp fill (timeline fill). -->
      <span class="track">
        <span class="fill" style:width="{Math.min(1, Math.max(0, progressFraction)) * 100}%"></span>
      </span>
    </div>
  </div>
{/if}

<style>
  .prompt-host {
    position: fixed;
    left: 50%;
    bottom: 72px;
    z-index: 85;
    box-sizing: border-box;
    width: min(520px, 100%);
    padding: 0 16px;
    transform: translateX(-50%);
  }

  /* Surface: `shapes.card` 24 dp, surfacePopover (surfaceCard), `elevation.modal` shadow;
     `cardPaddingCompact` 14 dp and `listGap` 12 dp between the row and the bar. */
  .prompt {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    border-radius: 24px;
    background: var(--nuvio-surface-card);
    box-shadow: 0 8px 24px rgb(0 0 0 / 40%);
    color: var(--nuvio-text);
    touch-action: none;
    user-select: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-left: 2px;
  }

  .art {
    position: relative;
    flex: none;
    width: 54px;
    height: 78px;
    overflow: hidden;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
  }

  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  /* labelSmall, textMuted. */
  .eyebrow {
    color: var(--nuvio-text-muted);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* bodyLarge SemiBold, one line. */
  .title {
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* bodySmall, textMuted, one line. */
  .subtitle {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .title,
  .subtitle {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .action {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 42px;
    height: 42px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    cursor: pointer;
  }

  .track {
    display: block;
    box-sizing: border-box;
    height: 8px;
    padding: 1px;
    border-radius: 999px;
    background: rgb(255 255 255 / 30%);
  }

  .fill {
    display: block;
    height: 6px;
    border-radius: 999px;
    background: var(--nuvio-accent);
  }
</style>
