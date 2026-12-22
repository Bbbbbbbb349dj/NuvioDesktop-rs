import type {
  StreamRankingAction,
  StreamRankingCondition,
  StreamRankingField,
  StreamRankingKey,
  StreamRankingOperator,
  StreamRankingProfile,
  StreamRankingRule,
  StreamReleaseQuality,
} from "./usenetApi";

// Port of the list edits of `StreamRankingEditing.kt`: the edits the custom sorting editor makes,
// kept out of the page so they match NuvioTV's phone editor and can be tested. Each returns a new
// profile; validation happens on Save. The draft, the file format and the preview are the
// backend's (`nuvio_engines::usenet::ranking::editing`).

export const MAX_TIERS = 24;
export const MAX_RULES = 80;
export const MAX_CONDITIONS = 8;

export const RANKING_KEYS: StreamRankingKey[] = [
  "TIER",
  "SCORE",
  "LANGUAGE",
  "RESOLUTION",
  "QUALITY",
  "SIZE",
  "AGE",
  "INDEXER",
  "SIZE_PREFERENCE",
];
export const RANKING_FIELDS: StreamRankingField[] = [
  "TITLE",
  "GROUP",
  "QUALITY",
  "RESOLUTION",
  "CODEC",
  "VISUAL",
  "AUDIO",
  "LANGUAGE",
  "INDEXER",
  "SIZE_GB",
  "AGE_DAYS",
  "MEDIA_TYPE",
];
export const RANKING_ACTIONS: StreamRankingAction[] = ["BOOST", "EXCLUDE", "REQUIRE"];
export const RESOLUTIONS = [2160, 1440, 1080, 720, 576, 480, 360];
export const QUALITIES: StreamReleaseQuality[] = ["REMUX", "BLURAY", "WEB_DL", "WEBRIP", "HDTV", "DVD", "CAM", "UNKNOWN"];
export const NUMERIC_FIELDS: StreamRankingField[] = ["RESOLUTION", "SIZE_GB", "AGE_DAYS"];

/** One release per line: name | size in GB | age in days | indexer. */
export const DEFAULT_SAMPLES = [
  "Movie.2025.2160p.UHD.BluRay.REMUX.HDR.TrueHD.Atmos-FraMeSToR | 65 | 120",
  "Movie.2025.1080p.BluRay.REMUX-CiNEPHiLES | 18 | 90",
  "Movie.2025.2160p.WEB-DL.DDP.HDR-FLUX | 16 | 20",
  "Movie.2025.2160p.WEB-DL-Unknown | 8 | 100",
  "Movie.2025.1080p.WEB-DL.HEVC-NTb | 4 | 5",
  "Movie.2025.720p.WEBRip-Other | 1 | 2",
].join("\n");

export function moved<T>(list: T[], index: number, offset: number): T[] {
  const target = index + offset;
  if (index < 0 || index >= list.length || target < 0 || target >= list.length) return list;
  const next = [...list];
  const [item] = next.splice(index, 1);
  next.splice(target, 0, item);
  return next;
}

export function replaced<T>(list: T[], index: number, value: T): T[] {
  return index >= 0 && index < list.length ? list.map((item, position) => (position === index ? value : item)) : list;
}

export function without<T>(list: T[], index: number): T[] {
  return index >= 0 && index < list.length ? list.filter((_, position) => position !== index) : list;
}

export function toggled<T>(list: T[], value: T): T[] {
  return list.includes(value) ? list.filter((item) => item !== value) : [...list, value];
}

/** `unusedKeys`: the sorting keys not used yet, the ones Add priority can offer. */
export function unusedKeys(profile: StreamRankingProfile): StreamRankingKey[] {
  return RANKING_KEYS.filter((key) => !profile.sort.some((sort) => sort.key === key));
}

export function addPriority(profile: StreamRankingProfile, key: StreamRankingKey): StreamRankingProfile {
  return profile.sort.some((sort) => sort.key === key)
    ? profile
    : { ...profile, sort: [...profile.sort, { key, descending: true }] };
}

