import type { MetaPreview } from "./api";
import {
  localeTag,
  localizedMediaStatusLabel as i18nMediaStatusLabel,
  localizedMediaTypeLabel,
  t,
} from "./i18n.svelte";

// `ReleaseInfoUtils.kt`, `EpisodeReleaseDateParser.kt` and `ReleaseDateDisplay.kt`.

const ISO_DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const EMBEDDED_ISO_DATE = /\d{4}-\d{2}-\d{2}/;
const YEAR = /\b(19|20)\d{2}\b/;

function validIsoDate(value: string): string | null {
  const match = ISO_DATE.exec(value);
  if (!match) return null;
  const date = new Date(`${value}T00:00:00Z`);
  return Number.isNaN(date.getTime()) || date.toISOString().slice(0, 10) !== value ? null : value;
}

/**
 * `parseEpisodeReleaseLocalDate`: an ISO date, a timestamp (zoned → the viewer's local date,
 * unzoned → its date part) or an ISO date embedded in other text.
 */
export function parseReleaseLocalDate(raw: string | null | undefined): string | null {
  const value = raw?.trim();
  if (!value) return null;
  const iso = validIsoDate(value);
  if (iso) return iso;
  if (/^\d{4}-\d{2}-\d{2}T/.test(value)) {
    const zoned = /(Z|[+-]\d{2}:?\d{2})$/.test(value);
    if (zoned) {
      const time = Date.parse(value);
      if (!Number.isNaN(time)) {
        const local = new Date(time);
        const month = String(local.getMonth() + 1).padStart(2, "0");
        const day = String(local.getDate()).padStart(2, "0");
        return `${local.getFullYear()}-${month}-${day}`;
      }
    } else {
      return validIsoDate(value.slice(0, 10));
    }
  }
  const embedded = EMBEDDED_ISO_DATE.exec(value)?.[0];
  return embedded ? validIsoDate(embedded) : null;
}

/**
 * `isEpisodeReleaseAired`: date-only values count from midnight UTC, timestamps from their instant;
 * `null` when the value is not a date.
 */
export function isReleaseAired(raw: string, now: number): boolean | null {
  const value = raw.trim();
  const iso = validIsoDate(value);
  if (iso) return Date.parse(`${iso}T00:00:00Z`) <= now;
  if (/^\d{4}-\d{2}-\d{2}T/.test(value)) {
    const time = Date.parse(value);
    if (!Number.isNaN(time)) return time <= now;
  }
  return null;
}

/** `MetaPreview.isUnreleased`. */
export function isUnreleased(item: MetaPreview, now = Date.now()): boolean {
  const rawReleased = item.rawReleaseDate?.trim();
  if (rawReleased) {
    const aired = isReleaseAired(rawReleased, now);
    if (aired !== null) return !aired;
  }
  const info = item.releaseInfo;
  if (!info) return false;
  const aired = isReleaseAired(info, now);
  if (aired !== null) return !aired;
  const releaseYear = Number(YEAR.exec(info)?.[0]);
  if (!releaseYear) return false;
  return releaseYear > new Date(now).getFullYear();
}

/** `filterReleasedItems`. */
export function filterReleasedItems(items: MetaPreview[], now = Date.now()): MetaPreview[] {
  return items.filter((item) => !isUnreleased(item, now));
}

/** `formatReleaseDateForDisplay`: a parseable date as `d MMMM y` in the locale, else the raw value. */
export function formatReleaseDateForDisplay(raw: string): string {
  const date = parseReleaseLocalDate(raw);
  if (!date) return raw;
  return new Intl.DateTimeFormat(localeTag(), {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  }).format(new Date(`${date}T00:00:00Z`));
}

/**
 * `parseEpisodeReleaseEpochMs` (`EpisodeReleaseDateParser.kt`): zoned timestamps use their exact
 * instant, zoned-less timestamps the viewer's timezone, date-only values midnight UTC.
 */
export function parseReleaseEpochMs(raw: string | null | undefined): number | null {
  const value = raw?.trim();
  if (!value) return null;
  const iso = validIsoDate(value);
  if (iso) return Date.parse(`${iso}T00:00:00Z`);
  if (/^\d{4}-\d{2}-\d{2}T/.test(value)) {
    const time = Date.parse(value);
    if (!Number.isNaN(time)) return time;
  }
  const embedded = EMBEDDED_ISO_DATE.exec(value)?.[0];
  const embeddedIso = embedded ? validIsoDate(embedded) : null;
  return embeddedIso ? Date.parse(`${embeddedIso}T00:00:00Z`) : null;
}

/** `daysUntilEpisodeRelease` (`EpisodeReleaseDateParser.kt`). */
export function daysUntilEpisodeRelease(
  todayIsoDate: string,
  releasedDate: string | null | undefined,
): number | null {
  const start = validIsoDate(todayIsoDate.trim());
  if (!start) return null;
  const target = parseReleaseLocalDate(releasedDate);
  if (!target) return null;
  return Math.round(
    (Date.parse(`${target}T00:00:00Z`) - Date.parse(`${start}T00:00:00Z`)) / 86_400_000,
  );
}

