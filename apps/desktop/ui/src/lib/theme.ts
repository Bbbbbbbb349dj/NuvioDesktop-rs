import type { MetaScreenBackgroundMode } from "./api";
import { invoke } from "@tauri-apps/api/core";
import { setBrandingTheme } from "./branding.svelte";
import { t } from "./i18n.svelte";

/** Mirrors `ThemeTokens` in `apps/desktop/src-tauri/src/api.rs`. */
export interface ThemeOption {
  key: string;
  label: string;
  /** `ThemeColorPalette.accentGradient` stops. */
  gradient: string[];
  /** `ThemeColorPalette.onSecondary`. */
  onAccent: string;
  /** `ThemeColorPalette.focusRing`. */
  focusRing: string;
}

/** `NavBarStyle` keys from `NavBarStyle.kt`, as stored by `ThemeSettingsStorage`. */
export type NavBarStyleKey = "adaptive" | "expanded" | "compact" | "classic";

/** `DesktopNavigationLayout` names (`Sidebar` is the default). */
export type DesktopNavigationLayout = "Sidebar" | "TopBar";

export const DESKTOP_NAVIGATION_LAYOUT_LABELS: Record<DesktopNavigationLayout, string> = {
  get Sidebar() {
    return t("settings_appearance_desktop_navigation_sidebar");
  },
  get TopBar() {
    return t("settings_appearance_desktop_navigation_top_bar");
  },
};

/** `AnimatedArtworkMode` names, as stored by `PosterCardStyleRepository`. */
export type AnimatedArtworkMode = "Always" | "OnHover" | "Off";

/** Mirrors `nuvio_core::poster::PosterCardStyle` (`PosterCardStyleUiState`). */
export interface PosterCardStyle {
  widthDp: number;
  heightDp: number;
  cornerRadiusDp: number;
  catalogLandscapeModeEnabled: boolean;
  hideLabelsEnabled: boolean;
  hoverPreviewEnabled: boolean;
  hoverPreviewOpenDelayMillis: number;
  hoverPreviewTrailerEnabled: boolean;
  hoverPreviewTrailerSoundEnabled: boolean;
  hoverPreviewTrailerStartSeconds: number;
  homeHeroTrailerEnabled: boolean;
  alwaysShowLandscapeClearlogo: boolean;
  animatedArtworkMode: AnimatedArtworkMode;
  showLibraryBadge: boolean;
  homeBackgroundMode: MetaScreenBackgroundMode;
}

export interface ThemeTokens {
  theme: string;
  amoled: boolean;
  themes: ThemeOption[];
  navBarStyle: NavBarStyleKey;
  navBarGlow: boolean;
  /** `DesktopNavigationLayout` name. */
  navigationLayout: DesktopNavigationLayout;
  posterStyle: PosterCardStyle;
  /** `CustomThemeColors.encode()` of the effective custom palette. */
  customThemeColors: string;
  variables: Record<string, string>;
}

/**
 * Applies the palette returned by `nuvio-core::theme` to the document. The Rust side owns every
 * value (`ThemeColors.kt` / `Tokens.kt`), so the UI never duplicates a colour.
 */
export function applyTheme(tokens: ThemeTokens): void {
  setBrandingTheme(tokens.theme);
  const root = document.documentElement;
  for (const [name, value] of Object.entries(tokens.variables)) {
    root.style.setProperty(name, value);
  }
  root.dataset.theme = tokens.theme.toLowerCase();
  root.dataset.amoled = String(tokens.amoled);
}

export async function loadTheme(): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_tokens");
  applyTheme(tokens);
  return tokens;
}

export async function setTheme(theme: string, amoled: boolean): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_set_theme", { theme, amoled });
  applyTheme(tokens);
  return tokens;
}

export async function setCustomTheme(colors: string): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_set_custom", { colors });
  applyTheme(tokens);
  return tokens;
}

/** `ThemeSettingsRepository.setNavBarStyle`. */
export async function setNavBarStyle(style: NavBarStyleKey): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_set_nav_bar_style", { style });
  applyTheme(tokens);
  return tokens;
}

/** `ThemeSettingsRepository.setNavBarGlowEnabled`. */
export async function setNavBarGlow(enabled: boolean): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_set_nav_bar_glow", { enabled });
  applyTheme(tokens);
  return tokens;
}

/** `ThemeSettingsRepository.setDesktopNavigationLayout`. */
export async function setNavigationLayout(layout: DesktopNavigationLayout): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_set_navigation_layout", { layout });
  applyTheme(tokens);
  return tokens;
}

/** `PosterCardStyleRepository.set*`: the whole payload is persisted at once. */
export async function setPosterStyle(style: PosterCardStyle): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_set_poster_style", { style });
  applyTheme(tokens);
  return tokens;
}

/** `PosterCardStyleRepository.resetToDefaults`. */
export async function resetPosterStyle(): Promise<ThemeTokens> {
  const tokens = await invoke<ThemeTokens>("appearance_reset_poster_style");
  applyTheme(tokens);
  return tokens;
}

export const NAV_BAR_STYLE_LABELS: Record<NavBarStyleKey, string> = {
  get adaptive() {
    return t("settings_nav_bar_style_adaptive");
  },
  get expanded() {
    return t("settings_nav_bar_style_expanded");
  },
  get compact() {
    return t("settings_nav_bar_style_compact");
  },
  get classic() {
    return t("settings_nav_bar_style_classic");
  },
};

/** The desktop `NavBarStyleBottomSheet` offers Adaptive, Expanded and Compact (`isDesktop`). */
export const DESKTOP_NAV_BAR_STYLES: NavBarStyleKey[] = ["adaptive", "expanded", "compact"];
