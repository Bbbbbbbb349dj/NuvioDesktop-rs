<script lang="ts">
  import { onMount, untrack } from "svelte";
  import ShelfRow from "../ShelfRow.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../cardDepth.svelte";
  import { imageUrl, type CollectionFolder, type CollectionItem } from "../api";
  import type { PosterCardStyle } from "../theme";
  import { getHomeRowScroll, setHomeRowScroll } from "./homeRowScroll";
  import { collectionFolderCardLayers, collectionFolderCardSize } from "./collectionFolderCard";

  // `HomeCollectionRowSection` → `NuvioShelfSection` (`HomeCollectionRowSection.kt:72-197`,
  // `ShelfComponents.kt:110-184`): the catalog rows' shelf (header, 10 dp gaps, `ShelfRow`) with
  // one `CollectionFolderCard` per folder. Only the visible window of folders is rendered.
  let {
    collection,
    posterStyle,
    padX,
    scrollKey,
    animateGifs = true,
    onOpenFolder,
  }: {
    collection: CollectionItem;
    posterStyle: PosterCardStyle | null;
    /** `homeSectionHorizontalPaddingForWidth` (the page padding). */
    padX: number;
    scrollKey?: string;
    /** `animateCollectionGifs` (true on Home). */
    animateGifs?: boolean;
    onOpenFolder: (folder: CollectionFolder) => void;
  } = $props();

  // `NuvioShelfSection(itemSpacing = 10.dp)`.
  const GAP = 10;
  const OVERSCAN = 4;

  const radius = $derived(posterStyle?.cornerRadiusDp ?? 12);
  const folderLayout = $derived.by(() => {
    const widthDp = posterStyle?.widthDp ?? 126;
    const landscapeMode = posterStyle?.catalogLandscapeModeEnabled ?? false;
    let offset = 0;
    const items = collection.folders.map((folder) => {
      const size = collectionFolderCardSize(folder, widthDp, landscapeMode);
      const entry = { folder, ...size, start: offset };
      offset += size.width + GAP;
      return entry;
    });
    const last = items.at(-1);
    return { items, total: last ? last.start + last.width : 0 };
  });

  let rail = $state<HTMLDivElement | null>(null);
  let viewport = $state(0);
  let lastScrollLeft = untrack(() => getHomeRowScroll(scrollKey));
  let scrollLeft = $state(lastScrollLeft);
  let hoveredFolderId = $state<string | null>(null);

  const folderWindow = $derived.by(() => {
    const items = folderLayout.items;
    if (items.length === 0) return { first: 0, last: 0, leading: 0, trailing: 0 };
    const effectiveViewport = viewport > 0 ? Math.min(viewport, window.innerWidth) : window.innerWidth;
    const viewLeft = Math.max(0, scrollLeft - padX);
    const viewRight = viewLeft + effectiveViewport;
    let firstVisible = items.findIndex((item) => item.start + item.width > viewLeft);
    if (firstVisible < 0) firstVisible = items.length - 1;
    let lastVisible = firstVisible;
    for (let index = firstVisible; index < items.length; index++) {
      if (items[index].start < viewRight) lastVisible = index;
      else break;
    }
    const first = Math.max(0, firstVisible - OVERSCAN);
    const last = Math.min(items.length, lastVisible + 1 + OVERSCAN);
    const leading = first > 0 ? Math.max(0, items[first].start - GAP) : 0;
    const trailing = last < items.length ? Math.max(0, folderLayout.total - items[last].start) : 0;
    return { first, last, leading, trailing };
  });

  function syncScroll() {
    const element = rail;
    if (!element) return;
    viewport = element.clientWidth;
    scrollLeft = element.scrollLeft;
    lastScrollLeft = element.scrollLeft;
    setHomeRowScroll(scrollKey, lastScrollLeft);
  }

  onMount(() => {
    const element = rail;
    if (!element) return;
    const restored = getHomeRowScroll(scrollKey);
    if (restored > 0) element.scrollLeft = restored;
    syncScroll();
    requestAnimationFrame(syncScroll);
    const settle = setTimeout(syncScroll, 250);
    window.addEventListener("resize", syncScroll);
    return () => {
      setHomeRowScroll(scrollKey, lastScrollLeft);
      clearTimeout(settle);
      window.removeEventListener("resize", syncScroll);
    };
  });
</script>

