<script lang="ts">
  // Material 3 (1.13) `Slider` with `steps`: a 44 dp tall control, a 16 dp track with 8 dp outer
  // and 2 dp inner corners split 6 dp either side of a 4 dp × 44 dp handle (2 dp while pressed),
  // 4 dp tick dots at every step (none inside the handle gap; the last one is the stop indicator,
  // drawn 8 dp inside the end). `SliderDefaults.colors(thumbColor = primary, activeTrackColor =
  // primary)`: active ticks and the inactive track are `secondaryContainer`, inactive ticks
  // `primary`; disabled colours are onSurface at 38 % / 12 %.
  let {
    value,
    min,
    max,
    step,
    enabled = true,
    label,
    oninput,
    onchange,
  }: {
    value: number;
    min: number;
    max: number;
    step: number;
    enabled?: boolean;
    label: string;
    /** `onValueChange`, already snapped to the step. */
    oninput: (value: number) => void;
    /** `onValueChangeFinished`. */
    onchange: () => void;
  } = $props();

  const HANDLE_WIDTH = 4;
  const GAP = 6;
  const TRACK_HEIGHT = 16;

  let width = $state(0);
  let pressed = $state(false);

  const trackWidth = $derived(Math.max(0, width - HANDLE_WIDTH));
  const fraction = $derived(max > min ? Math.min(1, Math.max(0, (value - min) / (max - min))) : 0);
  const handleWidth = $derived(pressed ? HANDLE_WIDTH / 2 : HANDLE_WIDTH);
  // Track coordinates (the track starts half a handle in).
  const handleCenter = $derived(fraction * trackWidth);
  const gapStart = $derived(handleCenter - handleWidth / 2 - GAP);
  const gapEnd = $derived(handleCenter + handleWidth / 2 + GAP);
  const tickCount = $derived(Math.max(0, Math.round((max - min) / step) - 1));
  const ticks = $derived.by(() => {
    const fractions: number[] = [];
    for (let index = 0; index <= tickCount + 1; index += 1) fractions.push(index / (tickCount + 1));
    return fractions;
  });

  function snap(raw: number): number {
    return Math.round(raw / step) * step;
  }
</script>

<div class="slider" class:disabled={!enabled} bind:clientWidth={width}>
  <div class="track" style:left="{HANDLE_WIDTH / 2}px" style:width="{trackWidth}px">
    {#if gapStart > 0}
      <span class="active" style:width="{gapStart}px"></span>
    {/if}
    {#if gapEnd < trackWidth}
      <span class="inactive" style:left="{gapEnd}px" style:width="{trackWidth - gapEnd}px"></span>
    {/if}
    {#each ticks as tick, index (index)}
      {@const x = index === ticks.length - 1 ? trackWidth - TRACK_HEIGHT / 2 : tick * trackWidth}
      {#if index === ticks.length - 1 || x <= gapStart || x >= gapEnd}
        <span class="tick" class:on-active={tick <= fraction} style:left="{x}px"></span>
      {/if}
    {/each}
  </div>
  <span class="handle" style:left="{HANDLE_WIDTH / 2 + handleCenter}px" style:width="{handleWidth}px"></span>
  <input
    type="range"
    {min}
    {max}
    {step}
    {value}
    disabled={!enabled}
    aria-label={label}
    onpointerdown={() => (pressed = true)}
    onpointerup={() => (pressed = false)}
    onpointercancel={() => (pressed = false)}
    oninput={(event) => {
      if (enabled) oninput(snap(Number(event.currentTarget.value)));
    }}
    onchange={() => {
      pressed = false;
      if (enabled) onchange();
    }}
  />
</div>

<style>
  .slider {
    --slider-primary: var(--nuvio-accent);
    --slider-secondary-container: #4a4458;
    position: relative;
    width: 100%;
    height: 44px;
  }

  .track {
    position: absolute;
    top: 14px;
    height: 16px;
  }

  .active,
  .inactive {
    position: absolute;
    top: 0;
    height: 16px;
  }

  .active {
    left: 0;
    border-radius: 8px 2px 2px 8px;
    background: var(--slider-primary);
  }

  .inactive {
    border-radius: 2px 8px 8px 2px;
    background: var(--slider-secondary-container);
  }

  .tick {
    position: absolute;
    top: 6px;
    width: 4px;
    height: 4px;
    margin-left: -2px;
    border-radius: 50%;
    background: var(--slider-primary);
  }

  .tick.on-active {
    background: var(--slider-secondary-container);
  }

  .handle {
    position: absolute;
    top: 0;
    height: 44px;
    border-radius: 999px;
    background: var(--slider-primary);
    transform: translateX(-50%);
  }

  .disabled .active {
    background: rgb(245 247 248 / 38%);
  }

  .disabled .inactive {
    background: rgb(245 247 248 / 12%);
  }

  .disabled .tick {
    background: rgb(245 247 248 / 38%);
  }

  .disabled .tick.on-active {
    background: rgb(245 247 248 / 12%);
  }

  /* onSurface 38 % composited over the surface. */
  .disabled .handle {
    background: color-mix(in srgb, rgb(245 247 248) 38%, var(--nuvio-surface));
  }

  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    appearance: none;
    cursor: pointer;
  }

  /* The native thumb matches the handle width, so pointer positions map to the same values. */
  input::-webkit-slider-thumb {
    width: 4px;
    height: 44px;
    appearance: none;
  }

  input:disabled {
    cursor: default;
  }

  .slider:has(input:focus-visible) {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
    border-radius: 8px;
  }
</style>
