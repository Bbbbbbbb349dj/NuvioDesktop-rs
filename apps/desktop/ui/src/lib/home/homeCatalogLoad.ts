// Home catalog loading order and concurrency (`HomeRepository.kt` at 9419c682c).

/** `HOME_CATALOG_FETCH_BATCH_SIZE`: catalogs loading at the same time. */
export const HOME_CATALOG_FETCH_BATCH_SIZE = 4;

export interface HomeCatalogPriorityPreference {
  enabled: boolean;
  heroSourceEnabled: boolean;
  order: number;
}

/**
 * `prioritizeDefinitions`: definitions sorted by their stored order (unknown last), then the ones
 * shown as rows or used as hero sources first, the rest after.
 */
export function prioritizeHomeDefinitions<T extends { key: string }>(
  definitions: T[],
  preferences: Map<string, HomeCatalogPriorityPreference>,
  heroEnabled: boolean,
): T[] {
  const ordered = definitions
    .map((definition, index) => ({ definition, index }))
    .sort((left, right) => {
      const a = preferences.get(left.definition.key)?.order ?? Number.MAX_SAFE_INTEGER;
      const b = preferences.get(right.definition.key)?.order ?? Number.MAX_SAFE_INTEGER;
      return a - b || left.index - right.index;
    })
    .map((entry) => entry.definition);
  const priority: T[] = [];
  const remainder: T[] = [];
  for (const definition of ordered) {
    const preference = preferences.get(definition.key);
    const first =
      preference === undefined ||
      preference.enabled ||
      (heroEnabled && preference.heroSourceEnabled);
    (first ? priority : remainder).push(definition);
  }
  return [...priority, ...remainder];
}

/**
 * Runs `run` for every item with at most `slots` running at once, in order: a slot goes to the
 * next item as soon as its own one finishes (`Semaphore(HOME_CATALOG_FETCH_BATCH_SIZE)`).
 */
export async function forEachWithSlots<T>(
  items: T[],
  slots: number,
  run: (item: T, index: number) => Promise<void>,
): Promise<void> {
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const index = next++;
      await run(items[index], index);
    }
  };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(slots, items.length)) }, worker));
}

/** `HOME_CATALOG_PUBLISH_INTERVAL`: after the first rows, publish every 4 × 2 finished catalogs. */
export const HOME_CATALOG_PUBLISH_INTERVAL = 2;

/**
 * The publish rule of `HomeRepository.refresh`: the first rows once all of them answered, then
 * every `HOME_CATALOG_FETCH_BATCH_SIZE * HOME_CATALOG_PUBLISH_INTERVAL` answers, and once more as
 * soon as every hero source answered.
 */
export function shouldPublishHomeRows(state: {
  firstRowsReady: boolean;
  firstRowsPublished: boolean;
  finishedSincePublish: number;
  heroSourcesResolved: boolean;
  heroSourcesPublished: boolean;
}): boolean {
  return (
    (state.firstRowsReady && !state.firstRowsPublished) ||
    (state.firstRowsPublished &&
      state.finishedSincePublish >= HOME_CATALOG_FETCH_BATCH_SIZE * HOME_CATALOG_PUBLISH_INTERVAL) ||
    (state.firstRowsReady && state.heroSourcesResolved && !state.heroSourcesPublished)
  );
}

interface SignatureExtra {
  name: string;
  isRequired: boolean;
  options: string[];
  optionsLimit: number | null;
  defaultValue?: string | null;
}
interface SignatureCatalog {
  type: string;
  id: string;
  name: string;
  extra: SignatureExtra[];
  extraRequired?: string[];
  showInHome?: boolean | null;
}
interface SignatureManifest {
  id: string;
  name: string;
  version: string;
  description: string | null;
  logoUrl: string | null;
  transportUrl: string;
  types: string[];
  idPrefixes: string[];
  resources: { name: string; types: string[]; idPrefixes: string[] }[];
  behaviorHints: { configurable: boolean; configurationRequired: boolean; adult: boolean; p2p: boolean };
}

const MASK_64 = (1n << 64n) - 1n;

/** `AddonCatalog.supportsPagination`: a `skip` extra in either manifest form, any case. */
export function catalogSupportsPagination(catalog: {
  extra: { name: string }[];
  extraRequired?: string[];
}): boolean {
  const skip = (name: string) => name.trim().toLowerCase() === "skip";
  return catalog.extra.some((extra) => skip(extra.name)) || (catalog.extraRequired ?? []).some(skip);
}

