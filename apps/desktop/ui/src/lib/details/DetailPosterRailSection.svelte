<script lang="ts">
  import { tmdbLocalizedBackdrop, type MetaPreview, type TmdbSettings } from "../api";
  import { desktopDragScroll } from "../desktopDragScroll";
  import HomePosterCard from "../home/HomePosterCard.svelte";
  import { landscapePosterWidth } from "../posterGridSizing";
  import type { PosterCardStyle } from "../theme";

  // `DetailPosterRailSection`: a `NuvioShelfSection` of `HomePosterCard`s (no landscape overlay)
  // for the collection and More Like This, with an optional source label under the row. In
  // landscape, cards show the TMDB backdrop in the profile's language (`rememberDetailBackdrop`).
  let {
    title,
    items,
    posterStyle,
    pagePadding,
    tmdbSettings,
    sourceLabel = null,
    headerPadding = 0,
    onOpen,
    onBackdrop = false,
  }: {
    title: string;
    items: MetaPreview[];
    posterStyle: PosterCardStyle | null;
    /** `horizontalScrollPadding`: the row bleeds to the page edge with this inner padding. */
    pagePadding: number;
    /** `headerHorizontalPadding`: the title, the row's first card and the source label inset. */
    headerPadding?: number;
    tmdbSettings: TmdbSettings | null;
    sourceLabel?: string | null;
    onOpen: (item: MetaPreview) => void;
    /** `LocalOnBackdrop`: true on the details screen. */
    onBackdrop?: boolean;
  } = $props();

  // `DetailRailHoverInset` (desktop): room for the hover scale around the row.
  const HOVER_INSET = 20;
  // `desktopCatalogShelfPosterBaseWidthDp`: width × 1.4.
  const baseWidth = $derived(Math.round((posterStyle?.widthDp ?? 126) * 1.4));
  const radius = $derived(posterStyle?.cornerRadiusDp ?? 12);
  const hideLabels = $derived(posterStyle?.hideLabelsEnabled ?? false);

  const isLandscape = (item: MetaPreview) =>
    (posterStyle?.catalogLandscapeModeEnabled ?? false) || item.posterShape === "landscape";
  const backdropEnabled = (item: MetaPreview) =>
    isLandscape(item) &&
    (item.id.startsWith("tmdb:") || ((tmdbSettings?.enabled ?? false) && (tmdbSettings?.useArtwork ?? false)));

  // Localized backdrops by `type:id`; a missing key means the request is still pending.
  let backdrops = $state<Record<string, string | null>>({});
  const keyOf = (item: MetaPreview) => `${item.type}:${item.id}:${tmdbSettings?.language ?? ""}`;
  const requested = new Set<string>();
  $effect(() => {
    for (const item of items) {
      if (!backdropEnabled(item)) continue;
      const key = keyOf(item);
      if (requested.has(key)) continue;
      requested.add(key);
      void tmdbLocalizedBackdrop(item.id, item.type)
        .catch(() => null)
        .then((url) => (backdrops = { ...backdrops, [key]: url }));
    }
  });
</script>

{#if items.length > 0}
  <div
    class="rail"
    style:--row-out="{pagePadding > 0 ? pagePadding : HOVER_INSET}px"
    style:--header-pad="{headerPadding}px"
    style:--hover-inset="{HOVER_INSET}px"
  >
    {#if title}
      <!-- `NuvioShelfSectionHeader`: the title and, after `controlGap`, the 40 dp view-all pill, which
           stays in the row at alpha 0 when there is no view-all action (WIN-08). -->
      <div class="rail-header">
        <h2 class="rail-title">{title}</h2>
        <span class="view-all-placeholder" aria-hidden="true"></span>
      </div>
    {/if}
    <div class="row" use:desktopDragScroll>
      {#each items as item, index (`${item.type}:${item.id}#${index}`)}
        {@const landscape = isLandscape(item)}
        {@const width = landscape ? landscapePosterWidth(baseWidth) : baseWidth}
        {#if backdropEnabled(item) && !(keyOf(item) in backdrops)}
          <!-- `SkeletonPoster` (landscape, no detail line) while the backdrop loads. -->
          <div class="skeleton-card" style:width="{width}px">
            <span class="skeleton art" style:border-radius="{radius}px"></span>
            {#if !hideLabels}<span class="skeleton label"></span>{/if}
          </div>
        {:else}
          {@const url = backdropEnabled(item) ? backdrops[keyOf(item)] : null}
          <HomePosterCard
            item={url ? { ...item, banner: url } : item}
            {width}
            {baseWidth}
            {radius}
            {hideLabels}
            landscapeMode={landscape}
            alwaysShowLandscapeClearlogo={posterStyle?.alwaysShowLandscapeClearlogo ?? false}
            showLandscapeOverlay={false}
            {onOpen}
            {onBackdrop}
          />
        {/if}
      {/each}
    </div>
    {#if sourceLabel?.trim()}
      <span class="source-label">{sourceLabel}</span>
    {/if}
  </div>
{/if}

<style>
  .rail {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  /* `NuvioShelfSectionHeader`: a row centred on the invisible 40 dp view-all pill, 8 dp after the
     title, so the header is 40 dp tall; without it the rails sat 10 dp too close to their title
     and the title 5 dp too high (WIN-08). */
  .rail-header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 var(--header-pad);
  }

  .view-all-placeholder {
    flex: none;
    width: 40px;
    height: 40px;
  }

  /* `titleLarge` 18 sp / 24 sp, SemiBold, one line. */
  .rail-title {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* `nuvioHorizontalScrollBleed` + `nuvioShelfHoverOverdraw(20 dp)`: the row reaches the page
     edge (and, without a bleed, the 20 dp gutter), so the first card still lines up with the
     header padding. */
  .row {
    display: flex;
    gap: 10px;
    overflow-x: auto;
    overflow-y: hidden;
    margin: calc(-1 * var(--hover-inset)) calc(-1 * var(--row-out));
    padding: var(--hover-inset) calc(var(--row-out) + var(--header-pad));
    scrollbar-width: none;
  }

  /* `labelSmall`, onSurfaceVariant, end-aligned, 4 dp above. */
  .source-label {
    align-self: flex-end;
    margin-top: -6px;
    padding-right: var(--header-pad);
    color: var(--nuvio-text-muted);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .skeleton-card {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .skeleton.art {
    display: block;
    width: 100%;
    aspect-ratio: 1.77;
  }

  .skeleton.label {
    display: block;
    width: 82%;
    height: 16px;
    border-radius: 6px;
  }
</style>
