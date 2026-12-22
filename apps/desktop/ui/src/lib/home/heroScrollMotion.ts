// Hero backdrop motion while Home scrolls (`HeroArtwork.kt`, `HomeHeroSection.kt:325-345, 785-842`
// at 9419c682c).

/** `DESKTOP_HERO_SCROLL_PARALLAX`. */
const DESKTOP_HERO_SCROLL_PARALLAX = 0.38;
/** `HERO_SCROLL_DOWN_SCALE_MULTIPLIER`. */
const HERO_SCROLL_DOWN_SCALE_MULTIPLIER = 0.0001;
/** `HERO_SCROLL_UP_SCALE_MULTIPLIER`. */
const HERO_SCROLL_UP_SCALE_MULTIPLIER = 0.002;
/** `HERO_SCROLL_MAX_SCALE`. */
const HERO_SCROLL_MAX_SCALE = 1.3;

/** `heroScrollFade`: the squared scroll progress over the hero height. */
export function heroScrollFade(offsetPx: number, heroHeightPx: number): number {
  if (heroHeightPx <= 0) return 0;
  const progress = Math.min(Math.max(offsetPx / heroHeightPx, 0), 1);
  return progress * progress;
}

/** `heroBackgroundScrollScale`. */
export function heroBackgroundScrollScale(scrollOffsetPx: number): number {
  const increase =
    scrollOffsetPx < 0
      ? Math.abs(scrollOffsetPx) * HERO_SCROLL_UP_SCALE_MULTIPLIER
      : scrollOffsetPx * HERO_SCROLL_DOWN_SCALE_MULTIPLIER;
  return Math.min(1 + increase, HERO_SCROLL_MAX_SCALE);
}

/** `heroDesktopBackgroundScrollTranslationY`. */
export function heroDesktopBackgroundScrollTranslationY(scrollOffsetPx: number): number {
  return scrollOffsetPx * DESKTOP_HERO_SCROLL_PARALLAX;
}

/**
 * The desktop frame's backdrop motion for a scroll offset: the images move down by 0.38 × the
 * offset and grow by 0.0001 per pixel, both scaled by `backgroundMotionStrength` (1 − ultrawide
 * progress); `fade` is the background-coloured cover (or, in the Cinematic mode, the artwork's
 * lost opacity), only when the backdrop is taller than the hero.
 */
export function heroBackdropScrollMotion(
  scrollOffsetPx: number,
  heroHeightPx: number,
  backdropHeightPx: number,
  ultrawideProgress: number,
): { translateY: number; scale: number; fade: number } {
  const strength = 1 - ultrawideProgress;
  return {
    translateY: heroDesktopBackgroundScrollTranslationY(scrollOffsetPx) * strength,
    scale: 1 + (heroBackgroundScrollScale(scrollOffsetPx) - 1) * strength,
    fade: backdropHeightPx <= heroHeightPx ? 0 : heroScrollFade(scrollOffsetPx, heroHeightPx),
  };
}
