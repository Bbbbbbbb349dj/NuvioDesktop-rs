<script lang="ts">
  import SettingsSwitchVisual from "../../../lib/settings/SettingsSwitchVisual.svelte";

  // `UsenetSwitchLine` (`UsenetSourceSheets.kt`): bodyLarge textPrimary title and a switch.
  let { title, checked, onchange }: { title: string; checked: boolean; onchange: (checked: boolean) => void } =
    $props();
</script>

<button type="button" class="line" role="switch" aria-checked={checked} onclick={() => onchange(!checked)}>
  <span class="title">{title}</span>
  <SettingsSwitchVisual {checked} />
</button>

<style>
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .title {
    flex: 1;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
  }
</style>
