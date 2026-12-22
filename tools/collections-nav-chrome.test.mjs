import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { showsTabNavigation } from "../apps/desktop/ui/src/lib/appChrome.ts";
import { defaultCatalogGenre } from "../apps/desktop/ui/src/lib/collections.ts";

// SettingsDestinations.kt:67-147 + MainAppContent.kt:1882-1895: Collections management and the
// Collection editor are pushed full-screen routes outside MainTabsDestination, so the desktop
// sidebar/top navigation is hidden; Back pops to the opener (Settings page) or management.
test("collections_routes_hide_tab_navigation_but_tab_roots_keep_it", () => {
  assert.equal(
    showsTabNavigation({ detailsSelected: false, catalogOpen: false, route: "settings" }),
    true,
  );
  assert.equal(
    showsTabNavigation({
      detailsSelected: false,
      catalogOpen: false,
      route: "settings",
      collectionsOpen: true,
    }),
    false,
  );
  assert.equal(
    showsTabNavigation({
      detailsSelected: false,
      catalogOpen: false,
      route: "home",
      collectionsOpen: true,
    }),
    false,
  );
});

test("collections_are_pushed_over_settings_with_back_and_modal_order", () => {
  const app = readFileSync(new URL("../apps/desktop/ui/src/App.svelte", import.meta.url), "utf8");
  assert.ok(app.includes("collectionsOpen"));
  assert.ok(app.includes("collectionsOpen,"));
  assert.ok(app.includes('collectionsOpen ? "collections" : ""'));
  assert.ok(app.includes("onOpenCollections={() => (collectionsOpen = true)}"));
  assert.ok(app.includes("onCloseCollections={() => (collectionsOpen = false)}"));
  const back = app.slice(app.indexOf("function controllerBack()"), app.indexOf("const routeIdentities"));
  assert.ok(back.includes("if (collectionsOpen)"));
  assert.ok(back.indexOf("if (collectionsOpen)") < back.indexOf("if (downloadsOpen)"));
  assert.ok(back.slice(back.indexOf("if (collectionsOpen)"), back.indexOf("if (downloadsOpen)")).includes("collectionsOpen = false"));

  const settings = readFileSync(
    new URL("../apps/desktop/ui/src/views/SettingsView.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(settings.includes("onOpenCollections()"));
  assert.ok(settings.includes("onclick={onOpenCollections}"));
  assert.ok(!settings.includes("openPage(\"collections\")"));
  assert.ok(!settings.includes('page === "collections"'));
  assert.ok(settings.includes("!collectionsOpen && (page !== \"root\" || searchQuery !== \"\")"));
  const overlay = settings.slice(settings.indexOf('class="collections-route"'), settings.indexOf("NuvioDesktopVerticalScrollbar target={paneElement}"));
  assert.ok(overlay.includes("<CollectionsPage onEditorOpenChange={(open) => (collectionsEditorOpen = open)} />"));
  // RCOL-06: the header and scrollbar under the full-screen editor are no arrow-key targets.
  assert.ok(overlay.includes('<header class="collections-header" style:visibility={collectionsEditorOpen ? "hidden" : null}>'));
  assert.ok(overlay.includes("collections_header"));
  assert.ok(overlay.includes("onclick={onCloseCollections}"));
  assert.ok(overlay.includes("<FullscreenActionButton"));
  // Editor sheets (NuvioModalBottomSheet) register their own modal Back handler first; the
  // Settings page handler is disabled while the pushed route is open, so base Back closes it.
  assert.ok(settings.includes('style:display={collectionsOpen ? "none" : null}'));
  const sheet = readFileSync(
    new URL("../apps/desktop/ui/src/lib/NuvioModalBottomSheet.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(sheet.includes("useBackHandler("));
});

// CollectionManagementScreen.kt:84-106: NuvioScreenHeader title + FullscreenActionButton then
// ContentCopy ("Copy JSON") and ContentPaste ("Import") actions; the import dialog is a
// DialogSurface and copy failure is a status modal.
test("collections_management_header_has_copy_and_import_actions", () => {
  const settings = readFileSync(
    new URL("../apps/desktop/ui/src/views/SettingsView.svelte", import.meta.url),
    "utf8",
  );
  const header = settings.slice(settings.indexOf('class="collections-header"'), settings.indexOf('class="collections-pane"'));
  assert.ok(header.includes("collections_header"));
  const fullscreen = header.indexOf("<FullscreenActionButton");
  const copy = header.indexOf('name="contentCopy"');
  const paste = header.indexOf('name="contentPaste"');
  assert.ok(fullscreen >= 0 && copy > fullscreen && paste > copy);
  assert.ok(header.includes('t("collections_copy_json")'));
  assert.ok(header.includes('t("collections_import")'));
  assert.ok(settings.includes("copyCollectionsJson()"));
  assert.ok(settings.includes("navigator.clipboard.writeText(json)"));
  assert.ok(settings.includes("collectionsExportJson()"));
  assert.ok(settings.includes('<NuvioStatusModal'));
  assert.ok(settings.includes('t("collections_copy_json_error")'));
  assert.ok(settings.includes("<DialogSurface"));
  assert.ok(settings.includes('t("collections_import_header")'));
  assert.ok(settings.includes("collectionsValidateJson(importText)"));
  assert.ok(settings.includes("collectionsImportJson(importText)"));

  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(!page.includes("IMPORT / EXPORT"));
  assert.ok(!page.includes("collectionsExportJson"));
  assert.ok(!page.includes("collectionsImportJson"));
});

// CollectionEditorScreen.kt:243-253,639-656,941-1025: full-screen Root/FolderEditor/CatalogPicker
// pages with a per-page NuvioScreenHeader and PlatformBackHandler; the only bottom sheet inside the
// editor is the genre picker, and Back pops CatalogPicker -> FolderEditor -> Root -> management.
test("collection_editor_is_full_screen_paged_with_back_stack_and_focus_restore", () => {
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(page.includes('class="collection-editor-route" data-compose-route'));
  assert.ok(page.includes("editorTitle"));
  assert.ok(page.includes("onclick={editorBack}"));
  assert.ok(page.includes("<FullscreenActionButton"));
  for (const name of ["root", "folder", "catalogs", "tmdb", "trakt"]) {
    assert.ok(page.includes(`data-editor-page="${name}"`));
  }
  assert.ok(page.includes('type EditorPage = "root" | "folder" | "catalogs" | "tmdb" | "trakt";'));
  assert.ok(page.includes("let editorPage = $state<EditorPage>(\"root\")"));
  assert.ok(page.includes("useBackHandler("));
  assert.ok(page.includes("() => editing !== null && genrePickerSourceIndex === null"));

  const back = page.slice(page.indexOf("function editorBack()"), page.indexOf("useBackHandler("));
  // The TMDB and Trakt pickers pop back to the folder page like the catalog picker.
  assert.ok(back.indexOf('editorPage === "tmdb"') < back.indexOf('editorPage === "catalogs"'));
  assert.ok(back.indexOf('editorPage === "trakt"') < back.indexOf('editorPage === "catalogs"'));
  assert.ok(back.includes("closeTmdbPicker()") && back.includes("closeTraktPicker()"));
  assert.ok(back.indexOf('editorPage === "catalogs"') < back.indexOf('editorPage === "folder"'));
  assert.ok(back.indexOf('editorPage === "folder"') < back.indexOf("editing = null"));
  assert.ok(back.includes("editorPage = \"folder\""));
  assert.ok(back.includes("editorPage = \"root\""));
  assert.ok(page.includes("function focusEditorStart"));
  assert.ok(page.includes("function focusLater"));
  assert.ok(page.includes("focusLater(editorReturnFocus)"));
  assert.ok(page.includes("focusLater(folderReturnFocus)"));
  assert.ok(page.includes("focusLater(catalogReturnFocus)"));

  assert.ok(page.includes('data-editor-action="add-folder"'));
  assert.ok(page.includes('data-editor-action="add-catalog"'));
  assert.ok(page.includes("openCatalogPicker"));
  assert.ok(page.includes("saveEditingCollection"));
  assert.ok(page.includes("saveEditingFolder"));
  assert.ok(page.includes("collectionsSave"));
  // Bottom sheets remaining in CollectionsPage: only the genre picker.
  const sheetMatches = page.match(/<NuvioModalBottomSheet/g) ?? [];
  assert.equal(sheetMatches.length, 1);
  assert.ok(page.includes("genrePickerCatalog"));
  assert.ok(page.includes("GenrePickerSheet") === false);
});

// CollectionManagementScreen.kt:108-170,206-360: count summary card, New button, Your Collections
// label, reorderable cards (drag handle/edit/delete), empty card and destructive delete modal.
test("collections_management_body_matches_upstream_cards_and_actions", () => {
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(page.includes('t("collections_count_summary", collections.length, totalFolders)'));
  assert.ok(page.includes('t("collections_new")'));
  assert.ok(page.includes('t("collections_your_collections")'));
  assert.ok(!page.includes("settings_homescreen_section_collections"));
  assert.ok(!page.includes("No collections yet. Create a collection"));
  assert.ok(page.includes("startPointerReorder"));
  assert.ok(page.includes('itemSelector: ".collection-card"'));
  assert.ok(page.includes("reorderCollections"));
  assert.ok(page.includes("await persist(next)"));
  assert.ok(page.includes('aria-label={t("action_reorder")}'));
  assert.ok(page.includes('aria-label={t("action_edit")}'));
  assert.ok(page.includes('aria-label={t("action_delete")}'));
  assert.ok(page.includes('t("collections_empty_title")'));
  assert.ok(page.includes('t("collections_empty_subtitle")'));
  assert.ok(page.includes('t("collections_delete_title")'));
  assert.ok(page.includes('t("collections_delete_message", deleteCandidate.title)'));
  assert.ok(page.includes("destructive"));
  assert.ok(page.includes("confirmText={t(\"action_delete\")}"));
  assert.ok(page.includes("dismissText={t(\"action_cancel\")}"));
  assert.ok(page.includes("requestDelete") === false);
});

// CollectionEditorScreen.kt:330-628: root editor cards (name, backdrop, pin, view-mode filter
// chips without FOLLOW_LAYOUT, show-all), folders header/empty card, reorderable folder cards,
// no delete/cancel footer, and a single create/save primary button.
test("collection_editor_root_page_matches_upstream", () => {
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(!page.includes("FOLLOW_LAYOUT"));
  assert.ok(page.includes('collections_editor_view_mode_tabs'));
  assert.ok(page.includes('collections_editor_view_mode_rows'));
  assert.ok(page.includes('collections_editor_create_collection'));
  assert.ok(page.includes('collections_editor_save_changes'));
  assert.ok(page.includes('collections_editor_folder_empty_title'));
  assert.ok(page.includes('collections_editor_folder_empty_subtitle'));
  assert.ok(page.includes("reorderFolders"));
  assert.ok(page.includes("startFolderDrag"));
  assert.ok(page.includes('itemSelector: ".folder-card"'));
  assert.ok(page.includes('t("collections_editor_source_count", folder.sources.length || folder.catalogSources.length, posterShapeLabel(folder.tileShape))'));
  assert.ok(!page.includes("deleteEditingCollection"));
  const root = page.slice(page.indexOf('data-editor-page="root"'), page.indexOf("{#if editingFolder}"));
  assert.ok(!root.includes("action_cancel"));
  const bottom = root.slice(root.indexOf("editor-bottom-bar"));
  assert.ok(bottom.includes("primary-button"));
  assert.ok(!bottom.includes("action_delete"));
  assert.ok(!bottom.includes("action_cancel"));
  assert.ok(root.includes("collections_editor_add_folder"));
  assert.ok(root.includes("collections_editor_folders"));
});

// CollectionEditorScreen.kt:629-940,2125-2385: folder editor sections, cover mode chips,
// GIF/tile/toggle cards, the TMDB / Add Trakt List / Add Catalog actions, the TMDB, Trakt and
// catalog source cards, empty card and a single Save bottom button.
test("collection_editor_folder_page_matches_upstream", () => {
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  const folder = page.slice(page.indexOf('data-editor-page="folder"'), page.indexOf('{#if editorPage === "catalogs"}'));
  assert.ok(folder.includes("collections_editor_folder_editor_help"));
  assert.ok(folder.includes("collections_editor_section_basics"));
  assert.ok(folder.includes("collections_editor_section_appearance"));
  assert.ok(folder.includes("collections_editor_section_catalog_sources"));
  assert.ok(folder.includes("collections_editor_cover_none"));
  assert.ok(folder.includes("collections_editor_cover_emoji"));
  assert.ok(folder.includes("collections_editor_cover_image_url"));
  assert.ok(folder.includes("collections_editor_placeholder_gif"));
  assert.ok(folder.includes("collections_editor_show_gif_when_configured"));
  assert.ok(folder.includes("collections_editor_show_gif_when_configured_desc"));
  assert.ok(folder.includes("collections_editor_hide_title_desc"));
  assert.ok(folder.includes("collections_editor_tile_shape"));
  assert.ok(folder.includes("collections_editor_add_catalog"));
  const actions = folder.slice(folder.indexOf('class="source-actions"'), folder.indexOf("{#if editingFolder.sources.length === 0}"));
  assert.ok(actions.indexOf('t("source_tmdb")') < actions.indexOf('t("collections_editor_add_trakt_source")'));
  assert.ok(actions.indexOf('t("collections_editor_add_trakt_source")') < actions.indexOf('t("collections_editor_add_catalog")'));
  assert.equal((actions.match(/<Icon name="roundedAdd" size=\{18\} \/>/g) ?? []).length, 3);
  // `FolderTmdbSourceCard` (remove) and `FolderTraktSourceCard` (edit + remove).
  const tmdbCard = folder.slice(folder.indexOf('data-source-card="tmdb"'), folder.indexOf('data-source-card="trakt"'));
  assert.ok(tmdbCard.includes('source.title?.trim() ? source.title : t("source_tmdb")'));
  assert.ok(tmdbCard.includes("tmdbSourceSubtitle(t, source)"));
  assert.ok(tmdbCard.includes('name="roundedClose"') && !tmdbCard.includes("roundedEdit"));
  const traktCard = folder.slice(folder.indexOf('data-source-card="trakt"'), folder.indexOf("{:else if addonCatalogSource(source)}"));
  assert.ok(traktCard.includes('source.title?.trim() ? source.title : t("source_trakt")'));
  assert.ok(traktCard.indexOf("roundedEdit") < traktCard.indexOf("roundedClose"));
  assert.ok(traktCard.includes("openTraktPicker(index)"));
  assert.ok(traktCard.includes("traktSourceSubtitle(t, source, normalizeTraktListSort, normalizeTraktSortHow)"));
  assert.ok(folder.includes("collections_editor_catalog_sources_empty_title"));
  assert.ok(folder.includes("collections_editor_catalog_sources_empty_subtitle"));
  assert.ok(folder.includes("collections_editor_genre_filter"));
  assert.ok(folder.includes("collections_editor_choose_genre"));
  assert.ok(folder.includes("selectedGenreLabel(cat, source)"));
  assert.ok(folder.includes("typeLabel(source.type ?? \"\")"));
  assert.ok(folder.includes("collections_editor_save"));
  assert.ok(!folder.includes("collections_editor_done"));
  assert.ok(!folder.includes("action_cancel"));
  assert.ok(!folder.includes("action_remove") || folder.includes("removeFolderSourceAt"));
  const bottom = folder.slice(folder.indexOf("editor-bottom-bar"));
  assert.ok(bottom.includes("primary-button"));
  assert.ok(!bottom.includes("action_remove"));
  assert.ok(!bottom.includes("action_cancel"));
});

// CollectionEditorScreen.kt:941-1024,1838-1930: catalog picker help card, addon-grouped
// PickerPanels with selected/count subtitle, PickerOptionRows (catalogName + capitalised type,
// no addon name) and dividers.
test("collection_editor_catalog_picker_matches_upstream", () => {
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  const picker = page.slice(page.indexOf('data-editor-page="catalogs"'), page.indexOf("{#if genrePickerSourceIndex"));
  assert.ok(!picker.includes("collections_folder_count"));
  assert.ok(picker.includes('t("collections_editor_select_catalogs_description")'));
  // `resolvedCatalogSources.size`: TMDB and Trakt sources are not selected catalogs.
  assert.ok(picker.includes('t("collections_editor_selected_count", selectedCatalogCount)'));
  assert.ok(picker.includes("groupedCatalogs"));
  assert.ok(picker.includes('t("collections_editor_catalog_selected_count", selectedCount)'));
  assert.ok(picker.includes('t("collections_editor_catalog_count", catalogs.length)'));
  assert.ok(picker.includes("picker-panel"));
  assert.ok(picker.includes("picker-option"));
  assert.ok(picker.includes("typeLabel(cat.type)"));
  assert.ok(!picker.includes("cat.addonName"));
  assert.ok(picker.includes('t("cd_selected")'));
  assert.ok(picker.includes("picker-divider"));
});

// CollectionEditorScreen.kt:2064-2124,2568-2640: genre sheet header
// (collections_editor_genre_filter + catalog name), "All genres" only when !genreRequired, and
// GenrePickerOptionRow styling; available catalogs expose genreRequired from the addon extra.
test("collection_editor_genre_sheet_matches_upstream", () => {
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  const sheet = page.slice(page.indexOf('<div class="genre-sheet">'), page.indexOf("</NuvioModalBottomSheet>"));
  assert.ok(sheet.includes('t("collections_editor_genre_filter")'));
  assert.ok(sheet.includes("genrePickerCatalog.catalogName"));
  assert.ok(sheet.includes("{#if !genrePickerCatalog.genreRequired}"));
  assert.ok(sheet.includes('t("collections_editor_all_genres")'));
  assert.ok(sheet.includes("genre-option"));
  assert.ok(sheet.includes('t("collections_editor_select_genre")') || page.includes('t("collections_editor_select_genre")'));
  assert.ok(!page.includes(">All genres<"));
  assert.ok(!page.includes('"All genres"'));

  const api = readFileSync(new URL("../apps/desktop/ui/src/lib/api.ts", import.meta.url), "utf8");
  const catalogType = api.slice(api.indexOf("AvailableCollectionCatalog"), api.indexOf("};", api.indexOf("AvailableCollectionCatalog")));
  assert.ok(catalogType.includes("genreRequired: boolean"));
  const rust = readFileSync(
    new URL("../apps/desktop/src-tauri/src/collections.rs", import.meta.url),
    "utf8",
  );
  assert.ok(rust.includes("pub genre_required: bool"));
  assert.ok(rust.includes('cat.requires_extra("genre")'));
});

// CollectionEditorRepository.kt:253-266: adding a required-genre catalog defaults to the first
// genre option; optional catalogs keep genre unset.
test("adding_catalog_source_uses_first_genre_when_required", () => {
  assert.equal(defaultCatalogGenre(true, ["Action", "Drama"]), "Action");
  assert.equal(defaultCatalogGenre(true, []), undefined);
  assert.equal(defaultCatalogGenre(false, ["Action", "Drama"]), undefined);
  assert.equal(defaultCatalogGenre(true, ["Action", "Drama"], "Drama"), "Drama");
  assert.equal(defaultCatalogGenre(false, ["Action", "Drama"], "Drama"), undefined);
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(page.includes("defaultCatalogGenre(cat.genreRequired, cat.genres, cat.defaultGenre)"));
});

// CollectionEditorScreen.kt:1025-1836,2386-2512: the TMDB and Trakt source pickers are full-screen
// editor pages with their own headers, chips, fields, result sections and bottom action bars.
test("collection_editor_tmdb_and_trakt_pickers_match_upstream", () => {
  const page = readFileSync(
    new URL("../apps/desktop/ui/src/views/settings/CollectionsPage.svelte", import.meta.url),
    "utf8",
  );
  const title = page.slice(page.indexOf("const editorTitle"), page.indexOf("function catalogForSource"));
  assert.ok(title.includes('t("collections_editor_tmdb_sources")'));
  assert.ok(title.includes('"collections_editor_edit_trakt_source" : "collections_editor_trakt_sources"'));
  const tmdb = page.slice(page.indexOf('data-editor-page="tmdb"'), page.indexOf('{#if editorPage === "trakt"}'));
  assert.ok(tmdb.includes("TMDB_BUILDER_MODES") && tmdb.includes('name="roundedCheck"'));
  assert.ok(tmdb.includes("tmdbModeHelp(tmdbPicker.mode)"));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_display_title")'));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_title_helper")'));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_search_results")'));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_company_fallback", result.id)'));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_collection_fallback", result.id)'));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_type")') && tmdb.includes('t("collections_editor_tmdb_sort")'));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_filters")') && tmdb.includes('t("collections_editor_tmdb_filters_helper")'));
  assert.ok(tmdb.includes('t("collections_editor_tmdb_presets")') && tmdb.includes("tmdbPresets"));
  const tmdbBar = tmdb.slice(tmdb.indexOf("editor-bottom-bar"));
  assert.ok(tmdbBar.indexOf('t("collections_editor_tmdb_search")') < tmdbBar.indexOf('t("collections_editor_add_source")'));
  assert.ok(tmdb.indexOf('{#if tmdbPicker.mode !== "PRESETS"}\n              <div class="editor-bottom-bar">') > 0);
  // Every Custom filter of upstream, in order.
  const rows = page.slice(page.indexOf("const tmdbFilterRows"), page.indexOf("const tmdbControls"));
  const keys = [...rows.matchAll(/"(collections_editor_tmdb_(?:quick_[a-z_]+|genres|without_genres|date_from|date_to|rating_min|rating_max|votes_min|language|country|keywords|without_keywords|companies|without_companies|networks|year|watch_providers|without_watch_providers|watch_region))"/g)].map((m) => m[1]);
  assert.deepEqual(keys, [
    "collections_editor_tmdb_quick_genres", "collections_editor_tmdb_genres", "collections_editor_tmdb_without_genres", "collections_editor_tmdb_date_from",
    "collections_editor_tmdb_date_to", "collections_editor_tmdb_rating_min", "collections_editor_tmdb_rating_max",
    "collections_editor_tmdb_votes_min", "collections_editor_tmdb_quick_languages", "collections_editor_tmdb_language",
    "collections_editor_tmdb_quick_countries", "collections_editor_tmdb_country", "collections_editor_tmdb_quick_keywords",
    "collections_editor_tmdb_keywords", "collections_editor_tmdb_without_keywords", "collections_editor_tmdb_quick_studios",
    "collections_editor_tmdb_companies", "collections_editor_tmdb_without_companies", "collections_editor_tmdb_quick_networks",
    "collections_editor_tmdb_networks", "collections_editor_tmdb_year", "collections_editor_tmdb_quick_watch_providers",
    "collections_editor_tmdb_watch_providers", "collections_editor_tmdb_without_watch_providers",
    "collections_editor_tmdb_quick_watch_regions", "collections_editor_tmdb_watch_region",
  ]);
  const trakt = page.slice(page.indexOf('data-editor-page="trakt"'), page.indexOf("{#if genrePickerSourceIndex"));
  assert.ok(trakt.includes('t("collections_editor_trakt_list")') && trakt.includes('t("collections_editor_trakt_input_helper")'));
  assert.ok(trakt.includes('t("collections_editor_trakt_title_placeholder")'));
  assert.ok(trakt.includes("traktSortOptions(t)") && trakt.includes('t("collections_editor_trakt_direction")'));
  assert.ok(trakt.indexOf('"collections_editor_trakt_search_results"') < trakt.indexOf('"collections_editor_trakt_trending"'));
  assert.ok(trakt.indexOf('"collections_editor_trakt_trending"') < trakt.indexOf('"collections_editor_trakt_popular"'));
  assert.ok(trakt.includes('traktPicker.editingIndex !== null ? t("collections_editor_save") : t("collections_editor_add_source")'));
});
