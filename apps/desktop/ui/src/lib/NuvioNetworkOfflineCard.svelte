<script lang="ts">
  import { t } from "./i18n.svelte";

  import HomeEmptyStateCard from "./home/HomeEmptyStateCard.svelte";
  import { messageForEmptyState, titleForEmptyState, type NetworkCondition } from "./networkStatus.svelte";

  // `NuvioNetworkOfflineCard` (`NetworkOfflineCard.kt`): a `NuvioSurfaceCard` with the condition's
  // titleLarge title, `controlGap` 8 dp, the bodyLarge textMuted message and, with `onRetry`,
  // `screenHorizontal` 16 dp then a Retry `NuvioPrimaryButton`. The same layout as
  // `HomeEmptyStateCard`, so it reuses it.
  let {
    condition,
    onRetry = null,
  }: { condition: NetworkCondition; onRetry?: (() => void) | null } = $props();
</script>

<HomeEmptyStateCard
  title={titleForEmptyState(condition)}
  message={messageForEmptyState(condition)}
  actionLabel={onRetry ? t("action_retry") : null}
  onAction={onRetry}
/>
