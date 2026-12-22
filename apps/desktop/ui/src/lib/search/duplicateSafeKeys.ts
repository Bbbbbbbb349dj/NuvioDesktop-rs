// `DuplicateSafeLazyKeys.kt`: list keys that stay unique when two entries share a key, such as
// the same addon installed twice with two configurations (same manifest id, so the same
// search-section and Discover-catalog keys).

export interface DuplicateSafeEntry<T> {
  value: T;
  key: string;
}

/** `withDuplicateSafeLazyKeys`: the base key when unique, else `key#occurrence` (0-based). */
export function withDuplicateSafeKeys<T>(
  list: readonly T[],
  key: (entry: T) => string,
): DuplicateSafeEntry<T>[] {
  const counts = new Map<string, number>();
  for (const entry of list) {
    const base = key(entry);
    counts.set(base, (counts.get(base) ?? 0) + 1);
  }
  const occurrences = new Map<string, number>();
  return list.map((entry) => {
    const base = key(entry);
    if (counts.get(base) === 1) return { value: entry, key: base };
    const occurrence = occurrences.get(base) ?? 0;
    occurrences.set(base, occurrence + 1);
    return { value: entry, key: `${base}#${occurrence}` };
  });
}
