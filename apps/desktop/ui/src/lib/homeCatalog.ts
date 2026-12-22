import type {
  CollectionItem,
  HomeCatalogPreference,
  HomeCatalogSettings,
  ManagedAddon,
} from "./api";
import { addonDisplayTitle } from "./addonDisplayTitle";
import { localizedMediaTypeLabel as i18nLocalizedMediaTypeLabel, t } from "./i18n.svelte";

// Port of `HomeCatalogSettingsRepository.kt` + `HomeCatalogAddonsOrder.kt` + the collection
// definitions (`buildCollectionDefinitions`): Home rows are the enabled items in
// `home_catalog_settings` order, catalogs and collections mixed, with pinned collections at the
// top and optional addon-order following.

export const HERO_SOURCE_SELECTION_LIMIT = 2;

export interface HomeCatalogDefinition {
  key: string;
  defaultTitle: string;
  addonName: string;
  owner: string;
}

export interface CollectionCatalogDefinition {
  key: string;
  collectionId: string;
  title: string;
  subtitle: string;
  isPinnedToTop: boolean;
}

export interface HomeCatalogItem {
  key: string;
  defaultTitle: string;
  addonName: string;
  customTitle: string;
  enabled: boolean;
  heroSourceEnabled: boolean;
  order: number;
  isCollection: boolean;
  collectionId: string | null;
  isPinnedToTop: boolean;
  canReorder: boolean;
  displayTitle: string;
}

export function usableCatalog(catalog: {
  extra: { isRequired: boolean; name: string }[];
}): boolean {
  return !catalog.extra.some((extra) => extra.isRequired);
}

export function localizedMediaTypeLabel(type: string): string {
  return i18nLocalizedMediaTypeLabel(type);
}

export function catalogDefaultTitle(name: string, type: string): string {
  return t("home_catalog_default_title", name, localizedMediaTypeLabel(type));
}

