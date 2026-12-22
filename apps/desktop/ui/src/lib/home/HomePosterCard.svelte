<script lang="ts">
  import { imageUrl, type MetaPreview } from "../api";
  import NuvioPosterWatchedOverlay from "../NuvioPosterWatchedOverlay.svelte";
  import { formatReleaseDateForDisplay } from "../release";
  import { isPosterWatched } from "../watched.svelte";
  import { posterLongPress } from "../posterLongPress";
  import type { PosterLongPressHandler } from "../posterActions.svelte";
  import { ensureLibraryMembershipLoaded, isInLibrary as libraryContains } from "../libraryMembership.svelte";
  import { posterHoverPreviewAction } from "./posterHoverPreview.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../cardDepth.svelte";
  import type { ImageSurface } from "../imagePolicy";

  // `HomePosterCard` → `NuvioPosterCard`: poster (or landscape art with the clearlogo overlay),
  // name and the formatted release line, wrapped in `HomePosterHoverPreview`. Every caller passes
  // `WatchingState.isPosterWatched`, so
  // the card reads it from the shared watched keys.
  let {
    item,
    width,
    baseWidth,
    radius,
    hideLabels,
    landscapeMode,
    alwaysShowLandscapeClearlogo = false,
    showLandscapeOverlay = true,
    isInLibrary = undefined,
    imageSurface = "catalogPoster",
    onOpen,
    onLongPress = null,
    onBackdrop = false,
    rowIndex = undefined,
  }: {
    item: MetaPreview;
    /** Card width (the landscape width in landscape mode). */
    width: number;
    /** `desktopCatalogShelfPosterBaseWidthDp(widthDp)`, for the logo overlay size. */
    baseWidth: number;
    radius: number;
    hideLabels: boolean;
    landscapeMode: boolean;
    alwaysShowLandscapeClearlogo?: boolean;
    /** `showLandscapeOverlay`: the clearlogo/title overlay of landscape cards (off in the details rails). */
    showLandscapeOverlay?: boolean;
    isInLibrary?: boolean;
    /** Upstream Coil decode surface (shelves use Card 640; CatalogScreen uses Auto). */
    imageSurface?: ImageSurface;
    onOpen: (item: MetaPreview) => void;
    /** `onLongClick`: long press or right click, with the artwork element as the zoom anchor. */
    onLongPress?: PosterLongPressHandler;
    /** `LocalOnBackdrop` for the hover preview's icon actions (the details rails). */
    onBackdrop?: boolean;
    /** `rowItemIndex` of the card in a virtualised shelf (`ControllerFocusEngine.kt:131`). */
    rowIndex?: number;
  } = $props();

  let artwork = $state<HTMLElement | null>(null);
  $effect(() => { void ensureLibraryMembershipLoaded(); });
  const inLibrary = $derived(isInLibrary ?? libraryContains(item.id, item.type));

  // `catalogLogoOverlaySize` for landscape cards.
  const logoSize = $derived(
    baseWidth <= 108
      ? { w: 92, h: 24, text: 120 }
      : baseWidth <= 120
        ? { w: 104, h: 28, text: 132 }
        : baseWidth <= 132
          ? { w: 116, h: 30, text: 144 }
          : { w: 128, h: 34, text: 156 },
  );

  const src = $derived(image(item));
  const detail = $derived(item.releaseInfo ? formatReleaseDateForDisplay(item.releaseInfo) : null);

  const zoomAnchor = () =>
    artwork ? { element: artwork, cornerRadius: radius, imageUrl: src ? imageUrl(src) : null } : null;

  function image(item: MetaPreview): string | null {
    if (!landscapeMode) return item.poster ?? null;
    const landscape = alwaysShowLandscapeClearlogo ? null : item.landscapePoster;
    return landscape ?? item.banner ?? item.poster ?? null;
  }

  // `CustomPosterFallbackInterceptor`: a failed custom poster falls back to the original URL.
  function fallbackImage(item: MetaPreview): string | null {
    const original: MetaPreview = {
      ...item,
      poster: item.rawPosterUrl ?? item.poster,
      landscapePoster: item.rawLandscapePosterUrl ?? item.landscapePoster,
    };
    return image(original);
  }

  function onImageError(event: Event) {
    const target = event.currentTarget as HTMLImageElement;
    if (target.dataset.fallback === "1") return;
    const fallback = fallbackImage(item);
    if (!fallback) return;
    target.dataset.fallback = "1";
    target.src = imageUrl(fallback, imageSurface);
  }

  function showsOverlay(item: MetaPreview): boolean {
    return showLandscapeOverlay && landscapeMode && (alwaysShowLandscapeClearlogo || !item.landscapePoster);
  }
