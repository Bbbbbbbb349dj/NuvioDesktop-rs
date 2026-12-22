// Port of ArtworkBackdrop.kt / ArtworkBackdrop.desktop.kt / HeroArtwork.kt / HomeBackdrop.kt core rules.
export const ARTWORK_FADE_START = 0.58;
export const DOMINANT_BLEND_FRACTION = 0.42;
export const BACKDROP_SCRIM = "linear-gradient(to bottom, rgba(0,0,0,0.34) 0%, rgba(0,0,0,0.48) 55%, rgba(0,0,0,0.64) 100%)";
export const HERO_SCROLL_DOWN_SCALE_MULTIPLIER = 0.0001;
export const HERO_SCROLL_UP_SCALE_MULTIPLIER = 0.002;
export const HERO_SCROLL_MAX_SCALE = 1.3;
export const HERO_BACKGROUND_SCALE = 1.14;
export const HERO_BACKGROUND_PARALLAX = 0.38;
export const DESKTOP_HERO_BASE_WIDTH_FACTOR = 0.56;
export const DESKTOP_HERO_MIN_HEIGHT = 460;
export const DESKTOP_HERO_MAX_HEIGHT = 640;
export const STANDARD_DESKTOP_ASPECT = 16 / 9;
export const ULTRAWIDE_DESKTOP_ASPECT = 32 / 9;

export function ultrawideViewportProgress(widthDp: number, heightDp: number): number {
  if (heightDp <= 0) return 0;
  const ratio = widthDp / heightDp;
  return Math.min(1, Math.max(0, (ratio - STANDARD_DESKTOP_ASPECT) / (ULTRAWIDE_DESKTOP_ASPECT - STANDARD_DESKTOP_ASPECT)));
}

/**
 * LXV-06: the backdrop frame height on Linux, rounded down to whole device pixels. WebKitGTK
 * clips the 3D-transformed backdrop images to the frame rounded out to device pixels; when the
 * frame ends inside a pixel (window scale 2 times the desktop UI zoom) the images fill that row
 * past the fades and the mask, a thin bright line across the window under the rows. Other
 * platforms keep the height.
 */
export function snapToDevicePixelsOnLinux(px: number): number {
  if (typeof document === "undefined" || document.documentElement.dataset.platform !== "linux") return px;
  const ratio = typeof window === "undefined" ? 1 : window.devicePixelRatio;
  if (!Number.isFinite(ratio) || ratio <= 0) return px;
  return Math.floor(px * ratio + 1e-6) / ratio;
}

/** `CinematicBackground` (`HeroArtwork.kt:52-82`): top-58% clip only while at the list top. */
export function cinematicBackdropClipStyle(mode: string, atTop: boolean): string {
  return mode === "Cinematic" && atTop
    ? `clip-path: inset(${Math.round(ARTWORK_FADE_START * 100)}% 0 0 0)`
    : "clip-path: none";
}

/** `DesktopDetailBackdrop` (`DesktopDetailHero.kt:156-190`) frame sizing/fit decision. */
export function detailBackdropFrame(
  contentWidth: number,
  viewportHeight: number,
  cinematic: boolean,
): { width: number; fit: boolean } {
  const width = Math.max(0, contentWidth);
  const height = Math.max(1, viewportHeight);
  const aspect = width / height;
  const wideFrame = !cinematic && aspect > STANDARD_DESKTOP_ASPECT;
  const fit = wideFrame && aspect <= 24 / 9;
  const frameWidth = wideFrame
    ? Math.min(
        height * STANDARD_DESKTOP_ASPECT +
          Math.max(0, width - height * (24 / 9)),
        width,
      )
    : width;
  return { width: Math.round(frameWidth), fit };
}

/** `DesktopDetailHero.kt:156-195` Cinematic frame/artwork scroll state. */
export function detailCinematicScroll(
  scrollY: number,
  heroHeight: number,
  viewportHeight: number,
  contentWidth: number,
): {
  offset: number;
  motion: number;
  frameHeight: number;
  frameOpacity: number;
  artworkTranslateY: number;
  artworkScale: number;
} {
  const offset = Math.min(Math.max(scrollY, 0), Math.max(heroHeight, 0));
  const motion = 1 - ultrawideViewportProgress(contentWidth, viewportHeight);
  const frameHeight = Math.max(viewportHeight, heroHeight);
  const frameOpacity =
    viewportHeight > heroHeight ? 1 - heroScrollFade(offset, heroHeight) : 1;
  return {
    offset,
    motion,
    frameHeight,
    frameOpacity,
    artworkTranslateY: heroDesktopBackgroundScrollTranslationY(offset) * motion,
    artworkScale: 1 + (heroBackgroundScrollScale(offset) - 1) * motion,
  };
}

export function desktopHeroHeight(maxWidthDp: number, viewportHeightDp: number | null): number {
  const baseline = Math.min(DESKTOP_HERO_MAX_HEIGHT, Math.max(DESKTOP_HERO_MIN_HEIGHT, maxWidthDp * DESKTOP_HERO_BASE_WIDTH_FACTOR));
  if (viewportHeightDp === null) return baseline;
  const progress = ultrawideViewportProgress(maxWidthDp, viewportHeightDp);
  if (progress <= 0) return baseline;
  const ultrawideHeight = Math.max(baseline, viewportHeightDp);
  return baseline + (ultrawideHeight - baseline) * progress;
}

