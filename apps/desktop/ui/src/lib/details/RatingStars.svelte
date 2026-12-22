<script lang="ts">
  import { ICON_PATHS } from "../icons";

  // `RatingStars`: five 44 dp `Rounded.Star`s, `starSize / 7` apart, each filled in halves (one
  // point of 10); pressing or dragging across the row picks `ceil(x / width × 10)`, at least 1. A
  // star that fills grows to 1.2 and springs back, cascading 40 ms per star from the change.
  const STAR_COUNT = 5;
  const MAX = 10;

  let {
    value,
    onValueChange,
    starSize = 44,
  }: { value: number; onValueChange: (next: number) => void; starSize?: number } = $props();

  let row = $state<HTMLDivElement | null>(null);
  let cascadeFrom = $state(0);
  let dragging = false;
  let previousFractions: number[] = [];
  let popping = $state<boolean[]>(Array(STAR_COUNT).fill(false));

  const fractions = $derived(
    Array.from({ length: STAR_COUNT }, (_, index) => Math.min(1, Math.max(0, value / 2 - index))),
  );

  $effect(() => {
    const next = fractions;
    next.forEach((fraction, index) => {
      const grew = fraction > (previousFractions[index] ?? 0);
      if (grew) {
        const delay = Math.max(0, index - cascadeFrom) * 40;
        setTimeout(() => {
          popping[index] = true;
          setTimeout(() => (popping[index] = false), 90);
        }, delay);
      }
    });
    previousFractions = [...next];
  });

  function select(next: number) {
    const clamped = Math.min(MAX, Math.max(1, next));
    if (clamped === value) return;
    cascadeFrom = Math.floor(Math.min(value, clamped) / 2);
    onValueChange(clamped);
  }

  function valueAt(clientX: number): number {
    if (!row) return value;
    const rect = row.getBoundingClientRect();
    const width = Math.max(1, rect.width);
    const position = Math.min(width, Math.max(0, clientX - rect.left));
    return Math.ceil((position / width) * MAX);
  }

  function onPointerDown(event: PointerEvent) {
    dragging = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    select(valueAt(event.clientX));
  }

  function onPointerMove(event: PointerEvent) {
    if (dragging) select(valueAt(event.clientX));
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "ArrowRight" || event.key === "ArrowUp") {
      event.preventDefault();
      select(value + 1);
    } else if (event.key === "ArrowLeft" || event.key === "ArrowDown") {
      event.preventDefault();
      select(value - 1);
    }
  }
</script>

<div
  class="stars"
  bind:this={row}
  role="slider"
  tabindex="0"
  aria-valuemin={0}
  aria-valuemax={MAX}
  aria-valuenow={value}
  aria-valuetext={`${value} out of 10`}
  style:gap="{starSize / 7}px"
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={() => (dragging = false)}
  onpointercancel={() => (dragging = false)}
  onkeydown={onKeyDown}
>
  {#each fractions as fraction, index (index)}
    <span class="star" class:pop={popping[index]} style:width="{starSize}px" style:height="{starSize}px">
      <svg viewBox="0 0 24 24" class="empty" aria-hidden="true"><path d={ICON_PATHS.roundedStar} /></svg>
      <svg
        viewBox="0 0 24 24"
        class="filled"
        aria-hidden="true"
        style:clip-path="inset(0 {(1 - fraction) * 100}% 0 0)"
      ><path d={ICON_PATHS.roundedStar} /></svg>
    </span>
  {/each}
</div>

<style>
  .stars {
    display: flex;
    touch-action: none;
    cursor: pointer;
    outline: none;
  }

  .stars:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 4px;
    border-radius: 8px;
  }

  .star {
    position: relative;
    flex: 0 0 auto;
    transition: transform 300ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  /* `tween(90, FastOutSlowInEasing)` up to 1.2, then the spring back. */
  .star.pop {
    transform: scale(1.2);
    transition: transform 90ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .empty {
    fill: rgb(245 247 248 / 12%);
  }

  .filled {
    fill: var(--nuvio-accent);
    transition: clip-path 250ms cubic-bezier(0.2, 0, 0, 1);
  }
</style>
