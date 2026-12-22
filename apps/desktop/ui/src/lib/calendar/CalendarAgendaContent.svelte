<script lang="ts">
  import { isoDateFromEpochDay, type CalendarEntryView, type CalendarStateView } from "./CalendarModels";
  import CalendarDateBadge from "./CalendarDateBadge.svelte";
  import CalendarEpisodeRow from "./CalendarEpisodeRow.svelte";

  // `calendarAgendaContent` (`CalendarAgendaContent.kt`): one block per day with the pinned date
  // badge and rows chunked into `columns` tracks (1 on phone/wide, 2 on compact).
  let {
    calendarState,
    columns = 1,
    onEntryClick,
    stickyTop = 0,
    dayGap = 0,
  }: {
    calendarState: CalendarStateView;
    columns?: number;
    onEntryClick: (entry: CalendarEntryView) => void;
    stickyTop?: number;
    dayGap?: number;
  } = $props();

  const todayIso = $derived(isoDateFromEpochDay(calendarState.today));

  function lines(entries: CalendarEntryView[]): CalendarEntryView[][] {
    const result: CalendarEntryView[][] = [];
    for (let index = 0; index < entries.length; index += columns) {
      result.push(entries.slice(index, index + columns));
    }
    return result;
  }
</script>

<div class="agenda-days" style:--agenda-sticky-top="{stickyTop + 10}px" style:gap="{dayGap}px">
  {#each calendarState.days as day (day.epochDay)}
    <div class="agenda-day" data-agenda-day={day.epochDay}>
      <div class="badge-column">
        <CalendarDateBadge epochDay={day.epochDay} today={calendarState.today} />
      </div>
      <div class="day-entries">
        {#each lines(day.entries) as line, lineIndex (lineIndex)}
          <div class="line">
            {#each line as entry (entry.key)}
              <div class="entry-cell">
                <CalendarEpisodeRow
                  {entry}
                  {todayIso}
                  blurUnwatched={calendarState.blurUnwatchedEpisodes && !calendarState.watchedKeys.includes(entry.key)}
                  useEpisodeThumbnails={calendarState.useEpisodeThumbnails}
                  onClick={() => onEntryClick(entry)}
                  thumbnailWidth={104}
                />
              </div>
            {/each}
            {#each Array(Math.max(0, columns - line.length)) as _, spacer (spacer)}
              <span class="spacer"></span>
            {/each}
          </div>
        {/each}
      </div>
    </div>
  {/each}
</div>

<style>
  .agenda-days {
    display: flex;
    flex-direction: column;
    width: 100%;
  }
  .agenda-day {
    display: flex;
    gap: 12px;
    width: 100%;
    padding: 10px 0;
    box-sizing: border-box;
  }
  .badge-column {
    position: sticky;
    top: var(--agenda-sticky-top);
    align-self: flex-start;
    flex: none;
    width: 52px;
    padding-top: 4px;
    box-sizing: border-box;
  }
  .day-entries {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: flex-start;
    gap: 16px;
    min-width: 0;
  }
  .entry-cell,
  .spacer {
    flex: 1;
    min-width: 0;
  }
</style>