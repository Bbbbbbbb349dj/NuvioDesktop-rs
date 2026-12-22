/**
 * Maps the app theme CSS variables (`nuvio-core` `ThemePalette::css_variables`) to the
 * `PlayerControlsState.theme*` fields (`PlayerScreenRuntimeUi.kt:443-464`, ported from
 * `ThemeColors`/`defaultNuvioThemeTokens` in upstream `Tokens.kt:368-430`).
 */
export type CssVariableMap = Record<string, string>;

function variable(vars: CssVariableMap, name: string, fallback: string): string {
  const value = vars[name]?.trim();
  return value ? value : fallback;
}

function parseColor(color: string): [number, number, number] | null {
  const value = color.trim();
  if (value.startsWith("#")) {
    const hex = value.slice(1);
    if (hex.length === 3) {
      const r = Number.parseInt(hex[0] + hex[0], 16);
      const g = Number.parseInt(hex[1] + hex[1], 16);
      const b = Number.parseInt(hex[2] + hex[2], 16);
      return [r, g, b];
    }
    if (hex.length === 6 || hex.length === 8) {
      const r = Number.parseInt(hex.slice(0, 2), 16);
      const g = Number.parseInt(hex.slice(2, 4), 16);
      const b = Number.parseInt(hex.slice(4, 6), 16);
      if ([r, g, b].every((part) => Number.isFinite(part))) return [r, g, b];
    }
    return null;
  }
  const match = /^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/i.exec(value);
  if (match) {
    return [Number(match[1]), Number(match[2]), Number(match[3])];
  }
  return null;
}

/** `Rgba.toCssColorString()` equivalent for a base colour with an alpha multiplier. */
export function withAlpha(color: string, alpha: number): string {
  const rgb = parseColor(color);
  if (!rgb) return color;
  const [r, g, b] = rgb;
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/** `MaterialTheme.themePalette.accentGradient` stops when the accent has more than one stop. */
export function accentGradientStops(cssValue: string): string[] {
  const trimmed = cssValue.trim();
  if (!trimmed.toLowerCase().startsWith("linear-gradient")) return [];
  const open = trimmed.indexOf("(");
  const close = trimmed.lastIndexOf(")");
  if (open < 0 || close <= open) return [];
  const body = trimmed.slice(open + 1, close);
  const firstComma = body.indexOf(",");
  if (firstComma < 0) return [];
  const colorPart = body.slice(firstComma + 1);
  const stops = colorPart.match(/#[0-9a-fA-F]{3,8}\b|rgba?\([^)]+\)/g);
  return stops && stops.length > 1 ? stops : [];
}

export function playerControlsThemeOverrides(vars: CssVariableMap): Record<string, unknown> {
  const accent = variable(vars, "--nuvio-accent", "#f5f5f5");
  const accentStrong = variable(vars, "--nuvio-accent-strong", "#ffffff");
  const surfaceCard = variable(vars, "--nuvio-surface-card", "#1c1c1c");
  return {
    themeAccentColor: accent,
    themeAccentGradientColors: accentGradientStops(
      variable(vars, "--nuvio-accent-gradient", accent),
    ),
    themeAccentStrongColor: accentStrong,
    themeOnAccentColor: variable(vars, "--nuvio-on-accent", "#0d0d0d"),
    themeFocusColor: variable(vars, "--nuvio-focus-ring", "#f5f5f5"),
    themeSelectedSurfaceColor: withAlpha(accent, 0.24),
    themeSelectedSurfaceHoverColor: withAlpha(accent, 0.34),
    themeSelectedRingColor: withAlpha(accent, 0.35),
    themeTimelineFillColor: accent,
    themeTimelineTrackColor: "rgba(255, 255, 255, 0.3)",
    themeBufferingColor: accent,
    themeBufferingTrackColor: withAlpha(accent, 0.35),
    themeControlForegroundColor: "#ffffff",
    themeSurfaceElevatedColor: variable(vars, "--nuvio-bg-elevated", "#151515"),
    themeSurfaceCardColor: surfaceCard,
    themeSurfacePopoverColor: surfaceCard,
    themeTextPrimaryColor: variable(vars, "--nuvio-text", "#f5f7f8"),
    themeTextSecondaryColor: variable(vars, "--nuvio-text-secondary", "#b8bec5"),
    themeTextMutedColor: variable(vars, "--nuvio-text-muted", "#969ca3"),
    themeBorderDefaultColor: variable(vars, "--nuvio-border", "#252A2A"),
    themeDangerColor: variable(vars, "--nuvio-danger", "#e36a8a"),
  };
}

export function currentPlayerControlsTheme(): Record<string, unknown> {
  const vars: CssVariableMap = {};
  if (typeof document !== "undefined") {
    const style = getComputedStyle(document.documentElement);
    for (const name of [
      "--nuvio-accent",
      "--nuvio-accent-strong",
      "--nuvio-accent-gradient",
      "--nuvio-on-accent",
      "--nuvio-focus-ring",
      "--nuvio-bg-elevated",
      "--nuvio-surface-card",
      "--nuvio-text",
      "--nuvio-text-secondary",
      "--nuvio-text-muted",
      "--nuvio-border",
      "--nuvio-danger",
    ]) {
      vars[name] = style.getPropertyValue(name);
    }
  }
  return playerControlsThemeOverrides(vars);
}