export function buildHomeCatalogDefinitions(addons: ManagedAddon[]): HomeCatalogDefinition[] {
  const seen = new Set<string>();
  const definitions: HomeCatalogDefinition[] = [];
  for (const addon of addons) {
    if (!addon.enabled || !addon.manifest) continue;
    const manifest = addon.manifest;
    for (const catalog of manifest.catalogs.filter(usableCatalog)) {
      const key = `${manifest.id}:${catalog.type}:${catalog.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      definitions.push({
        key,
        defaultTitle: catalogDefaultTitle(catalog.name, catalog.type),
        addonName: addonDisplayTitle(addon, t("generic_addon")),
        owner: manifest.transportUrl || addon.manifestUrl,
      });
    }
  }
  return definitions;
}

export function buildCollectionDefinitions(
  collections: CollectionItem[],
): CollectionCatalogDefinition[] {
  const seen = new Set<string>();
  const definitions: CollectionCatalogDefinition[] = [];
  for (const collection of collections) {
    if (collection.folders.length === 0 || seen.has(collection.id)) continue;
    seen.add(collection.id);
    definitions.push({
      key: `collection_${collection.id}`,
      collectionId: collection.id,
      title: collection.title,
      subtitle: t("collections_folder_count", collection.folders.length),
      isPinnedToTop: collection.pinToTop,
    });
  }
  return definitions;
}

interface UnifiedDefinition {
  key: string;
  defaultTitle: string;
  addonName: string;
  isCollection: boolean;
  collectionId: string | null;
  isPinnedToTop: boolean;
}

function unifiedDefinitions(
  catalogs: HomeCatalogDefinition[],
  collections: CollectionCatalogDefinition[],
): UnifiedDefinition[] {
  return [
    ...catalogs.map((definition) => ({
      key: definition.key,
      defaultTitle: definition.defaultTitle,
      addonName: definition.addonName,
      isCollection: false,
      collectionId: null as string | null,
      isPinnedToTop: false,
    })),
    ...collections.map((definition) => ({
      key: definition.key,
      defaultTitle: definition.title,
      addonName: definition.subtitle,
      isCollection: true,
      collectionId: definition.collectionId as string | null,
      isPinnedToTop: definition.isPinnedToTop,
    })),
  ];
}

/** `normalizePreferences()` + `enforcePinnedCollectionsAtTop()`. */
export function normalizeHomeCatalogSettings(
  settings: HomeCatalogSettings,
  catalogs: HomeCatalogDefinition[],
  collections: CollectionCatalogDefinition[],
): HomeCatalogSettings {
  const definitions = unifiedDefinitions(catalogs, collections);
  const current = new Map<string, HomeCatalogPreference>();
  for (const item of settings.items) {
    current.set(item.key, { ...item });
  }
  const knownKeys = new Set(definitions.map((definition) => definition.key));
  let nextOrder = Math.max(-1, ...[...current.values()].map((pref) => pref.order)) + 1;
  const baseOrder = nextOrder;

  const orderedEntries = definitions
    .map((definition, defaultIndex) => {
      const stored = current.get(definition.key);
      return {
        definition,
        stored,
        defaultIndex,
        sortOrder: stored?.order ?? baseOrder + defaultIndex,
      };
    })
    .sort((left, right) => left.sortOrder - right.sortOrder || left.defaultIndex - right.defaultIndex);

  // Unknown keys (e.g. a catalog whose addon is temporarily disabled) are preserved.
  const normalized = new Map<string, HomeCatalogPreference>();
  for (const [key, preference] of current) {
    if (!knownKeys.has(key)) normalized.set(key, { ...preference });
  }

  let heroSources = 0;
  for (const { definition, stored } of orderedEntries) {
    let heroSourceEnabled = false;
    if (!definition.isCollection) {
      heroSourceEnabled = (stored?.heroSourceEnabled ?? true) && heroSources < HERO_SOURCE_SELECTION_LIMIT;
      if (heroSourceEnabled) heroSources += 1;
    }
    normalized.set(definition.key, {
      key: definition.key,
      customTitle: stored?.customTitle ?? "",
      enabled: stored?.enabled ?? true,
      heroSourceEnabled,
      order: stored?.order ?? nextOrder++,
    });
  }

  // `enforcePinnedCollectionsAtTop()`.
  const pinnedCollectionKeys = new Set(
    collections.filter((definition) => definition.isPinnedToTop).map((definition) => definition.key),
  );
  if (pinnedCollectionKeys.size > 0) {
    const orderedKeys = definitions
      .map((definition) => definition.key)
      .sort(
        (left, right) =>
          (normalized.get(left)?.order ?? Number.MAX_SAFE_INTEGER) -
          (normalized.get(right)?.order ?? Number.MAX_SAFE_INTEGER),
      );
    const pinnedKeys = orderedKeys.filter((key) => pinnedCollectionKeys.has(key));
    const nonPinnedKeys = orderedKeys.filter((key) => !pinnedCollectionKeys.has(key));
    if (pinnedKeys.length > 0) {
      const reorderedKeys = [...pinnedKeys, ...nonPinnedKeys];
      if (reorderedKeys.some((key, index) => key !== orderedKeys[index])) {
        reorderedKeys.forEach((key, index) => {
        const preference = normalized.get(key);
        if (preference) normalized.set(key, { ...preference, order: index });
      });
      }
    }
  }

  return {
    ...settings,
    items: [...normalized.values()].sort((left, right) => left.order - right.order),
  };
}

function followAddonsOrderKeys(
  addonKeys: string[],
  collectionKeys: string[],
  referenceOrderKeys: string[],
  ownerOf: (key: string) => string | null,
): string[] {
  const collectionKeySet = new Set(collectionKeys);
  if (referenceOrderKeys.length === 0) return [...addonKeys, ...collectionKeys];
  const addonIndex = new Map(addonKeys.map((key, index) => [key, index]));
  const result: string[] = [];
  const added = new Set<string>();
  let addonPointer = 0;

  for (const key of referenceOrderKeys) {
    if (collectionKeySet.has(key)) {
      if (!added.has(key)) {
        added.add(key);
        result.push(key);
      }
      continue;
    }
    const targetIndex = addonIndex.get(key);
    if (targetIndex === undefined) continue;
    while (addonPointer <= targetIndex) {
      const addonKey = addonKeys[addonPointer];
      if (!added.has(addonKey)) {
        added.add(addonKey);
        result.push(addonKey);
      }
      addonPointer += 1;
    }
  }
  while (addonPointer < addonKeys.length) {
    const addonKey = addonKeys[addonPointer];
    if (!added.has(addonKey)) {
      added.add(addonKey);
      result.push(addonKey);
    }
    addonPointer += 1;
  }
  for (const key of collectionKeys) {
    if (!added.has(key)) {
      added.add(key);
      result.push(key);
    }
  }
  return moveCollectionsToAddonBoundaries(result, collectionKeySet, ownerOf);
}

function nearestCatalogOwner(
  order: string[],
  index: number,
  step: number,
  collectionKeys: Set<string>,
  ownerOf: (key: string) => string | null,
): string | null {
  let scanIndex = index + step;
  while (scanIndex >= 0 && scanIndex < order.length) {
    const key = order[scanIndex];
    if (!collectionKeys.has(key)) return ownerOf(key);
    scanIndex += step;
  }
  return null;
}

function moveCollectionsToAddonBoundaries(
  order: string[],
  collectionKeys: Set<string>,
  ownerOf: (key: string) => string | null,
): string[] {
  const result = [...order];
  let changed = true;
  while (changed) {
    changed = false;
    let index = 0;
    while (index < result.length) {
      const key = result[index];
      if (!collectionKeys.has(key)) {
        index += 1;
        continue;
      }
      const previousOwner = nearestCatalogOwner(result, index, -1, collectionKeys, ownerOf);
      const nextOwner = nearestCatalogOwner(result, index, 1, collectionKeys, ownerOf);
      if (previousOwner !== null && previousOwner === nextOwner) {
        result.splice(index, 1);
        let insertAt = index;
        while (
          insertAt < result.length &&
          !collectionKeys.has(result[insertAt]) &&
          ownerOf(result[insertAt]) === previousOwner
        ) {
          insertAt += 1;
        }
        result.splice(insertAt, 0, key);
        if (insertAt !== index) changed = true;
      }
      index += 1;
    }
  }
  return result;
}

export function moveCollectionAcrossAddonBlock(
  order: string[],
  key: string,
  direction: number,
  collectionKeys: Set<string>,
  pinnedKeys: Set<string>,
  ownerOf: (key: string) => string | null,
): string[] | null {
  if (!collectionKeys.has(key) || pinnedKeys.has(key) || direction === 0) return null;
  const currentIndex = order.indexOf(key);
  if (currentIndex === -1) return null;
  const step = direction < 0 ? -1 : 1;

  let scanIndex = currentIndex + step;
  while (scanIndex >= 0 && scanIndex < order.length && collectionKeys.has(order[scanIndex])) {
    scanIndex += step;
  }
  if (scanIndex < 0 || scanIndex >= order.length) return null;
  const targetOwner = ownerOf(order[scanIndex]);
  if (targetOwner === null) return null;
  while (
    scanIndex + step >= 0 &&
    scanIndex + step < order.length &&
    !collectionKeys.has(order[scanIndex + step]) &&
    ownerOf(order[scanIndex + step]) === targetOwner
  ) {
    scanIndex += step;
  }
  if (scanIndex === currentIndex || pinnedKeys.has(order[scanIndex])) return null;
  const result = [...order];
  const [moved] = result.splice(currentIndex, 1);
  result.splice(scanIndex, 0, moved);
  return result;
}

export function dragCollectionOverAddonBlock(
  order: string[],
  key: string,
  targetKey: string,
  collectionKeys: Set<string>,
  pinnedKeys: Set<string>,
  ownerOf: (key: string) => string | null,
): string[] | null {
  if (!collectionKeys.has(key) || pinnedKeys.has(key) || pinnedKeys.has(targetKey)) return null;
  const fromIndex = order.indexOf(key);
  const targetIndex = order.indexOf(targetKey);
  if (fromIndex === -1 || targetIndex === -1 || fromIndex === targetIndex) return null;
  if (collectionKeys.has(targetKey)) {
    const result = [...order];
    const [moved] = result.splice(fromIndex, 1);
    result.splice(targetIndex, 0, moved);
    return result;
  }
  return moveCollectionAcrossAddonBlock(
    order,
    key,
    targetIndex > fromIndex ? 1 : -1,
    collectionKeys,
    pinnedKeys,
    ownerOf,
  );
}

export interface HomeCatalogState {
  normalized: HomeCatalogSettings;
  items: HomeCatalogItem[];
  effectiveKeys: string[];
  collectionKeys: Set<string>;
  pinnedKeys: Set<string>;
  addonKeys: string[];
  ownerOf: (key: string) => string | null;
}

export function homeCatalogState(
  settings: HomeCatalogSettings,
  catalogs: HomeCatalogDefinition[],
  collections: CollectionCatalogDefinition[],
): HomeCatalogState {
  const normalized = normalizeHomeCatalogSettings(settings, catalogs, collections);
  const definitions = unifiedDefinitions(catalogs, collections);
  const preferenceByKey = new Map(normalized.items.map((item) => [item.key, item]));
  const addonKeys = catalogs.map((definition) => definition.key);
  const collectionKeys = new Set(collections.map((definition) => definition.key));
  const pinnedKeys = new Set(
    collections
      .filter((definition) => definition.isPinnedToTop)
      .map((definition) => definition.key),
  );
  const ownerByKey = new Map(catalogs.map((definition) => [definition.key, definition.owner]));
  const ownerOf = (key: string) => ownerByKey.get(key) ?? null;

  const orderedKeys = definitions
    .map((definition) => definition.key)
    .sort(
      (left, right) =>
        (preferenceByKey.get(left)?.order ?? Number.MAX_SAFE_INTEGER) -
        (preferenceByKey.get(right)?.order ?? Number.MAX_SAFE_INTEGER),
    );
  const pinnedOrdered = orderedKeys.filter((key) => pinnedKeys.has(key));
  const nonPinnedOrdered = orderedKeys.filter((key) => !pinnedKeys.has(key));
  const effectiveKeys = normalized.followAddonsOrder
    ? [
        ...pinnedOrdered,
        ...followAddonsOrderKeys(
          addonKeys,
          collections
            .map((definition) => definition.key)
            .filter((key) => !pinnedKeys.has(key)),
          nonPinnedOrdered,
          ownerOf,
        ),
      ]
    : orderedKeys;
  const effectiveIndex = new Map(effectiveKeys.map((key, index) => [key, index]));

  const items: HomeCatalogItem[] = definitions
    .map((definition) => {
      const preference = preferenceByKey.get(definition.key);
      if (!preference) return null;
      const isCollection = definition.isCollection;
      return {
        key: definition.key,
        defaultTitle: definition.defaultTitle,
        addonName: definition.addonName,
        customTitle: preference.customTitle,
        enabled: preference.enabled,
        heroSourceEnabled: isCollection ? false : preference.heroSourceEnabled,
        order: effectiveIndex.get(definition.key) ?? preference.order,
        isCollection,
        collectionId: definition.collectionId,
        isPinnedToTop: isCollection ? definition.isPinnedToTop : false,
        canReorder: isCollection ? true : !normalized.followAddonsOrder,
        displayTitle: preference.customTitle || definition.defaultTitle,
      };
    })
    .filter((item): item is HomeCatalogItem => item !== null)
    .sort((left, right) => left.order - right.order);

  return {
    normalized,
    items,
    effectiveKeys,
    collectionKeys,
    pinnedKeys,
    addonKeys,
    ownerOf,
  };
}

export function settingsFromCatalogItems(
  settings: HomeCatalogSettings,
  items: HomeCatalogItem[],
  patch: Partial<HomeCatalogSettings> = {},
): HomeCatalogSettings {
  const knownKeys = new Set(items.map((item) => item.key));
  const itemsWithOrder: HomeCatalogPreference[] = items.map((item, index) => ({
    key: item.key,
    customTitle: item.customTitle,
    enabled: item.enabled,
    heroSourceEnabled: item.isCollection ? false : item.heroSourceEnabled,
    order: index,
  }));
  const unknown = settings.items.filter((preference) => !knownKeys.has(preference.key));
  return {
    ...settings,
    ...patch,
    items: [...itemsWithOrder, ...unknown],
  };
}
