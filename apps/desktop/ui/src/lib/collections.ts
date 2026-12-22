/** `CollectionEditorRepository.addCatalogSource` (`CollectionEditorRepository.kt:253-266`). */
export function defaultCatalogGenre(
  genreRequired: boolean,
  genres: readonly string[],
): string | undefined {
  return genreRequired ? genres[0] : undefined;
}