/** `addTier`: tiers only sort once Quality tier is a priority, so it is added first when missing. */
export function addTier(profile: StreamRankingProfile, name: string): StreamRankingProfile {
  if (profile.tiers.length >= MAX_TIERS) return profile;
  const keyed = withKey(profile, "TIER", true);
  return { ...keyed, tiers: [...profile.tiers, { name, resolutions: [], qualities: [] }] };
}

/** `addRule`: a new score rule on release group; scores only sort once Rule score is a priority. */
export function addRule(profile: StreamRankingProfile, name: string): StreamRankingProfile {
  if (profile.rules.length >= MAX_RULES) return profile;
  const rule: StreamRankingRule = {
    name,
    enabled: true,
    action: "BOOST",
    score: 100,
    matchAny: false,
    conditions: [{ field: "GROUP", operator: "IS", value: "" }],
    minimumRemaining: 0,
  };
  const keyed = withKey(profile, "SCORE", false);
  return { ...keyed, rules: [...profile.rules, rule] };
}

export function setRuleAction(
  profile: StreamRankingProfile,
  index: number,
  action: StreamRankingAction,
): StreamRankingProfile {
  const rule = profile.rules[index];
  if (!rule) return profile;
  const updated = { ...profile, rules: replaced(profile.rules, index, { ...rule, action }) };
  return action === "BOOST" ? withKey(updated, "SCORE", false) : updated;
}

export function addCondition(rule: StreamRankingRule): StreamRankingRule {
  return rule.conditions.length >= MAX_CONDITIONS
    ? rule
    : { ...rule, conditions: [...rule.conditions, { field: "TITLE", operator: "CONTAINS", value: "" }] };
}

/** `withField`: a new field keeps no value or operator that would not fit it. */
export function withField(condition: StreamRankingCondition, field: StreamRankingField): StreamRankingCondition {
  if (field === condition.field) return condition;
  const numeric = NUMERIC_FIELDS.includes(field);
  return { field, operator: numeric ? "AT_LEAST" : "IS", value: numeric ? "0" : "" };
}

export function operatorsFor(field: StreamRankingField): StreamRankingOperator[] {
  return NUMERIC_FIELDS.includes(field)
    ? ["IS", "IS_NOT", "AT_LEAST", "AT_MOST"]
    : ["IS", "IS_NOT", "CONTAINS", "MATCHES"];
}

/** `parseLanguages`: "en, ja" as language codes, in order and lowercase. */
export function parseLanguages(text: string): string[] {
  return text
    .split(",")
    .map((part) => part.trim().toLowerCase())
    .filter((part) => part.length > 0);
}

/** `formatNumber`: whole numbers without a decimal point (JavaScript writes them so). */
export function formatNumber(value: number): string {
  return String(value);
}

/** `parseNumber`: blank is 0; a comma is a decimal point; negative or non-numbers are refused. */
export function parseNumber(text: string): number | null {
  if (text.trim() === "") return 0;
  const normalized = text.trim().replace(/,/g, ".");
  if (!/^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(normalized)) return null;
  const value = Number(normalized);
  return Number.isFinite(value) && value >= 0 ? value : null;
}

/** `text.trim().toIntOrNull()` with blank as 0; `nonNegative` refuses values below 0. */
export function parseWhole(text: string, nonNegative: boolean): number | null {
  if (text.trim() === "") return 0;
  if (!/^[+-]?\d+$/.test(text.trim())) return null;
  const value = Number(text.trim());
  if (!Number.isSafeInteger(value) || value > 2_147_483_647 || value < -2_147_483_648) return null;
  return nonNegative && value < 0 ? null : value;
}

function withKey(profile: StreamRankingProfile, key: StreamRankingKey, first: boolean): StreamRankingProfile {
  if (profile.sort.some((sort) => sort.key === key)) return profile;
  const sort = [...profile.sort];
  sort.splice(first ? 0 : Math.min(1, sort.length), 0, { key, descending: true });
  return { ...profile, sort };
}
