import type { MetaExternalRating } from "../api";

/** The densities of the rating logos (`drawable-mdpi` … `drawable-xxxhdpi`). */
const LOGO_DENSITIES = ["1.5x", "2x", "3x", "4x"];

/** `src` and `srcset` of a rating logo (`Res.drawable.rating_*`): the file of the screen density. */
export function ratingLogo(name: string): { src: string; srcset: string } {
  const src = `/images/${name}.png`;
  const denser = LOGO_DENSITIES.map((density) => `/images/${name}@${density}.png ${density}`);
  return { src, srcset: [`${src} 1x`, ...denser].join(", ") };
}

/** `orderRatingsForDisplay` (`MdbListSettings.kt`): the ratings in the user's provider order, then
 *  the ones it does not name. */
export function orderRatingsForDisplay(
  ratings: MetaExternalRating[],
  order: string[] = [],
  maxItems = Number.POSITIVE_INFINITY,
): MetaExternalRating[] {
  if (ratings.length === 0 || maxItems <= 0) return [];
  if (order.length === 0) return ratings.slice(0, maxItems);
  const bySource = new Map(ratings.map((rating) => [rating.source, rating]));
  const seen = new Set<string>();
  const ordered: MetaExternalRating[] = [];
  for (const source of order) {
    const rating = bySource.get(source);
    if (rating && !seen.has(source)) {
      seen.add(source);
      ordered.push(rating);
    }
  }
  for (const rating of ratings) {
    if (!seen.has(rating.source)) {
      seen.add(rating.source);
      ordered.push(rating);
    }
  }
  return ordered.slice(0, maxItems);
}
