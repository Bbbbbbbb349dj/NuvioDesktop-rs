<script lang="ts">
  import { t } from "../i18n.svelte";
  import NuvioChip from "../NuvioChip.svelte";
  import { rememberDateText, relativeDayLabel } from "./CalendarDateText";
  import CalendarEpisodeRow from "./CalendarEpisodeRow.svelte";
  import {
    isoDateFromEpochDay,
    nextCalendarDayWithEpisodes,
    type CalendarEntryView,
    type CalendarStateView,
  } from "./CalendarModels";

  // `calendarMonthContent` + `DayHeader` (`CalendarMonthContent.kt`): day title, episode count /
  // Updating… / Nothing airing, an empty day's "Next: …" chip, or the day's episode rows.
  let {
    calendarState,
    selectedDay,
    onDaySelected,
    onEntryClick,
    thumbnailWidth = 128,
  }: {
    calendarState: CalendarStateView;
    selectedDay: number;
    onDaySelected: (day: number) => void;
    onEntryClick: (entry: CalendarEntryView) => void;
    thumbnailWidth?: number;
  } = $props();

  const entries = $derived(calendarState.daysByDate[String(selectedDay)]?.entries ?? []);
  const relative = $derived(relativeDayLabel(selectedDay, calendarState.today));
  const countText = $derived.by(() => {
    if (entries.length > 0) return t("calendar_episode_count", entries.length);
    if (calendarState.isRefreshing) return t("calendar_updating");
    return t("calendar_day_empty");
  });
  const nextDay = $derived(
    entries.length === 0 ? nextCalendarDayWithEpisodes(calendarState.daysByDate, selectedDay) : null,
  );
  const todayIso = $derived(isoDateFromEpochDay(calendarState.today));
</script>

<div class="month-content">
  <div class="day-header">
    <span class="day-title">{rememberDateText(selectedDay, "EEEEMMMMd")}</span>
    <span class="day-count" class:today={selectedDay === calendarState.today}>
      {relative ? `${relative} · ${countText}` : countText}
    </span>
  </div>

  {#if entries.length > 0}
    {#each entries as entry (entry.key)}
      <div class="entry">
        <CalendarEpisodeRow
          {entry}
          {todayIso}
          blurUnwatched={calendarState.blurUnwatchedEpisodes && !calendarState.watchedKeys.includes(entry.key)}
          useEpisodeThumbnails={calendarState.useEpisodeThumbnails}
          onClick={() => onEntryClick(entry)}
          {thumbnailWidth}
        />
      </div>
    {/each}
  {:else if nextDay !== null}
    <div class="next-airing">
      <NuvioChip
        label={t("calendar_next_airing", rememberDateText(nextDay, "EEEMMMd"))}
        selected={false}
        onclick={() => onDaySelected(nextDay)}
      />
    </div>
  {/if}
</div>

<style>
  .month-content {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 100%;
  }
  .day-header {
    display: flex;
    flex-direction: column;
    width: 100%;
    padding-bottom: 8px;
  }
  /* titleMedium: 16 / 20 SemiBold. */
  .day-title {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* labelMedium: 12 / 15 SemiBold, 0.8 sp. */
  .day-count {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .day-count.today {
    color: var(--nuvio-accent);
  }
  .entry {
    padding: 4px 0;
  }
  .next-airing {
    display: flex;
    width: 100%;
  }
</style>
