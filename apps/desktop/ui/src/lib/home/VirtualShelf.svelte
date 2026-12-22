<script lang="ts">
  import { onMount, untrack } from "svelte";
  import ShelfRow from "../ShelfRow.svelte";
  import type { MetaPreview } from "../api";
  import { getHomeRowScroll, setHomeRowScroll } from "./homeRowScroll";
  import HomePosterCard from "./HomePosterCard.svelte";
  import type { PosterLongPressHandler } from "../posterActions.svelte";
  import DisintegratingContainer from "../DisintegratingContainer.svelte";

  // The `LazyRow` of `NuvioShelfSection` with `HomePosterCard` / `NuvioPosterCard` items
  // (`ShelfComponents.kt`, `HomePosterCard.kt`). Only the visible window is rendered.
  let {
    items,
    baseWidth,
    radius,
    hideLabels,
    landscapeMode,
    alwaysShowLandscapeClearlogo = false,
    padX = 0,
    scrollKey,
    onOpen,
    onLongPress = null,
    itemState = undefined,
    onDisintegrated = undefined,
    isInLibrary = undefined,
  }: {
    items: MetaPreview[];
    /** `desktopCatalogShelfPosterBaseWidthDp(widthDp)` (width × 1.4). */
    baseWidth: number;
    radius: number;
    hideLabels: boolean;
    landscapeMode: boolean;
    alwaysShowLandscapeClearlogo?: boolean;
    /** `rowContentPadding` (the section padding, inside the scroll area). */
    padX?: number;
    /** Row key for saving horizontal scroll across vertical unmount (LazyRow state by key). */
    scrollKey?: string;
    onOpen: (item: MetaPreview) => void;
    onLongPress?: PosterLongPressHandler;
    itemState?: (item: MetaPreview) => { exiting: boolean; key: string } | null;
    onDisintegrated?: (key: string) => void;
    /** `HomePosterCard(isInLibrary)`: `false` on the Library screen, the membership lookup otherwise. */
    isInLibrary?: boolean;
  } = $props();

  // `NuvioShelfSection(itemSpacing = 10.dp)`.
  const GAP = 10;
  const OVERSCAN = 4;
  // `PosterLandscapeWidthScale` = 180 / 110; `PosterLandscapeAspectRatio` = 1.77; poster 0.675.
  const LANDSCAPE_WIDTH_SCALE = 180 / 110;

  const cardWidth = $derived(landscapeMode ? Math.round(baseWidth * LANDSCAPE_WIDTH_SCALE) : baseWidth);
  let row = $state<HTMLDivElement | null>(null);
  let viewport = $state(0);
  let lastScrollLeft = untrack(() => getHomeRowScroll(scrollKey));
  let scrollLeft = $state(lastScrollLeft);

  const stride = $derived(Math.max(1, cardWidth + GAP));
  const effectiveViewport = $derived(viewport > 0 ? Math.min(viewport, window.innerWidth) : window.innerWidth);
  const first = $derived(Math.max(0, Math.floor(Math.max(0, scrollLeft - padX) / stride) - OVERSCAN));
  const visibleCount = $derived(Math.max(1, Math.ceil(effectiveViewport / stride) + OVERSCAN * 2 + 1));
  const last = $derived(Math.min(items.length, first + visibleCount));
  const visible = $derived(items.slice(first, last));
  const leadingSpace = $derived(first * stride);
  const trailingSpace = $derived((items.length - last) * stride);

  onMount(() => {
    const element = row;
    if (!element) return;
    const restored = getHomeRowScroll(scrollKey);
    if (restored > 0) element.scrollLeft = restored;
    const update = () => {
      viewport = element.clientWidth;
      scrollLeft = element.scrollLeft;
      lastScrollLeft = element.scrollLeft;
      setHomeRowScroll(scrollKey, lastScrollLeft);
    };
    update();
    requestAnimationFrame(update);
    const settle = setTimeout(update, 250);
    const observer = new ResizeObserver(update);
    observer.observe(element);
    element.addEventListener("scroll", update, { passive: true });
    window.addEventListener("resize", update);
    return () => {
      setHomeRowScroll(scrollKey, lastScrollLeft);
      observer.disconnect();
      clearTimeout(settle);
      element.removeEventListener("scroll", update);
      window.removeEventListener("resize", update);
    };
  });

</script>

<ShelfRow rowClass="poster-row" rowStyle="gap:10px;padding-block:14px;margin-block:-14px" padX={padX} bind:rowElement={row} onscroll={() => { if (row) { viewport = row.clientWidth; scrollLeft = row.scrollLeft; lastScrollLeft = row.scrollLeft; setHomeRowScroll(scrollKey, lastScrollLeft); } }}>
  {#if leadingSpace > 0}
    <div class="spacer" style={`width:${leadingSpace}px`} aria-hidden="true"></div>
  {/if}
  {#each visible as item, index (`${item.type}:${item.id}`)}
    {@const state = itemState?.(item) ?? null}
    <DisintegratingContainer
      disintegrating={state?.exiting ?? false}
      onDisintegrated={() => {
        if (state) onDisintegrated?.(state.key);
      }}
    >
      <HomePosterCard
        {item}
        rowIndex={first + index}
        width={cardWidth}
        {baseWidth}
        {radius}
        {hideLabels}
        {landscapeMode}
        {alwaysShowLandscapeClearlogo}
        {isInLibrary}
        onOpen={state?.exiting ? () => {} : onOpen}
        onLongPress={state?.exiting ? null : onLongPress}
      />
    </DisintegratingContainer>
  {/each}
  {#if trailingSpace > 0}
    <div class="spacer" style={`width:${trailingSpace}px`} aria-hidden="true"></div>
  {/if}
</ShelfRow>

<style>
  .spacer {
    flex: 0 0 auto;
    height: 1px;
  }
</style>
