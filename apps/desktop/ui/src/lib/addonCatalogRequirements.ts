// Port of `AddonCatalogRequirements.kt` and `HomeCatalogEligibility.kt` (upstream PR #3069), as
// `nuvio_core::addons::AddonCatalog` has them for the shell.

export interface CatalogRequirements {
  extra: { name: string; isRequired: boolean; defaultValue?: string | null }[];
  /** Short-form `extraRequired` names from the manifest. */
  extraRequired?: string[];
  /** The manifest's `showInHome`, or null when the catalog declares none. */
  showInHome?: boolean | null;
}

/** `requiredExtraNames`: from both `extra[].isRequired` and `extraRequired`. */
export function requiredExtraNames(catalog: CatalogRequirements): string[] {
  return [
    ...catalog.extra.filter((extra) => extra.isRequired).map((extra) => extra.name),
    ...(catalog.extraRequired ?? []),
  ]
    .map((name) => name.trim())
    .filter((name) => name.length > 0);
}

const sameName = (left: string, right: string) => left.toLowerCase() === right.toLowerCase();

/** `requiresExtra`: in either the full or the short manifest form. */
export function requiresExtra(catalog: CatalogRequirements, name: string): boolean {
  return requiredExtraNames(catalog).some((required) => sameName(required, name));
}

/**
 * `requiredGenreDefault`: the manifest `default` of the required `genre`, so the catalog can be
 * requested without the user picking one.
 */
export function requiredGenreDefault(catalog: CatalogRequirements): string | null {
  if (!requiresExtra(catalog, "genre")) return null;
  const withDefault = catalog.extra.filter(
    (extra) => sameName(extra.name.trim(), "genre") && !!extra.defaultValue?.trim(),
  );
  const chosen = withDefault.find((extra) => extra.isRequired) ?? withDefault[0];
  return chosen?.defaultValue?.trim() ?? null;
}

/** `canBeRequestedWith`: a request that sends only `genre` satisfies every required extra. */
export function canBeRequestedWith(catalog: CatalogRequirements, genre: string | null): boolean {
  return requiredExtraNames(catalog).every((name) => sameName(name, "genre") && !!genre?.trim());
}

/**
 * `shouldShowOnHome`: search-only catalogs never; an explicit `showInHome` is honoured; otherwise
 * only catalogs Home can request without user input.
 */
export function shouldShowOnHome(catalog: CatalogRequirements): boolean {
  if (requiresExtra(catalog, "search")) return false;
  if (catalog.showInHome !== null && catalog.showInHome !== undefined) return catalog.showInHome;
  return canBeRequestedWith(catalog, requiredGenreDefault(catalog));
}
