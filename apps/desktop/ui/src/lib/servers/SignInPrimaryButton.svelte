<script lang="ts">
  import NuvioLoadingIndicator from "../NuvioLoadingIndicator.svelte";

  // `SignInPrimaryButton` (`ServerSignInParts.kt`): 56 dp, `shapes.button`, accent / onAccent.
  let {
    text,
    enabled = true,
    loading = false,
    onclick,
  }: { text: string; enabled?: boolean; loading?: boolean; onclick: () => void } = $props();
</script>

<button type="button" class="primary" disabled={!enabled} {onclick}>
  {#if loading}
    <NuvioLoadingIndicator size={16} colorVar="--nuvio-on-accent" />
  {:else}
    {text}
  {/if}
</button>

<style>
  .primary {
    display: grid;
    place-items: center;
    width: 100%;
    height: 56px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .primary:disabled {
    background: color-mix(in srgb, var(--nuvio-text) 12%, transparent);
    color: color-mix(in srgb, var(--nuvio-text) 38%, transparent);
    cursor: default;
  }
</style>