/**
 * `buildHomeCatalogDescriptorSignature` (`CatalogDescriptorSignature`): a 64-bit FNV-style hash of
 * what changes the fetched row, printed as unsigned hex.
 */
export function homeCatalogDescriptorSignature(
  manifestUrl: string,
  manifest: SignatureManifest,
  catalog: SignatureCatalog,
): string {
  // -3750763034362895579 as an unsigned 64-bit value.
  let hash = BigInt.asUintN(64, -3750763034362895579n);
  const mix = (value: number) => {
    hash = ((hash ^ BigInt.asUintN(64, BigInt(value | 0))) * 1099511628211n) & MASK_64;
  };
  const addText = (value: string | null | undefined) => {
    const text = value ?? "";
    mix(text.length);
    for (let index = 0; index < text.length; index++) mix(text.charCodeAt(index));
  };
  const addBool = (value: boolean) => mix(value ? 1 : 0);
  const addInt = (value: number | null | undefined) => mix(value ?? -2147483648);
  addText(manifestUrl);
  addText(manifest.id);
  addText(manifest.name);
  addText(manifest.version);
  addText(manifest.description);
  addText(manifest.logoUrl);
  addText(manifest.transportUrl);
  manifest.types.forEach(addText);
  manifest.idPrefixes.forEach(addText);
  for (const resource of manifest.resources) {
    addText(resource.name);
    resource.types.forEach(addText);
    resource.idPrefixes.forEach(addText);
  }
  addBool(manifest.behaviorHints.configurable);
  addBool(manifest.behaviorHints.configurationRequired);
  addBool(manifest.behaviorHints.adult);
  addBool(manifest.behaviorHints.p2p);
  addText(catalog.type);
  addText(catalog.id);
  addText(catalog.name);
  addBool(catalogSupportsPagination(catalog));
  for (const extra of catalog.extra) {
    addText(extra.name);
    addBool(extra.isRequired);
    extra.options.forEach(addText);
    addInt(extra.optionsLimit);
    addText(extra.defaultValue);
  }
  (catalog.extraRequired ?? []).forEach(addText);
  addInt(catalog.showInHome === null || catalog.showInHome === undefined ? null : catalog.showInHome ? 1 : 0);
  return hash.toString(16);
}

/** `HomeCatalogDefinition.cacheKey`. */
export function homeCatalogCacheKey(key: string, descriptorSignature: string): string {
  return `${key}|${descriptorSignature}`;
}

/** `requestKey`: the sorted cache keys, so a reordered addon list loads nothing again. */
export function homeCatalogRequestKey(cacheKeys: string[]): string {
  return [...cacheKeys].sort().join("|");
}

/** `HomeCatalogBaselinePreviewLimit` and `HomeCatalogItemSpacingDp`. */
const HOME_CATALOG_BASELINE_PREVIEW_LIMIT = 18;
const HOME_CATALOG_ITEM_SPACING = 10;

/**
 * `homeCatalogPreviewLimitForWidth` (desktop sizing): the posters that fit in the row, at least 18.
 */
export function homeCatalogPreviewLimitForWidth(
  maxWidth: number,
  sectionPadding: number,
  basePosterWidthDp: number,
  useLandscapeMode: boolean,
): number {
  const base = Math.round(basePosterWidthDp * 1.4);
  const posterWidth = useLandscapeMode ? base * (180 / 110) : base;
  const available = Math.max(0, maxWidth - sectionPadding * 2);
  const visible = Math.ceil((available + HOME_CATALOG_ITEM_SPACING) / (posterWidth + HOME_CATALOG_ITEM_SPACING));
  return Math.max(HOME_CATALOG_BASELINE_PREVIEW_LIMIT, visible);
}

/** `HomeCatalogSection.canOpenCatalog`. */
export function canOpenHomeCatalog(
  availableItemCount: number,
  hasMore: boolean,
  previewLimit: number,
): boolean {
  return availableItemCount > previewLimit || hasMore;
}

