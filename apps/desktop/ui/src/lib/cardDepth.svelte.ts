import { settingsGet, settingsSet } from "./api";

// `CardDepthStyleRepository`: the card depth effect settings, stored as the JSON payload
// `card_depth_style` and synced through the profile settings blob
// (`card_depth_style_settings_payload`).

export type CardDepthSurface =
  | "posters"
  | "continue_watching"
  | "episode_cards"
  | "cast"
  | "trailers";

export interface CardDepthStyleState {
  enabled: boolean;
  edgeStrength: number;
  sheenStrength: number;
  edgeCoverage: number;
  postersEnabled: boolean;
  continueWatchingEnabled: boolean;
  episodeCardsEnabled: boolean;
  castEnabled: boolean;
  trailersEnabled: boolean;
}

export const DEFAULT_CARD_DEPTH_EDGE_STRENGTH = 28;
export const DEFAULT_CARD_DEPTH_SHEEN_STRENGTH = 10;
export const DEFAULT_CARD_DEPTH_EDGE_COVERAGE = 0;

const DEFAULTS: CardDepthStyleState = {
  enabled: false,
  edgeStrength: DEFAULT_CARD_DEPTH_EDGE_STRENGTH,
  sheenStrength: DEFAULT_CARD_DEPTH_SHEEN_STRENGTH,
  edgeCoverage: DEFAULT_CARD_DEPTH_EDGE_COVERAGE,
  postersEnabled: true,
  continueWatchingEnabled: true,
  episodeCardsEnabled: true,
  castEnabled: true,
  trailersEnabled: true,
};

const STORAGE_KEY = "card_depth_style";

let style = $state<CardDepthStyleState>({ ...DEFAULTS });
let loaded = false;
let loading: Promise<void> | null = null;

function clampInt(value: unknown, fallback: number): number {
  const parsed = typeof value === "number" ? value : Number.NaN;
  if (!Number.isFinite(parsed)) return fallback;
  return Math.max(0, Math.min(100, Math.round(parsed)));
}

function parse(raw: string | null | undefined): CardDepthStyleState {
  if (!raw?.trim()) return { ...DEFAULTS };
  try {
    const stored = JSON.parse(raw) as unknown;
    if (!stored || typeof stored !== "object" || Array.isArray(stored)) return { ...DEFAULTS };
    const values = stored as Record<string, unknown>;
    const booleanField = (name: string, fallback: boolean): boolean | null => {
      if (!(name in values)) return fallback;
      return typeof values[name] === "boolean" ? values[name] : null;
    };
    const intField = (name: string, fallback: number): number | null => {
      if (!(name in values)) return fallback;
      const value = values[name];
      return typeof value === "number" && Number.isInteger(value)
        ? Math.max(0, Math.min(100, value))
        : null;
    };
    const enabled = booleanField("enabled", DEFAULTS.enabled);
    const edgeStrength = intField("edgeStrength", DEFAULTS.edgeStrength);
    const sheenStrength = intField("sheenStrength", DEFAULTS.sheenStrength);
    const edgeCoverage = intField("edgeCoverage", DEFAULTS.edgeCoverage);
    const postersEnabled = booleanField("postersEnabled", DEFAULTS.postersEnabled);
    const continueWatchingEnabled = booleanField(
      "continueWatchingEnabled",
      DEFAULTS.continueWatchingEnabled,
    );
    const episodeCardsEnabled = booleanField(
      "episodeCardsEnabled",
      DEFAULTS.episodeCardsEnabled,
    );
    const castEnabled = booleanField("castEnabled", DEFAULTS.castEnabled);
    const trailersEnabled = booleanField("trailersEnabled", DEFAULTS.trailersEnabled);
    if (
      enabled === null ||
      edgeStrength === null ||
      sheenStrength === null ||
      edgeCoverage === null ||
      postersEnabled === null ||
      continueWatchingEnabled === null ||
      episodeCardsEnabled === null ||
      castEnabled === null ||
      trailersEnabled === null
    ) {
      return { ...DEFAULTS };
    }
    return {
      enabled,
      edgeStrength,
      sheenStrength,
      edgeCoverage,
      postersEnabled,
      continueWatchingEnabled,
      episodeCardsEnabled,
      castEnabled,
      trailersEnabled,
    };
  } catch {
    return { ...DEFAULTS };
  }
}

