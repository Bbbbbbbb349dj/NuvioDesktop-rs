<script lang="ts">
  import NuvioLoadingIndicator from "../NuvioLoadingIndicator.svelte";

  // `SignInStatusLine` (`ServerSignInParts.kt`).
  let {
    text,
    loading = false,
    error = false,
  }: { text: string; loading?: boolean; error?: boolean } = $props();
</script>

<div class="line" class:error>
  {#if loading}<NuvioLoadingIndicator size={16} />{/if}
  <span>{text}</span>
</div>

<style>
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .line.error {
    color: var(--nuvio-danger);
  }
</style>
