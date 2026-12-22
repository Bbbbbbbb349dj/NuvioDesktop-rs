<script lang="ts">
  import { tick } from "svelte";
  import { t } from "../i18n.svelte";
  import Icon from "../Icon.svelte";
  import CalendarPage from "./CalendarPage.svelte";
  import CalendarViewModeButton from "./CalendarViewModeButton.svelte";
  import CalendarMonthNavigation from "./CalendarMonthNavigation.svelte";
  import CalendarMonthPanel from "./CalendarMonthPanel.svelte";
  import CalendarDays from "./CalendarDays.svelte";
  import CalendarAgendaContent from "./CalendarAgendaContent.svelte";
  import {
    type CalendarEntryView,
    type CalendarMonthValue,
    type CalendarStateView,
    type CalendarViewMode,
  } from "./CalendarModels";
  import type { CalendarMonthGridView } from "../api";

  // `CalendarCompactLayout` (`CalendarCompactLayout.kt`): PaneGap 16, ContentTop 8; the toolbar
  // uses MonthNavigation while the month grid is shown, else the Calendar title; MONTH is
  // MonthDays + DayList side by side, AGENDA is a two-column agenda list.
  const PANE_GAP = 16;
  const CONTENT_TOP = 8;

  let {
    calendarState,
    viewMode,
    month,
    selectedDay,
    firstDayOfWeek,
    cells,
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
    onViewModeChange: (mode: CalendarViewMode) => void;
    onMonthChange: (month: CalendarMonthValue) => void;
    onDaySelected: (day: number) => void;
    onEntryClick: (entry: CalendarEntryView) => void;
    onBack: () => void;
  } = $props();

  const showMonth = $derived(
    viewMode === "MONTH" && Object.keys(calendarState.daysByDate).length > 0,
  );
  let agendaList: HTMLDivElement | null = $state(null);
  let wasNonEmpty = false;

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
  <div class="compact-toolbar">
    <button type="button" class="back" aria-label={t("action_back")} title={t("action_back")} onclick={onBack}>
      <Icon name="arrowBack" size={24} />
    </button>
    {#if showMonth}
      <div class="toolbar-nav">
        <CalendarMonthNavigation
          {calendarState}
          {month}
          {selectedDay}
          {onMonthChange}
          {onDaySelected}
        />
      </div>
    {:else}
      <h1 class="toolbar-title">{t("calendar_title")}</h1>
    {/if}
    <CalendarViewModeButton mode={viewMode} onChange={onViewModeChange} />
  </div>
{/snippet}

{#snippet content()}
  {#if viewMode === "MONTH"}
    <div
      class="compact-month"
      style:gap="{PANE_GAP}px"
      style:padding="{CONTENT_TOP}px 16px 0"
    >
      <div class="month-pane">
        <CalendarMonthPanel
          {calendarState}
          {month}
          {selectedDay}
          {firstDayOfWeek}
          {cells}
          collapse={null}
          showNavigation={false}
          onMonthChange={onMonthChange}
          onDaySelected={onDaySelected}
        />
      </div>
      <div class="day-pane">
        <CalendarDays {calendarState} {selectedDay} {onDaySelected} {onEntryClick} contentPadding="0 0 18px 0" />
      </div>
    </div>
  {:else}
    <div class="compact-agenda" bind:this={agendaList}>
      <CalendarAgendaContent {calendarState} columns={2} {onEntryClick} dayGap={12} />
    </div>
  {/if}
{/snippet}

<CalendarPage {calendarState} {header} {content} />

<style>
  .compact-toolbar {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    padding: 0 16px;
    box-sizing: border-box;
  }
  .back {
    display: grid;
    place-items: center;
    flex: none;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }
  :root:not([data-nav-active="true"]) .back:hover {
    background: rgb(245 247 248 / 8%);
  }
  .back:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
  .toolbar-nav {
    display: flex;
    flex: 1;
    min-width: 0;
  }
  /* titleLarge: 18 / 24 SemiBold. */
  .toolbar-title {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .compact-month {
    display: flex;
    flex: 1;
    min-height: 0;
    box-sizing: border-box;
    padding-top: 8px;
  }
  .month-pane,
  .day-pane {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .compact-agenda {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    box-sizing: border-box;
    padding: 8px 16px 18px;
  }
</style>