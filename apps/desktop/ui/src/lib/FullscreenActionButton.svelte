<script lang="ts">
  import { t } from "./i18n.svelte";

  import { onMount } from "svelte";
  import { onPlayerState, playerFullscreenGet, playerToggleFullscreen } from "./bridge";

  // `FullscreenActionButton` + `PlayerFullscreenIcon` (`FullscreenAction.kt`): a circular button
  // that toggles the window's borderless fullscreen (`toggleDesktopAppFullscreen`).
  let {
    size = 40,
    iconSize = 24,
    containerColor = "transparent",
    contentColor = "var(--nuvio-text)",
  }: {
    size?: number;
    iconSize?: number;
    containerColor?: string;
    contentColor?: string;
  } = $props();

  let active = $state(false);

  onMount(() => {
    let unlisten: (() => void) | undefined;
    let heard = false;
    onPlayerState((payload) => {
      heard = true;
      active = payload.fullscreen;
    }).then((stop) => {
      unlisten = stop;
      // `isDesktopAppFullscreen` is read when the button is composed (a window restored to
      // fullscreen at start, or a remount while fullscreen); an event that arrives first wins.
      void playerFullscreenGet()
        .then((fullscreen) => {
          if (!heard) active = fullscreen;
        })
        .catch(() => undefined);
    });
    return () => unlisten?.();
  });

  // Enter: four stroked corners (24 viewport, 1.5 stroke, round caps). Exit: filled corners.
  const ENTER = [
    "M8 2H4C2.89543 2 2 2.89543 2 4V8",
    "M22 8L22 4C22 2.89543 21.1046 2 20 2H16",
    "M16 22L20 22C21.1046 22 22 21.1046 22 20L22 16",
    "M8 22L4 22C2.89543 22 2 21.1046 2 20V16",
  ];
  const EXIT = [
    "M264.943 156.665h108.273c6.833 0 11.934-5.39 11.934-12.211 0-6.833-5.101-11.85-11.934-11.838h-96.242V36.181c0-6.833-5.197-12.03-12.03-12.03s-12.03 5.197-12.03 12.03v108.273c0 .036.012.06.012.084 0 .036-.012.06-.012.096-.001 6.713 5.316 12.043 12.029 12.031z",
    "M120.291 24.247c-6.821 0-11.838 5.113-11.838 11.934v96.242H12.03c-6.833 0-12.03 5.197-12.03 12.03 0 6.833 5.197 12.03 12.03 12.03h108.273c.036 0 .06-.012.084-.012.036 0 .06.012.096.012 6.713 0 12.03-5.317 12.03-12.03V36.181c.001-6.821-5.389-11.922-12.222-11.934z",
    "M120.387 228.666H12.115C5.282 228.678.181 234.056.181 240.889s5.101 11.85 11.934 11.838h96.242v96.423c0 6.833 5.197 12.03 12.03 12.03s12.03-5.197 12.03-12.03V240.877c0-.036-.012-.06-.012-.084 0-.036.012-.06.012-.096.001-6.714-5.317-12.031-12.03-12.031z",
    "M373.3 228.666H265.028c-.036 0-.06.012-.084.012-.036 0-.06-.012-.096-.012-6.713 0-12.03 5.317-12.03 12.03v108.273c0 6.833 5.39 11.922 12.223 11.934 6.821.012 11.838-5.101 11.838-11.922v-96.242H373.3c6.833 0 12.03-5.197 12.03-12.03s-5.196-12.031-12.03-12.043z",
  ];
</script>

<button
  type="button"
  class="fullscreen"
  aria-label={active ? t("action_exit_fullscreen") : t("action_fullscreen")}
  style={`width:${size}px;height:${size}px;background:${containerColor};color:${contentColor}`}
  onclick={() => void playerToggleFullscreen()}
>
  {#if active}
    <svg viewBox="0 0 385.331 385.331" width={iconSize} height={iconSize} aria-hidden="true">
      {#each EXIT as d, index (index)}<path {d} fill="currentColor" />{/each}
    </svg>
  {:else}
    <svg viewBox="0 0 24 24" width={iconSize} height={iconSize} aria-hidden="true">
      {#each ENTER as d, index (index)}
        <path {d} fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      {/each}
    </svg>
  {/if}
</button>

<style>
  .fullscreen {
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: 50%;
    cursor: pointer;
  }

  .fullscreen:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
