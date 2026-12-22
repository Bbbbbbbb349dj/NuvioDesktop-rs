<script lang="ts">
  import { imageUrl, type MetaPreview } from "../api";
  import NuvioPosterWatchedOverlay from "../NuvioPosterWatchedOverlay.svelte";
  import { formatReleaseDateForDisplay } from "../release";
  import { isPosterWatched } from "../watched.svelte";
  import { posterLongPress } from "../posterLongPress";
  import type { PosterLongPressHandler } from "../posterActions.svelte";
  import type { PosterCardStyle } from "../theme";
  import { posterHoverPreviewAction } from "./posterHoverPreview.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../cardDepth.svelte";
  import { ensureLibraryMembershipLoaded, isInLibrary as libraryContains } from "../libraryMembership.svelte";
  import DisintegratingContainer from "../DisintegratingContainer.svelte";

  // `PosterGridRow` / `PosterGridTile` (each tile in a `HomePosterHoverPreview`; and
  // `PosterGridSkeletonRow` when `skeletonRows` is set): `columns` equal-width tiles 12 dp apart per row, rows one `listGap` (12 dp) apart. Rows off
  // screen skip rendering through `content-visibility`, like the lazy column's recycling.
  let {
    items = [],
    columns,
    posterStyle,
    skeletonRows = 0,
    onOpen = () => {},
    onLongPress = null,
  inLibraryView = false,
  itemState = undefined,
  onDisintegrated = undefined,
  }: {
    items?: MetaPreview[];
    columns: number;
    posterStyle: PosterCardStyle | null;
    skeletonRows?: number;
    inLibraryView?: boolean;
    onOpen?: (item: MetaPreview) => void;
    /** `onPosterLongClick`, with the tile's poster as the zoom anchor. */
    onLongPress?: PosterLongPressHandler;
    itemState?: (item: MetaPreview) => { exiting: boolean; key: string } | null;
    onDisintegrated?: (key: string) => void;
  } = $props();

  const posterElements: Record<string, HTMLElement | null> = {};
  $effect(() => { void ensureLibraryMembershipLoaded(); });
  const radius = $derived(posterStyle?.cornerRadiusDp ?? 12);
  const hideLabels = $derived(posterStyle?.hideLabelsEnabled ?? false);
  const rows = $derived.by(() => {
    const result: MetaPreview[][] = [];
    for (let index = 0; index < items.length; index += columns) {
      result.push(items.slice(index, index + columns));
    }
    return result;
  });

  // `posterGridAspectRatio`.
  function aspect(item: MetaPreview): number {
    return item.posterShape === "square" ? 1 : item.posterShape === "landscape" ? 1.78 : 0.68;
  }

  // `CustomPosterFallbackInterceptor`: a failed custom poster falls back to the original URL.
  function onPosterError(event: Event, item: MetaPreview) {
    const target = event.currentTarget as HTMLImageElement;
    const fallback = item.rawPosterUrl ?? item.rawLandscapePosterUrl;
    if (target.dataset.fallback === "1" || !fallback) return;
    target.dataset.fallback = "1";
    target.src = imageUrl(fallback, "posterGrid");
  }
</script>

