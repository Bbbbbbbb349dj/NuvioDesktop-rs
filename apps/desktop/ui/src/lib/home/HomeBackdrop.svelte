<script lang="ts">
  import {
    BACKDROP_SCRIM,
    blurBackdropPixels,
    cinematicBackdropClipStyle,
    cssRgb,
    hexToRgb,
    homeBackdropColor,
    modeUsesBackdrop,
    type Rgb,
  } from "./homeBackdrop";
  import { untrack } from "svelte";
  import { imageUrl } from "../api";
  import { originalTmdbImageUrl, sampleArtwork, themeBackground } from "../dominantColor";

  export interface HomeBackdropItem {
    banner?: string | null;
    poster?: string | null;
  }

  let {
    items,
    mode,
    page = 0,
    progress = 0,
    atTop = true,
    background = themeBackground(),
    onColor = undefined,
  }: {
    items: HomeBackdropItem[];
    mode: string;
    page?: number;
    progress?: number;
    atTop?: boolean;
    background?: string;
    onColor?: (color: Rgb | null) => void;
  } = $props();

  type Artwork = { dominant: Rgb | null; blurred: string | null; url: string };
  const cache = new Map<string, Promise<Artwork | null>>();
  let loaded = $state<Record<string, Artwork | null>>({});
  let backgroundRgb = $derived(hexToRgb(background) ?? { r: 13, g: 13, b: 13 });
  const safeCount = $derived(Math.max(1, items.length));
  const urlAt = (target: number): string | null => {
    const item = items[((target % safeCount) + safeCount) % safeCount];
    const url = item?.banner ?? item?.poster ?? null;
    return url?.trim() ? url : null;
  };
  // `HomeBackdropState` (`HomeBackdrop.kt:36-76`): `firstPage` is the page at or left of the pager
  // position and `second` the one entering. A page whose artwork is not ready yet shows the last
  // settled artwork (`previous`) instead of the theme background, so a slide change never flashes
  // the background colour.
  const firstPage = $derived(Math.floor(page));
  const derivedProgress = $derived(
    items.length <= 1 ? 0 : Math.min(1, Math.max(0, progress)),
  );
  const currentUrl = $derived(urlAt(firstPage));
  const nextUrl = $derived(derivedProgress === 0 ? null : urlAt(firstPage + 1));
  let previous = $state.raw<Artwork | null>(null);
  let settledPage = $state(0);
  $effect(() => {
    if (derivedProgress === 0) settledPage = Math.round(page);
  });
  const artworkFor = (url: string | null): Artwork | null => {
    if (!url) return null;
    return url in loaded ? loaded[url] : untrack(() => previous);
  };
  const settled = $derived(artworkFor(urlAt(settledPage)));
  // `SideEffect { state.previous = settled }`.
  $effect(() => {
    previous = settled;
  });
  const currentArt = $derived(artworkFor(currentUrl));
  const nextArt = $derived(derivedProgress === 0 ? null : artworkFor(nextUrl));
  // `color`: `start = first ?: second`, `end = second ?: start`, each artwork's dominant colour or
  // the background, lerped by the pager progress and blended over the background.
  const blendColor = $derived.by(() => {
    if (!modeUsesBackdrop(mode)) return backgroundRgb;
    const start = currentArt ?? nextArt;
    const end = nextArt ?? start;
    return homeBackdropColor(
      mode,
      start?.dominant ?? backgroundRgb,
      end?.dominant ?? backgroundRgb,
      derivedProgress,
      backgroundRgb,
    );
  });
  $effect(() => {
    onColor?.(mode === "Normal" ? null : blendColor);
  });
  const clipStyle = $derived(cinematicBackdropClipStyle(mode, atTop));
  const style = $derived(
    mode === "DominantColor"
      ? `background-color:${cssRgb(blendColor)}`
      : `background-color:${cssRgb(backgroundRgb)}`,
  );

  async function loadArtwork(url: string | null): Promise<Artwork | null> {
    if (!url) return null;
    if (loaded[url] !== undefined) return loaded[url];
    let pending = cache.get(url);
    if (!pending) {
      pending = (async () => {
        try {
          const image = new Image();
          image.crossOrigin = "anonymous";
          image.src = imageUrl(originalTmdbImageUrl(url), "heroBackdrop");
          const { dominant, pixels, context } = await sampleArtwork(image);
          blurBackdropPixels(pixels.data, pixels.width, pixels.height);
          context.putImageData(pixels, 0, 0);
          return { dominant, blurred: context.canvas.toDataURL("image/png"), url };
        } catch {
          return null;
        }
      })();
      cache.set(url, pending);
    }
    const result = await pending;
    loaded = { ...loaded, [url]: result };
    return result;
  }

  // `HeroBackgroundLayers` prepares the artwork of every visible page (`abs(pageOffset) < 1`) once
  // its image loads, in both backdrop modes, so the colour follows the swipe.
  $effect(() => {
    if (!modeUsesBackdrop(mode)) return;
    void loadArtwork(currentUrl);
    void loadArtwork(nextUrl);
  });
</script>

{#if mode !== "Normal"}
  <div class="home-backdrop" data-mode={mode} style={style} aria-hidden="true">
    {#if mode === "Cinematic"}
      <div class="backdrop-clip" style={clipStyle}>
        {#if currentArt?.blurred ?? nextArt?.blurred}
          <img class="backdrop-image" src={(currentArt ?? nextArt)?.blurred ?? ""} alt="" />
        {/if}
        {#if currentArt?.blurred && nextArt?.blurred && currentUrl !== nextUrl}
          <img
            class="backdrop-image next"
            style:opacity={derivedProgress}
            src={nextArt?.blurred ?? ""}
            alt=""
          />
        {/if}
        <div class="backdrop-scrim" style:background={BACKDROP_SCRIM}></div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .home-backdrop {
    position: fixed;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
  }

  .backdrop-clip {
    position: absolute;
    inset: 0;
  }


  .backdrop-image {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 20%;
  }

  .backdrop-image.next {
    transition: opacity 80ms linear;
  }

  .backdrop-scrim {
    position: absolute;
    inset: 0;
  }
</style>
