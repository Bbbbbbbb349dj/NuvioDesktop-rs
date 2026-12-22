<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import {
    calendarMonthGrid,
    calendarRefresh,
    calendarStateGet,
    calendarViewModeGet,
    calendarViewModeSet,
    type CalendarEntryView,
    type CalendarMonthGridView,
    type CalendarStateView,
  } from "../api";
  import type { PosterCardStyle } from "../theme";
  import CalendarWideLayout from "./CalendarWideLayout.svelte";
  import CalendarCompactLayout from "./CalendarCompactLayout.svelte";
  import CalendarPhoneLayout from "./CalendarPhoneLayout.svelte";
  import {
    calendarMonthCompare,
    calendarMonthFirstDay,
    calendarMonthFromIndex,
    calendarMonthIndex,
    calendarMonthOf,
    localeFirstDayOfWeek,
    type CalendarMonthValue,
    type CalendarViewMode,
  } from "./CalendarModels";

  // `CalendarScreen` (`CalendarScreen.kt`): layout selection from the live window size
  // (largeScreen = min(w, h) >= 600 dp, landscape = w > h; Wide when largeScreen &&
  // (landscape || AGENDA), Compact when landscape, else Phone), monthIndex/selectedDay state,
  // changeMonth/selectDay semantics and the event-driven refresh/grid loading.
  let {
    onBack,
    onOpenSeries,
    posterStyle = null,
  }: {
    onBack: () => void;
    onOpenSeries: (entry: CalendarEntryView) => void;
    posterStyle?: PosterCardStyle | null;
  } = $props();

  let calendarState = $state<CalendarStateView | null>(null);
  let viewMode = $state<CalendarViewMode>("MONTH");
  let monthIndex = $state(0);
  let selectedDay = $state(0);
  const firstDayOfWeek = $derived(localeFirstDayOfWeek());
  let gridCells = $state<CalendarMonthGridView["cells"]>([]);
  let width = $state(0);
  let height = $state(0);
  let initialized = false;
  let destroyed = false;
  let lastSignature = "";
  let refreshTimer: ReturnType<typeof setTimeout> | undefined;
  let gridRequest = 0;
  const stops: UnlistenFn[] = [];

  const month = $derived<CalendarMonthValue>(calendarMonthFromIndex(monthIndex));
  const landscape = $derived(width > height);
  const largeScreen = $derived(Math.min(width, height) >= 600);
  const layout = $derived.by<"wide" | "compact" | "phone" | null>(() => {
    if (width <= 0 || height <= 0) return null;
    if (largeScreen && (landscape || viewMode === "AGENDA")) return "wide";
    if (landscape) return "compact";
    return "phone";
  });

  async function loadGrid(forMonth: CalendarMonthValue) {
    const request = ++gridRequest;
    try {
      const grid = await calendarMonthGrid(forMonth.year, forMonth.month, firstDayOfWeek);
      if (!destroyed && request === gridRequest) gridCells = grid.cells;
    } catch (failure) {
      console.warn("calendar grid failed", failure);
    }
  }

  $effect(() => {
    const current = calendarState;
    const target = month;
    const first = firstDayOfWeek;
    if (!current) return;
    void first;
    void loadGrid(target);
  });

  async function load(updateSelection = false) {
    try {
      const next = await calendarStateGet();
      if (destroyed) return;
      calendarState = next;
      if (!initialized) {
        initialized = true;
        monthIndex = calendarMonthIndex(calendarMonthOf(next.today));
        selectedDay = next.today;
      } else if (updateSelection && selectedDay === 0) {
        selectedDay = next.today;
      }
    } catch (failure) {
      console.warn("calendar state failed", failure);
    }
  }

  async function checkTargets() {
    try {
      const next = await calendarStateGet();
      if (destroyed) return;
      const signature = next.targetsSignature ?? "";
      if (signature !== lastSignature) {
        lastSignature = signature;
        const refreshed = await calendarRefresh(null).catch(() => next);
        if (!destroyed) calendarState = refreshed;
      } else {
        calendarState = next;
      }
    } catch (failure) {
      console.warn("calendar targets failed", failure);
    }
  }

  function scheduleTargetCheck() {
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => void checkTargets(), 500);
  }

  async function refreshNow() {
    const refreshed = await calendarRefresh(null).catch(() => calendarState);
    if (destroyed || !refreshed) return;
    calendarState = refreshed;
    lastSignature = refreshed.targetsSignature ?? "";
  }

  function changeViewMode(mode: CalendarViewMode) {
    viewMode = mode;
    void calendarViewModeSet(mode).catch(() => undefined);
  }

  function changeMonth(target: CalendarMonthValue) {
    monthIndex = calendarMonthIndex(target);
    selectedDay =
      calendarState && calendarMonthCompare(target, calendarMonthOf(calendarState.today)) === 0
        ? calendarState.today
        : calendarMonthFirstDay(target);
  }

  function selectDay(day: number) {
    selectedDay = day;
    monthIndex = calendarMonthIndex(calendarMonthOf(day));
  }

  onMount(async () => {
    viewMode = ((await calendarViewModeGet().catch(() => "MONTH")) as CalendarViewMode) ?? "MONTH";
    await load(true);
    if (!destroyed) {
      lastSignature = calendarState?.targetsSignature ?? "";
      void refreshNow();
    }
    for (const event of [
      "watch-progress",
      "watched",
      "library-changed",
      "calendar-changed",
      "cloud-sync",
    ]) {
      void listen(event, () => {
        if (event === "calendar-changed") void load();
        else scheduleTargetCheck();
      }).then((stop) => (destroyed ? stop() : stops.push(stop)));
    }
  });

  onDestroy(() => {
    destroyed = true;
    clearTimeout(refreshTimer);
    stops.forEach((stop) => stop());
  });
</script>

<div class="calendar-screen" data-compose-route bind:clientWidth={width} bind:clientHeight={height}>
  {#if calendarState && layout === "wide"}
    <CalendarWideLayout
      calendarState={calendarState}
      {viewMode}
      {month}
      {selectedDay}
      {firstDayOfWeek}
      cells={gridCells}
      {posterStyle}
      onViewModeChange={changeViewMode}
      onMonthChange={changeMonth}
      onDaySelected={selectDay}
      onEntryClick={onOpenSeries}
      {onBack}
    />
  {:else if calendarState && layout === "compact"}
    <CalendarCompactLayout
      calendarState={calendarState}
      {viewMode}
      {month}
      {selectedDay}
      {firstDayOfWeek}
      cells={gridCells}
      onViewModeChange={changeViewMode}
      onMonthChange={changeMonth}
      onDaySelected={selectDay}
      onEntryClick={onOpenSeries}
      {onBack}
    />
  {:else if calendarState && layout === "phone"}
    <CalendarPhoneLayout
      calendarState={calendarState}
      {viewMode}
      {month}
      {selectedDay}
      {firstDayOfWeek}
      cells={gridCells}
      onViewModeChange={changeViewMode}
      onMonthChange={changeMonth}
      onDaySelected={selectDay}
      onEntryClick={onOpenSeries}
      {onBack}
    />
  {/if}
</div>

<style>
  .calendar-screen {
    width: 100%;
    height: 100vh;
    min-height: 0;
    overflow: hidden;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
  }
</style>
