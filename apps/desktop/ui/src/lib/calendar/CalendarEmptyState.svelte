<script lang="ts">
  import { t } from "../i18n.svelte";
  import HomeEmptyStateCard from "../home/HomeEmptyStateCard.svelte";

  // `CalendarEmptyState` (`CalendarScreen.kt`): `HomeEmptyStateCard`.
  let { padded = true }: { padded?: boolean } = $props();
</script>

<div class="empty" style:padding={padded ? "12px 16px 0" : "0"}>
  <HomeEmptyStateCard title={t("calendar_empty_title")} message={t("calendar_empty_subtitle")} />
</div>

<style>
  .empty {
    width: 100%;
    box-sizing: border-box;
  }
</style>