/**
 * `CollectionEditorRepository.addCatalogSource` (`CollectionEditorRepository.kt:253-270`): a
 * required genre takes the manifest default, else the first option (PR #3069).
 */
export function defaultCatalogGenre(
  genreRequired: boolean,
  genres: readonly string[],
  defaultGenre: string | null = null,
): string | undefined {
  return genreRequired ? (defaultGenre ?? genres[0]) : undefined;
}
