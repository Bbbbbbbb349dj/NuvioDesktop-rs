<script lang="ts">
  import type { Snippet } from "svelte";
  import { buildAshField, drawAsh } from "./disintegration";
  import { Animatable, fastOutSlowInEasing, tween } from "./motion";
  import { captureElementBitmap } from "./posterCapture";

  // Port of `DisintegrationEffect.kt`: while an armed item is exiting the list, capture its
  // card, hide the live DOM in place and draw the ash field for 1500 ms (FastOutSlowIn) before
  // `onDisintegrated` lets the tracker drop it.
  let {
    disintegrating,
    onDisintegrated,
    durationMillis = 1500,
    children,
  }: {
    disintegrating: boolean;
    onDisintegrated: () => void;
    durationMillis?: number;
    children: Snippet;
  } = $props();

  let slotElement = $state<HTMLDivElement | null>(null);
  let ashCanvas = $state<HTMLCanvasElement | null>(null);
  let ashStyle = $state<{
    left: string;
    top: string;
    width: string;
    height: string;
  } | null>(null);
  let destroyed = false;

  $effect(() => {
    if (!disintegrating) {
      ashStyle = null;
      return;
    }
    let cancelled = false;
    let finished = false;
    let progress: Animatable | null = null;
    const finish = () => {
      if (finished || cancelled) return;
      finished = true;
      onDisintegrated();
    };
    void (async () => {
      const slot = slotElement;
      const canvas = ashCanvas;
      const root = slot?.firstElementChild as HTMLElement | null;
      if (!slot || !canvas || !root) {
        finish();
        return;
      }
      const rect = root.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) {
        finish();
        return;
      }
      const captured = await captureElementBitmap(root, rect.width, rect.height);
      if (cancelled || destroyed || !captured) {
        finish();
        return;
      }
      const field = buildAshField(captured, Math.floor(Math.random() * 2 ** 31));
      if (!field) {
        finish();
        return;
      }
      root.style.visibility = "hidden";
      const ratio = window.devicePixelRatio || 1;
      canvas.width = Math.round(rect.width * 3 * ratio);
      canvas.height = Math.round(rect.height * 3 * ratio);
      ashStyle = {
        left: `${rect.left - rect.width}px`,
        top: `${rect.top - rect.height}px`,
        width: `${rect.width * 3}px`,
        height: `${rect.height * 3}px`,
      };
      const context = canvas.getContext("2d");
      if (!context) {
        finish();
        return;
      }
      progress = new Animatable(0, () => {
        context.setTransform(1, 0, 0, 1, 0, 0);
        context.clearRect(0, 0, canvas.width, canvas.height);
        context.setTransform(ratio, 0, 0, ratio, rect.width * ratio, rect.height * ratio);
        drawAsh(context, field, progress!.value, rect.width, rect.height);
      });
      await progress.animateTo(1, tween(durationMillis, fastOutSlowInEasing));
      root.style.visibility = "";
      finish();
    })().catch(() => finish());
    return () => {
      cancelled = true;
      progress?.stop();
    };
  });

  $effect(() => () => {
    destroyed = true;
  });
</script>

{#if !disintegrating}
  {@render children()}
{:else}
  <div class="slot" bind:this={slotElement}>
    {@render children()}
    <canvas
      class="ash"
      class:hidden={ashStyle === null}
      bind:this={ashCanvas}
      style:left={ashStyle?.left ?? "0"}
      style:top={ashStyle?.top ?? "0"}
      style:width={ashStyle?.width ?? "0"}
      style:height={ashStyle?.height ?? "0"}
    ></canvas>
  </div>
{/if}

<style>
  .slot {
    display: contents;
  }

  .ash {
    position: fixed;
    z-index: 20;
    pointer-events: none;
  }

  .hidden {
    visibility: hidden;
  }
</style>
