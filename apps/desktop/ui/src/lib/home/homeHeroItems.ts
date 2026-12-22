// Home hero items (`HomeRepository.kt` at 9419c682c): the catalog hero sources, the collection
// fallback and Kotlin's seeded shuffle, so the same catalogs give the same banner order.

/** `HOME_HERO_ITEM_LIMIT`. */
export const HOME_HERO_ITEM_LIMIT = 8;
/** `HOME_COLLECTION_HERO_SOURCE_LIMIT`: folder sources asked for the collection fallback. */
export const HOME_COLLECTION_HERO_SOURCE_LIMIT = 6;
/** `HOME_COLLECTION_HERO_SOURCE_ITEM_LIMIT`: items kept from each of them. */
export const HOME_COLLECTION_HERO_SOURCE_ITEM_LIMIT = 8;

/** `String.hashCode()` on the JVM: `s[0]·31^(n−1) + … + s[n−1]` in 32-bit integers. */
export function kotlinStringHashCode(value: string): number {
  let hash = 0;
  for (let index = 0; index < value.length; index++) {
    hash = (Math.imul(hash, 31) + value.charCodeAt(index)) | 0;
  }
  return hash;
}

/** `Int.absoluteValue` (`Int.MIN_VALUE` stays negative). */
export function kotlinAbs(value: number): number {
  return value < 0 ? -value | 0 : value | 0;
}

/** `kotlin.random.Random(seed: Int)`: the stdlib `XorWowRandom`. */
export class KotlinRandom {
  private x: number;
  private y: number;
  private z = 0;
  private w = 0;
  private v: number;
  private addend: number;

  constructor(seed: number) {
    const seed1 = seed | 0;
    const seed2 = seed1 >> 31;
    this.x = seed1;
    this.y = seed2;
    this.v = ~seed1;
    this.addend = (seed1 << 10) ^ (seed2 >>> 4);
    for (let index = 0; index < 64; index++) this.nextInt();
  }

  nextInt(): number {
    let t = this.x;
    t ^= t >>> 2;
    this.x = this.y;
    this.y = this.z;
    this.z = this.w;
    const v0 = this.v;
    this.w = v0;
    t = t ^ (t << 1) ^ v0 ^ (v0 << 4);
    this.v = t | 0;
    this.addend = (this.addend + 362437) | 0;
    return (t + this.addend) | 0;
  }

  /** `Random.nextInt(until)` for `until > 0`. */
  nextIntUntil(until: number): number {
    const n = until | 0;
    if ((n & -n) === n) {
      const bitCount = 31 - Math.clz32(n);
      // `takeUpperBits(bitCount)`.
      return bitCount === 0 ? 0 : (this.nextInt() >>> (32 - bitCount)) & (-bitCount >> 31);
    }
    let bits: number;
    let value: number;
    do {
      bits = this.nextInt() >>> 1;
      value = bits % n;
    } while (((bits - value + (n - 1)) | 0) < 0);
    return value;
  }
}

/** `Iterable.shuffled(random)`: Fisher–Yates from the last index down. */
export function kotlinShuffled<T>(items: readonly T[], random: KotlinRandom): T[] {
  const result = [...items];
  for (let index = result.length - 1; index >= 1; index--) {
    const swap = random.nextIntUntil(index + 1);
    const held = result[swap];
    result[swap] = result[index];
    result[index] = held;
  }
  return result;
}

const stableKey = (item: { type: string; id: string }) => `${item.type}:${item.id}`;

function distinctByStableKey<T extends { type: string; id: string }>(items: T[]): T[] {
  const seen = new Set<string>();
  return items.filter((item) => {
    const key = stableKey(item);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/**
 * `catalogHeroItems`: the items of every loaded definition whose `heroSourceEnabled` is not off,
 * rows shown or not, in definition order, without duplicates, shuffled with
 * `Random(|requestKey.hashCode()| + 1)` and cut to eight.
 */
export function catalogHeroItems<T extends { type: string; id: string }>(
  sectionsInDefinitionOrder: T[][],
  requestKey: string | null,
): T[] {
  const random = new KotlinRandom(
    (kotlinAbs(requestKey === null ? 0 : kotlinStringHashCode(requestKey)) + 1) | 0,
  );
  return kotlinShuffled(distinctByStableKey(sectionsInDefinitionOrder.flat()), random).slice(
    0,
    HOME_HERO_ITEM_LIMIT,
  );
}

/** `roundRobinCollectionHeroItems`: one item of each non-empty source in turn, up to 48. */
export function roundRobinCollectionHeroItems<T>(sourceResults: T[][]): T[] {
  const sources = sourceResults.filter((items) => items.length > 0);
  const merged: T[] = [];
  const limit = HOME_COLLECTION_HERO_SOURCE_LIMIT * HOME_COLLECTION_HERO_SOURCE_ITEM_LIMIT;
  for (let index = 0; merged.length < limit; index++) {
    let added = false;
    for (const items of sources) {
      if (index < items.length) {
        merged.push(items[index]);
        added = true;
      }
    }
    if (!added) break;
  }
  return merged;
}

/**
 * `cachedCollectionHeroItems`: the round-robin merge, without duplicates, shuffled with
 * `Random(|collectionRequestKey.hashCode()| + 7)` and cut to eight.
 */
export function collectionHeroItems<T extends { type: string; id: string }>(
  sourceResults: T[][],
  collectionRequestKey: string,
): T[] {
  const random = new KotlinRandom((kotlinAbs(kotlinStringHashCode(collectionRequestKey)) + 7) | 0);
  return kotlinShuffled(distinctByStableKey(roundRobinCollectionHeroItems(sourceResults)), random).slice(
    0,
    HOME_HERO_ITEM_LIMIT,
  );
}
