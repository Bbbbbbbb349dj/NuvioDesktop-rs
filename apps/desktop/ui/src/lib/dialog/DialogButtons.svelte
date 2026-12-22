<script lang="ts">
  import type { Snippet } from "svelte";

  // `DialogButtons` (`Dialog.kt`): 8 dp above, buttons 10 dp apart. Every button gets the same
  // width when each one's text fits in it; otherwise they stack full width in reverse order, so
  // the confirming button ends up on top.
  let { children }: { children: Snippet } = $props();

  let row = $state<HTMLDivElement | null>(null);
  let stacked = $state(false);

  function measure() {
    const element = row;
    if (!element) return;
    const buttons = Array.from(element.children) as HTMLElement[];
    if (buttons.length === 0) return;
    const gap = 10;
    const itemWidth = (element.clientWidth - gap * (buttons.length - 1)) / buttons.length;
    stacked = buttons.some((button) => intrinsicWidth(button) > itemWidth);
  }

  // The button's max intrinsic width: its label at full length plus the 16 dp side padding.
  function intrinsicWidth(button: HTMLElement): number {
    const label = button.querySelector<HTMLElement>(".dialog-button-label");
    const indicator = button.querySelector<HTMLElement>(".dialog-button-indicator");
    const labelWidth = label ? label.scrollWidth : 0;
    const indicatorWidth = indicator ? indicator.offsetWidth + 8 : 0;
    return labelWidth + indicatorWidth + 32;
  }

  $effect(() => {
    const element = row;
    if (!element) return;
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    const mutations = new MutationObserver(measure);
    mutations.observe(element, { childList: true, subtree: true, characterData: true });
    return () => {
      observer.disconnect();
      mutations.disconnect();
    };
  });
</script>

<div class="dialog-buttons" class:stacked bind:this={row}>
  {@render children()}
</div>

<style>
  .dialog-buttons {
    display: flex;
    gap: 10px;
    padding-top: 8px;
  }

  .dialog-buttons > :global(*) {
    flex: 1 1 0;
    min-width: 0;
  }

  .dialog-buttons.stacked {
    flex-direction: column-reverse;
  }
</style>
