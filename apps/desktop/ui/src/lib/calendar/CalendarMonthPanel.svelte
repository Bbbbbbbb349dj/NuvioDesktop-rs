<script lang="ts">
  import { imageUrl, type CalendarMonthGridView } from "../api";
  import { rememberDateText } from "./CalendarDateText";
  import {
    calendarMonthCompare,
    calendarMonthOf,
    type CalendarMonthValue,
    type CalendarStateView,
  } from "./CalendarModels";
  import CalendarMonthNavigation from "./CalendarMonthNavigation.svelte";
  import type { CalendarMonthCollapse } from "./CalendarMonthCollapse.svelte";

  // `MonthPanel` / `MonthDays` / `MonthNavigation` / `WeekdayRow` / `MonthGrid` / `MonthCell`
  // (`CalendarMonthPanel.kt`). `cells` come from the shell's core `build_month_grid`.
  let {
    calendarState,
    month,
    selectedDay,
    firstDayOfWeek,
    cells,
    collapse = null,
    showNavigation = true,
    onMonthChange,
    onDaySelected,
  }: {
    calendarState: CalendarStateView;
    month: CalendarMonthValue;
    selectedDay: number;
    firstDayOfWeek: number;
    cells: CalendarMonthGridView["cells"];
    collapse?: CalendarMonthCollapse | null;
    showNavigation?: boolean;
    onMonthChange: (month: CalendarMonthValue) => void;
    onDaySelected: (day: number) => void;
  } = $props();

  const GRID_GAP = 4;
  const CELL_ASPECT = 0.72;
  const FOLDED_ROW_ALPHA = 0.35;

  let gridWidth = $state(0);
  let gridHeight = $state(0);

  const weeks = $derived.by(() => {
    const result: CalendarMonthGridView["cells"][] = [];
    for (let index = 0; index < cells.length; index += 7) {
      const week = cells.slice(index, index + 7);
      if (week.some((cell) => cell.inMonth)) result.push(week);
    }
    return result;
  });
  const selectedRow = $derived(
    Math.max(0, weeks.findIndex((week) => week.some((cell) => cell.epochDay === selectedDay))),
  );
  const wideArtwork = $derived.by(() => {
    if (collapse !== null || weeks.length === 0 || gridWidth <= 0 || gridHeight <= 0) return false;
    const cellWidth = (gridWidth - GRID_GAP * 6) / 7;
    const cellHeight = (gridHeight - GRID_GAP * (weeks.length - 1)) / weeks.length;
    return cellWidth > cellHeight;
  });
  const collapsedMetrics = $derived.by(() => {
    if (collapse === null || weeks.length === 0 || gridWidth <= 0) return null;
    const cellWidth = (gridWidth - GRID_GAP * 6) / 7;
    const cellHeight = cellWidth / CELL_ASPECT;
    const rowStride = cellHeight + GRID_GAP;
    const range = Math.max(0, weeks.length - 1) * rowStride;
    const fraction = collapse.fraction;
    const shift = Math.min(fraction * range, selectedRow * rowStride);
    const height = weeks.length * rowStride - GRID_GAP - fraction * range;
    return { cellWidth, cellHeight, rowStride, range, fraction, shift, height };
  });

  $effect(() => {
    if (collapse !== null && collapsedMetrics) collapse.range = collapsedMetrics.range;
  });

  function onDayClick(epochDay: number) {
    const target = calendarMonthOf(epochDay);
    if (
      calendarMonthCompare(target, calendarState.firstMonth) >= 0 &&
      calendarMonthCompare(target, calendarState.lastMonth) <= 0
    ) {
      onDaySelected(epochDay);
    }
  }

  function weekdayLabel(weekday: number): string {
    // `rememberDateText(3L + weekday, "EEE")`: epoch day 4 = Monday.
    return rememberDateText(3 + weekday, "EEE");
  }

  function cellArtwork(cell: CalendarMonthGridView["cells"][number]): string | null {
    return wideArtwork ? cell.background ?? cell.poster : cell.poster ?? cell.background;
  }
</script>

