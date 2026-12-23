import { invoke } from "@tauri-apps/api/core";
import type { AppLanguageState, SeriesPrimaryAction } from "./api";

// `AppLanguage.kt` entries in upstream order, with their label resource keys.
export interface AppLanguageOption {
  code: string;
  labelKey: string;
}

export const APP_LANGUAGES: readonly AppLanguageOption[] = [
  { code: "device", labelKey: "settings_appearance_app_language_device" },
  { code: "ar", labelKey: "lang_arabic" },
  { code: "bn", labelKey: "lang_bengali" },
  { code: "bg", labelKey: "lang_bulgarian" },
  { code: "hr", labelKey: "lang_croatian" },
  { code: "cs", labelKey: "lang_czech" },
  { code: "nl", labelKey: "lang_dutch" },
  { code: "en", labelKey: "lang_english" },
  { code: "fr", labelKey: "lang_french" },
  { code: "de", labelKey: "lang_german" },
  { code: "el", labelKey: "lang_greek" },
  { code: "he", labelKey: "lang_hebrew" },
  { code: "hu", labelKey: "lang_hungarian" },
  { code: "id", labelKey: "lang_indonesian" },
  { code: "it", labelKey: "lang_italian" },
  { code: "pl", labelKey: "lang_polish" },
  { code: "pt-BR", labelKey: "lang_portuguese_brazil" },
  { code: "pt", labelKey: "lang_portuguese_portugal" },
  { code: "ro", labelKey: "lang_romanian" },
  { code: "ru", labelKey: "lang_russian" },
  { code: "sk", labelKey: "lang_slovak" },
  { code: "sl", labelKey: "lang_slovenian" },
  { code: "es", labelKey: "lang_spanish" },
  { code: "ta", labelKey: "lang_tamil" },
  { code: "tr", labelKey: "lang_turkish" },
  { code: "uk", labelKey: "lang_ukrainian" },
  { code: "ur", labelKey: "lang_urdu" },
  { code: "nb", labelKey: "lang_norwegian" },
  { code: "ja", labelKey: "lang_japanese" },
  { code: "vi", labelKey: "lang_vietnamese" },
  { code: "zh", labelKey: "lang_chinese" },
  { code: "zh-Hant", labelKey: "lang_chinese_traditional" },
];

export type MessageValue = string | Record<string, string>;
export type MessageDictionary = Record<string, MessageValue>;

export const i18n = $state<{
  language: string;
  resolvedCode: string;
  rtl: boolean;
  messages: MessageDictionary;
  regionalFallback: MessageDictionary;
  fallback: MessageDictionary;
  deviceTags: string[];
  loaded: boolean;
}>({
  language: "device",
  resolvedCode: "en",
  rtl: false,
  messages: {},
  regionalFallback: {},
  fallback: {},
  deviceTags: [],
  loaded: false,
});

const dictionaryCache = new Map<string, Promise<MessageDictionary>>();
const pluralRules = new Map<string, Intl.PluralRules>();

function loadDictionary(code: string): Promise<MessageDictionary> {
  const cached = dictionaryCache.get(code);
  if (cached) return cached;
  const request = fetch(`/i18n/${encodeURIComponent(code)}.json`)
    .then(async (response) => (response.ok ? ((await response.json()) as MessageDictionary) : {}))
    .catch(() => ({}));
  dictionaryCache.set(code, request);
  return request;
}

export function languageByCode(code: string | null | undefined): AppLanguageOption {
  const normalized = (code ?? "").trim().toLowerCase();
  return (
    APP_LANGUAGES.find((language) => language.code.toLowerCase() === normalized) ??
    APP_LANGUAGES[0]
  );
}

function isRtlTag(tag: string | null | undefined): boolean {
  const base = (tag ?? "").trim().split(/[-_]/)[0]?.toLowerCase();
  return base === "ar" || base === "he" || base === "ur";
}

/** `AppLanguage.isRightToLeft`: DEVICE inspects the first preferred device language. */
export function isRightToLeft(language: AppLanguageOption): boolean {
  const code =
    language.code === "device"
      ? (i18n.deviceTags[0] ?? navigator.language ?? "en")
      : language.code;
  return isRtlTag(code);
}