/** ArtworkBackdrop.kt featherArtwork: 17-stop quintic smootherstep DstIn gradient from 58% to 100%, alpha = 1 - progress. */
export function featherArtworkMask(stops = 17): string {
  const parts: string[] = [];
  for (let i = 0; i < stops; i++) {
    const t = i / (stops - 1);
    const progress = t * t * t * (t * (t * 6 - 15) + 10);
    const alpha = 1 - progress;
    const percent = (ARTWORK_FADE_START + (1 - ARTWORK_FADE_START) * t) * 100;
    parts.push(`rgba(0,0,0,${alpha.toFixed(4)}) ${percent.toFixed(4)}%`);
  }
  return `linear-gradient(to bottom, rgba(0,0,0,1) 0%, rgba(0,0,0,1) ${ARTWORK_FADE_START * 100}%, ${parts.join(", ")})`;
}

export type Rgb = { r: number; g: number; b: number };

export function modeUsesBackdrop(mode: string): boolean {
  return mode !== "Normal";
}

export function parseBackgroundMode(raw: string | null | undefined): "Normal" | "Cinematic" | "DominantColor" {
  const value = (raw ?? "").toLowerCase();
  if (value === "cinematic") return "Cinematic";
  if (value === "dominant_color" || value === "dominantcolor") return "DominantColor";
  return "Normal";
}

export function hexToRgb(hex: string): Rgb | null {
  const cleaned = hex.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?$/.test(cleaned)) return null;
  return { r: parseInt(cleaned.slice(0, 2), 16), g: parseInt(cleaned.slice(2, 4), 16), b: parseInt(cleaned.slice(4, 6), 16) };
}

export function cssRgb(color: Rgb): string {
  return `rgb(${Math.round(color.r)}, ${Math.round(color.g)}, ${Math.round(color.b)})`;
}

export function lerpRgb(from: Rgb, to: Rgb, progress: number): Rgb {
  const t = Math.min(1, Math.max(0, progress));
  return { r: from.r + (to.r - from.r) * t, g: from.g + (to.g - from.g) * t, b: from.b + (to.b - from.b) * t };
}

export function dominantBackdropBlendColor(dominant: Rgb, background: Rgb): Rgb {
  return lerpRgb(background, dominant, DOMINANT_BLEND_FRACTION);
}

export function homeBackdropColor(mode: string, from: Rgb | null, to: Rgb | null, progress: number, background: Rgb): Rgb {
  if (!modeUsesBackdrop(mode)) return background;
  const start = from ?? to ?? background;
  const end = to ?? start;
  const blended = start.r === end.r && start.g === end.g && start.b === end.b ? start : lerpRgb(start, end, progress);
  return dominantBackdropBlendColor(blended, background);
}

export function heroScrollOffset(firstVisibleIndex: number, firstVisibleOffset: number, heroHeightPx: number): number {
  return firstVisibleIndex > 0 ? heroHeightPx : firstVisibleOffset;
}

export function heroScrollFade(offsetPx: number, heroHeightPx: number): number {
  if (heroHeightPx <= 0) return 0;
  const progress = Math.min(1, Math.max(0, offsetPx / heroHeightPx));
  return progress * progress;
}

export function heroBackgroundScrollScale(scrollOffsetPx: number): number {
  const increase = scrollOffsetPx < 0 ? Math.abs(scrollOffsetPx) * HERO_SCROLL_UP_SCALE_MULTIPLIER : scrollOffsetPx * HERO_SCROLL_DOWN_SCALE_MULTIPLIER;
  return Math.min(1 + increase, HERO_SCROLL_MAX_SCALE);
}

export function heroDesktopBackgroundScrollTranslationY(scrollOffsetPx: number): number {
  return scrollOffsetPx * HERO_BACKGROUND_PARALLAX;
}

/** Port of sampleArtwork scaling (sqrt(12_544 / w / h), max 1). */
export function artworkSampleSize(width: number, height: number): { width: number; height: number } {
  const scale = Math.min(1, Math.sqrt(12544 / Math.max(1, width) / Math.max(1, height)));
  return { width: Math.max(1, Math.ceil(width * scale)), height: Math.max(1, Math.ceil(height * scale)) };
}

/** Port of ArtworkBackdrop.desktop.kt blurBackdropPixels: 3 separable box passes, radius max(2, min/12). */
export function blurBackdropPixels(pixels: Uint8ClampedArray, width: number, height: number): void {
  if (width <= 0 || height <= 0 || pixels.length !== width * height * 4) return;
  const scratch = new Uint8ClampedArray(pixels.length);
  const radius = Math.max(2, Math.floor(Math.min(width, height) / 12));
  const count = radius * 2 + 1;
  const pass = (source: Uint8ClampedArray, target: Uint8ClampedArray, horizontal: boolean) => {
    const length = horizontal ? width : height;
    const lines = horizontal ? height : width;
    for (let line = 0; line < lines; line++) {
      const start = horizontal ? line * width : line;
      let r = 0, g = 0, b = 0, a = 0;
      const idx = (pos: number) => {
        const clamped = Math.min(length - 1, Math.max(0, pos));
        return (start + (horizontal ? clamped : clamped * width)) * 4;
      };
      for (let offset = -radius; offset <= radius; offset++) {
        const i = idx(offset);
        r += source[i]; g += source[i + 1]; b += source[i + 2]; a += source[i + 3];
      }
      for (let pos = 0; pos < length; pos++) {
        const targetIdx = (start + (horizontal ? pos : pos * width)) * 4;
        target[targetIdx] = r / count;
        target[targetIdx + 1] = g / count;
        target[targetIdx + 2] = b / count;
        target[targetIdx + 3] = a / count;
        const leave = idx(pos - radius);
        const enter = idx(pos + radius + 1);
        r += source[enter] - source[leave];
        g += source[enter + 1] - source[leave + 1];
        b += source[enter + 2] - source[leave + 2];
        a += source[enter + 3] - source[leave + 3];
      }
    }
  };
  for (let passIndex = 0; passIndex < 3; passIndex++) {
    pass(pixels, scratch, true);
    pass(scratch, pixels, false);
  }
}
