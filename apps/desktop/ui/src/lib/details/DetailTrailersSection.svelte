<script lang="ts">
  import { useBackHandler } from "../backHandler.svelte";
  import { localizeMessage, t } from "../i18n.svelte";
  import { APP_FEATURE_POLICY } from "../appFeaturePolicy";

  import { imageUrl, type MetaTrailer } from "../api";
  import ShelfRow from "../ShelfRow.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../cardDepth.svelte";

  // Port of `DetailTrailersSection` + `TrailerCard` + `trailerSectionSizing`, with the `Menu` /
  // `MenuItem` dropdown for the category selector.

  let {
    trailers,
    width,
    pagePadding,
    cornerRadius,
    fallbackThumbnail,
    showHeader = true,
    onTrailerClick,
  }: {
    trailers: MetaTrailer[];
    /** Section width (the content width inside the page padding), as `BoxWithConstraints`. */
    width: number;
    pagePadding: number;
    /** `rememberPosterCardStyleUiState().cornerRadiusDp`. */
    cornerRadius: number;
    /** `meta.background ?: meta.poster`. */
    fallbackThumbnail: string | null;
    /** `showHeader`: false inside a tab group (the category selector stays). */
    showHeader?: boolean;
    /** `onTrailerClick`: `MetaDetailsScreen.resolveTrailer`. */
    onTrailerClick: (trailer: MetaTrailer) => void;
  } = $props();

  const trailerLabel = $derived(t("detail_tab_trailer"));

  // With YouTube trailer playback enabled (desktop), trailers keep the addon order.
  const availableTrailers = $derived(
    APP_FEATURE_POLICY.youTubeTrailerPlaybackEnabled
      ? trailers
      : trailers.filter((trailer) => trailer.url !== null),
  );
  const grouped = $derived.by(() => {
    const groups = new Map<string, MetaTrailer[]>();
    for (const trailer of availableTrailers) {
      const category = trailer.type.trim() ? trailer.type : trailerLabel;
      const list = groups.get(category);
      if (list) list.push(trailer);
      else groups.set(category, [trailer]);
    }
    return groups;
  });
  const categories = $derived([...grouped.keys()]);
  const initialCategory = $derived(
    categories.find((category) => category.toLowerCase() === trailerLabel.toLowerCase()) ??
      categories[0] ??
      "",
  );

  let chosenCategory = $state<string | null>(null);
  let menuExpanded = $state(false);
  let selectorElement = $state<HTMLDivElement | null>(null);

  const selectedCategory = $derived(
    chosenCategory !== null && grouped.has(chosenCategory) ? chosenCategory : initialCategory,
  );
  const selectedTrailers = $derived(grouped.get(selectedCategory) ?? []);

  // `trailerSectionSizing`.
  const sizing = $derived(
    width >= 1200
      ? { card: 280, spacing: 16, selectorRadius: 20, padX: 14, padY: 8, icon: 22, title: 16, meta: 14 }
      : width >= 1024
        ? { card: 260, spacing: 14, selectorRadius: 18, padX: 12, padY: 6, icon: 20, title: 15, meta: 13 }
        : width >= 768
          ? { card: 240, spacing: 12, selectorRadius: 16, padX: 10, padY: 5, icon: 18, title: 14, meta: 12 }
          : { card: 200, spacing: 12, selectorRadius: 16, padX: 10, padY: 5, icon: 18, title: 12, meta: 10 },
  );

  function thumbnail(trailer: MetaTrailer): string | null {
    return trailer.url !== null
      ? (trailer.thumbnail ?? fallbackThumbnail)
      : `https://img.youtube.com/vi/${trailer.key}/hqdefault.jpg`;
  }

  function selectCategory(category: string) {
    chosenCategory = category;
    menuExpanded = false;
  }

  function onWindowPointerDown(event: PointerEvent) {
    if (menuExpanded && selectorElement && !selectorElement.contains(event.target as Node)) {
      menuExpanded = false;
    }
  }

  useBackHandler(() => menuExpanded, () => (menuExpanded = false));
</script>

<svelte:window onpointerdown={onWindowPointerDown} />