</script>

<button
  type="button"
  class="card"
  data-focus-key="{item.type}:{item.id}"
  data-row-index={rowIndex}
  style:--card-width="{width}px"
  style:--card-radius="{radius}px"
  onclick={() => onOpen(item)}
  use:posterLongPress={onLongPress
    ? () => {
        const anchor = zoomAnchor();
        if (anchor) onLongPress(item, anchor);
      }
    : null}
  use:posterHoverPreviewAction={{ item, onOpen, onLongPress, zoomAnchor, onBackdrop }}
>
  <!-- `ShelfComponents.kt:632-634,650-671`: ring on the artwork Box with
       `RoundedCornerShape(posterCardStyle.cornerRadiusDp)`; `--card-radius` comes from the
       poster card style (default 12 dp). -->
  <span
    class="art"
    data-focus-ring-target
    class:landscape={landscapeMode}
    class:card-depth={isCardDepthEnabledFor("posters")}
    style={cardDepthCss("posters")}
    bind:this={artwork}
  >
    {#if src}
      <img
        src={imageUrl(src, imageSurface)}
        alt={item.name}
        loading="lazy"
        onerror={onImageError}
      />
    {:else}
      <span class="fallback-title">{item.name}</span>
    {/if}
    {#if showsOverlay(item) && (item.logo || !hideLabels)}
      <span class="scrim"></span>
      <span class="overlay">
        {#if item.logo}
          <img
            class="logo"
            src={imageUrl(item.logo, "logo")}
            alt=""
            style={`width:${logoSize.w}px;height:${logoSize.h}px`}
          />
        {:else}
          <span class="overlay-title" style={`max-width:${logoSize.text}px`}>{item.name}</span>
        {/if}
      </span>
    {/if}
    <NuvioPosterWatchedOverlay watched={isPosterWatched(item)} inLibrary={inLibrary} />
  </span>
  <!-- `showTitleBelow = !hideLabelsEnabled` (landscape cards too); `detailLine` only for posters. -->
  {#if !hideLabels}
    <span class="title">{item.name}</span>
    {#if detail && !landscapeMode}
      <span class="detail">{detail}</span>
    {/if}
  {/if}
</button>

<style>
  /* `NuvioPosterCard`: column with 6 dp spacing; hover scale 1.045 (`DesktopPosterHoverScale`). */
  .card {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: var(--card-width);
    border: 0;
    padding: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform 200ms cubic-bezier(0.2, 0, 0, 1);
  }

  :root:not([data-nav-active="true"]) .card:hover,
  .card:focus-visible {
    transform: scale(1.045);
  }

  .card:focus-visible {
    outline: none;
  }

  .art {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    aspect-ratio: 0.675;
    overflow: hidden;
    border-radius: var(--card-radius);
    background: var(--nuvio-surface);
  }

  .art.landscape {
    aspect-ratio: 1.77;
  }

  .art > img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* Missing image: `titleMedium`, muted, centred, three lines. */
  .fallback-title {
    padding: 0 14px;
    color: var(--nuvio-text-muted);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: center;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* Bottom scrim: transparent until 58 %, black 75 % at the bottom. */
  .scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, transparent 0%, transparent 58%, rgb(0 0 0 / 75%) 100%);
  }

  .overlay {
    position: absolute;
    left: 10px;
    bottom: 10px;
  }

  .logo {
    display: block;
    object-fit: contain;
    object-position: left center;
  }

  /* `labelMedium`: 12 sp / 14 sp, SemiBold, 0.8 sp tracking. */
  .overlay-title {
    display: block;
    color: var(--nuvio-text);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* `bodyMedium`: 14 sp / 20 sp, primary text. */
  .title {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Material `labelSmall` (not overridden by `NuvioTypography`): 11 sp / 16 sp, Medium. */
  .detail {
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
