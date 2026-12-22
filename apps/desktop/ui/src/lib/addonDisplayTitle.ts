/** The fields of `ManagedAddon` that `displayTitle` reads. */
export interface AddonTitleSource {
  manifestUrl: string;
  userSetName: string | null;
  manifest: { name: string } | null;
}

/**
 * `ManagedAddon.displayTitle` (`AddonModels.kt:75-80`): the custom name when it is set and differs
 * from the manifest name, then the manifest name, then the last path segment of the manifest URL
 * without its query, then `genericName` (`generic_addon`).
 */
export function addonDisplayTitle(addon: AddonTitleSource, genericName: string): string {
  const custom = addon.userSetName;
  if (custom && custom.trim() && custom !== addon.manifest?.name) return custom;
  if (addon.manifest) return addon.manifest.name;
  const last = addon.manifestUrl.split("?")[0].split("/").pop() ?? "";
  return last.trim() ? last : genericName;
}
