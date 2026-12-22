<script lang="ts">
  // `SignInTextButton` (`ServerSignInParts.kt`): 8 dp above, full-width `TextButton` in accent.
  let {
    text,
    enabled = true,
    onclick,
  }: { text: string; enabled?: boolean; onclick: () => void } = $props();
</script>

<button type="button" class="text-button" disabled={!enabled} {onclick}>{text}</button>

<style>
  .text-button {
    width: 100%;
    min-height: 40px;
    margin-top: 8px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .text-button:hover:not(:disabled) {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }

  .text-button:disabled {
    opacity: 0.38;
    cursor: default;
  }
</style>
