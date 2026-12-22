/** `HERO_SWIPE_THRESHOLD_FRACTION` and `HERO_SWIPE_VELOCITY_THRESHOLD` (`HomeHeroSection.kt`). */
const HERO_SWIPE_THRESHOLD_FRACTION = 0.16;
const HERO_SWIPE_VELOCITY_THRESHOLD = 300;

/**
 * `resolveHeroTargetPage` (`HomeHeroSection.kt:1469-1487`): the page a released drag goes to. A
 * drag of 16 % of the width or a release faster than 300 px/s turns the page, in the direction of
 * the whole movement. The pages here have no first or last one (`HomeView` wraps them).
 */
export function resolveHeroTargetPage(startPage: number, totalDx: number, velocityX: number, widthPx: number): number {
  const thresholdPassed =
    Math.abs(totalDx) > widthPx * HERO_SWIPE_THRESHOLD_FRACTION || Math.abs(velocityX) > HERO_SWIPE_VELOCITY_THRESHOLD;
  if (!thresholdPassed || totalDx === 0) return startPage;
  return totalDx > 0 ? startPage - 1 : startPage + 1;
}
