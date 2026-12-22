<script lang="ts">
  // `NuvioPrimaryButton` (`Components.kt:348-378`): full width, 52 dp (`s48 + s4`),
  // `shapes.button` 16 dp, accent container with onAccent content, titleMedium (16 / 20 SemiBold)
  // centred. Disabled: container and content at `opacity.disabled` (0.38). No loading indicator.
  let {
    text,
    onclick,
    enabled = true,
  }: {
    text: string;
    onclick: () => void;
    enabled?: boolean;
  } = $props();
</script>

<button type="button" class="nuvio-primary-button" disabled={!enabled} {onclick}>{text}</button>

<style>
  .nuvio-primary-button {
    flex: 0 0 auto;
    width: 100%;
    height: 52px;
    padding: 0 24px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: center;
    cursor: pointer;
  }

  .nuvio-primary-button:disabled {
    background: color-mix(in srgb, var(--nuvio-accent) 38%, transparent);
    color: color-mix(in srgb, var(--nuvio-on-accent) 38%, transparent);
    cursor: default;
  }
</style>