/** `DESKTOP_HOME_ROW_ITEM_LIMIT`: a desktop Home row shows at most 64 items. */
export const DESKTOP_HOME_ROW_ITEM_LIMIT = 64;
/** `DESKTOP_HOME_ROW_MAX_PAGES`: from at most four catalog pages. */
export const DESKTOP_HOME_ROW_MAX_PAGES = 4;

interface RowItem {
  type: string;
  id: string;
}

/** A loaded Home row: `HomeCatalogSection.items`, `availableItemCount` and `hasMore`. */
export interface HomeRowSection<T extends RowItem = RowItem> {
  items: T[];
  availableItemCount: number;
  hasMore: boolean;
}

/** `DesktopRowContinuation`: where a row continues after the pages loaded so far. */
export interface DesktopRowContinuation {
  nextSkip: number;
  rawItemCount: number;
  pagesFetched: number;
}

/** `desktopRowContinuation`: how to continue a row after its first page, or null. */
export function desktopRowContinuation(
  supportsPagination: boolean,
  firstPage: { rawItemCount: number; nextSkip: number | null },
  itemCount: number,
): DesktopRowContinuation | null {
  const nextSkip = firstPage.nextSkip;
  if (!supportsPagination || nextSkip === null || itemCount >= DESKTOP_HOME_ROW_ITEM_LIMIT) return null;
  return { nextSkip, rawItemCount: firstPage.rawItemCount, pagesFetched: 1 };
}

const rowStableKey = (item: RowItem) => `${item.type}:${item.id}`;

/** `mergeCatalogItems`: appends the unseen items. */
function mergeRowItems<T extends RowItem>(existing: T[], incoming: T[]): T[] {
  if (incoming.length === 0) return existing;
  const seen = new Set(existing.map(rowStableKey));
  const merged = [...existing];
  for (const item of incoming) {
    const key = rowStableKey(item);
    if (!seen.has(key)) {
      seen.add(key);
      merged.push(item);
    }
  }
  return merged;
}

/**
 * `fetchDesktopRowRest`: the pages after the first one, until the row holds 64 items, has four
 * pages or the catalog ends. `fetchPage(skip, maxItems)` returns the page cut to `maxItems`.
 */
export async function fetchDesktopRowRest<T extends RowItem>(
  continuation: DesktopRowContinuation,
  loadedItemCount: number,
  fetchPage: (
    skip: number,
    maxItems: number,
  ) => Promise<{ items: T[]; rawItemCount: number; nextSkip: number | null }>,
): Promise<{ items: T[]; rawItemCount: number; nextSkip: number | null }> {
  let items: T[] = [];
  let rawItemCount = 0;
  let nextSkip: number | null = continuation.nextSkip;
  let pagesFetched = continuation.pagesFetched;
  while (
    nextSkip !== null &&
    loadedItemCount + items.length < DESKTOP_HOME_ROW_ITEM_LIMIT &&
    pagesFetched < DESKTOP_HOME_ROW_MAX_PAGES
  ) {
    const page = await fetchPage(nextSkip, DESKTOP_HOME_ROW_ITEM_LIMIT - loadedItemCount - items.length);
    items = mergeRowItems(items, page.items);
    rawItemCount += page.rawItemCount;
    nextSkip = page.nextSkip;
    pagesFetched++;
  }
  return { items, rawItemCount, nextSkip };
}

/** `extendedWith`: the later pages appended, the shown items first, at most 64. */
export function extendedRowSection<T extends RowItem>(
  section: HomeRowSection<T>,
  laterPages: { items: T[]; rawItemCount: number; nextSkip: number | null },
  continuation: DesktopRowContinuation,
): HomeRowSection<T> {
  return {
    ...section,
    items: mergeRowItems(section.items, laterPages.items).slice(0, DESKTOP_HOME_ROW_ITEM_LIMIT),
    availableItemCount: continuation.rawItemCount + laterPages.rawItemCount,
    hasMore: laterPages.nextSkip !== null,
  };
}

/**
 * `continuesWith`: `fresh`, a newly loaded first page, is the start of this row, which an earlier
 * load already completed; the longer row is kept instead of shrinking back to one page.
 */
export function rowContinuesWith(earlier: HomeRowSection, fresh: HomeRowSection): boolean {
  if (fresh.items.length === 0 || earlier.items.length <= fresh.items.length) return false;
  return fresh.items.every((item, index) => rowStableKey(item) === rowStableKey(earlier.items[index]));
}