/** `CurrentDateProvider.todayIsoDate`: the viewer's local calendar date. */
export function todayIsoDate(now = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/**
 * `formatDateSkeleton` (`DateSkeletonDisplay.desktop.kt`): the skeleton fields are reordered by
 * Java's `yMEd` TemplateOrder and the localized date pattern is then resolved with the month and
 * weekday letter counts of the skeleton. `Intl.DateTimeFormat` resolves the same localized
 * pattern (verified against the desktop formatter for EEE, MMM, MMMMy, EEEEMMMMd and EEEMMMd in
 * en, pt, pt-BR, pt-PT, de and fr).
 */
export function formatDateSkeleton(isoDate: string, locale: string, skeleton: string): string {
  const order = "yMEd";
  const template = skeleton
    .split("")
    .sort((left, right) => order.indexOf(left) - order.indexOf(right))
    .join("");
  const counts = Array.from(template).reduce<Record<string, number>>((result, char) => {
    result[char] = (result[char] ?? 0) + 1;
    return result;
  }, {});
  const options: Intl.DateTimeFormatOptions = { timeZone: "UTC" };
  if (counts.y) options.year = "numeric";
  if (counts.M >= 4) options.month = "long";
  else if (counts.M === 3) options.month = "short";
  else if (counts.M > 0) options.month = "numeric";
  if (counts.E >= 4) options.weekday = "long";
  else if (counts.E === 3) options.weekday = "short";
  else if (counts.E > 0) options.weekday = "narrow";
  if (counts.d) options.day = "numeric";
  try {
    return new Intl.DateTimeFormat(locale, options).format(
      new Date(`${isoDate}T00:00:00Z`),
    );
  } catch {
    return isoDate;
  }
}

/**
 * `formatCalendarDate` (`ReleaseDateDisplay.desktop.kt`): desktop uses the fixed patterns
 * `d MMM [yyyy]` / `d MMMM [yyyy]` with the app locale's month name.
 */
export function formatCalendarDate(
  isoDate: string,
  locale: string,
  includeYear: boolean,
  abbreviatedMonth = false,
): string {
  const match = validIsoDate(isoDate);
  if (!match) return isoDate;
  const date = new Date(`${match}T00:00:00Z`);
  const month = new Intl.DateTimeFormat(locale, {
    timeZone: "UTC",
    month: abbreviatedMonth ? "short" : "long",
  }).format(date);
  const day = date.getUTCDate();
  return includeYear ? `${day} ${month} ${date.getUTCFullYear()}` : `${day} ${month}`;
}

/** `formatCompactReleaseDate`: `d MMM yyyy` with the app locale. */
export function formatCompactReleaseDate(raw: string, locale = localeTag()): string {
  const date = parseReleaseLocalDate(raw);
  if (!date) return raw;
  return formatCalendarDate(date, locale, true, true);
}

/** `formatShortReleaseDate`: `d MMM` or `d MMM yyyy` when the year differs from today. */
export function formatShortReleaseDate(
  raw: string,
  today: string,
  locale = localeTag(),
): string {
  const date = parseReleaseLocalDate(raw);
  if (!date) return raw;
  const includeYear = date.slice(0, 4) !== today.slice(0, 4);
  return formatCalendarDate(date, locale, includeYear, true);
}

/** `computeAirDateBadgeText` (`AirDateUtils.kt`): Airing today/tomorrow/in N days/date badge. */
export function computeAirDateBadgeText(
  releasedIso: string | null | undefined,
  todayIso: string,
  nowMs = Date.now(),
  short = false,
): string | null {
  if (!releasedIso?.trim() || !todayIso.trim()) return null;
  const releaseEpoch = parseReleaseEpochMs(releasedIso);
  if (releaseEpoch !== null && nowMs >= releaseEpoch) return null;
  const days = daysUntilEpisodeRelease(todayIso, releasedIso);
  if (days === null || days < 0) return null;
  if (days === 0) return t(short ? "cw_airs_today_short" : "cw_airs_today");
  if (days === 1) return t(short ? "cw_airs_tomorrow_short" : "cw_airs_tomorrow");
  if (days <= 7) return t(short ? "cw_airs_in_days_short" : "cw_airs_in_days", days);
  return t(short ? "cw_airs_date_short" : "cw_airs_date", formatShortReleaseDate(releasedIso, todayIso));
}

/** `computePremiereBadgeText` (`AirDateUtils.kt:46-72`): Premiere once released, else
 *  Premieres today/tomorrow/in N days/date. */
export function computePremiereBadgeText(
  releasedIso: string | null | undefined,
  todayIso: string,
  nowMs = Date.now(),
): string | null {
  if (!releasedIso?.trim() || !todayIso.trim()) return null;
  const releaseEpoch = parseReleaseEpochMs(releasedIso);
  if (releaseEpoch !== null && nowMs >= releaseEpoch) return t("cw_premiere");
  const days = daysUntilEpisodeRelease(todayIso, releasedIso);
  if (days === null) return null;
  if (days < 0) return t("cw_premiere");
  if (days === 0) return t("cw_premiere_today");
  if (days === 1) return t("cw_premiere_tomorrow");
  if (days <= 7) return t("cw_premiere_in_days", days);
  return t("cw_premiere_date", formatShortReleaseDate(releasedIso, todayIso));
}

/** `localizedMediaStatusLabel`: the English status label, or the trimmed raw value. */
export function localizedMediaStatusLabel(status: string, isSeries: boolean): string {
  return i18nMediaStatusLabel(status, isSeries);
}

/** `localizedMediaTypeLabel`. */
export function mediaTypeLabel(type: string): string {
  return localizedMediaTypeLabel(type);
}
