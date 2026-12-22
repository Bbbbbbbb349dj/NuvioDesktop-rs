<script lang="ts">
  let { checked, disabled = false }: { checked: boolean; disabled?: boolean } = $props();
</script>

<span class="switch" class:on={checked} class:disabled>
  <span class="thumb"></span>
</span>

<style>
  /* Material 3 `SwitchDefaults.colors` from SettingsComponents.kt. */
  .switch {
    position: relative;
    flex: 0 0 auto;
    width: 52px;
    height: 32px;
    margin-left: 4px;
    border-radius: 16px;
    background: var(--track-off, var(--nuvio-border));
    transition: background 150ms ease;
  }

  .switch.on {
    background: var(--nuvio-accent);
  }

  /* Material 3 disabled switch: the whole control at 38 %. */
  .switch.disabled {
    opacity: 0.38;
  }

  .thumb {
    position: absolute;
    top: 8px;
    left: 8px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--nuvio-text-muted);
    transition:
      width 150ms ease,
      height 150ms ease,
      top 150ms ease,
      left 150ms ease,
      background 150ms ease;
  }

  .switch.on .thumb {
    top: 4px;
    left: 24px;
    width: 24px;
    height: 24px;
    background: var(--nuvio-on-accent);
  }
</style>