<div class="month-panel" class:with-navigation={showNavigation}>
  {#if showNavigation}
    <div class="month-nav-wrap">
      <CalendarMonthNavigation
        {calendarState}
        {month}
        {selectedDay}
        {onMonthChange}
        {onDaySelected}
      />
    </div>
  {/if}

  <div class="month-days" class:collapsed={collapse !== null}>
    <div class="weekday-row">
      {#each Array(7) as _, offset (offset)}
        <span class="weekday">{weekdayLabel(((firstDayOfWeek - 1 + offset) % 7) + 1)}</span>
      {/each}
    </div>
    <div class="grid-gap"></div>

    {#if collapse === null}
      <div
        class="grid-wrap"
        bind:clientWidth={gridWidth}
        bind:clientHeight={gridHeight}
        style:grid-template-rows={`repeat(${Math.max(1, weeks.length)}, minmax(0, 1fr))`}
      >
        {#each weeks as week, rowIndex (week[0]?.epochDay ?? rowIndex)}
          {#each week as cell (cell.epochDay)}
            {@const selected = cell.epochDay === selectedDay}
            {@const artwork = cellArtwork(cell)}
            <button
              type="button"
              class="cell"
              class:outside={!cell.inMonth}
              class:selected
              class:today={cell.isToday}
              style:background={cell.inMonth ? "var(--nuvio-surface-card)" : "transparent"}
              onclick={() => onDayClick(cell.epochDay)}
            >
              {#if artwork}
                <img
                  src={imageUrl(artwork, "catalogPoster")}
                  alt=""
                  loading="lazy"
                  onerror={(event) => ((event.currentTarget as HTMLImageElement).style.display = "none")}
                />
                <span class="cell-fade"></span>
              {/if}
              <span class="day-number" class:today={cell.isToday}>{cell.dayOfMonth}</span>
              {#if cell.overflow > 0}
                <span class="overflow">+{cell.overflow}</span>
              {/if}
            </button>
          {/each}
        {/each}
      </div>
    {:else}
      <div
        class="grid-wrap collapsed-grid"
        bind:clientWidth={gridWidth}
        style:height="{collapsedMetrics?.height ?? 0}px"
      >
        {#if collapsedMetrics}
          {#each weeks as week, rowIndex (week[0]?.epochDay ?? rowIndex)}
            {#each week as cell, columnIndex (cell.epochDay)}
              {@const selected = cell.epochDay === selectedDay}
              {@const artwork = cellArtwork(cell)}
              <button
                type="button"
                class="cell"
                class:outside={!cell.inMonth}
                class:selected
                class:today={cell.isToday}
                style:left="{columnIndex * (collapsedMetrics.cellWidth + GRID_GAP)}px"
                style:top="{rowIndex * collapsedMetrics.rowStride - collapsedMetrics.shift}px"
                style:width="{collapsedMetrics.cellWidth}px"
                style:height="{collapsedMetrics.cellHeight}px"
                style:background={cell.inMonth ? "var(--nuvio-surface-card)" : "transparent"}
                style:opacity={1 -
                  collapsedMetrics.fraction *
                    Math.min(Math.abs(rowIndex - selectedRow), 1) *
                    (1 - FOLDED_ROW_ALPHA)}
                onclick={() => onDayClick(cell.epochDay)}
              >
                {#if artwork}
                  <img
                    src={imageUrl(artwork, "catalogPoster")}
                    alt=""
                    loading="lazy"
                    onerror={(event) => ((event.currentTarget as HTMLImageElement).style.display = "none")}
                  />
                  <span class="cell-fade"></span>
                {/if}
                <span class="day-number" class:today={cell.isToday}>{cell.dayOfMonth}</span>
                {#if cell.overflow > 0}
                  <span class="overflow">+{cell.overflow}</span>
                {/if}
              </button>
            {/each}
          {/each}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .month-panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    width: 100%;
    min-width: 0;
    min-height: 0;
  }
  .month-nav-wrap {
    padding-bottom: 20px;
  }
  .month-days {
    display: flex;
    flex: 1;
    flex-direction: column;
    width: 100%;
    min-width: 0;
    min-height: 0;
  }
  .month-days.collapsed {
    flex: none;
  }
  .weekday-row {
    display: flex;
    gap: 4px;
  }
  .weekday {
    flex: 1;
    min-width: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    text-align: center;
    white-space: nowrap;
  }
  .grid-gap {
    height: 4px;
  }
  .grid-wrap {
    position: relative;
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 4px;
    flex: 1;
    width: 100%;
    min-height: 0;
    overflow: hidden;
    box-sizing: border-box;
  }
  .grid-wrap.collapsed-grid {
    display: block;
    flex: none;
    overflow: hidden;
  }
  .grid-wrap.collapsed-grid .cell {
    position: absolute;
    inset: auto;
  }
  .cell {
    position: relative;
    display: block;
    box-sizing: border-box;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border: 0;
    border-radius: 10px;
    overflow: hidden;
    color: var(--nuvio-text);
    font: inherit;
    cursor: pointer;
  }
  .cell.selected {
    box-shadow: inset 0 0 0 2px var(--nuvio-accent);
  }
  .cell:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
  }
  .cell img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .cell.outside img {
    opacity: 0.35;
  }
  .cell-fade {
    position: absolute;
    inset: 0;
    background: linear-gradient(to bottom, rgb(0 0 0 / 65%) 0%, transparent 55%);
  }
  .day-number {
    position: absolute;
    top: 4px;
    left: 4px;
    z-index: 1;
    padding: 0 2px;
    color: var(--nuvio-text);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
  }
  .cell.outside .day-number {
    color: var(--nuvio-text-muted);
  }
  .day-number.today {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font-weight: 700;
  }
  .overflow {
    position: absolute;
    right: 3px;
    bottom: 3px;
    z-index: 1;
    padding: 0 4px;
    border-radius: 6px;
    background: rgb(0 0 0 / 65%);
    color: #fff;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
  }
</style>
