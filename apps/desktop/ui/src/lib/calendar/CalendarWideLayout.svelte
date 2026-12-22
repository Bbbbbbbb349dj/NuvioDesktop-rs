<script lang="ts">
  import { tick } from "svelte";
  import CalendarPage from "./CalendarPage.svelte";
  import CalendarHeader from "./CalendarHeader.svelte";
  import CalendarMonthPanel from "./CalendarMonthPanel.svelte";
  import CalendarDays from "./CalendarDays.svelte";
  import CalendarDateBadge from "./CalendarDateBadge.svelte";
  import CalendarEpisodeCard from "./CalendarEpisodeCard.svelte";
  import {
    isoDateFromEpochDay,
    type CalendarEntryView,
    type CalendarMonthValue,
    type CalendarStateView,
    type CalendarViewMode,
  } from "./CalendarModels";
  import type { CalendarMonthGridView } from "../api";
  import type { PosterCardStyle } from "../theme";

  // `CalendarWideLayout` (`CalendarWideLayout.kt`): DayPanelWidth 320, PaneGap 20, ContentTop 12,
  // AgendaDateWidth 64; MONTH is MonthPanel + DayList surface panel, AGENDA is AgendaRows.
  const DAY_PANEL_WIDTH = 320;
  const PANE_GAP = 20;
  const CONTENT_TOP = 12;
  const AGENDA_DATE_WIDTH = 64;

  let {
    calendarState,
    viewMode,
    month,
    selectedDay,
    firstDayOfWeek,
    cells,
    posterStyle,
    onViewModeChange,
    onMonthChange,
    onDaySelected,
    onEntryClick,
    onBack,
  }: {
    calendarState: CalendarStateView;
    viewMode: CalendarViewMode;
    month: CalendarMonthValue;
    selectedDay: number;
    firstDayOfWeek: number;
    cells: CalendarMonthGridView["cells"];
    posterStyle: PosterCardStyle | null;
    onViewModeChange: (mode: CalendarViewMode) => void;
    onMonthChange: (month: CalendarMonthValue) => void;
    onDaySelected: (day: number) => void;
    onEntryClick: (entry: CalendarEntryView) => void;
    onBack: () => void;
  } = $props();

  let agendaList: HTMLDivElement | null = $state(null);
  let wasNonEmpty = false;
  const todayIso = $derived(isoDateFromEpochDay(calendarState.today));

  async function scrollAgendaToFocus() {
    await tick();
    if (!agendaList || calendarState.days.length === 0) return;
    const day = agendaList.querySelector<HTMLElement>(`[data-agenda-day="${calendarState.days[calendarState.focusDayIndex]?.epochDay}"]`);
    if (!day) return;
    agendaList.scrollTop = Math.max(
      0,
      agendaList.scrollTop + day.getBoundingClientRect().top - agendaList.getBoundingClientRect().top,
    );
  }

  $effect(() => {
    const nonEmpty = calendarState.days.length > 0;
    if (viewMode === "AGENDA" && nonEmpty && !wasNonEmpty) {
      wasNonEmpty = true;
      void scrollAgendaToFocus();
    } else if (!nonEmpty || viewMode !== "AGENDA") {
      wasNonEmpty = false;
    }
  });
</script>

{#snippet header()}
  <CalendarHeader {viewMode} {onViewModeChange} {onBack} padded />
{/snippet}

{#snippet content()}
  {#if viewMode === "MONTH"}
    <div
      class="wide-month"
      style:gap="{PANE_GAP}px"
      style:padding="{CONTENT_TOP}px 16px 18px"
    >
      <div class="month-pane">
        <CalendarMonthPanel
          {calendarState}
          {month}
          {selectedDay}
          {firstDayOfWeek}
          {cells}
          collapse={null}
          onMonthChange={onMonthChange}
          onDaySelected={onDaySelected}
        />
      </div>
      <div class="day-panel" style:width="{DAY_PANEL_WIDTH}px">
        <CalendarDays {calendarState} {selectedDay} {onDaySelected} {onEntryClick} contentPadding="16px" />
      </div>
    </div>
  {:else}
    <div class="wide-agenda" bind:this={agendaList}>
      {#each calendarState.days as day (day.epochDay)}
        <div class="agenda-row" data-agenda-day={day.epochDay}>
          <div class="agenda-date" style:width="{AGENDA_DATE_WIDTH}px">
            <CalendarDateBadge epochDay={day.epochDay} today={calendarState.today} />
          </div>
          <div class="agenda-cards">
            {#each day.entries as entry (entry.key)}
              <CalendarEpisodeCard
                {entry}
                {todayIso}
                blurUnwatched={calendarState.blurUnwatchedEpisodes && !calendarState.watchedKeys.includes(entry.key)}
                useEpisodeThumbnails={calendarState.useEpisodeThumbnails}
                {posterStyle}
                onClick={() => onEntryClick(entry)}
              />
            {/each}
          </div>
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

<CalendarPage {calendarState} {header} {content} />

<style>
  .wide-month {
    display: flex;
    flex: 1;
    min-height: 0;
    box-sizing: border-box;
    padding-top: 12px;
  }
  .month-pane {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .day-panel {
    flex: none;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    box-sizing: border-box;
    border-radius: 16px;
    background: var(--nuvio-surface);
  }
  .wide-agenda {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    box-sizing: border-box;
    padding: 12px 0 18px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .agenda-row {
    display: flex;
    align-items: center;
    flex: none;
    min-width: 0;
  }
  .agenda-date {
    flex: none;
    margin-left: 16px;
    box-sizing: border-box;
  }
  .agenda-cards {
    display: flex;
    flex: 1;
    gap: 12px;
    min-width: 0;
    padding: 10px 16px 10px 12px;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }
  .agenda-cards::-webkit-scrollbar {
    display: none;
  }
</style>
