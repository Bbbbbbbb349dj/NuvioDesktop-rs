<script lang="ts">
  // `SignInErrorText` (`ServerSignInParts.kt`): nothing when there is no text.
  let { text }: { text: string | null } = $props();
</script>

{#if text}
  <p class="error">{text}</p>
{/if}

<style>
  .error {
    margin: 10px 0 0;
    color: var(--nuvio-danger);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
</style>
