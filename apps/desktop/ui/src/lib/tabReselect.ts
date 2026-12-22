import type { Route } from "./routes";

/**
 * Port of `handleRootTabClick` (`MainAppContent.kt:450-465`):
 * - Clicking a different tab (or while not on an active root tab) switches to it.
 * - Re-selecting Home scrolls Home smoothly back to the top (`homeScrollToTopRequests`, `HomeScreen.kt:202-208`).
 * - Re-selecting Search requests input focus and scrolls Search/Discover smoothly back to the top
 *   (`searchFocusRequestCount++` + `searchScrollToTopRequests`, `SearchScreen.kt:147-152,285-292`).
 * - Re-selecting Library scrolls Library smoothly back to the top (`libraryScrollToTopRequests`, `LibraryScreen.kt:286-291`).
 * - Re-selecting Settings emits `settingsRootActionRequests` (`SettingsScreen.kt:409-417`).
 */
export type RootTabClickAction =
  | "switch"
  | "homeScrollToTop"
  | "searchReselect"
  | "libraryScrollToTop"
  | "settingsRootAction";

export function resolveRootTabClick(
  current: Route,
  next: Route,
  tabsActive: boolean,
): RootTabClickAction {
  if (!tabsActive || current !== next) return "switch";
  switch (next) {
    case "home":
      return "homeScrollToTop";
    case "search":
      return "searchReselect";
    case "library":
      return "libraryScrollToTop";
    case "settings":
      return "settingsRootAction";
    default:
      return "switch";
  }
}

/**
 * Port of `SettingsScreen.kt:409-417`: on re-selecting the Settings tab, a sub-page or an active
 * root search navigates back (`previousPage != null || searching`); on the root page with no search
 * query it scrolls the settings list back to the top (`scrollToTopRequests`).
 */
export function resolveSettingsRootAction(
  page: string,
  searchQuery: string,
): "back" | "scrollToTop" {
  return page !== "root" || searchQuery !== "" ? "back" : "scrollToTop";
}
