<script lang="ts">
  import { t } from "../i18n.svelte";
  import { rememberDateText } from "./CalendarDateText";
  import { isoDateFromEpochDay } from "./CalendarModels";

  // `DateBadge` (`CalendarAgendaContent.kt`): weekday/day/month column, accent for today and
  // 55 % opacity for past days.
  let { epochDay, today }: { epochDay: number; today: number } = $props();
  const PAST_DAY_ALPHA = 0.55;
  const isToday = $derived(epochDay === today);
  const weekday = $derived(isToday ? t("calendar_today") : rememberDateText(epochDay, "EEE"));
  const month = $derived(rememberDateText(epochDay, "MMM"));
  const dayNumber = $derived(isoDateFromEpochDay(epochDay).slice(8, 10).replace(/^0+/, ""));
</script>

<div class="badge" style:opacity={epochDay < today ? PAST_DAY_ALPHA : 1}>
  <span class="weekday" class:today={isToday}>{weekday.toLocaleUpperCase()}</span>
  <span class="day" class:today={isToday}>{dayNumber}</span>
  <span class="month">{month.toLocaleUpperCase()}</span>
</div>

<style>
  .badge {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 0;
  }
  .weekday,
  .month {
    max-width: 100%;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .weekday.today {
    color: var(--nuvio-accent);
  }
  /* headlineLarge: 26 / 30 SemiBold, -0.8 sp, Bold override. */
  .day {
    color: var(--nuvio-text);
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
  }
  .day.today {
    color: var(--nuvio-accent);
  }
</style>