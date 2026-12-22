<script lang="ts">
  import { t } from "../i18n.svelte";

  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { trackingRatingState, type RatingMedia, type TrackingRatingState } from "../api";
  import { ICON_PATHS } from "../icons";
  import RatingSheet from "./RatingSheet.svelte";

  // `DetailRating` / `RatingChip`: shown while a rating source applies to the title
  // (`rememberRatingState(...).isAvailable`). A `MetaBadgeShape` (6 dp) chip, 8 × 4 dp, on accent
  // 16 % when rated or textPrimary 8 % otherwise (240 ms): a 14 dp star (filled in the accent, or
  // the outline in onSurfaceVariant) and the value (labelMedium Bold) or "Rate". Rating twirls the
  // star (144° and a pop).
  let { media, title }: { media: RatingMedia; title: string } = $props();

  let ratingState = $state<TrackingRatingState>({ provider: null, rating: null });
  let showSheet = $state(false);
  let twirl = $state(false);

  async function refresh() {
    try {
      const next = await trackingRatingState(media);
      if (next.rating !== null && next.rating !== ratingState.rating) {
        twirl = false;
        requestAnimationFrame(() => (twirl = true));
      }
      ratingState = next;
    } catch (failure) {
      console.warn("rating state failed", failure);
    }
  }

  $effect(() => {
    void media;
    void refresh();
  });

  onMount(() => {
    const unlisten = listen("tracking-ratings", () => void refresh());
    return () => void unlisten.then((stop) => stop());
  });

  /** `formatRating`: whole numbers without decimals, else one decimal. */
  function formatRating(value: number): string {
    return Number.isInteger(value) ? String(value) : value.toFixed(1);
  }
</script>

{#if ratingState.provider}
  <button
    type="button"
    class="chip"
    class:rated={ratingState.rating !== null}
    aria-label={`${t("rating_your_rating")}, ${ratingState.rating !== null ? t("rating_value", formatRating(ratingState.rating)) : t("rating_rate")}`}
    onclick={() => (showSheet = true)}
  >
    <svg viewBox="0 0 24 24" class="star" class:twirl aria-hidden="true">
      <path d={ratingState.rating !== null ? ICON_PATHS.roundedStar : ICON_PATHS.roundedStarOutline} />
    </svg>
    <span class="value">{ratingState.rating !== null ? formatRating(ratingState.rating) : t("rating_rate")}</span>
  </button>
  {#if showSheet}
    <RatingSheet
      {media}
      {title}
      {ratingState}
      onDismiss={() => (showSheet = false)}
      onSaved={() => void refresh()}
    />
  {/if}
{/if}

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    border: 0;
    border-radius: 6px;
    background: rgb(245 247 248 / 8%);
    color: var(--nuvio-text-muted);
    font: inherit;
    cursor: pointer;
    transition: background-color 240ms;
  }

  .chip.rated {
    background: color-mix(in srgb, var(--nuvio-accent) 16%, transparent);
  }

  .chip:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .star {
    width: 14px;
    height: 14px;
    fill: currentColor;
  }

  .chip.rated .star {
    fill: var(--nuvio-accent);
  }

  /* `spring(0.55, StiffnessLow)` towards 144° with a 1.3 pop at the midpoint. */
  .star.twirl {
    animation: twirl 700ms cubic-bezier(0.34, 1.4, 0.64, 1);
  }

  @keyframes twirl {
    50% {
      transform: rotate(72deg) scale(1.3);
    }
    to {
      transform: rotate(144deg) scale(1);
    }
  }

  /* labelMedium (12 / 14, 0.8 sp); Bold in onBackground when rated. */
  .value {
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  .chip.rated .value {
    color: var(--nuvio-text);
    font-weight: 700;
  }
</style>
