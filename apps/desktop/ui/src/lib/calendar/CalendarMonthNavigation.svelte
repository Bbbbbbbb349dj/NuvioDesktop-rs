<script lang="ts">
  import { t } from "../i18n.svelte";
  import Icon from "../Icon.svelte";
  import NuvioChip from "../NuvioChip.svelte";
  import { rememberDateText } from "./CalendarDateText";
  import {
    calendarMonthCompare,
    calendarMonthFirstDay,
    calendarMonthPlus,
    type CalendarMonthValue,
    type CalendarStateView,
  } from "./CalendarModels";

  // `MonthNavigation` (`CalendarMonthPanel.kt`): localized month title, Today chip when the
  // selected day is not today and chevrons bounded by firstMonth..lastMonth.
  let {
    calendarState,
    month,
    selectedDay,
    onMonthChange,
    onDaySelected,
  }: {
    calendarState: CalendarStateView;
    month: CalendarMonthValue;
    selectedDay: number;
    onMonthChange: (month: CalendarMonthValue) => void;
    onDaySelected: (day: number) => void;
  } = $props();

  const canGoBack = $derived(calendarMonthCompare(month, calendarState.firstMonth) > 0);
  const canGoForward = $derived(calendarMonthCompare(month, calendarState.lastMonth) < 0);
  const title = $derived(rememberDateText(calendarMonthFirstDay(month), "MMMMy"));
</script>

<div class="month-navigation">
  <span class="month-title">{title}</span>
  {#if selectedDay !== calendarState.today}
    <NuvioChip label={t("calendar_today")} selected={false} onclick={() => onDaySelected(calendarState.today)} />
  {/if}
  <button
    type="button"
    class="nav-button"
    disabled={!canGoBack}
    aria-label={t("calendar_previous_month")}
    title={t("calendar_previous_month")}
    onclick={() => onMonthChange(calendarMonthPlus(month, -1))}
  >
    <Icon name="chevronLeft" size={24} />
  </button>
  <button
    type="button"
    class="nav-button"
    disabled={!canGoForward}
    aria-label={t("calendar_next_month")}
    title={t("calendar_next_month")}
    onclick={() => onMonthChange(calendarMonthPlus(month, 1))}
  >
    <Icon name="chevronRight" size={24} />
  </button>
</div>

<style>
  .month-navigation {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    min-width: 0;
  }
  /* titleLarge: 18 / 24 SemiBold. */
  .month-title {
    flex: 1;
    min-width: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .nav-button {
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
  :root:not([data-nav-active="true"]) .nav-button:hover:not(:disabled) {
    background: rgb(245 247 248 / 8%);
  }
  .nav-button:disabled {
    color: var(--nuvio-text-muted);
    opacity: 0.4;
    cursor: default;
  }
  .nav-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>