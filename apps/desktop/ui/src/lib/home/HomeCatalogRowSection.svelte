<script lang="ts">
  import { t } from "../i18n.svelte";

  import type { MetaPreview } from "../api";
  import type { PosterCardStyle } from "../theme";
  import VirtualShelf from "./VirtualShelf.svelte";
  import type { PosterLongPressHandler } from "../posterActions.svelte";

  // `HomeCatalogRowSection` → `NuvioShelfSection` with a compact view-all pill. Without
  // `onViewAll` the pill stays as an invisible placeholder and the title is not clickable.
  let {
    title,
    items,
    posterStyle,
    padX,
    scrollKey,
    onOpen,
    onLongPress = null,
    onViewAll = null,
    bottomPadding = 12,
    itemState = undefined,
    onDisintegrated = undefined,
    isInLibrary = undefined,
    titleClickable = true,
  }: {
    title: string;
    items: MetaPreview[];
    posterStyle: PosterCardStyle | null;
    /** `homeSectionHorizontalPaddingForWidth` (the page padding). */
    padX: number;
    scrollKey?: string;
    onOpen: (item: MetaPreview) => void;
    onLongPress?: PosterLongPressHandler;
    onViewAll?: (() => void) | null;
    /** `padding(bottom = 12.dp)` on Home and Search; Library shelves have none. */
    bottomPadding?: number;
    itemState?: (item: MetaPreview) => { exiting: boolean; key: string } | null;
    onDisintegrated?: (key: string) => void;
    /** `HomePosterCard(isInLibrary)`; the Library shelves pass `false`. */
    isInLibrary?: boolean;
    /**
     * `onTitleClick = onViewAllClick.takeIf { isDesktop }` on Home and Search; the Library screen
     * passes no `onTitleClick` (`LibraryScreen.kt:1290-1301`).
     */
    titleClickable?: boolean;
  } = $props();

  // `desktopCatalogShelfPosterBaseWidthDp`: width × `NuvioDesktopCatalogShelfPosterScale` (1.4).
  const posterWidth = $derived(Math.round((posterStyle?.widthDp ?? 126) * 1.4));
</script>

<section class="shelf" style:--page-pad-x="{padX}px" style:padding-bottom="{bottomPadding}px">
  <!-- `NuvioShelfSectionHeader`: titleLarge title (clickable on desktop) + compact view-all pill. -->
  <div class="shelf-head">
    {#if onViewAll && titleClickable}
      <!-- Neither the clickable title nor the pill is a controller node upstream (no `view_all_pill_*`
           node is registered at 9419c682c), so they are Tab / pointer targets only. -->
      <button type="button" class="shelf-title" data-nav-skip data-focus-ring-radius="8" onclick={onViewAll}>{title}</button>
    {:else}
      <h2 class="shelf-title">{title}</h2>
    {/if}
    {#if onViewAll}
      <!-- `ShelfComponents.kt:840-847` + `Tokens.kt:50-60`: NuvioViewAllPill uses
           nuvioFocusBorder(RoundedCornerShape(Radius.xl)) = 16 dp. -->
      <button
        type="button"
        class="view-all"
        data-nav-skip
        data-focus-ring-target
        data-focus-ring-radius="16"
        aria-label={t("home_view_all")}
        onclick={onViewAll}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path
            d="M9.29 6.71a.996.996 0 0 0 0 1.41L13.17 12l-3.88 3.88a.996.996 0 1 0 1.41 1.41l4.59-4.59a.996.996 0 0 0 0-1.41L10.7 6.7c-.38-.38-1.02-.38-1.41.01z"
          />
        </svg>
      </button>
    {:else}
      <!-- `ShelfComponents.kt:816-826`: without `onViewAllClick` the pill is drawn with alpha 0 and
           no semantics, so every shelf header keeps the 32 dp pill height. -->
      <span class="view-all placeholder" aria-hidden="true"></span>
    {/if}
  </div>
  <VirtualShelf
    {items}
    baseWidth={posterWidth}
    radius={posterStyle?.cornerRadiusDp ?? 12}
    hideLabels={posterStyle?.hideLabelsEnabled ?? false}
    landscapeMode={posterStyle?.catalogLandscapeModeEnabled ?? false}
    alwaysShowLandscapeClearlogo={posterStyle?.alwaysShowLandscapeClearlogo ?? false}
    {padX}
    {scrollKey}
    {onOpen}
    {onLongPress}
    {itemState}
    {onDisintegrated}
    {isInLibrary}
  />
</section>

<style>
  /* `HomeCatalogRowSection(padding(bottom = 12.dp))`; header and row separated by
     `controlGap + s2` (10 dp). The row's padding lives inside its scroll area. */
  .shelf {
    display: flex;
    flex-direction: column;
    gap: 10px;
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
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  button.shelf-title {
    cursor: pointer;
  }

  /* `NuvioViewAllPill(Compact)`: 32 dp, `Radius.xl` (16 dp), surface, 16 dp muted arrow. */
  .view-all {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-surface);
    cursor: pointer;
  }

  .view-all.placeholder {
    visibility: hidden;
    cursor: default;
  }

  .view-all svg {
    width: 16px;
    height: 16px;
    fill: var(--nuvio-text-muted);
  }

  .shelf-title:focus-visible,
  .view-all:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