function resolveSupportedCode(tag: string): string {
  const normalized = tag.trim();
  if (!normalized) return "en";
  const exact = APP_LANGUAGES.find(
    (language) =>
      language.code !== "device" && language.code.toLowerCase() === normalized.toLowerCase(),
  );
  if (exact) return exact.code;
  const parts = normalized.replace(/_/g, "-").split("-");
  const base = parts[0].toLowerCase();
  const region = parts.slice(1).join("-").toLowerCase();
  if (base === "zh") {
    const subtags = parts.slice(1).map((part) => part.toLowerCase());
    return subtags.some((part) => ["hant", "tw", "hk", "mo"].includes(part)) ? "zh-Hant" : "zh";
  }
  if (base === "pt") {
    return region === "br" ? "pt-BR" : "pt";
  }
  const baseMatch = APP_LANGUAGES.find(
    (language) => language.code !== "device" && language.code.toLowerCase() === base,
  );
  return baseMatch?.code ?? "en";
}

function applyDocumentLanguage(): void {
  if (typeof document === "undefined") return;
  document.documentElement.lang = i18n.resolvedCode;
  document.documentElement.dir = i18n.rtl ? "rtl" : "ltr";
}

async function activateLanguage(selectedCode: string): Promise<void> {
  const language = languageByCode(selectedCode);
  const deviceTag = i18n.deviceTags[0] ?? navigator.language ?? "en";
  const resolved =
    language.code === "device" ? resolveSupportedCode(deviceTag) : language.code;
  const regionalCode =
    resolved === "pt-BR" ? "pt" : resolved === "zh-Hant" ? "zh" : null;
  const [fallback, regionalFallback, messages] = await Promise.all([
    loadDictionary("en"),
    regionalCode ? loadDictionary(regionalCode) : Promise.resolve({}),
    loadDictionary(resolved),
  ]);
  i18n.language = language.code;
  i18n.resolvedCode = resolved;
  i18n.rtl = isRightToLeft(language);
  i18n.fallback = fallback;
  i18n.messages = messages;
  i18n.regionalFallback = regionalFallback;
  i18n.loaded = true;
  applyDocumentLanguage();
}

export async function initI18n(): Promise<void> {
  if (i18n.loaded) return;
  let state: AppLanguageState = { selected: "device", deviceTags: [] };
  try {
    state = await invoke<AppLanguageState>("app_language_state");
  } catch {
    state = {
      selected: "device",
      deviceTags: Array.from(navigator.languages ?? [navigator.language ?? "en"]),
    };
  }
  i18n.deviceTags =
    state.deviceTags && state.deviceTags.length > 0
      ? state.deviceTags
      : [navigator.language ?? "en"];
  await activateLanguage(state.selected);
}

export async function setAppLanguage(code: string): Promise<void> {
  const language = languageByCode(code);
  try {
    const state = await invoke<AppLanguageState>("app_language_set", {
      code: language.code,
    });
    if (state.deviceTags && state.deviceTags.length > 0) i18n.deviceTags = state.deviceTags;
  } catch (failure) {
    console.warn("app language save failed", failure);
  }
  await activateLanguage(language.code);
}

export function languageLabel(language: AppLanguageOption): string {
  return t(language.labelKey);
}

function formatMessage(template: string, params: (string | number)[]): string {
  let sequential = 0;
  return template.replace(/%%|%(\d+)\$([sd])|%([sd])/g, (match, position, _type, _simple) => {
    if (match === "%%") return "%";
    const index = position ? Number(position) - 1 : sequential++;
    const value = params[index];
    return value === undefined ? match : String(value);
  });
}

function lookup(key: string): MessageValue | undefined {
  const current = i18n.messages[key];
  if (current !== undefined) return current;
  const regional = i18n.regionalFallback[key];
  return regional !== undefined ? regional : i18n.fallback[key];
}

/** Compose resource lookup with English fallback and positional `%1$s` / `%1$d` formatting. */
export function t(key: string, ...params: (string | number)[]): string {
  return pluralOrText(key, Number(params[0]), params);
}

