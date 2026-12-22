// Port of CatalogDestination.kt isShowingDetailFor + DetailsDestinations.kt openMeta.
export interface DetailIdentity { type: string; id: string }

export function isShowingDetailFor(current: DetailIdentity | null, preview: DetailIdentity & { hasCollectionTarget?: boolean }): boolean {
  if (preview.hasCollectionTarget) return false;
  if (!current) return false;
  return current.type === preview.type && current.id === preview.id;
}

export async function resolveOpenMetaTarget<T extends DetailIdentity & { hasCollectionTarget?: boolean }>(
  current: DetailIdentity | null,
  preview: T,
  resolveTmdb: (tmdbId: number, mediaType: string) => Promise<string | null>,
): Promise<T | null> {
  // Same-detail check BEFORE tmdb→imdb resolution (DetailsDestinations.kt openMeta).
  if (isShowingDetailFor(current, preview)) return null;
  let id = preview.id;
  if (preview.id.startsWith("tmdb:")) {
    const tmdbId = Number.parseInt(preview.id.slice(5), 10);
    const resolved = Number.isFinite(tmdbId) ? await resolveTmdb(tmdbId, preview.type) : null;
    id = resolved ?? preview.id;
  }
  const resolvedPreview = { ...preview, id };
  if (isShowingDetailFor(current, resolvedPreview)) return null;
  return resolvedPreview;
}