function serialize(value: CardDepthStyleState): string {
  return JSON.stringify({
    enabled: value.enabled,
    edgeStrength: value.edgeStrength,
    sheenStrength: value.sheenStrength,
    edgeCoverage: value.edgeCoverage,
    postersEnabled: value.postersEnabled,
    continueWatchingEnabled: value.continueWatchingEnabled,
    episodeCardsEnabled: value.episodeCardsEnabled,
    castEnabled: value.castEnabled,
    trailersEnabled: value.trailersEnabled,
  });
}

export function ensureCardDepthLoaded(): Promise<void> {
  if (loaded) return Promise.resolve();
  if (loading) return loading;
  loading = (async () => {
    try {
      style = parse(await settingsGet(STORAGE_KEY));
    } catch (failure) {
      console.warn("card depth settings failed", failure);
    } finally {
      loaded = true;
      loading = null;
    }
  })();
  return loading;
}

export async function reloadCardDepthSettings(): Promise<void> {
  loaded = false;
  await ensureCardDepthLoaded();
}

export function cardDepthStyle(): CardDepthStyleState {
  return style;
}

export function isCardDepthEnabledFor(surface: CardDepthSurface): boolean {
  if (!style.enabled) return false;
  switch (surface) {
    case "posters":
      return style.postersEnabled;
    case "continue_watching":
      return style.continueWatchingEnabled;
    case "episode_cards":
      return style.episodeCardsEnabled;
    case "cast":
      return style.castEnabled;
    case "trailers":
      return style.trailersEnabled;
  }
}

/** CSS custom properties consumed by the global `.card-depth` effect. */
export function cardDepthCss(surface: CardDepthSurface): string {
  if (!isCardDepthEnabledFor(surface)) return "";
  const edge = Math.max(0, Math.min(100, style.edgeStrength)) / 100;
  const sheen = Math.max(0, Math.min(100, style.sheenStrength)) / 100;
  const coverage = Math.max(0, Math.min(100, style.edgeCoverage)) / 100;
  if (edge <= 0 && sheen <= 0) return "";
  return `--depth-edge:${edge};--depth-sheen:${sheen};--depth-coverage:${coverage};`;
}

async function persist(next: CardDepthStyleState): Promise<void> {
  await settingsSet(STORAGE_KEY, serialize(next));
}

async function update(patch: Partial<CardDepthStyleState>): Promise<void> {
  await ensureCardDepthLoaded();
  const next = { ...style, ...patch };
  if (serialize(next) === serialize(style)) return;
  const previous = style;
  style = next;
  try {
    await persist(next);
  } catch (failure) {
    style = previous;
    throw failure;
  }
}

export function setCardDepthEnabled(enabled: boolean): Promise<void> {
  return update({ enabled });
}

export function setCardDepthEdgeStrength(value: number): Promise<void> {
  return update({ edgeStrength: clampInt(value, DEFAULTS.edgeStrength) });
}

export function setCardDepthSheenStrength(value: number): Promise<void> {
  return update({ sheenStrength: clampInt(value, DEFAULTS.sheenStrength) });
}

export function setCardDepthEdgeCoverage(value: number): Promise<void> {
  return update({ edgeCoverage: clampInt(value, DEFAULTS.edgeCoverage) });
}

export function setCardDepthSurfaceEnabled(
  surface: CardDepthSurface,
  enabled: boolean,
): Promise<void> {
  switch (surface) {
    case "posters":
      return update({ postersEnabled: enabled });
    case "continue_watching":
      return update({ continueWatchingEnabled: enabled });
    case "episode_cards":
      return update({ episodeCardsEnabled: enabled });
    case "cast":
      return update({ castEnabled: enabled });
    case "trailers":
      return update({ trailersEnabled: enabled });
  }
}

export function resetCardDepthToDefaults(): Promise<void> {
  return update({ ...DEFAULTS });
}
