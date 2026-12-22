<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../i18n.svelte";
  import { ICON_PATHS } from "../icons";
  import { downloadsStore } from "../downloads.svelte";
  import { accentGradientStops, downloadsFlowGradient } from "./libraryScreen";

  // `LibraryDownloadsButton` (`LibraryDownloadsButton.kt:36-99`): an `IconButton` (48 dp) with the
  // `Rounded.Download` icon. While a download runs, the accent gradient (or the accent and its
  // `overlayLight` tint) flows down the icon, mirrored, every 1.6 s; with an unseen completed
  // download the icon is masked with the accent brush; otherwise it is `onSurfaceVariant`.
  let { onclick }: { onclick: () => void } = $props();

  const downloading = $derived(downloadsStore.items.some((item) => item.status === "Downloading"));
  const unseenCompleted = $derived(downloadsStore.hasUnseenCompleted);
  const mask = `url("data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="${ICON_PATHS.download}"/></svg>`,
  )}")`;

  // The palette's accent stops (`ThemeColorPalette.accentGradient`), read from the theme variables.
  let stops = $state<string[]>([]);
  function readStops() {
    const root = getComputedStyle(document.documentElement);
    stops = accentGradientStops(
      root.getPropertyValue("--nuvio-accent-gradient"),
      root.getPropertyValue("--nuvio-accent"),
    );
  }
  onMount(() => {
    readStops();
    const observer = new MutationObserver(readStops);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["style"] });
    return () => observer.disconnect();
  });
  // `accentBrush()`: `Brush.linearGradient(stops)` from the top-left to the bottom-right corner,
  // or a solid colour with fewer than two stops.
  const unseenBrush = $derived(
    stops.length >= 2 ? `linear-gradient(to bottom right, ${stops.join(", ")})` : (stops[0] ?? "var(--nuvio-accent)"),
  );
  const flowBrush = $derived(downloadsFlowGradient(stops));
</script>

<button
  type="button"
  class="downloads-button"
  aria-label={t("compose_settings_root_downloads_title")}
  title={t("compose_settings_root_downloads_title")}
  {onclick}
>
  {#if downloading}
    <span class="glyph flowing" style:--glyph-mask={mask} style:background-image={flowBrush}></span>
  {:else if unseenCompleted}
    <span class="glyph" style:--glyph-mask={mask} style:background={unseenBrush}></span>
  {:else}
    <span class="glyph" style:--glyph-mask={mask} style:background="var(--nuvio-text-muted)"></span>
  {/if}
</button>

<style>
  /* Material 3 `IconButton`: 48 dp target, transparent, round state layer. */
  .downloads-button {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .downloads-button:hover {
    background: rgb(245 247 248 / 8%);
  }

  .glyph {
    display: block;
    width: 24px;
    height: 24px;
    -webkit-mask: var(--glyph-mask) center / 24px 24px no-repeat;
    mask: var(--glyph-mask) center / 24px 24px no-repeat;
  }

  /* `offset = phase × height × 2` over `tween(1600, LinearEasing)`, `TileMode.Mirror`: one
     mirrored period (two icon heights) slides down per cycle. */
  .glyph.flowing {
    background-size: 100% 48px;
    background-repeat: repeat-y;
    animation: downloads-flow 1.6s linear infinite;
  }

  @keyframes downloads-flow {
    from {
      background-position-y: 0;
    }
    to {
      background-position-y: 48px;
    }
  }
</style>