<div class="grid" style:--grid-columns={columns}>
  {#if skeletonRows > 0}
    {#each Array(skeletonRows) as _, row (row)}
      <div class="row">
        {#each Array(columns) as __, column (column)}
          <div class="tile skeleton-tile">
            <span class="skeleton art" style:border-radius="{radius}px"></span>
            {#if !hideLabels}
              <span class="skeleton label"></span>
              <span class="skeleton detail"></span>
            {/if}
          </div>
        {/each}
      </div>
    {/each}
  {:else}
    {#each rows as row, rowIndex (rowIndex)}
      {@const rowDisintegrating = row.some((item) => itemState?.(item)?.exiting === true)}
      <div class="row lazy" class:disintegrating={rowDisintegrating}>
        {#each row as item (`${item.type}:${item.id}`)}
          {@const detail = item.releaseInfo ? formatReleaseDateForDisplay(item.releaseInfo) : null}
          {@const state = itemState?.(item) ?? null}
          {@const zoomAnchor = (element: HTMLElement | null = null) => {
            const poster = element ?? posterElements[`${item.type}:${item.id}`];
            return poster ? { element: poster, cornerRadius: radius, imageUrl: item.poster ? imageUrl(item.poster) : null } : null;
          }}
          <DisintegratingContainer
            disintegrating={state?.exiting ?? false}
            onDisintegrated={() => {
              if (state) onDisintegrated?.(state.key);
            }}
          >
          <div
            class="tile"
            use:posterHoverPreviewAction={{
              item,
              onOpen: state?.exiting ? () => {} : onOpen,
              onLongPress: state?.exiting ? null : onLongPress,
              zoomAnchor,
            }}
          >
            <!-- `PosterGrid.kt:137`: nuvioFocusBorder(RoundedCornerShape(cornerRadiusDp.dp)). -->
            <button
              bind:this={posterElements[`${item.type}:${item.id}`]}
              type="button"
              class="poster"
              data-focus-ring-target
              class:card-depth={isCardDepthEnabledFor("posters")}
              style="aspect-ratio:{aspect(item)};border-radius:{radius}px;{cardDepthCss("posters")}"
              aria-label={item.name}
              onclick={() => !state?.exiting && onOpen(item)}
              use:posterLongPress={onLongPress && !state?.exiting
                ? (element) => {
                    const anchor = zoomAnchor(element);
                    if (anchor) onLongPress(item, anchor);
                  }
                : null}
            >
              {#if item.poster}
                <img
                  src={imageUrl(item.poster, "posterGrid")}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  onerror={(event) => onPosterError(event, item)}
                />
              {/if}
              <NuvioPosterWatchedOverlay watched={isPosterWatched(item)} inLibrary={!inLibraryView && libraryContains(item.id, item.type)} />
            </button>
            {#if !hideLabels}
              <span class="name">{item.name}</span>
              {#if detail}
                <span class="detail-text">{detail}</span>
              {:else}
                <span class="detail-spacer"></span>
              {/if}
            {/if}
          </div>
          </DisintegratingContainer>
        {/each}
        {#each Array(columns - row.length) as _, filler (filler)}
          <div class="tile"></div>
        {/each}
      </div>
    {/each}
  {/if}
</div>

<style>
  .grid {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .row {
    display: grid;
    grid-template-columns: repeat(var(--grid-columns), minmax(0, 1fr));
    gap: 12px;
    align-items: start;
  }

  /* Off-screen rows skip rendering; the 8 px inset keeps the 1.045 hover scale unclipped. */
  .row.lazy {
    padding: 8px;
    margin: -8px;
    content-visibility: auto;
    contain-intrinsic-size: auto 360px;
  }

  /* The lazy grid keeps a row with a disintegrating tile composed; its paint containment would
     otherwise become the containing block of the fixed ash canvas (`DisintegratingContainer`),
     moving the ash off the tile and clipping the grains to the row. */
  .row.lazy.disintegrating {
    content-visibility: visible;
  }

  /* Column 8 dp apart: the poster, then the name and the release line. */
  .tile {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  /* `desktopPosterHoverScale` on the whole tile. */
  .tile:has(.poster) {
    transition: transform 160ms cubic-bezier(0.2, 0, 0, 1);
  }

  :root:not([data-nav-active="true"]) .tile:has(.poster:hover) {
    transform: scale(1.045);
  }

  .poster {
    position: relative;
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    overflow: hidden;
    background: var(--nuvio-surface);
    cursor: pointer;
  }

  .poster img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* titleMedium (JetBrains Sans 16 / 20) SemiBold, onBackground, two lines. */
  .name {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* bodyMedium (14 / 20), onSurfaceVariant, one line. */
  .detail-text {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .detail-spacer {
    height: 8px;
  }

  /* `SkeletonPoster`: 0.68 art, label 82 % × 16, detail 46 % × 12, 8 dp apart. */
  .art {
    display: block;
    width: 100%;
    aspect-ratio: 0.68;
  }

  .label,
  .detail {
    display: block;
    border-radius: 6px;
  }

  .label {
    width: 82%;
    height: 16px;
  }

  .detail {
    width: 46%;
    height: 12px;
  }
</style>
