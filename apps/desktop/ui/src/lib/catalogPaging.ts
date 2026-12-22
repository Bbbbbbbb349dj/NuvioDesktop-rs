import type { MetaPreview } from "./api";

// `CatalogData.kt`: page size, duplicate-page handling and item merging.

export const CATALOG_PAGE_SIZE = 100;
const DUPLICATE_CATALOG_PAGE_ADVANCE_LIMIT = 3;

/** `MetaPreview.stableKey`. */
export function stableKey(item: MetaPreview): string {
  return `${item.type}:${item.id}`;
}

/** `fetchCatalogPage`'s `nextSkip`: the skip after this page, when it had entries. */
export function pageNextSkip(requestedSkip: number, rawItemCount: number): number | null {
  return rawItemCount > 0 ? requestedSkip + rawItemCount : null;
}

export interface CatalogPaginationState {
  nextSkip: number | null;
  consecutiveDuplicatePages: number;
}

/** `nextCatalogPaginationState`. */
export function nextCatalogPaginationState(args: {
  supportsPagination: boolean;
  requestedSkip: number;
  rawItemCount: number;
  nextSkip: number | null;
  loadedNewItems: boolean;
  consecutiveDuplicatePages: number;
}): CatalogPaginationState {
  const { supportsPagination, requestedSkip, rawItemCount, nextSkip, loadedNewItems } = args;
  if (!supportsPagination || rawItemCount <= 0 || nextSkip === null) {
    return { nextSkip: null, consecutiveDuplicatePages: 0 };
  }
  if (loadedNewItems) return { nextSkip, consecutiveDuplicatePages: 0 };
  const duplicatePages = args.consecutiveDuplicatePages + 1;
  const advancedSkip = nextSkip > requestedSkip ? nextSkip : requestedSkip + Math.max(1, rawItemCount);
  return duplicatePages < DUPLICATE_CATALOG_PAGE_ADVANCE_LIMIT && advancedSkip > requestedSkip
    ? { nextSkip: advancedSkip, consecutiveDuplicatePages: duplicatePages }
    : { nextSkip: null, consecutiveDuplicatePages: duplicatePages };
}

/** `mergeCatalogItems`: appends the unseen items. */
export function mergeCatalogItems(existing: MetaPreview[], incoming: MetaPreview[]): MetaPreview[] {
  if (incoming.length === 0) return existing;
  const seen = new Set(existing.map(stableKey));
  const merged = [...existing];
  for (const item of incoming) {
    const key = stableKey(item);
    if (!seen.has(key)) {
      seen.add(key);
      merged.push(item);
    }
  }
  return merged;
}

/** `dedupeCatalogItems`. */
export function dedupeCatalogItems(items: MetaPreview[]): MetaPreview[] {
  return mergeCatalogItems([], items);
}