/**
 * `pluralStringResource(key, quantity, ...params)`: the plural form for `quantity`, which need
 * not be the first argument.
 */
export function tPlural(key: string, quantity: number, ...params: (string | number)[]): string {
  return pluralOrText(key, quantity, params);
}

function pluralOrText(key: string, count: number, params: (string | number)[]): string {
  const value = lookup(key);
  if (value === undefined) return key;
  if (typeof value === "object") {
    let category = "other";
    if (Number.isFinite(count)) {
      let rules = pluralRules.get(i18n.resolvedCode);
      if (!rules) {
        try {
          rules = new Intl.PluralRules(i18n.resolvedCode);
        } catch {
          rules = new Intl.PluralRules("en");
        }
        pluralRules.set(i18n.resolvedCode, rules);
      }
      category = rules.select(count);
    }
    const form =
      value[category] ??
      value.other ??
      value.one ??
      Object.values(value)[0] ??
      "";
    const applied = params.length === 0 && Number.isFinite(count) ? [count] : params;
    return formatMessage(form ?? "", applied);
  }
  return formatMessage(value, params);
}

// `nuvio_core::ui_text` markers: `\u0002key\u001farg…\u0003`, anywhere inside a message.
const UI_TEXT_MARKER = /\u0002([^\u0002\u0003]*)\u0003/g;

/**
 * Text from the shell in the current language: each `ui_text` marker (a string resource the
 * Rust side could not localize) becomes `t(key, ...args)`, and a message that is a bare resource
 * key (the older error-code convention) becomes `t(key)`; other text is shown as it is.
 */
export function localizeMessage(text: string): string {
  if (!text.includes("\u0002")) return lookup(text.trim()) !== undefined ? t(text.trim()) : text;
  return text.replace(UI_TEXT_MARKER, (_match, body: string) => {
    const [key, ...args] = body.split("\u001f");
    return t(key, ...args);
  });
}

export function localizedMediaTypeLabel(type: string): string {
  const fallback = type ? type.charAt(0).toUpperCase() + type.slice(1) : type;
  switch (type.trim().toLowerCase()) {
    case "movie":
      return t("media_movies");
    case "series":
      return t("media_series");
    case "anime":
      return t("media_anime");
    case "channel":
      return t("media_channels");
    case "tv":
      return t("media_tv");
    default:
      return fallback;
  }
}

export function localizedMovieTypeLabel(): string {
  return t("media_movie");
}

const GENERIC_EPISODE_TITLE = /^Episode\s+(\d+)$/i;

export function localizedEpisodeTitle(
  episodeTitle: string | null | undefined,
  episodeNumber?: number | null,
): string | null {
  const title = episodeTitle?.trim();
  if (!title) return null;
  const match = GENERIC_EPISODE_TITLE.exec(title);
  if (!match) return title;
  const number = Number.parseInt(match[1], 10);
  const value = Number.isFinite(number) ? number : episodeNumber;
  if (value === null || value === undefined || !Number.isFinite(value)) return title;
  return `${t("streams_episode_fallback_title")} ${value}`;
}

export function localizedSeasonEpisodeCode(
  seasonNumber: number | null | undefined,
  episodeNumber: number | null | undefined,
): string | null {
  if (seasonNumber !== null && seasonNumber !== undefined && episodeNumber !== null && episodeNumber !== undefined) {
    return t("compose_player_episode_code_full", seasonNumber, episodeNumber);
  }
  if (episodeNumber !== null && episodeNumber !== undefined) {
    return t("compose_player_episode_code_episode_only", episodeNumber);
  }
  return null;
}

export function localizedPlayLabel(
  seasonNumber: number | null | undefined,
  episodeNumber: number | null | undefined,
): string {
  const episodeCode = localizedSeasonEpisodeCode(seasonNumber, episodeNumber);
  return episodeCode
    ? t("action_play_episode", episodeCode)
    : t("action_play");
}

export function localizedResumeLabel(
  seasonNumber: number | null | undefined,
  episodeNumber: number | null | undefined,
): string {
  const episodeCode = localizedSeasonEpisodeCode(seasonNumber, episodeNumber);
  return episodeCode
    ? t("action_resume_episode", episodeCode)
    : t("action_resume");
}

