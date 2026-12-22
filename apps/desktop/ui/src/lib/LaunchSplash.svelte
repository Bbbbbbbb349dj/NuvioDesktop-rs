<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import lottie, { type AnimationItem } from "lottie-web";

  let { onFinished }: { onFinished: () => void } = $props();
  let container = $state<HTMLDivElement | null>(null);
  let fallback = $state(true);
  let animation: AnimationItem | null = null;
  let disposed = false;

  /** LaunchAnimation.kt: original uses splash.json, coloured icons use splash_<key>.json. */
  function animationPath(iconKey: string): string {
    return !iconKey || iconKey === "original"
      ? "/splash/splash.json"
      : `/splash/splash_${iconKey}.json`;
  }

  onMount(async () => {
    let iconKey = "original";
    try {
      const state = await invoke<{ selected: string }>("app_icon_state");
      iconKey = state.selected || "original";
    } catch {}
    if (disposed || !container) return;
    try {
      const response = await fetch(animationPath(iconKey));
      if (!response.ok) throw new Error("splash animation unavailable");
      const animationData = await response.json();
      if (disposed || !container) return;
      fallback = false;
      animation = lottie.loadAnimation({
        container,
        renderer: "svg",
        loop: false,
        autoplay: false,
        animationData,
      });
      animation.addEventListener("DOMLoaded", () => {
        if (!disposed) animation?.play();
      });
      animation.addEventListener("complete", () => {
        if (!disposed) onFinished();
      });
    } catch {
      fallback = true;
      onFinished();
    }
  });

  onDestroy(() => {
    disposed = true;
    animation?.destroy();
    animation = null;
  });
</script>

<div class="splash-animation" bind:this={container}>
  {#if fallback}
    <img src="/images/default-app-mark.png" width="220" height="220" alt="" />
  {/if}
</div>

<style>
  .splash-animation {
    width: 220px;
    height: 220px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .splash-animation :global(svg) {
    width: 100%;
    height: 100%;
  }
</style>
