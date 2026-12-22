import { t } from "../i18n.svelte";
import { localeTag } from "../i18n.svelte";
import { formatDateSkeleton } from "../release";
import { isoDateFromEpochDay } from "./CalendarModels";

/**
 * `rememberDateText` (`CalendarDateText.kt` / `DateSkeletonDisplay.desktop.kt`) for the
 * skeletons used by the calendar: EEE, MMM, MMMMy, EEEEMMMMd, EEEMMMd.
 */
export function rememberDateText(epochDay: number, skeleton: string): string {
  return formatDateSkeleton(isoDateFromEpochDay(epochDay), localeTag(), skeleton);
}

/** `relativeDayLabel` (`CalendarDateText.kt`). */
export function relativeDayLabel(epochDay: number, today: number): string | null {
  switch (epochDay - today) {
    case 0:
      return t("calendar_today");
    case 1:
      return t("calendar_tomorrow");
    case -1:
      return t("calendar_yesterday");
    default:
      return null;
  }
}
