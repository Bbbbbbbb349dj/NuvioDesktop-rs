import { invoke } from "@tauri-apps/api/core";
import { t } from "./i18n.svelte";

/** `SubtitleAppearance` (`subtitle_style.rs`). */
export interface SubtitleStyleAppearance {
  fontId: string;
  backgroundRadius: number;
  shadowEnabled: boolean;
  shadowOpacity: number;
  shadowSize: number;
  customizeAss: boolean;
}

/** `SubtitleStyleState` without the subtitle flags; colors are `#AARRGGBB`. */
export interface SubtitleStyleState {
  textColor: string;
  backgroundColor: string;
  outlineColor: string;
  outlineEnabled: boolean;
  outlineWidth: number;
  bold: boolean;
  fontSizeSp: number;
  bottomOffset: number;
  appearance: SubtitleStyleAppearance;
}

export interface SubtitleRenderingSettings {
  style: SubtitleStyleState;
  useLibass: boolean;
  showLibass: boolean;
}

export interface SubtitleFontEntry {
  id: string;
  name: string;
}

/** `subtitleFontSizeRangeSp` (desktop), `subtitleOutlineWidthRange`. */
export const SUBTITLE_FONT_SIZE_RANGE = [6, 40] as const;
export const SUBTITLE_OUTLINE_WIDTH_RANGE = [1, 5] as const;
/** `BuiltInSubtitleFonts`. */
export const BUILT_IN_SUBTITLE_FONTS = ["default", "sans", "serif", "mono"] as const;
/** `SubtitleColorSwatches + Color.Black` (`SubtitleAppearanceSettings.kt:183`). */
export const SUBTITLE_COLOR_OPTIONS = [
  "#FFFFFFFF",
  "#FFFFD700",
  "#FF00E5FF",
  "#FFFF5C5C",
  "#FF00FF88",
  "#FF9B59B6",
  "#FFF97316",
  "#FF22C55E",
  "#FF3B82F6",
  "#FF000000",
  "#FF000000",
] as const;

export function subtitleRenderingGet(): Promise<SubtitleRenderingSettings> {
  return invoke("subtitle_rendering_get");
}

/** `PlayerSettingsRepository.setSubtitleStyle`. */
export function subtitleStyleSet(style: SubtitleStyleState): Promise<SubtitleRenderingSettings> {
  return invoke("subtitle_style_set", { style });
}

export function subtitleUseLibassSet(enabled: boolean): Promise<SubtitleRenderingSettings> {
  return invoke("subtitle_use_libass_set", { enabled });
}

export function subtitleFontsList(): Promise<SubtitleFontEntry[]> {
  return invoke("subtitle_fonts_list");
}

/** The picker and `SubtitleFonts.import`: the new font id, or null when cancelled. */
export function subtitleFontImport(): Promise<string | null> {
  return invoke("subtitle_font_import");
}

export function subtitleFontRemove(id: string): Promise<void> {
  return invoke("subtitle_font_remove", { id });
}

/** The alpha of a `#AARRGGBB` color, 0..1. */
export function colorAlpha(color: string): number {
  const alpha = Number.parseInt(color.slice(1, 3), 16);
  return Number.isFinite(alpha) ? alpha / 255 : 1;
}

/** `color.copy(alpha = alpha)` for a `#AARRGGBB` color. */
export function withAlpha(color: string, alpha: number): string {
  const byte = Math.round(Math.min(1, Math.max(0, alpha)) * 255);
  return `#${byte.toString(16).padStart(2, "0").toUpperCase()}${color.slice(3)}`;
}

/** A `#AARRGGBB` color as CSS, with `alphaScale` applied. */
export function cssColor(color: string, alphaScale = 1): string {
  const rgb = color.slice(3);
  const red = Number.parseInt(rgb.slice(0, 2), 16);
  const green = Number.parseInt(rgb.slice(2, 4), 16);
  const blue = Number.parseInt(rgb.slice(4, 6), 16);
  return `rgb(${red} ${green} ${blue} / ${colorAlpha(color) * alphaScale})`;
}

/** `subtitleColorLabel`. */
export function subtitleColorLabel(color: string): string {
  return colorAlpha(color) === 0 ? t("settings_playback_subtitle_color_transparent") : color;
}

/** `subtitleFontLabel`. */
export function subtitleFontLabel(id: string, fonts: SubtitleFontEntry[]): string {
  switch (id) {
    case "sans":
      return t("subtitle_font_sans");
    case "serif":
      return t("subtitle_font_serif");
    case "mono":
      return t("subtitle_font_mono");
    case "default":
      return t("subtitle_font_default");
    default:
      return fonts.find((font) => font.id === id)?.name ?? t("subtitle_font_default");
  }
}

const loadedFonts = new Map<string, Promise<boolean>>();

/** Loads an imported font into the page (`rememberSubtitleFontFamily`); false when unavailable. */
function loadImportedFont(id: string): Promise<boolean> {
  let pending = loadedFonts.get(id);
  if (!pending) {
    pending = invoke<ArrayBuffer>("subtitle_font_file", { id })
      .then(async (bytes) => {
        const face = new FontFace(`nuvio-subtitle-${id}`, bytes);
        await face.load();
        document.fonts.add(face);
        return true;
      })
      .catch(() => {
        loadedFonts.delete(id);
        return false;
      });
    loadedFonts.set(id, pending);
  }
  return pending;
}

/** The CSS font family of a subtitle font id (`rememberSubtitleFontFamily`; on desktop
 * `defaultFamily()` is SansSerif, also for a font that is not on this device). */
export async function subtitleFontFamily(id: string): Promise<string> {
  switch (id) {
    case "serif":
      return "serif";
    case "mono":
      return "monospace";
    case "default":
    case "sans":
      return "sans-serif";
    default:
      return (await loadImportedFont(id)) ? `"nuvio-subtitle-${id}"` : "sans-serif";
  }
}
