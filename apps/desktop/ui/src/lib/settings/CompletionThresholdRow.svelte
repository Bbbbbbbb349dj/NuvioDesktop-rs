<script lang="ts">
  import { t } from "../i18n.svelte";
  import MaterialSlider from "./MaterialSlider.svelte";

  // `CompletionThresholdRow` (`TrackingSettingsPage.kt`, `isTablet = true`): where a Simkl or
  // MDBList playback counts as finished, 80 to 100 %. Stored when the slider is released.
  let { percent, onCommit }: { percent: number; onCommit: (percent: number) => void } = $props();

  // `remember(percent)`: the slider restarts from the stored value whenever it changes.
  let value = $derived(percent);
</script>

<div class="threshold-row">
  <div class="head">
    <span class="title">{t("settings_tracking_completion_title")}</span>
    <span class="value">{t("settings_tracking_completion_value", Math.round(value))}</span>
  </div>
  <span class="desc">{t("settings_tracking_completion_subtitle")}</span>
  <MaterialSlider
    {value}
    min={80}
    max={100}
    step={1}
    label={t("settings_tracking_completion_title")}
    oninput={(next) => (value = next)}
    onchange={() => onCommit(Math.round(value))}
  />
</div>

<style>
  /* 20 × 10 dp, 6 dp apart. */
  .threshold-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 20px;
  }

  .head {
    display: flex;
    align-items: center;
  }

  /* bodyLarge Medium, onSurface. */
  .title {
    flex: 1;
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* bodyMedium, onSurfaceVariant. */
  .value {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* bodySmall (default font, 0.4 sp), onSurfaceVariant. */
  .desc {
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }
</style>
