<script lang="ts">
  // `SheetHeader` (`ServerSignInSheet.kt`): titleLarge SemiBold, 4 dp, bodyMedium textSecondary.
  let { title, subtitle }: { title: string; subtitle: string } = $props();
</script>

<h3 class="title">{title}</h3>
<p class="subtitle">{subtitle}</p>

<style>
  .title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .subtitle {
    margin: 4px 0 0;
    min-height: 20px;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
</style>
