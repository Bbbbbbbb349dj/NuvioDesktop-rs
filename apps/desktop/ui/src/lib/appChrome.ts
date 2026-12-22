/**
 * `MainTabsDestination` chrome rule: only tab roots (TabsRoute: Home, Search, Library,
 * Settings) render the sidebar/top navigation. Pushed destinations (DetailRoute, CatalogRoute,
 * DownloadsRoute, PartyRoute, CalendarRoute, ...) cover the whole window; the port models
 * Details/Catalog as `selected`/`catalog` and Calendar as a shell route (`MainAppContent.kt:1407-1413,
 * 1832-1833`, `Routes.kt:75-97`).
 */
export interface AppChromeState {
  detailsSelected: boolean;
  catalogOpen: boolean;
  route: string;
  /** Collections management/editor pushed over Settings (`CollectionsRoute`/`CollectionEditorRoute`). */
  collectionsOpen?: boolean;
}

export function showsTabNavigation({
  detailsSelected,
  catalogOpen,
  route,
  collectionsOpen = false,
}: AppChromeState): boolean {
  return !detailsSelected && !catalogOpen && !collectionsOpen && route !== "calendar";
}