{#if collection.folders.length > 0}
  <section class="shelf collection-shelf" style:--page-pad-x="{padX}px">
    <!-- `NuvioShelfSectionHeader` (default pill size): titleLarge title and the 40 dp view-all
         pill drawn with alpha 0 (no `onViewAllClick` on a collection row). -->
    {#if collection.title.trim()}
      <div class="shelf-head">
        <h2 class="shelf-title">{collection.title}</h2>
        <span class="view-all placeholder" aria-hidden="true"></span>
      </div>
    {/if}
    <ShelfRow
      rowClass="folder-row"
      rowStyle="gap:10px;padding-block:14px;margin-block:-14px"
      {padX}
      bind:rowElement={rail}
      onscroll={syncScroll}
    >
      {#if folderWindow.leading > 0}
        <span class="spacer" style:width="{folderWindow.leading}px" aria-hidden="true"></span>
      {/if}
      {#each folderLayout.items.slice(folderWindow.first, folderWindow.last) as entry, index (entry.folder.id)}
        {@const folder = entry.folder}
        {@const layers = collectionFolderCardLayers(folder, animateGifs, hoveredFolderId === folder.id)}
        <!-- `CollectionFolderCard`: `nuvioFocusBorder` + `posterCardClickable` (desktop hover
             scale) on a column of the card and the label, 6 dp apart. -->
        <button
          type="button"
          class="folder-card"
          data-focus-key="folder:{collection.id}:{folder.id}"
          data-row-index={folderWindow.first + index}
          data-focus-ring-radius={radius}
          style:width="{entry.width}px"
          style:--card-radius="{radius}px"
          onclick={() => onOpenFolder(folder)}
        >
          <!-- `Card(surface, elevation 2 dp)` with `nuvioCardDepth(Posters)`. -->
          <span
            class="folder-cover"
            role="presentation"
            class:card-depth={isCardDepthEnabledFor("posters")}
            style={cardDepthCss("posters")}
            style:aspect-ratio={entry.aspectRatio}
            onpointerenter={() => (hoveredFolderId = folder.id)}
            onpointerleave={() => {
              if (hoveredFolderId === folder.id) hoveredFolderId = null;
            }}
          >
            {#if layers}
              <img src={imageUrl(layers.base, "collectionCover")} alt={folder.title} loading="lazy" />
              {#if layers.animated}
                <img src={imageUrl(layers.animated)} alt={folder.title} />
              {/if}
            {:else if folder.coverEmoji?.trim()}
              <span class="folder-emoji">{folder.coverEmoji}</span>
            {:else}
              <span class="folder-monogram">{folder.title.slice(0, 2).toUpperCase()}</span>
            {/if}
          </span>
          {#if !folder.hideTitle}
            <span class="folder-title">{folder.title}</span>
          {/if}
        </button>
      {/each}
      {#if folderWindow.trailing > 0}
        <span class="spacer" style:width="{folderWindow.trailing}px" aria-hidden="true"></span>
      {/if}
    </ShelfRow>
  </section>
{/if}

<style>
  /* `HomeCollectionRowSection(padding(bottom = 12.dp))`; header and row separated by
     `controlGap + s2` (10 dp), like the catalog rows. */
  .shelf {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 12px;
  }

  /* Header row: spacedBy(controlGap 8 dp), padded by the section padding. */
  .shelf-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 var(--page-pad-x);
  }

  /* `titleLarge`: 18 sp / 24 sp, SemiBold, primary text, one line. */
  .shelf-title {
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

  /* `NuvioViewAllPill(Default)`: 40 dp (`Space.s40`), here only as the invisible placeholder. */
  .view-all.placeholder {
    flex: none;
    width: 40px;
    height: 40px;
    visibility: hidden;
  }

  .spacer {
    flex: 0 0 auto;
    height: 1px;
  }

  /* Column with 6 dp spacing; desktop hover scale 1.045 (`DesktopPosterHoverScale`). */
  .folder-card {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform 200ms cubic-bezier(0.2, 0, 0, 1);
  }

  :root:not([data-nav-active="true"]) .folder-card:hover,
  .folder-card:focus-visible {
    transform: scale(1.045);
  }

  .folder-card:focus-visible {
    outline: none;
  }

  /* Material3 `Card` with `containerColor = surface` and 2 dp elevation: the surface with the
     2 dp tonal overlay of the primary colour (6.94 %) and a level-1 shadow. */
  .folder-cover {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    overflow: hidden;
    border-radius: var(--card-radius);
    background: color-mix(in srgb, var(--nuvio-accent) 6.94%, var(--nuvio-surface));
    box-shadow:
      0 1px 2px rgb(0 0 0 / 30%),
      0 1px 3px 1px rgb(0 0 0 / 15%);
  }

  .folder-cover > img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* Emoji cover at 36 sp. */
  .folder-emoji {
    font-size: calc(36px * var(--nuvio-font-scale));
    line-height: 1;
  }

  /* Monogram: Material `headlineSmall` (24 / 32, regular, default font), onSurfaceVariant. */
  .folder-monogram {
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(24px * var(--nuvio-font-scale));
    line-height: calc(32px * var(--nuvio-font-scale));
    font-weight: 400;
    text-align: center;
  }

  /* `bodyMedium`: 14 sp / 20 sp, onSurface, one line. */
  .folder-title {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