{#if selectedTrailers.length > 0}
  <div class="trailers">
    <div class="header">
      {#if showHeader}<h2>{t("detail_trailers_title")}</h2>{/if}
      <div class="selector-anchor" bind:this={selectorElement}>
        <button
          type="button"
          class="selector"
          aria-haspopup="menu"
          aria-expanded={menuExpanded}
          style:border-radius="{sizing.selectorRadius}px"
          style:padding="{sizing.padY}px {sizing.padX}px"
          onclick={() => (menuExpanded = !menuExpanded)}
        >
          <span class="selector-label">{selectedCategory}</span>
          <svg
            viewBox="0 0 24 24"
            aria-hidden="true"
            style:width="{sizing.icon}px"
            style:height="{sizing.icon}px"
          >
            <path d="M16.59 8.59 12 13.17 7.41 8.59 6 10l6 6 6-6z" />
          </svg>
        </button>
        {#if menuExpanded}
          <div class="menu" role="menu">
            {#each categories as category (category)}
              <button
                type="button"
                class="menu-item"
                class:selected={category === selectedCategory}
                role="menuitemradio"
                aria-checked={category === selectedCategory}
                onclick={() => selectCategory(category)}
              >
                <span class="menu-item-label">{t("detail_trailer_category_count", category, grouped.get(category)?.length ?? 0)}</span>
                {#if category === selectedCategory}
                  <svg class="menu-check" viewBox="0 0 24 24" aria-hidden="true">
                    <path
                      d="M9 16.17 5.53 12.7a.996.996 0 0 0-1.41 0c-.39.39-.39 1.02 0 1.41l4.18 4.18c.39.39 1.02.39 1.41 0L20.29 7.71c.39-.39.39-1.02 0-1.41a.996.996 0 0 0-1.41 0L9 16.17z"
                    />
                  </svg>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <ShelfRow
      rowClass="row"
      rowStyle={`gap:${sizing.spacing}px;margin:0 -${pagePadding}px;padding:0 ${pagePadding}px`}
    >
      {#each selectedTrailers as trailer, index (`${trailer.type}-${trailer.id}-${trailer.seasonNumber ?? 0}#${index}`)}
        {@const image = thumbnail(trailer)}
        {@const year = trailer.publishedAt?.slice(0, 4) ?? ""}
        <div class="card" style:width="{sizing.card}px">
          <button
            type="button"
            class="thumb"
            class:card-depth={isCardDepthEnabledFor("trailers")}
            style="border-radius:{cornerRadius}px;{cardDepthCss("trailers")}"
            aria-label={localizeMessage(trailer.displayName ?? trailer.name)}
            onclick={() => onTrailerClick(trailer)}
          >
            {#if image}
              <img src={imageUrl(image, "posterGrid")} alt="" loading="lazy" />
            {/if}
            <span class="scrim"></span>
          </button>
          <span class="title" style:font-size="calc({sizing.title}px * var(--nuvio-font-scale))">{localizeMessage(trailer.displayName ?? trailer.name)}</span>
          {#if year.trim()}
            <span class="year" style:font-size="calc({sizing.meta}px * var(--nuvio-font-scale))">{year}</span>
          {/if}
        </div>
      {/each}
    </ShelfRow>
  </div>
{/if}

<style>
  .trailers {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  /* `DetailSectionTitle(fullWidth = false)`: titleLarge at 22 sp, SemiBold. */
  h2 {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .selector-anchor {
    position: relative;
  }

  /* `backdropControlColor(surfaceVariant @ 45 %)` on the backdrop: textPrimary at 8 %. */
  .selector {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: rgb(245 247 248 / 8%);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .selector:hover,
  :root:not([data-nav-active="true"]) .thumb:hover .scrim {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  .selector-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .selector svg {
    flex: none;
    fill: var(--nuvio-text-muted);
  }

  .selector:focus-visible,
  .thumb:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  /* `Menu`: 180 dp min width, radius 20, surfacePopover, `SurfaceEdge` border, 6 dp below. */
  .menu {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 5;
    min-width: 180px;
    padding: 8px 0;
    border: 1px solid transparent;
    border-radius: 20px;
    background:
      linear-gradient(var(--nuvio-surface-card), var(--nuvio-surface-card)) padding-box,
      linear-gradient(180deg, rgb(255 255 255 / 16%), rgb(255 255 255 / 4%)) border-box;
    box-shadow: 0 6px 16px rgb(0 0 0 / 30%);
  }

  /* `MenuItem`: 8 dp inset, radius 12, 12 dp padding, bodyLarge, check in the accent. */
  .menu-item {
    display: flex;
    align-items: center;
    gap: 12px;
    width: calc(100% - 16px);
    margin: 0 8px;
    padding: 12px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 400;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }

  .menu-item.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
    font-weight: 600;
  }

  :root:not([data-nav-active="true"]) .menu-item:hover {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  .menu-item-label {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .menu-check {
    flex: none;
    width: 20px;
    height: 20px;
    fill: var(--nuvio-accent);
  }

  /* Only this section's row: an unscoped `:global(.row)` gave every `.row` of the app a
     horizontal scroller (LXV-14). */
  .trailers :global(.row) {
    display: flex;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .trailers :global(.row)::-webkit-scrollbar {
    display: none;
  }

  /* `TrailerCard`: column 8 dp apart, 16:9 crop on surfaceVariant with a 20 % scrim. */
  .card {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .thumb {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    padding: 0;
    border: 0;
    overflow: hidden;
    background: var(--nuvio-surface-card);
    cursor: pointer;
  }

  .thumb img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .scrim {
    position: absolute;
    inset: 0;
    background-color: rgb(0 0 0 / 20%);
  }

  /* bodyMedium (JetBrains Sans, line height 20) SemiBold at the sizing's title size. */
  .title {
    color: var(--nuvio-text);
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* Material bodySmall (default font, line height 16, 0.4 sp). */
  .year {
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }
</style>
