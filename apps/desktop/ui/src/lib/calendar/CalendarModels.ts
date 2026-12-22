import type { CalendarEntryView, CalendarStateView } from "../api";
import { localeTag } from "../i18n.svelte";

/** `CalendarViewMode` (`CalendarDays.kt`). */
export type CalendarViewMode = "MONTH" | "AGENDA";

/** `CalendarMonth` (`CalendarDays.kt`). */
export type CalendarMonthValue = { year: number; month: number };

export function calendarMonthIndex(month: CalendarMonthValue): number {
  return month.year * 12 + month.month - 1;
}

export function calendarMonthFromIndex(index: number): CalendarMonthValue {
  return { year: Math.floor(index / 12), month: ((index % 12) + 12) % 12 + 1 };
}

export function calendarMonthPlus(month: CalendarMonthValue, months: number): CalendarMonthValue {
  return calendarMonthFromIndex(calendarMonthIndex(month) + months);
}

export function calendarMonthCompare(left: CalendarMonthValue, right: CalendarMonthValue): number {
  return calendarMonthIndex(left) - calendarMonthIndex(right);
}

export function isoDateFromEpochDay(epochDay: number): string {
  return new Date(epochDay * 86_400_000).toISOString().slice(0, 10);
}

export function isoEpochDay(isoDate: string): number {
  const parsed = Date.parse(`${isoDate}T00:00:00Z`);
  return Number.isFinite(parsed) ? Math.floor(parsed / 86_400_000) : 0;
}

export function calendarMonthFirstDay(month: CalendarMonthValue): number {
  const year = String(month.year).padStart(4, "0");
  const monthNumber = String(month.month).padStart(2, "0");
  return isoEpochDay(`${year}-${monthNumber}-01`);
}

export function calendarMonthOf(epochDay: number): CalendarMonthValue {
  const date = isoDateFromEpochDay(epochDay);
  return { year: Number(date.slice(0, 4)), month: Number(date.slice(5, 7)) };
}

export function calendarMonthLength(month: CalendarMonthValue): number {
  return calendarMonthFirstDay(calendarMonthPlus(month, 1)) - calendarMonthFirstDay(month);
}

export function isoDayOfWeek(epochDay: number): number {
  return (((epochDay + 3) % 7) + 7) % 7 + 1;
}

/** `nextCalendarDayWithEpisodes` (`CalendarDays.kt`). */
export function nextCalendarDayWithEpisodes(
  daysByDate: Record<string, { epochDay: number; entries: CalendarEntryView[] }>,
  after: number,
): number | null {
  const keys = Object.keys(daysByDate)
    .map(Number)
    .filter((day) => day > after);
  return keys.length === 0 ? null : Math.min(...keys);
}

/** `firstDayOfWeek()` (`DateSkeletonDisplay.desktop.kt`): locale week first day, Monday=1..Sunday=7. */
export function localeFirstDayOfWeek(): number {
  const tag = localeTag();
  // The upstream desktop follows the app locale and Portuguese weeks start on Monday.
  if (tag.toLowerCase() === "pt" || tag.toLowerCase().startsWith("pt-")) return 1;
  try {
    const locale = new Intl.Locale(tag) as unknown as {
      weekInfo?: { firstDay?: number };
      getWeekInfo?: () => { firstDay?: number };
    };
    return (locale.weekInfo ?? locale.getWeekInfo?.())?.firstDay ?? 1;
  } catch {
    return 1;
  }
}

export type CalendarDayMap = CalendarStateView["daysByDate"];
export type { CalendarEntryView, CalendarStateView };
