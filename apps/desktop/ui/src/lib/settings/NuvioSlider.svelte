<script lang="ts">
  // `com.nuvio.app.core.ui.Slider` (`core/ui/Slider.kt`): Material's `Slider` with a custom thumb
  // and track. The track slot is 48 dp tall and spans the thumb centres (half a thumb in from each
  // end); it draws a 4 dp rounded track in textPrimary at 18 % (8 % disabled) with the active part
  // in accent (textDisabled when disabled). The thumb is a 20 dp circle in accent (textMuted when
  // disabled). No tick marks. Same props as `MaterialSlider`.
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

  const THUMB = 20;

  const fraction = $derived(max > min ? Math.min(1, Math.max(0, (value - min) / (max - min))) : 0);

  function snap(raw: number): number {
    return step > 0 ? Math.round(raw / step) * step : raw;
  }
</script>

<div class="nuvio-slider" class:disabled={!enabled} style:--fraction={fraction} style:--thumb="{THUMB}px">
  <div class="track">
    <span class="active"></span>
  </div>
  <span class="thumb"></span>
  <input
    type="range"
    {min}
    {max}
    step={step > 0 ? step : "any"}
    {value}
    disabled={!enabled}
    aria-label={label}
    oninput={(event) => {
      if (enabled) oninput(snap(Number(event.currentTarget.value)));
    }}
    onchange={() => {
      if (enabled) onchange();
    }}
  />
</div>

<style>
  .nuvio-slider {
    position: relative;
    width: 100%;
    height: 48px;
  }

  .track {
    position: absolute;
    top: 22px;
    right: calc(var(--thumb) / 2);
    left: calc(var(--thumb) / 2);
    height: 4px;
    overflow: hidden;
    border-radius: 999px;
    background: color-mix(in srgb, var(--nuvio-text) 18%, transparent);
  }

  .active {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: calc(var(--fraction) * 100%);
    background: var(--nuvio-accent);
  }

  .thumb {
    position: absolute;
    top: 14px;
    left: calc(var(--fraction) * (100% - var(--thumb)));
    width: var(--thumb);
    height: var(--thumb);
    border-radius: 50%;
    background: var(--nuvio-accent);
    pointer-events: none;
  }

  .disabled .track {
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }

  .disabled .active {
    background: var(--nuvio-text-disabled, color-mix(in srgb, var(--nuvio-text-muted) 38%, transparent));
  }

  .disabled .thumb {
    background: var(--nuvio-text-muted);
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

  /* The hidden native thumb matches the drawn one, so a click maps to the same value. */
  input::-webkit-slider-thumb {
    width: var(--thumb);
    height: var(--thumb);
    appearance: none;
  }

  input:disabled {
    cursor: default;
  }

  .nuvio-slider:has(input:focus-visible) .thumb {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
