import { invoke } from "@tauri-apps/api/core";
import { artworkSampleSize, cssRgb, dominantBackdropBlendColor, hexToRgb, type Rgb } from "./home/homeBackdrop";

const TMDB_W1280_IMAGE_PREFIX = "https://image.tmdb.org/t/p/w1280/";
const TMDB_ORIGINAL_IMAGE_PREFIX = "https://image.tmdb.org/t/p/original/";

/** `originalTmdbImageUrl`: TMDB `w1280` artwork is requested at its original size. */
export function originalTmdbImageUrl(imageUrl: string | null | undefined): string | null {
  if (!imageUrl) return null;
  if (!imageUrl.startsWith(TMDB_W1280_IMAGE_PREFIX)) return imageUrl;
  return TMDB_ORIGINAL_IMAGE_PREFIX + imageUrl.slice(TMDB_W1280_IMAGE_PREFIX.length);
}

/** The theme background (`colorScheme.background`) as the CSS hex the theme set. */
export function themeBackground(): string {
  return getComputedStyle(document.documentElement).getPropertyValue("--nuvio-bg").trim() || "#000000";
}

/** Sample the same decoded image as the hero (ArtworkBackdrop.desktop.kt:17-34).
 * Skia nearest picks the preceding pixel on an exact tie. A tiny positive destination
 * translation keeps Chromium's float rounding from flipping those ties halfway across
 * the scanline, e.g. columns 82, 87, ... of a 1920 to 150 reduction. */
export async function sampleArtwork(image: HTMLImageElement) {
  await image.decode();
  const { width, height } = artworkSampleSize(image.naturalWidth, image.naturalHeight);
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Cannot sample artwork");
  const tieBias = 1 / 16384;
  context.imageSmoothingEnabled = false;
  context.drawImage(image, tieBias, tieBias, width, height);
  const pixels = context.getImageData(0, 0, width, height);
  const argb = await invoke<number | null>("artwork_dominant_swatch", new Uint8Array(pixels.data.buffer));
  const dominant: Rgb | null = argb == null ? null : {
    r: (argb >>> 16) & 255, g: (argb >>> 8) & 255, b: argb & 255,
  };
  return { dominant, pixels, context };
}

/** The colours `MetaDetailsScreen` derives from a backdrop, as CSS colours. */
export interface DominantBackdrop {
  /** `dominantBackdropBlendColor(dominant, colorScheme.background)`: the swatch 42 % over the background. */
  backdrop: string;
  /** The dominant swatch itself (`extractedDominantColor`). */
  dominant: string;
}

/**
 * The kmpalette dominant swatch of the artwork at `url` and its blend over the theme background.
 * Both are the background when the image has no usable swatch; `null` when it cannot be loaded.
 */
export async function dominantBackdropColors(url: string, image?: HTMLImageElement): Promise<DominantBackdrop | null> {
  const background = themeBackground();
  const rgb = hexToRgb(background);
  if (image && rgb) {
    try {
      const { dominant } = await sampleArtwork(image);
      if (!dominant) return { backdrop: background, dominant: background };
      return {
        backdrop: cssRgb(dominantBackdropBlendColor(dominant, rgb)),
        dominant: "#" + [dominant.r, dominant.g, dominant.b].map((n) => n.toString(16).padStart(2, "0")).join(""),
      };
    } catch {
      // Keep the native decoder for unreadable canvases and callers without a rendered image.
    }
  }
  try {
    return await invoke<DominantBackdrop>("image_dominant_backdrop_color", {
      url,
      background,
    });
  } catch (failure) {
    console.warn("dominant colour failed", failure);
    return null;
  }
}

/** `dominantBackdropBlendColor(dominantColorState.color, colorScheme.background)` for `url`. */
export async function dominantBackdropColor(url: string): Promise<string | null> {
  return (await dominantBackdropColors(url))?.backdrop ?? null;
}