export function localizedUpNextLabel(
  seasonNumber: number | null | undefined,
  episodeNumber: number | null | undefined,
): string {
  if (seasonNumber !== null && seasonNumber !== undefined && episodeNumber !== null && episodeNumber !== undefined) {
    return t("continue_watching_up_next_episode", seasonNumber, episodeNumber);
  }
  return t("continue_watching_up_next");
}

/** `watchAgainLabel`. */
export function localizedWatchAgainLabel(
  seasonNumber: number | null | undefined,
  episodeNumber: number | null | undefined,
): string {
  const episodeCode = localizedSeasonEpisodeCode(seasonNumber, episodeNumber);
  return episodeCode ? t("action_watch_again_episode", episodeCode) : t("action_watch_again");
}

/** `SeriesPrimaryAction.label` as upstream builds it (`SeriesContinuity.kt:205-212`). */
export function seriesPrimaryActionLabel(
  action: Pick<SeriesPrimaryAction, "kind" | "seasonNumber" | "episodeNumber">,
): string {
  switch (action.kind) {
    case "RESUME":
      return localizedResumeLabel(action.seasonNumber, action.episodeNumber);
    case "UP_NEXT":
      return localizedUpNextLabel(action.seasonNumber, action.episodeNumber);
    case "WATCH_AGAIN":
      return localizedWatchAgainLabel(action.seasonNumber, action.episodeNumber);
    default:
      return localizedPlayLabel(action.seasonNumber, action.episodeNumber);
  }
}

const MONTH_KEYS = [
  "date_month_january",
  "date_month_february",
  "date_month_march",
  "date_month_april",
  "date_month_may",
  "date_month_june",
  "date_month_july",
  "date_month_august",
  "date_month_september",
  "date_month_october",
  "date_month_november",
  "date_month_december",
];
const MONTH_FALLBACK = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
const SHORT_MONTH_KEYS = [
  "date_month_short_jan",
  "date_month_short_feb",
  "date_month_short_mar",
  "date_month_short_apr",
  "date_month_short_may",
  "date_month_short_jun",
  "date_month_short_jul",
  "date_month_short_aug",
  "date_month_short_sep",
  "date_month_short_oct",
  "date_month_short_nov",
  "date_month_short_dec",
];
const SHORT_MONTH_FALLBACK = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

export function localizedMonthName(month: number): string {
  if (month < 1 || month > 12) return String(month);
  const value = lookup(MONTH_KEYS[month - 1]);
  return typeof value === "string" ? value : MONTH_FALLBACK[month - 1];
}

export function localizedShortMonthName(month: number): string {
  if (month < 1 || month > 12) return String(month);
  const value = lookup(SHORT_MONTH_KEYS[month - 1]);
  return typeof value === "string" ? value : SHORT_MONTH_FALLBACK[month - 1];
}

export function localizedMediaStatusLabel(status: string, isSeries: boolean): string {
  const normalized = status.trim().toLowerCase();
  const suffix = isSeries ? "series" : "movie";
  const key = (() => {
    switch (normalized) {
      case "ended":
        return `${suffix}_status_ended`;
      case "continuing":
      case "returning series":
        return `${suffix}_status_continuing`;
      case "current":
        return `${suffix}_status_current`;
      case "cancelled":
      case "canceled":
        return `${suffix}_status_cancelled`;
      case "released":
        return `${suffix}_status_released`;
      case "planned":
        return `${suffix}_status_planned`;
      case "rumored":
        return `${suffix}_status_rumored`;
      case "in production":
        return `${suffix}_status_in_production`;
      case "post production":
        return `${suffix}_status_post_production`;
      default:
        return null;
    }
  })();
  return key ? t(key) : status.trim();
}

export function localizedByteUnit(unit: string): string {
  if (unit === "GB") return t("unit_bytes_gb");
  if (unit === "MB") return t("unit_bytes_mb");
  if (unit === "KB") return t("unit_bytes_kb");
  return t("unit_bytes_b");
}

export function localeTag(): string {
  return i18n.resolvedCode;
}
