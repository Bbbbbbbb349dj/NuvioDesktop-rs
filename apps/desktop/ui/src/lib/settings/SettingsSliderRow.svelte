<script lang="ts">
  import MaterialSlider from "./MaterialSlider.svelte";

  // `SettingsSliderRow` (`PlaybackSettingsComponents.kt:64-125`, isTablet): 20 × 10 dp padding,
  // 8 dp between the title row and the slider, bodyLarge Medium title in onSurface and the
  // `ValueBox` (bodyMedium SemiBold in primary); disabled rows are drawn at 55 %. The slider
  // snaps to `step`; `onValueChange` runs while dragging and once more when it ends.
  let {
    title,
    value,
    valueText,
    min,
    max,
    step,
    enabled = true,
    onValueChange,
  }: {
    title: string;
    value: number;
    valueText: (value: number) => string;
    min: number;
    max: number;
    step: number;
    enabled?: boolean;
    onValueChange: (value: number) => void;
  } = $props();

  let dragging = $state(false);
  let sliderValue = $state(0);

  $effect(() => {
    if (!dragging) sliderValue = Math.min(max, Math.max(min, value));
  });

  const shownValue = $derived(Math.min(max, Math.max(min, Math.round(sliderValue))));
</script>

<div class="slider-row" class:disabled={!enabled}>
  <div class="slider-head">
    <span class="slider-title">{title}</span>
    <span class="value-box">{valueText(shownValue)}</span>
  </div>
  <MaterialSlider
    value={sliderValue}
    {min}
    {max}
    {step}
    {enabled}
    label={title}
    oninput={(raw) => {
      if (!enabled) return;
      dragging = true;
      sliderValue = Math.min(max, Math.max(min, Math.round(raw / step) * step));
      const next = Math.min(max, Math.max(min, Math.round(sliderValue)));
      if (next !== value) onValueChange(next);
    }}
    onchange={() => {
      dragging = false;
      if (!enabled) return;
      const next = Math.min(max, Math.max(min, Math.round(sliderValue)));
      if (next !== value) onValueChange(next);
    }}
  />
</div>

<style>
  .slider-row {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 20px;
  }

  .slider-row.disabled {
    opacity: 0.55;
  }

  .slider-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .slider-title {
    flex: 1 1 auto;
    min-width: 0;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .value-box {
    flex: 0 0 auto;
    overflow: hidden;
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
