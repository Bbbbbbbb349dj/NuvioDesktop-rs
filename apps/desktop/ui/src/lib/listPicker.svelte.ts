import { libraryListTabs, previewToLibrary, type LibraryItem, type LibraryListTab, type MetaPreview } from "./api";

/** Request of the library lists picker (`TrackingListPickerDialog`). */
export interface LibraryListPickerRequest {
  item: LibraryItem;
  /** `pickerTabs = libraryListTabs(item)` taken before the picker shows, every one unchecked. */
  tabs?: LibraryListTab[];
  onSaved?: () => void;
}

/** `showLibraryListPicker` / `pickerItem` of `MetaDetailsScreen` and `MainAppContent`. */
export const libraryListPicker = $state<{ request: LibraryListPickerRequest | null }>({ request: null });

/**
 * Opens the picker for a library item. Upstream reads the destinations synchronously from the
 * cached snapshots, so the picker opens on them (unchecked, disabled) and only waits for
 * `getMembershipSnapshot` (`MetaDetailsScreen.kt:578-599`, `MainAppContent.kt:2045-2064`); the
 * port fetches them first. If that fails the picker opens without them and loads them itself.
 */
export async function openListPickerForItem(item: LibraryItem, onSaved?: () => void) {
  let tabs: LibraryListTab[] | undefined;
  try {
    tabs = await libraryListTabs(item);
  } catch {
    tabs = undefined;
  }
  libraryListPicker.request = { item, tabs, onSaved };
}

/** Opens the picker for a preview; `onSaved` runs after a successful save. */
export function openListPicker(preview: MetaPreview, onSaved?: () => void) {
  return openListPickerForItem(previewToLibrary(preview), onSaved);
}
