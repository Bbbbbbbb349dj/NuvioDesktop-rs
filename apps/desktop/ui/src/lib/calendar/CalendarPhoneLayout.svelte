<script lang="ts">
  import { tick } from "svelte";
  import { t } from "../i18n.svelte";
  import NuvioLoadingIndicator from "../NuvioLoadingIndicator.svelte";
  import CalendarHeader from "./CalendarHeader.svelte";
  import CalendarEmptyState from "./CalendarEmptyState.svelte";
  import CalendarMonthPanel from "./CalendarMonthPanel.svelte";
  import CalendarMonthContent from "./CalendarMonthContent.svelte";
  import CalendarAgendaContent from "./CalendarAgendaContent.svelte";
  import { CalendarMonthCollapse } from "./CalendarMonthCollapse.svelte";
  import {
    type CalendarEntryView,
    type CalendarMonthValue,
    type CalendarStateView,
    type CalendarViewMode,
  } from "./CalendarModels";
  import type { CalendarMonthGridView } from "../api";

  // `CalendarPhoneLayout` (`CalendarPhoneLayout.kt`): NuvioScreen scroll with a sticky header
  // (CalendarHeader + MonthPanel when MONTH has data), the month grid collapsing on nested
  // scroll, day content for MONTH and the agenda list for AGENDA.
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

  const collapse = new CalendarMonthCollapse();
  let scrollEl: HTMLDivElement | null = $state(null);
  let stickyEl: HTMLDivElement | null = $state(null);
  let headerHeight = $state(0);
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let touchY: number | null = null;
  let touchActive = false;

  const showMonth = $derived(
    viewMode === "MONTH" && Object.keys(calendarState.daysByDate).length > 0,
  );

  function settleSoon() {
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => {
      if (showMonth) collapse.settle();
    }, 120);
  }

  function handleWheel(event: WheelEvent) {
    if (!showMonth || !scrollEl || event.deltaY === 0) return;
    const delta = event.deltaY;
    const canCollapse = delta > 0 && collapse.fraction < 1 && scrollEl.scrollTop <= 0;
    const canExpand = delta < 0 && collapse.fraction > 0 && scrollEl.scrollTop <= 0;
    if (!canCollapse && !canExpand) return;
    collapse.move(-delta);
    event.preventDefault();
    settleSoon();
  }

  function handleTouchStart(event: TouchEvent) {
    if (event.touches.length !== 1) return;
    touchY = event.touches[0].clientY;
    touchActive = false;
  }

  function handleTouchMove(event: TouchEvent) {
    if (!showMonth || !scrollEl || event.touches.length !== 1 || touchY === null) return;
    const currentY = event.touches[0].clientY;
    const delta = touchY - currentY;
    const canCollapse = delta > 0 && collapse.fraction < 1 && scrollEl.scrollTop <= 0;
    const canExpand = delta < 0 && collapse.fraction > 0 && scrollEl.scrollTop <= 0;
    if (!canCollapse && !canExpand) return;
    collapse.move(delta);
    touchY = currentY;
    touchActive = true;
    event.preventDefault();
  }

  function handleTouchEnd() {
    touchY = null;
    if (touchActive) {
      touchActive = false;
      settleSoon();
    }
  }

  let lastViewMode: CalendarViewMode | null = null;
  let lastNonEmpty = false;
  let lastSelectedDay: number | undefined;

  async function scrollAgendaToFocus() {
    await tick();
    if (!scrollEl || calendarState.days.length === 0) return;
    const day = scrollEl.querySelector<HTMLElement>(
      `[data-agenda-day="${calendarState.days[calendarState.focusDayIndex]?.epochDay}"]`,
    );
    if (!day) return;
    const header = stickyEl?.getBoundingClientRect().height ?? headerHeight;
    scrollEl.scrollTop = Math.max(
      0,
      scrollEl.scrollTop +
        day.getBoundingClientRect().top -
        scrollEl.getBoundingClientRect().top -
        header,
    );
  }

  $effect(() => {
    const nonEmpty = calendarState.days.length > 0;
    if (viewMode !== lastViewMode || nonEmpty !== lastNonEmpty) {
      lastViewMode = viewMode;
      lastNonEmpty = nonEmpty;
      if (viewMode === "MONTH") {
        collapse.reset();
        if (scrollEl) scrollEl.scrollTop = 0;
      } else if (nonEmpty) {
        void scrollAgendaToFocus();
      }
    }
  });

  $effect(() => {
    const day = selectedDay;
    if (lastSelectedDay === undefined) {
      lastSelectedDay = day;
      return;
    }
    if (day === lastSelectedDay) return;
    lastSelectedDay = day;
    if (viewMode === "MONTH" && scrollEl && scrollEl.scrollTop > 0) {
      scrollEl.scrollTop = 0;
    }
  });

  $effect(() => () => collapse.destroy());
</script>

<div
  class="phone-scroll"
  class:collapsing={showMonth}
  role="region"
  aria-label={t("calendar_title")}
  bind:this={scrollEl}
  onwheel={handleWheel}
  ontouchstart={handleTouchStart}
  ontouchmove={handleTouchMove}
  ontouchend={handleTouchEnd}
>
  <div class="phone-sticky" bind:this={stickyEl} bind:clientHeight={headerHeight}>
    <CalendarHeader
      {viewMode}
      {onViewModeChange}
      {onBack}
      padded={false}
    />
    {#if showMonth}
      <div class="phone-month-panel">
        <CalendarMonthPanel
          {calendarState}
          {month}
          {selectedDay}
          {firstDayOfWeek}
          {cells}
          {collapse}
          onMonthChange={onMonthChange}
          onDaySelected={onDaySelected}
        />
      </div>
    {/if}
  </div>

  <div class="phone-content">
    {#if calendarState.isLoading}
      <div class="phone-loading"><NuvioLoadingIndicator /></div>
    {:else if Object.keys(calendarState.daysByDate).length === 0}
      <CalendarEmptyState padded={false} />
    {:else if viewMode === "MONTH"}
      <CalendarMonthContent
        {calendarState}
        {selectedDay}
        {onDaySelected}
        {onEntryClick}
        thumbnailWidth={128}
      />
    {:else}
      <CalendarAgendaContent
        {calendarState}
        columns={1}
        {onEntryClick}
        stickyTop={headerHeight}
        dayGap={12}
      />
    {/if}
  </div>
</div>

<style>
  .phone-scroll {
    width: 100%;
    height: 100%;
    min-height: 0;
    box-sizing: border-box;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0 16px 18px;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
    overscroll-behavior: contain;
  }
  .phone-sticky {
    position: sticky;
    top: 0;
    z-index: 5;
    width: 100%;
    box-sizing: border-box;
    padding-top: 10px;
    background: var(--nuvio-bg);
  }
  .phone-month-panel {
    padding-top: 12px;
    padding-bottom: 20px;
  }
  .phone-content {
    width: 100%;
    padding-top: 12px;
  }
  .phone-loading {
    display: grid;
    place-items: center;
    width: 100%;
    height: 320px;
  }
</style>
