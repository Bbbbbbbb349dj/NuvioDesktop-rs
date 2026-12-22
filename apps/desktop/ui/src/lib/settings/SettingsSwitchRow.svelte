<script lang="ts">
  import SettingsSwitchVisual from "./SettingsSwitchVisual.svelte";

  let {
    title,
    description = null,
    checked,
    padded = true,
    uncheckedTrack = null,
    enabled = true,
    onchange,
  }: {
    title: string;
    description?: string | null;
    checked: boolean;
    padded?: boolean;
    /** `PosterToggleRow` uses `outlineVariant` for the unchecked track. */
    uncheckedTrack?: string | null;
    /** Disabled rows dim their text to `opacity.medium` and stop toggling. */
    enabled?: boolean;
    onchange: (checked: boolean) => void;
  } = $props();
</script>

<!-- `SettingsComponents.kt:410` + `Tokens.kt:50-60`: nuvioFocusBorder(RoundedCornerShape(
     Radius.card)) where Radius.card = xxl = 24 dp. -->
<button
  type="button"
  class="row"
  class:flush={!padded}
  data-focus-ring-target
  data-focus-ring-radius="24"
  role="switch"
  aria-checked={checked}
  aria-label={title}
  disabled={!enabled}
  onclick={() => onchange(!checked)}
>
  <span class="row-text" class:dimmed={!enabled}>
    <span class="row-title">{title}</span>
    {#if description}
      <span class="row-desc">{description}</span>
    {/if}
  </span>
  <span class="switch-slot" style:--track-off={uncheckedTrack}>
    <SettingsSwitchVisual {checked} disabled={!enabled} />
  </span>
</button>

<style>
  /* `SettingsSwitchRow` (isTablet = true). */
  .row {
    display: flex;
    align-items: center;
    width: 100%;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    padding: 16px 20px;
    cursor: pointer;
    font: inherit;
  }

  .row:disabled {
    cursor: default;
  }

  :root:not([data-nav-active="true"]) .row:disabled:hover {
    background: transparent;
  }

  .row-text.dimmed {
    opacity: 0.52;
  }

  .row.flush {
    padding: 0;
  }

  :root:not([data-nav-active="true"]) .row:hover {
    background: var(--nuvio-overlay-hover);
  }

  :root:not([data-nav-active="true"]) .row.flush:hover {
    background: transparent;
  }

  /* `weight(1f).padding(end = 12.dp).widthIn(max = 560.dp)`: the column takes the free width, so
     the switch sits at the row's end. The 560 dp cap has no effect in Compose: `weight(1f)` hands
     the column an exact width, and `widthIn` cannot go below incoming constraints (LXV-23). */
  .row-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    padding-right: 12px;
    gap: 4px;
  }

  .row-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .row-desc {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* Material 3 `Switch` with an `onCheckedChange` reserves the 48 dp minimum interactive size,
     so a row is never shorter than 48 dp plus its padding (LXV-24). */
  .switch-slot {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    min-height: 48px;
  }
</style>
