<script lang="ts">
  import { t } from "./i18n.svelte";

  import { fade } from "svelte/transition";
  import Icon from "./Icon.svelte";

  // `NuvioPosterWatchedOverlay`: the `NuvioAnimatedWatchedBadge` at the top end of the poster,
  // `Space.s6` in. The badge (`NuvioWatchedBadge`) is an `Icon.md` (20 dp) circle filled with the
  // accent brush and an `Icon.xs` (12 dp) check in `onSecondary`. It fades in and out on change
  // only (`MutableTransitionState(initialState = isVisible)`): local transitions do not run when
  // the card first renders.
  let { watched, inset = 6, inLibrary = false }: { watched: boolean; /** `padding` (`Space.s6` by default). */ inset?: number; inLibrary?: boolean } = $props();
</script>

{#if watched}
  <span class="watched-badge" style:--badge-inset="{inset}px" transition:fade aria-label={t("episodes_cd_watched")}>
    <Icon name="check" size={12} />
  </span>
{:else if inLibrary}
  <span class="watched-badge library-badge" style:--badge-inset="{inset}px" transition:fade aria-label={t("cd_in_library")}>
    <svg viewBox="0 0 24 24" aria-hidden="true" style="width:12px;height:12px;fill:currentColor"><path d="M17 3H7a2 2 0 0 0-2 2v16l7-3 7 3V5a2 2 0 0 0-2-2z" /></svg>
  </span>
{/if}

<style>
  .watched-badge {
    position: absolute;
    top: var(--badge-inset);
    right: var(--badge-inset);
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--nuvio-accent-gradient, var(--nuvio-accent));
    color: var(--nuvio-on-accent);
    pointer-events: none;
  }
</style>
