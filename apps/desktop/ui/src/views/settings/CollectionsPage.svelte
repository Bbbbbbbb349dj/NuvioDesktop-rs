<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onDestroy, onMount, type Snippet } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import Icon from "../../lib/Icon.svelte";
  import NuvioModalBottomSheet from "../../lib/NuvioModalBottomSheet.svelte";
  import FullscreenActionButton from "../../lib/FullscreenActionButton.svelte";
  import { useBackHandler } from "../../lib/backHandler.svelte";
  import { startPointerReorder } from "../../lib/pointerReorder";
  import { defaultCatalogGenre } from "../../lib/collections";
  import NuvioStatusModal from "../../lib/dialog/NuvioStatusModal.svelte";
  import NuvioInputField from "../../lib/NuvioInputField.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    collectionsAvailableCatalogs,
    collectionsList,
    collectionsSave,
    collectionsTmdbImportMetadata,
    collectionsTmdbPresets,
    collectionsTmdbSearchCollections,
    collectionsTmdbSearchCompanies,
    collectionsTraktListImportMetadata,
    collectionsTraktProminentLists,
    collectionsTraktSearchLists,
    EVENT_COLLECTIONS_CHANGED,
    type AvailableCollectionCatalog,
    type CollectionFolder,
    type CollectionItem,
    type CollectionSource,
    type TmdbCollectionFilters,
    type TmdbSourceImportMetadata,
    type TraktPublicListImportMetadata,
  } from "../../lib/api";
  import {
    addonCatalogSource,
    catalogRouteKey,
    isTmdb,
    isTrakt,
    normalizeTraktListSort,
    normalizeTraktSortHow,
    resolvedSources,
  } from "../../lib/collection/folderDetail";
  import {
    COVER_METADATA_SOURCE_TYPES,
    TMDB_BUILDER_MODES,
    initialTmdbPickerState,
    initialTraktPickerState,
    inputMediaTypes,
    isTraktListIdentifierInput,
    kotlinDoubleText,
    kotlinToDoubleOrNull,
    kotlinToIntOrNull,
    mediaTypeOf,
    mergeNewSources,
    parseTmdbId,
    selectedMediaTypes,
    sourceTypeForMode,
    titleForMedia,
    tmdbInputBaseTitle,
    tmdbModeControls,
    tmdbSortChips,
    tmdbSortLabel,
    tmdbSourceSubtitle,
    tmdbTypeOf,
    traktListResult,
    traktSortOptions,
    traktSourceSubtitle,
    withTmdbBuilderMode,
    type MediaType,
    type TmdbBuilderMode,
    type TraktListResult,
  } from "../../lib/collection/sourceEditor";
  import { collectionSourceErrorText } from "../../lib/collection/sourceErrors";

  const VIEW_MODES: { value: string; label?: string; labelKey?: string }[] = [
    { value: "TABBED_GRID", labelKey: "collections_editor_view_mode_tabs" },
    { value: "ROWS", labelKey: "collections_editor_view_mode_rows" },
  ];

  const TILE_SHAPES: { value: string; label?: string; labelKey?: string }[] = [
    { value: "poster", labelKey: "collections_editor_shape_poster" },
    { value: "square", labelKey: "collections_editor_shape_square" },
    { value: "landscape", labelKey: "collections_editor_shape_wide" },
  ];

  let {
    onEditorOpenChange,
  }: {
    /** The full-screen editor opened or closed: the host hides its Collections header under it,
     *  so arrow keys and the controller cannot reach it (review finding RCOL-06). */
    onEditorOpenChange?: (open: boolean) => void;
  } = $props();

  let collections = $state<CollectionItem[]>([]);
  let availableCatalogs = $state<AvailableCollectionCatalog[]>([]);
  let editing = $state<CollectionItem | null>(null);
  let editingFolder = $state<CollectionFolder | null>(null);
  let folderEmojiDraft = $state("");
  let folderCoverDraft = $state("");
  let folderFocusGifDraft = $state("");
  let collectionBackdropDraft = $state("");
  type EditorPage = "root" | "folder" | "catalogs" | "tmdb" | "trakt";
  let editorPage = $state<EditorPage>("root");
  // `CollectionEditorUiState`'s TMDB and Trakt picker fields: the TMDB builder keeps its mode,
  // type, sort and filters between visits; the Trakt picker starts over each time.
  let tmdbPicker = $state(initialTmdbPickerState());
  let traktPicker = $state(initialTraktPickerState());
  let tmdbPresets = $state<CollectionSource[]>([]);
  let pickerReturnFocus: HTMLElement | null = null;
  let genrePickerSourceIndex = $state<number | null>(null);
  let editorReturnFocus: HTMLElement | null = null;
  let folderReturnFocus: HTMLElement | null = null;
  let catalogReturnFocus: HTMLElement | null = null;
  let deleteCandidate = $state<CollectionItem | null>(null);
  let collectionsListEl = $state<HTMLDivElement | null>(null);
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  let foldersListEl = $state<HTMLDivElement | null>(null);
  let folderDragFrom = $state<number | null>(null);

  let unlisten: UnlistenFn | null = null;

  $effect(() => {
    const open = editing !== null;
    onEditorOpenChange?.(open);
  });

  onMount(() => {
    void load();
    void listen<CollectionItem[]>(EVENT_COLLECTIONS_CHANGED, (ev) => {
      collections = ev.payload;
    }).then((fn) => {
      unlisten = fn;
    });
  });

  onDestroy(() => {
    unlisten?.();
    unlisten = null;
  });

  async function load() {
    try {
      const [list, catalogs] = await Promise.all([
        collectionsList(),
        collectionsAvailableCatalogs(),
      ]);
      collections = list;
      availableCatalogs = catalogs;
    } catch (failure) {
      console.warn("collections load failed", failure);
    }
  }

  async function persist(next: CollectionItem[], editedCollectionId: string | null = null) {
    const previous = collections;
    collections = next;
    try {
      collections = await collectionsSave(next, editedCollectionId);
    } catch (failure) {
      collections = previous;
      console.warn("collections save failed", failure);
    }
  }

  const totalFolders = $derived(collections.reduce((total, collection) => total + collection.folders.length, 0));

  function collectionSummary(collection: CollectionItem): string {
    let summary = t("collections_folder_count", collection.folders.length);
    if (collection.pinToTop) summary += ` · ${t("collections_pinned")}`;
    return summary;
  }

  function posterShapeLabel(shape: string): string {
    if (shape === "poster") return t("collections_editor_shape_poster");
    if (shape === "square") return t("collections_editor_shape_square");
    if (shape === "landscape") return t("collections_editor_shape_wide");
    return shape;
  }

  function typeLabel(type: string): string {
    return type ? type.charAt(0).toUpperCase() + type.slice(1) : type;
  }

  async function deleteCollection(id: string) {
    deleteCandidate = null;
    await persist(collections.filter((collection) => collection.id !== id));
  }

  async function reorderCollections(from: number, to: number) {
    if (from === to || from < 0 || to < 0 || from >= collections.length || to >= collections.length) return;
    const next = [...collections];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    await persist(next);
  }

  function startCollectionDrag(event: PointerEvent, index: number) {
    startPointerReorder({
      event,
      listEl: collectionsListEl,
      itemSelector: ".collection-card",
      startIndex: index,
      onStart: () => {
        dragFrom = index;
      },
      onOverChange: (target) => {
        dragOver = target;
      },
      onCommit: (from, to) => {
        void reorderCollections(from, to);
      },
      onEnd: () => {
        dragFrom = null;
        dragOver = null;
      },
    });
  }

  function activeElement(): HTMLElement | null {
    return document.activeElement instanceof HTMLElement ? document.activeElement : null;
  }

  function focusLater(target: HTMLElement | null) {
    if (!target) return;
    requestAnimationFrame(() => {
      if (target.isConnected) target.focus({ preventScroll: true });
    });
  }

  function focusEditorStart(page: EditorPage) {
    requestAnimationFrame(() => {
      const container = document.querySelector<HTMLElement>(`[data-editor-page="${page}"]`);
      const first = container?.querySelector<HTMLElement>("input, button:not(:disabled)");
      first?.focus({ preventScroll: true });
    });
  }

  function createCollection() {
    editorReturnFocus = activeElement();
    editing = {
      id: crypto.randomUUID(), // `Uuid.random().toString()` (`CollectionEditorRepository.kt:121`)
      title: "",
      backdropImageUrl: null,
      pinToTop: false,
      viewMode: "TABBED_GRID",
      showAllTab: true,
      folders: [],
    };
    collectionBackdropDraft = "";
    editorPage = "root";
    focusEditorStart("root");
  }

  function editCollection(col: CollectionItem) {
    editorReturnFocus = activeElement();
    editing = JSON.parse(JSON.stringify(col));
    collectionBackdropDraft = col.backdropImageUrl ?? "";
    editorPage = "root";
    focusEditorStart("root");
  }

  async function saveEditingCollection() {
    if (!editing || !editing.title.trim()) return;
    const cleaned: CollectionItem = {
      ...editing,
      title: editing.title.trim(),
      // `backdropImageUrl.ifBlank { null }`.
      backdropImageUrl: collectionBackdropDraft.trim() ? collectionBackdropDraft : null,
    };
    const exists = collections.some((c) => c.id === cleaned.id);
    const next = exists
      ? collections.map((c) => (c.id === cleaned.id ? cleaned : c))
      : [...collections, cleaned];
    // `replaceCollectionFolderGifSettings(collection.id, collection.folders)` before the save.
    await persist(next, cleaned.id);
    editing = null;
    editingFolder = null;
    genrePickerSourceIndex = null;
    editorPage = "root";
    focusLater(editorReturnFocus);
    editorReturnFocus = null;
  }

  function addFolder() {
    folderReturnFocus = activeElement();
    folderEmojiDraft = "";
    folderCoverDraft = "";
    folderFocusGifDraft = "";
    editingFolder = {
      id: crypto.randomUUID(), // `Uuid.random().toString()` (`CollectionEditorRepository.kt:160`)
      // `addFolder(collections_editor_new_folder)`: `CollectionFolder(id, title)` with no cover.
      title: t("collections_editor_new_folder"),
      coverImageUrl: null,
      focusGifUrl: null,
      focusGifEnabled: true,
      mobileFocusGifEnabled: true,
      coverEmoji: null,
      tileShape: "poster",
      hideTitle: false,
      sources: [],
      catalogSources: [],
      heroBackdropUrl: null,
      heroVideoUrl: null,
      titleLogoUrl: null,
    };
    editorPage = "folder";
    focusEditorStart("folder");
  }

  function editFolder(folder: CollectionFolder) {
    folderReturnFocus = activeElement();
    folderEmojiDraft = folder.coverEmoji ?? "";
    folderCoverDraft = folder.coverImageUrl ?? "";
    folderFocusGifDraft = folder.focusGifUrl ?? "";
    // `editFolder` edits `resolvedSources` (a legacy folder's catalog sources become sources).
    const copy: CollectionFolder = JSON.parse(JSON.stringify(folder));
    editingFolder = { ...copy, sources: resolvedSources(copy) };
    editorPage = "folder";
    focusEditorStart("folder");
  }

  function openCatalogPicker() {
    catalogReturnFocus = activeElement();
    editorPage = "catalogs";
    focusEditorStart("catalogs");
  }

  function editorBack() {
    if (editorPage === "tmdb") {
      closeTmdbPicker();
      return;
    }
    if (editorPage === "trakt") {
      closeTraktPicker();
      return;
    }
    if (editorPage === "catalogs") {
      editorPage = "folder";
      focusLater(catalogReturnFocus);
      catalogReturnFocus = null;
      return;
    }
    if (editorPage === "folder") {
      editingFolder = null;
      genrePickerSourceIndex = null;
      editorPage = "root";
      focusLater(folderReturnFocus);
      folderReturnFocus = null;
      return;
    }
    editing = null;
    editingFolder = null;
    genrePickerSourceIndex = null;
    editorPage = "root";
    focusLater(editorReturnFocus);
    editorReturnFocus = null;
  }

  useBackHandler(
    () => editing !== null && genrePickerSourceIndex === null,
    () => editorBack(),
  );

  const editorTitle = $derived(
    editorPage === "catalogs"
      ? t("collections_editor_select_catalogs")
      : editorPage === "tmdb"
        ? t("collections_editor_tmdb_sources")
        : editorPage === "trakt"
          ? t(traktPicker.editingIndex !== null ? "collections_editor_edit_trakt_source" : "collections_editor_trakt_sources")
          : editorPage === "folder" && editingFolder
        ? t(
            editing?.folders.some((folder) => folder.id === editingFolder?.id)
              ? "collections_editor_edit_folder"
              : "collections_editor_new_folder",
          )
        : editing && collections.some((collection) => collection.id === editing?.id)
          ? t("collections_editor_edit_collection")
          : t("collections_new"),
  );

  function catalogForSource(cat: AvailableCollectionCatalog, source: CollectionFolder["sources"][number]) {
    return (
      source.provider === "addon" &&
      source.addonId === cat.addonId &&
      source.type === cat.type &&
      source.catalogId === cat.catalogId
    );
  }

  const genrePickerCatalog = $derived.by(() => {
    if (genrePickerSourceIndex === null || !editingFolder) return null;
    const source = editingFolder.sources[genrePickerSourceIndex];
    if (!source) return null;
    return availableCatalogs.find((cat) => catalogForSource(cat, source)) ?? null;
  });

  function chooseGenre(genre: string | null) {
    if (!editingFolder || genrePickerSourceIndex === null) return;
    const index = genrePickerSourceIndex;
    editingFolder = {
      ...editingFolder,
      sources: editingFolder.sources.map((source, sourceIndex) =>
        sourceIndex === index ? { ...source, genre: genre ?? undefined } : source,
      ),
    };
    genrePickerSourceIndex = null;
  }

  function toggleFolderCatalog(cat: AvailableCollectionCatalog) {
    if (!editingFolder) return;
    const has = editingFolder.sources.some(
      (s) =>
        s.provider === "addon" &&
        s.addonId === cat.addonId &&
        s.type === cat.type &&
        s.catalogId === cat.catalogId,
    );
    if (has) {
      editingFolder = {
        ...editingFolder,
        sources: editingFolder.sources.filter(
          (s) =>
            !(
              s.provider === "addon" &&
              s.addonId === cat.addonId &&
              s.type === cat.type &&
              s.catalogId === cat.catalogId
            ),
        ),
      };
    } else {
      editingFolder = {
        ...editingFolder,
        sources: [
          ...editingFolder.sources,
          {
            provider: "addon",
            addonId: cat.addonId,
            type: cat.type,
            catalogId: cat.catalogId,
            genre: defaultCatalogGenre(cat.genreRequired, cat.genres, cat.defaultGenre),
          },
        ],
      };
    }
  }

  function removeFolderSourceAt(index: number) {
    if (!editingFolder) return;
    editingFolder = {
      ...editingFolder,
      sources: editingFolder.sources.filter((_, sourceIndex) => sourceIndex !== index),
    };
  }

  function catalogForFolderSource(source: CollectionFolder["sources"][number]) {
    return availableCatalogs.find((cat) => catalogForSource(cat, source)) ?? null;
  }

  const groupedCatalogs = $derived.by(() => {
    const groups = new Map<string, AvailableCollectionCatalog[]>();
    for (const catalog of availableCatalogs) {
      const list = groups.get(catalog.addonName);
      if (list) list.push(catalog);
      else groups.set(catalog.addonName, [catalog]);
    }
    return Array.from(groups.entries());
  });

  function isCatalogSelected(catalog: AvailableCollectionCatalog): boolean {
    if (!editingFolder) return false;
    return editingFolder.sources.some(
      (source) =>
        source.provider === "addon" &&
        source.addonId === catalog.addonId &&
        source.type === catalog.type &&
        source.catalogId === catalog.catalogId,
    );
  }

  /** `resolvedCatalogSources.size`: the addon catalogs only, not the TMDB and Trakt sources. */
  const selectedCatalogCount = $derived(
    editingFolder ? editingFolder.sources.filter((source) => addonCatalogSource(source) !== null).length : 0,
  );

  function selectedCatalogsInGroup(catalogs: AvailableCollectionCatalog[]): number {
    return catalogs.filter((catalog) => isCatalogSelected(catalog)).length;
  }

  function selectedGenreLabel(cat: AvailableCollectionCatalog | null, source: CollectionFolder["sources"][number]): string {
    if (source.genre) return source.genre;
    if (cat?.genreRequired) return t("collections_editor_select_genre");
    return t("collections_editor_all_genres");
  }

  function saveEditingFolder() {
    if (!editing || !editingFolder || !editingFolder.title.trim()) return;
    // `saveFolderEdit` keeps the values as typed: the title untrimmed, the cover of the selected
    // mode even when empty (`updateFolderCoverImage("")`), the GIF URL `ifBlank { null }`.
    const cleaned: CollectionFolder = {
      ...editingFolder,
      coverImageUrl: editingFolder.coverImageUrl != null ? folderCoverDraft : null,
      coverEmoji: editingFolder.coverEmoji != null ? folderEmojiDraft : null,
      focusGifUrl: folderFocusGifDraft.trim() ? folderFocusGifDraft : null,
    };
    const exists = editing.folders.some((f) => f.id === cleaned.id);
    editing = {
      ...editing,
      folders: exists
        ? editing.folders.map((f) => (f.id === cleaned.id ? cleaned : f))
        : [...editing.folders, cleaned],
    };
    editingFolder = null;
    genrePickerSourceIndex = null;
    editorPage = "root";
    focusLater(folderReturnFocus);
    folderReturnFocus = null;
  }

  function removeFolder(folderId: string) {
    if (!editing) return;
    const removingCurrent = editingFolder?.id === folderId;
    editing = {
      ...editing,
      folders: editing.folders.filter((f) => f.id !== folderId),
    };
    if (removingCurrent) {
      editingFolder = null;
      genrePickerSourceIndex = null;
      editorPage = "root";
      focusLater(folderReturnFocus);
      folderReturnFocus = null;
    }
  }

  function reorderFolders(from: number, to: number) {
    if (!editing || from === to || from < 0 || to < 0 || from >= editing.folders.length || to >= editing.folders.length) {
      return;
    }
    const folders = [...editing.folders];
    const [moved] = folders.splice(from, 1);
    folders.splice(to, 0, moved);
    editing = { ...editing, folders };
  }

  function startFolderDrag(event: PointerEvent, index: number) {
    startPointerReorder({
      event,
      listEl: foldersListEl,
      itemSelector: ".folder-card",
      startIndex: index,
      onStart: () => {
        folderDragFrom = index;
      },
      onCommit: (from, to) => reorderFolders(from, to),
      onEnd: () => {
        folderDragFrom = null;
      },
    });
  }

  // ---- TMDB and Trakt sources (`CollectionEditorRepository`) ----

  /** `addTmdbSources` / `addTraktSourcesToFolder`: appends (or replaces) and closes the picker. */
  function applySources(
    folderId: string,
    incoming: CollectionSource[],
    coverImageUrl: string | null,
    coverNeedsMetadataType: boolean,
    page: "tmdb" | "trakt",
  ): boolean {
    if (!editingFolder || editingFolder.id !== folderId) return false;
    const editingIndex = page === "trakt" ? traktPicker.editingIndex : null;
    const replace =
      editingIndex !== null && editingFolder.sources[editingIndex] !== undefined && isTrakt(editingFolder.sources[editingIndex]);
    const merged = mergeNewSources(editingFolder.sources, incoming, catalogRouteKey, editingIndex, replace);
    if (!merged) return false;
    const applyCover =
      (!coverNeedsMetadataType || merged.added.some((source) => COVER_METADATA_SOURCE_TYPES.includes(tmdbTypeOf(source)))) &&
      !!coverImageUrl?.trim() &&
      !folderCoverDraft.trim();
    editingFolder = applyCover
      ? { ...editingFolder, sources: merged.sources, coverImageUrl, coverEmoji: null }
      : { ...editingFolder, sources: merged.sources };
    if (applyCover) {
      folderCoverDraft = coverImageUrl ?? "";
      folderEmojiDraft = "";
    }
    if (page === "tmdb") {
      tmdbPicker = { ...tmdbPicker, input: "", titleInput: "", companyResults: [], collectionResults: [], searchError: null };
      if (editorPage === "tmdb") closeTmdbPicker();
    } else {
      traktPicker = { ...traktPicker, editingIndex: null, input: "", titleInput: "", searchResults: [], searchError: null };
      if (editorPage === "trakt") closeTraktPicker();
    }
    return true;
  }

  function openTmdbPicker() {
    pickerReturnFocus = activeElement();
    tmdbPicker = { ...tmdbPicker, searchError: null };
    editorPage = "tmdb";
    focusEditorStart("tmdb");
    if (tmdbPresets.length === 0) {
      collectionsTmdbPresets()
        .then((presets) => (tmdbPresets = presets))
        .catch((failure) => console.warn("tmdb presets failed", failure));
    }
  }

  /** `hideTmdbSourcePicker`. */
  function closeTmdbPicker() {
    tmdbPicker = { ...tmdbPicker, searchError: null };
    editorPage = "folder";
    focusLater(pickerReturnFocus);
    pickerReturnFocus = null;
  }

  async function tmdbMetadata(sourceType: string, id: number): Promise<TmdbSourceImportMetadata | null> {
    try {
      return await collectionsTmdbImportMetadata(sourceType, id);
    } catch {
      return null;
    }
  }

  /** `addTmdbSource` (presets, collection results): the TMDB title and cover of a cover source. */
  async function addTmdbSource(source: CollectionSource) {
    const folderId = editingFolder?.id;
    if (!folderId) return;
    if (source.tmdbId != null && COVER_METADATA_SOURCE_TYPES.includes(tmdbTypeOf(source))) {
      const metadata = await tmdbMetadata(tmdbTypeOf(source), source.tmdbId);
      applySources(
        folderId,
        [source.title?.trim() ? source : { ...source, title: metadata?.title ?? null }],
        metadata?.coverImageUrl ?? null,
        true,
        "tmdb",
      );
      return;
    }
    applySources(folderId, [source], null, true, "tmdb");
  }

  /** `addTmdbSourcesFromPicker`: the cover of the first cover source. */
  async function addTmdbSourcesFromPicker(sources: CollectionSource[]) {
    const folderId = editingFolder?.id;
    if (!folderId) return;
    const metadataSource = sources.find(
      (source) => source.tmdbId != null && COVER_METADATA_SOURCE_TYPES.includes(tmdbTypeOf(source)),
    );
    const metadata = metadataSource ? await tmdbMetadata(tmdbTypeOf(metadataSource), metadataSource.tmdbId!) : null;
    applySources(folderId, sources, metadata?.coverImageUrl ?? null, true, "tmdb");
  }

  /** `addTmdbSourceFromInput`. */
  async function addTmdbSourceFromInput() {
    const state = $state.snapshot(tmdbPicker);
    const folderId = editingFolder?.id;
    if (!folderId) return;
    const sourceType = sourceTypeForMode(state.mode);
    const id = parseTmdbId(state.input);
    if (sourceType !== "DISCOVER" && id === null) {
      tmdbPicker = { ...tmdbPicker, searchError: t("collections_editor_tmdb_invalid_id_error") };
      return;
    }
    const mediaTypes = inputMediaTypes(state, sourceType);
    const baseTitle = tmdbInputBaseTitle(t, state.titleInput, sourceType, id);
    const sources: CollectionSource[] = mediaTypes.map((mediaType) => ({
      provider: "tmdb",
      tmdbSourceType: sourceType,
      title: titleForMedia(
        baseTitle,
        mediaType,
        mediaTypes.length > 1,
        t("collections_editor_media_movies_suffix"),
        t("collections_editor_media_series_suffix"),
      ),
      tmdbId: id,
      mediaType,
      sortBy: state.sortBy,
      filters: { ...state.filters },
    }));
    if (sourceType === "LIST" || sourceType === "COLLECTION") {
      let metadata: TmdbSourceImportMetadata;
      try {
        metadata = await collectionsTmdbImportMetadata(sourceType, id!);
      } catch (failure) {
        tmdbPicker = { ...tmdbPicker, searchError: collectionSourceErrorText(failure, "collections_editor_tmdb_load_error") };
        return;
      }
      const title = state.titleInput.trim() ? state.titleInput : (metadata.title ?? baseTitle);
      applySources(folderId, sources.map((source) => ({ ...source, title })), metadata.coverImageUrl, true, "tmdb");
      return;
    }
    await addTmdbSourcesFromPicker(sources);
  }

  /** `searchTmdbCompanies` / `searchTmdbCollections`. */
  async function searchTmdb() {
    const query = tmdbPicker.input.trim();
    if (!query) return;
    const companies = tmdbPicker.mode === "PRODUCTION";
    try {
      if (companies) {
        const results = await collectionsTmdbSearchCompanies(query);
        tmdbPicker = { ...tmdbPicker, companyResults: results, searchError: null };
      } else {
        const results = await collectionsTmdbSearchCollections(query);
        tmdbPicker = { ...tmdbPicker, collectionResults: results, searchError: null };
      }
    } catch (failure) {
      const searchError = collectionSourceErrorText(failure, "collections_editor_tmdb_load_error");
      tmdbPicker = companies
        ? { ...tmdbPicker, companyResults: [], searchError }
        : { ...tmdbPicker, collectionResults: [], searchError };
    }
  }

  /** A company result: one source per selected type, with the picker's sort and filters. */
  function addTmdbCompany(result: { id: number; name: string | null }) {
    const title = result.name ?? t("collections_editor_tmdb_company_fallback", result.id);
    const state = $state.snapshot(tmdbPicker);
    void addTmdbSourcesFromPicker(
      selectedMediaTypes(state.mediaBoth, state.mediaType).map((mediaType) => ({
        provider: "tmdb",
        tmdbSourceType: "COMPANY",
        title: titleForMedia(
          title,
          mediaType,
          state.mediaBoth,
          t("collections_editor_tmdb_movies"),
          t("collections_editor_tmdb_series"),
        ),
        tmdbId: result.id,
        mediaType,
        sortBy: state.sortBy,
        filters: { ...state.filters },
      })),
    );
  }

  function addTmdbCollection(result: { id: number; name: string | null }) {
    void addTmdbSource({
      provider: "tmdb",
      tmdbSourceType: "COLLECTION",
      title: result.name ?? t("collections_editor_tmdb_collection_fallback", result.id),
      tmdbId: result.id,
      mediaType: "MOVIE",
      sortBy: tmdbPicker.sortBy,
    });
  }

  function setTmdbMedia(mediaType: MediaType | null) {
    tmdbPicker =
      mediaType === null
        ? { ...tmdbPicker, mediaBoth: true, mediaType: "MOVIE" }
        : { ...tmdbPicker, mediaBoth: false, mediaType };
  }

  function updateTmdbFilters(patch: Partial<TmdbCollectionFilters>) {
    tmdbPicker = { ...tmdbPicker, filters: { ...tmdbPicker.filters, ...patch } };
  }

  /** A text filter: blank clears it (`value.ifBlank { null }`). */
  function textFilter(key: keyof TmdbCollectionFilters, value: string) {
    updateTmdbFilters({ [key]: value.trim() ? value : null });
  }

  /**
   * A number filter (`toDoubleOrNull` / `toIntOrNull`): the field shows the parsed value again, as
   * Compose re-renders `value?.toString()`.
   */
  function numberFilter(key: keyof TmdbCollectionFilters, input: HTMLInputElement, kind: "double" | "int") {
    const value = kind === "double" ? kotlinToDoubleOrNull(input.value) : kotlinToIntOrNull(input.value);
    updateTmdbFilters({ [key]: value });
    input.value = numberFilterText(value, kind);
  }

  function numberFilterText(value: unknown, kind: "double" | "int"): string {
    if (typeof value !== "number") return "";
    return kind === "double" ? kotlinDoubleText(value) : String(value);
  }

  function tmdbModeLabel(mode: TmdbBuilderMode): string {
    const keys: Record<TmdbBuilderMode, string> = {
      PRESETS: "collections_editor_tmdb_presets",
      LIST: "collections_editor_tmdb_public_list_mode",
      PRODUCTION: "collections_editor_tmdb_production_mode",
      NETWORK: "collections_editor_tmdb_network_mode",
      COLLECTION: "collections_editor_tmdb_collection_mode",
      PERSON: "collections_editor_tmdb_person_mode",
      DIRECTOR: "collections_editor_tmdb_director_mode",
      DISCOVER: "collections_editor_tmdb_custom_mode",
    };
    return t(keys[mode]);
  }

  function tmdbModeHelp(mode: TmdbBuilderMode): string {
    const keys: Record<TmdbBuilderMode, string> = {
      PRESETS: "collections_editor_tmdb_help_presets",
      LIST: "collections_editor_tmdb_help_list",
      PRODUCTION: "collections_editor_tmdb_help_production",
      NETWORK: "collections_editor_tmdb_help_network",
      COLLECTION: "collections_editor_tmdb_help_collection",
      PERSON: "collections_editor_tmdb_help_person",
      DIRECTOR: "collections_editor_tmdb_help_director",
      DISCOVER: "collections_editor_tmdb_help_discover",
    };
    return t(keys[mode]);
  }

  /** `tmdbInputLabel` / `tmdbInputPlaceholder` / `tmdbInputHelper` / `tmdbTitlePlaceholder`. */
  function tmdbInputTexts(mode: TmdbBuilderMode): { label: string; placeholder: string; helper: string; title: string } {
    switch (mode) {
      case "LIST":
        return {
          label: t("collections_editor_tmdb_public_list"),
          placeholder: t("collections_editor_tmdb_list_placeholder"),
          helper: t("collections_editor_tmdb_list_helper"),
          title: t("collections_editor_tmdb_title_placeholder"),
        };
      case "NETWORK":
        return {
          label: t("collections_editor_tmdb_network_id"),
          placeholder: t("collections_editor_tmdb_network_placeholder"),
          helper: t("collections_editor_tmdb_network_helper"),
          title: t("collections_editor_tmdb_title_placeholder"),
        };
      case "COLLECTION":
        return {
          label: t("collections_editor_tmdb_collection_id"),
          placeholder: t("collections_editor_tmdb_collection_placeholder"),
          helper: t("collections_editor_tmdb_collection_helper"),
          title: t("collections_editor_tmdb_title_placeholder"),
        };
      case "PRODUCTION":
        return {
          label: t("collections_editor_tmdb_company_search"),
          placeholder: t("collections_editor_tmdb_company_placeholder"),
          helper: t("collections_editor_tmdb_search_helper"),
          title: t("collections_editor_tmdb_title_placeholder"),
        };
      case "PERSON":
      case "DIRECTOR":
        return {
          label: t("collections_editor_tmdb_person_id"),
          placeholder: t("collections_editor_tmdb_person_placeholder"),
          helper: t("collections_editor_tmdb_person_helper"),
          title: t(
            mode === "PERSON"
              ? "collections_editor_tmdb_person_title_placeholder"
              : "collections_editor_tmdb_director_title_placeholder",
          ),
        };
      default:
        return {
          label: t("collections_editor_tmdb_id_or_url"),
          placeholder: t("collections_editor_tmdb_id_or_url"),
          helper: "",
          title: t(
            mode === "DISCOVER"
              ? "collections_editor_tmdb_discover_title_placeholder"
              : "collections_editor_tmdb_title_placeholder",
          ),
        };
    }
  }

  /** `tmdbGenreQuickChips`. */
  const tmdbGenreChips = $derived<[string, string][]>(
    tmdbPicker.mediaType === "MOVIE"
      ? [
          [t("collections_editor_tmdb_genre_action"), "28"],
          [t("collections_editor_tmdb_genre_adventure"), "12"],
          [t("collections_editor_tmdb_genre_animation"), "16"],
          [t("collections_editor_tmdb_genre_comedy"), "35"],
          [t("collections_editor_tmdb_genre_horror"), "27"],
          [t("collections_editor_tmdb_genre_scifi"), "878"],
        ]
      : [
          [t("collections_editor_tmdb_genre_drama"), "18"],
          [t("collections_editor_tmdb_genre_comedy"), "35"],
          [t("collections_editor_tmdb_genre_animation"), "16"],
          [t("collections_editor_tmdb_genre_crime"), "80"],
          [t("collections_editor_tmdb_genre_scifi"), "10765"],
          [t("collections_editor_tmdb_genre_reality"), "10764"],
        ],
  );

  /** `showTraktSourcePicker` (no index) / `editTraktSource(index)`. */
  function openTraktPicker(editIndex: number | null) {
    const source = editIndex !== null ? editingFolder?.sources[editIndex] : null;
    if (editIndex !== null && !(source && isTrakt(source))) return;
    pickerReturnFocus = activeElement();
    const fresh = initialTraktPickerState();
    traktPicker = source
      ? {
          ...traktPicker,
          editingIndex: editIndex,
          input: source.traktListId != null ? String(source.traktListId) : "",
          titleInput: source.title ?? "",
          mediaType: mediaTypeOf(source.mediaType),
          mediaBoth: false,
          sortBy: normalizeTraktListSort(source.sortBy),
          sortHow: normalizeTraktSortHow(source.sortHow),
          searchResults: [],
          searchError: null,
        }
      : {
          ...fresh,
          trendingResults: traktPicker.trendingResults,
          popularResults: traktPicker.popularResults,
        };
    editorPage = "trakt";
    focusEditorStart("trakt");
    void loadTraktFeaturedLists();
  }

  /** `hideTraktSourcePicker`. */
  function closeTraktPicker() {
    traktPicker = { ...traktPicker, editingIndex: null, searchError: null };
    editorPage = "folder";
    focusLater(pickerReturnFocus);
    pickerReturnFocus = null;
  }

  /** `loadTraktFeaturedLists`: trending, then popular; a failure keeps the previous lists. */
  async function loadTraktFeaturedLists() {
    let trending: TraktListResult[] | null = null;
    let popular: TraktListResult[] | null = null;
    let error: string | null = null;
    try {
      trending = (await collectionsTraktProminentLists(true)).map((raw) => traktListResult(t, raw));
    } catch (failure) {
      error = collectionSourceErrorText(failure, "collections_trakt_request_failed");
    }
    try {
      popular = (await collectionsTraktProminentLists(false)).map((raw) => traktListResult(t, raw));
    } catch (failure) {
      error ??= collectionSourceErrorText(failure, "collections_trakt_request_failed");
    }
    traktPicker = {
      ...traktPicker,
      trendingResults: trending ?? traktPicker.trendingResults,
      popularResults: popular ?? traktPicker.popularResults,
      searchError: traktPicker.searchError ?? error,
    };
  }

  /** `searchTraktLists`: an id or URL resolves that list, anything else searches by name. */
  async function searchTraktLists() {
    const query = traktPicker.input.trim();
    if (!query) {
      traktPicker = { ...traktPicker, searchError: t("collections_editor_trakt_input_required") };
      return;
    }
    let results: TraktListResult[] = [];
    let error: string | null = null;
    try {
      if (isTraktListIdentifierInput(query)) {
        const metadata = await collectionsTraktListImportMetadata(query);
        const id = metadata.traktListId;
        if (id == null) throw new Error(t("collections_editor_trakt_load_error"));
        results = [
          {
            traktListId: id,
            title: metadata.title ?? t("collections_editor_trakt_list_title_format", id),
            subtitle: t("collections_editor_resolved_trakt_list"),
            coverImageUrl: metadata.coverImageUrl,
          },
        ];
      } else {
        results = (await collectionsTraktSearchLists(query)).map((raw) => traktListResult(t, raw));
      }
    } catch (failure) {
      error = collectionSourceErrorText(failure, "collections_editor_trakt_load_error");
    }
    traktPicker = {
      ...traktPicker,
      searchResults: results,
      searchError: error ?? (results.length === 0 ? t("collections_editor_trakt_no_lists_found") : null),
    };
  }

  function traktSources(title: string, listId: number): CollectionSource[] {
    const state = $state.snapshot(traktPicker);
    return selectedMediaTypes(state.mediaBoth, state.mediaType).map((mediaType) => ({
      provider: "trakt",
      title: titleForMedia(
        title,
        mediaType,
        state.mediaBoth,
        t("collections_editor_media_movies_suffix"),
        t("collections_editor_media_series_suffix"),
      ),
      traktListId: listId,
      mediaType,
      sortBy: normalizeTraktListSort(state.sortBy),
      sortHow: normalizeTraktSortHow(state.sortHow),
    }));
  }

  /** `addTraktSourceFromInput`: resolves the list first. */
  async function addTraktSourceFromInput() {
    const input = traktPicker.input.trim();
    const folderId = editingFolder?.id;
    if (!folderId) return;
    if (!input) {
      traktPicker = { ...traktPicker, searchError: t("collections_editor_trakt_id_url_required") };
      return;
    }
    let metadata: TraktPublicListImportMetadata;
    try {
      metadata = await collectionsTraktListImportMetadata(input);
    } catch (failure) {
      traktPicker = { ...traktPicker, searchError: collectionSourceErrorText(failure, "collections_editor_trakt_load_error") };
      return;
    }
    const listId = metadata.traktListId;
    if (listId == null) {
      traktPicker = { ...traktPicker, searchError: t("collections_editor_trakt_load_error") };
      return;
    }
    const title = traktPicker.titleInput.trim()
      ? traktPicker.titleInput
      : (metadata.title ?? t("collections_editor_trakt_list_title_format", listId));
    applySources(folderId, traktSources(title, listId), metadata.coverImageUrl, false, "trakt");
  }

  /** `addTraktSourceFromResult`. */
  function addTraktSourceFromResult(result: TraktListResult) {
    const folderId = editingFolder?.id;
    if (!folderId) return;
    const title = traktPicker.titleInput.trim() ? traktPicker.titleInput : result.title;
    applySources(folderId, traktSources(title, result.traktListId), result.coverImageUrl, false, "trakt");
  }

  function setTraktMedia(mediaType: MediaType | null) {
    traktPicker =
      mediaType === null
        ? { ...traktPicker, mediaBoth: true, mediaType: "MOVIE" }
        : { ...traktPicker, mediaBoth: false, mediaType };
  }

  /** The watch region field's placeholder (`placeholder = "US"`, the region TMDB assumes). */
  const TMDB_DEFAULT_WATCH_REGION = "US";

  type FilterKey = keyof TmdbCollectionFilters;
  type FilterRow =
    | { kind: "quick"; label: string; chips: [string, string][]; key: FilterKey }
    | { kind: "text" | "double" | "int"; label: string; key: FilterKey; placeholder: string; helper: string };

  /** The Filters panel of the Custom mode, in upstream order: quick chips, then their fields. */
  const tmdbFilterRows = $derived.by((): FilterRow[] => {
    const field = (
      kind: "text" | "double" | "int",
      key: FilterKey,
      label: string,
      placeholder: string,
      helper: string,
    ): FilterRow => ({ kind, key, label: t(label), placeholder: t(placeholder), helper: t(helper) });
    const quick = (key: FilterKey, label: string, chips: [string, string][]): FilterRow => ({
      kind: "quick",
      key,
      label: t(label),
      chips: chips.map(([chipLabel, value]) => [t(chipLabel), value]),
    });
    const movie = tmdbPicker.mediaType === "MOVIE";
    return [
      { kind: "quick", key: "withGenres", label: t("collections_editor_tmdb_quick_genres"), chips: tmdbGenreChips },
      field(
        "text",
        "withGenres",
        "collections_editor_tmdb_genres",
        movie ? "collections_editor_tmdb_genres_movie_placeholder" : "collections_editor_tmdb_genres_series_placeholder",
        "collections_editor_tmdb_genres_helper",
      ),
      field(
        "text",
        "withoutGenres",
        "collections_editor_tmdb_without_genres",
        "collections_editor_tmdb_without_genres_placeholder",
        "collections_editor_tmdb_without_genres_helper",
      ),
      field(
        "text",
        "releaseDateGte",
        "collections_editor_tmdb_date_from",
        "collections_editor_tmdb_date_from_placeholder",
        "collections_editor_tmdb_date_helper",
      ),
      field(
        "text",
        "releaseDateLte",
        "collections_editor_tmdb_date_to",
        "collections_editor_tmdb_date_to_placeholder",
        "collections_editor_tmdb_date_helper",
      ),
      field(
        "double",
        "voteAverageGte",
        "collections_editor_tmdb_rating_min",
        "collections_editor_tmdb_rating_min_placeholder",
        "collections_editor_tmdb_rating_helper",
      ),
      field(
        "double",
        "voteAverageLte",
        "collections_editor_tmdb_rating_max",
        "collections_editor_tmdb_rating_max_placeholder",
        "collections_editor_tmdb_rating_helper",
      ),
      field(
        "int",
        "voteCountGte",
        "collections_editor_tmdb_votes_min",
        "collections_editor_tmdb_votes_min_placeholder",
        "collections_editor_tmdb_votes_helper",
      ),
      quick("withOriginalLanguage", "collections_editor_tmdb_quick_languages", [
        ["collections_editor_tmdb_language_english", "en"],
        ["collections_editor_tmdb_language_korean", "ko"],
        ["collections_editor_tmdb_language_japanese", "ja"],
        ["collections_editor_tmdb_language_hindi", "hi"],
        ["collections_editor_tmdb_language_spanish", "es"],
      ]),
      field(
        "text",
        "withOriginalLanguage",
        "collections_editor_tmdb_language",
        "collections_editor_tmdb_language_placeholder",
        "collections_editor_tmdb_language_helper",
      ),
      quick("withOriginCountry", "collections_editor_tmdb_quick_countries", [
        ["collections_editor_tmdb_country_us", "US"],
        ["collections_editor_tmdb_country_korea", "KR"],
        ["collections_editor_tmdb_country_japan", "JP"],
        ["collections_editor_tmdb_country_india", "IN"],
        ["collections_editor_tmdb_country_uk", "GB"],
      ]),
      field(
        "text",
        "withOriginCountry",
        "collections_editor_tmdb_country",
        "collections_editor_tmdb_country_placeholder",
        "collections_editor_tmdb_country_helper",
      ),
      quick("withKeywords", "collections_editor_tmdb_quick_keywords", [
        ["collections_editor_tmdb_keyword_superhero", "9715"],
        ["collections_editor_tmdb_keyword_based_on_novel", "818"],
        ["collections_editor_tmdb_keyword_time_travel", "4379"],
        ["collections_editor_tmdb_keyword_space", "9882"],
      ]),
      field(
        "text",
        "withKeywords",
        "collections_editor_tmdb_keywords",
        "collections_editor_tmdb_keywords_placeholder",
        "collections_editor_tmdb_keywords_helper",
      ),
      field(
        "text",
        "withoutKeywords",
        "collections_editor_tmdb_without_keywords",
        "collections_editor_tmdb_without_keywords_placeholder",
        "collections_editor_tmdb_without_keywords_helper",
      ),
      quick("withCompanies", "collections_editor_tmdb_quick_studios", [
        ["collections_editor_tmdb_studio_marvel", "420"],
        ["collections_editor_tmdb_studio_disney", "2"],
        ["collections_editor_tmdb_studio_pixar", "3"],
        ["collections_editor_tmdb_studio_lucasfilm", "1"],
        ["collections_editor_tmdb_studio_warner", "174"],
      ]),
      field(
        "text",
        "withCompanies",
        "collections_editor_tmdb_companies",
        "collections_editor_tmdb_companies_placeholder",
        "collections_editor_tmdb_companies_helper",
      ),
      field(
        "text",
        "withoutCompanies",
        "collections_editor_tmdb_without_companies",
        "collections_editor_tmdb_without_companies_placeholder",
        "collections_editor_tmdb_without_companies_helper",
      ),
      quick("withNetworks", "collections_editor_tmdb_quick_networks", [
        ["collections_editor_tmdb_network_netflix", "213"],
        ["collections_editor_tmdb_network_hbo", "49"],
        ["collections_editor_tmdb_network_disney_plus", "2739"],
        ["collections_editor_tmdb_network_prime_video", "1024"],
        ["collections_editor_tmdb_network_hulu", "453"],
      ]),
      field(
        "text",
        "withNetworks",
        "collections_editor_tmdb_networks",
        "collections_editor_tmdb_networks_placeholder",
        "collections_editor_tmdb_networks_helper",
      ),
      field(
        "int",
        "year",
        "collections_editor_tmdb_year",
        "collections_editor_tmdb_year_placeholder",
        "collections_editor_tmdb_year_helper",
      ),
      quick("withWatchProviders", "collections_editor_tmdb_quick_watch_providers", [
        ["collections_editor_tmdb_watch_provider_netflix", "8"],
        ["collections_editor_tmdb_watch_provider_prime", "119"],
        ["collections_editor_tmdb_watch_provider_disney", "337"],
        ["collections_editor_tmdb_watch_provider_apple", "350"],
        ["collections_editor_tmdb_watch_provider_hulu", "15"],
      ]),
      field(
        "text",
        "withWatchProviders",
        "collections_editor_tmdb_watch_providers",
        "collections_editor_tmdb_watch_providers_placeholder",
        "collections_editor_tmdb_watch_providers_helper",
      ),
      field(
        "text",
        "withoutWatchProviders",
        "collections_editor_tmdb_without_watch_providers",
        "collections_editor_tmdb_without_watch_providers_placeholder",
        "collections_editor_tmdb_without_watch_providers_helper",
      ),
      quick("watchRegion", "collections_editor_tmdb_quick_watch_regions", [
        ["collections_editor_tmdb_country_us", "US"],
        ["collections_editor_tmdb_country_uk", "GB"],
        ["collections_editor_tmdb_country_ca", "CA"],
        ["collections_editor_tmdb_country_au", "AU"],
        ["collections_editor_tmdb_country_de", "DE"],
      ]),
      {
        kind: "text",
        key: "watchRegion",
        label: t("collections_editor_tmdb_watch_region"),
        placeholder: TMDB_DEFAULT_WATCH_REGION,
        helper: t("collections_editor_tmdb_watch_region_helper"),
      },
    ];
  });

  const tmdbControls = $derived(tmdbModeControls(tmdbPicker.mode));
  const tmdbTexts = $derived(tmdbInputTexts(tmdbPicker.mode));
</script>

<!-- `PickerPanel`: a surface card with a titleMedium SemiBold title, an optional subtitle and the
     content 12 dp below. -->
{#snippet pickerPanel(title: string, subtitle: string | null, body: Snippet)}
  <div class="surface-card picker-panel">
    <div class="picker-panel-head">
      <span class="picker-panel-title">{title}</span>
      {#if subtitle?.trim()}<span class="picker-panel-subtitle">{subtitle}</span>{/if}
    </div>
    {@render body()}
  </div>
{/snippet}

<!-- `PickerOptionRow(selected = false)`. -->
{#snippet optionRow(title: string, subtitle: string | null, onclick: () => void)}
  <button type="button" class="picker-option" {onclick}>
    <span class="picker-option-copy">
      <span class="picker-option-title">{title}</span>
      {#if subtitle?.trim()}<span class="picker-option-subtitle single-line">{subtitle}</span>{/if}
    </span>
  </button>
{/snippet}

<!-- `PickerSectionLabel`: the upper-cased `NuvioSectionLabel`, 4 dp above and 2 dp below. -->
{#snippet sectionLabel(text: string)}
  <h3 class="section-label bare picker-section-label">{text.toUpperCase()}</h3>
{/snippet}

<!-- The Movies / Series / Both `FilterChip`s of the Type panel. -->
{#snippet mediaChips(mediaType: MediaType, mediaBoth: boolean, select: (mediaType: MediaType | null) => void)}
  <div class="chips">
    <button type="button" class="chip-btn" class:active={mediaType === "MOVIE" && !mediaBoth} onclick={() => select("MOVIE")}>
      {t("collections_editor_tmdb_movies")}
    </button>
    <button type="button" class="chip-btn" class:active={mediaType === "TV" && !mediaBoth} onclick={() => select("TV")}>
      {t("collections_editor_tmdb_series")}
    </button>
    <button type="button" class="chip-btn" class:active={mediaBoth} onclick={() => select(null)}>
      {t("collections_editor_tmdb_both")}
    </button>
  </div>
{/snippet}

<!-- `TmdbLabeledField` / `TmdbFilterField`: bodyMedium Medium label, `NuvioInputField` with its
     placeholder, bodySmall helper (6 dp apart). -->
{#snippet labeledField(
  label: string,
  value: string,
  oninput: (value: string) => void,
  placeholder: string,
  helper: string,
  name: string | null = null,
)}
  <label class="labeled-field">
    <span class="labeled-field-label">{label}</span>
    <input
      class="input-field"
      type="text"
      autocomplete="off"
      spellcheck="false"
      data-field={name}
      {value}
      {placeholder}
      oninput={(event) => oninput(event.currentTarget.value)}
    />
    {#if helper.trim()}<span class="labeled-field-helper">{helper}</span>{/if}
  </label>
{/snippet}

<!-- A number filter (`toDoubleOrNull()` / `toIntOrNull()`), shown as `value?.toString()`. -->
{#snippet numberField(
  label: string,
  key: keyof TmdbCollectionFilters,
  kind: "double" | "int",
  placeholder: string,
  helper: string,
)}
  <label class="labeled-field">
    <span class="labeled-field-label">{label}</span>
    <input
      class="input-field"
      type="text"
      autocomplete="off"
      spellcheck="false"
      data-field={key}
      value={numberFilterText(tmdbPicker.filters[key], kind)}
      {placeholder}
      oninput={(event) => numberFilter(key, event.currentTarget, kind)}
    />
    {#if helper.trim()}<span class="labeled-field-helper">{helper}</span>{/if}
  </label>
{/snippet}

<!-- `TmdbQuickChips`: a bodyMedium Medium label over unselected `FilterChip`s. -->
{#snippet quickChips(label: string, chips: [string, string][], onSelect: (value: string) => void)}
  <div class="quick-chips">
    <span class="quick-chips-label">{label}</span>
    <div class="chips">
      {#each chips as [chipLabel, value] (chipLabel + value)}
        <button type="button" class="chip-btn" onclick={() => onSelect(value)}>{chipLabel}</button>
      {/each}
    </div>
  </div>
{/snippet}

<!-- `TraktResultSection`: nothing when empty. -->
{#snippet traktResultSection(title: string, results: TraktListResult[])}
  {#if results.length > 0}
    {@render sectionLabel(title)}
    {#each results as result, index (String(result.traktListId) + ":" + index)}
      {@render optionRow(result.title, result.subtitle, () => addTraktSourceFromResult(result))}
    {/each}
  {/if}
{/snippet}

<div class="collections-management" style:display={editing ? "none" : null}>
  <div class="management-body">
    <div class="surface-card">
      <span class="summary-text">
        {t("collections_count_summary", collections.length, totalFolders)}
      </span>
    </div>
    <button type="button" class="primary-button" onclick={createCollection}>
      {t("collections_new")}
    </button>
    {#if collections.length > 0}
      <h3 class="section-label bare">{t("collections_your_collections")}</h3>
      <div class="collection-list" bind:this={collectionsListEl}>
        {#each collections as col, index (col.id)}
          <div class="surface-card collection-card" class:dragging={dragFrom === index} class:drag-over={dragOver === index}>
            <div class="collection-info">
              <span class="collection-name">{col.title}</span>
              <span class="collection-meta">{collectionSummary(col)}</span>
            </div>
            <div class="collection-actions">
              <button
                type="button"
                class="icon-button muted drag-handle"
                aria-label={t("action_reorder")}
                title={t("action_reorder")}
                data-drag-scroll-ignore
                onpointerdown={(event) => startCollectionDrag(event, index)}
              >
                <Icon name="dragHandle" size={20} />
              </button>
              <span class="action-spacer"></span>
              <button
                type="button"
                class="icon-button accent"
                aria-label={t("action_edit")}
                title={t("action_edit")}
                onclick={() => editCollection(col)}
              >
                <Icon name="edit" size={20} />
              </button>
              <button
                type="button"
                class="icon-button error"
                aria-label={t("action_delete")}
                title={t("action_delete")}
                onclick={() => (deleteCandidate = col)}
              >
                <Icon name="delete" size={20} />
              </button>
            </div>
          </div>
        {/each}
      </div>
    {:else}
      <div class="surface-card empty-card">
        <span class="empty-icon"><Icon name="folder" size={40} /></span>
        <span class="empty-title">{t("collections_empty_title")}</span>
        <span class="empty-subtitle">{t("collections_empty_subtitle")}</span>
      </div>
    {/if}
  </div>
</div>

{#if deleteCandidate}
  <NuvioStatusModal
    title={t("collections_delete_title")}
    message={t("collections_delete_message", deleteCandidate.title)}
    destructive
    confirmText={t("action_delete")}
    dismissText={t("action_cancel")}
    onConfirm={() => void deleteCollection(deleteCandidate!.id)}
    onDismiss={() => (deleteCandidate = null)}
  />
{/if}

{#if editing}
  <div class="collection-editor-route" data-compose-route>
    <header class="editor-header">
      <div class="editor-leading">
        <button type="button" class="editor-back" aria-label={t("action_back")} title={t("action_back")} onclick={editorBack}>
          <Icon name="arrowBack" size={24} />
        </button>
        <h1>{editorTitle}</h1>
      </div>
      <div class="editor-actions">
        <FullscreenActionButton size={48} iconSize={24} />
      </div>
    </header>
    <div class="editor-pages">
      <div class="editor-page" data-editor-page="root" style:display={editorPage === "root" ? null : "none"}>
        <div class="editor-scroll">
          <div class="editor-inner">
            <NuvioInputField bind:value={editing.title} placeholder={t("collections_editor_placeholder_name")} />
            <NuvioInputField bind:value={collectionBackdropDraft} placeholder={t("collections_editor_placeholder_backdrop")} />
            <div class="surface-card switch-card">
              <SettingsSwitchRow
                title={t("collections_editor_pin_above")}
                description={t("collections_editor_pin_above_desc")}
                checked={editing.pinToTop}
                padded={false}
                onchange={(checked) => {
                  if (editing) editing = { ...editing, pinToTop: checked };
                }}
              />
            </div>
            <div class="surface-card editor-pad">
              <span class="field-title">{t("collections_editor_view_mode")}</span>
              <div class="chips">
                {#each VIEW_MODES as mode (mode.value)}
                  <button
                    type="button"
                    class="chip-btn"
                    class:active={editing.viewMode === mode.value}
                    aria-pressed={editing.viewMode === mode.value}
                    onclick={() => {
                      if (editing) editing = { ...editing, viewMode: mode.value };
                    }}
                  >
                    {#if editing.viewMode === mode.value}<Icon name="check" size={18} />{/if}
                    {mode.labelKey ? t(mode.labelKey) : mode.label ?? ""}
                  </button>
                {/each}
              </div>
            </div>
            <div class="surface-card switch-card">
              <SettingsSwitchRow
                title={t("collections_editor_show_all_tab")}
                description={t("collections_editor_show_all_tab_desc")}
                checked={editing.showAllTab}
                padded={false}
                onchange={(checked) => {
                  if (editing) editing = { ...editing, showAllTab: checked };
                }}
              />
            </div>
            <div class="folders-head">
              <h3 class="section-label bare">{t("collections_editor_folders")}</h3>
              <button type="button" class="text-button" data-editor-action="add-folder" onclick={addFolder}>
                <Icon name="add" size={18} />
                <span>{t("collections_editor_add_folder")}</span>
              </button>
            </div>
            {#if editing.folders.length > 0}
              <div class="folder-cards" bind:this={foldersListEl}>
                {#each editing.folders as folder, idx (folder.id)}
                  <div class="surface-card folder-card" class:dragging={folderDragFrom === idx}>
                    <div class="folder-card-head">
                      {#if folder.coverEmoji}
                        <span class="folder-cover-emoji">{folder.coverEmoji}</span>
                      {/if}
                      <div class="folder-meta">
                        <span class="folder-title">{folder.title}</span>
                        <span class="folder-sub">
                          {t("collections_editor_source_count", folder.sources.length || folder.catalogSources.length, posterShapeLabel(folder.tileShape))}
                        </span>
                      </div>
                    </div>
                    <div class="folder-actions">
                      <button
                        type="button"
                        class="icon-button muted drag-handle"
                        aria-label={t("action_reorder")}
                        title={t("action_reorder")}
                        data-drag-scroll-ignore
                        onpointerdown={(event) => startFolderDrag(event, idx)}
                      >
                        <Icon name="dragHandle" size={20} />
                      </button>
                      <span class="action-spacer"></span>
                      <button
                        type="button"
                        class="icon-button accent"
                        aria-label={t("action_edit")}
                        title={t("action_edit")}
                        onclick={() => editFolder(folder)}
                      >
                        <Icon name="edit" size={20} />
                      </button>
                      <button
                        type="button"
                        class="icon-button error"
                        aria-label={t("action_delete")}
                        title={t("action_delete")}
                        onclick={() => removeFolder(folder.id)}
                      >
                        <Icon name="delete" size={20} />
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {:else}
              <div class="surface-card empty-folders-card">
                <span class="empty-title">{t("collections_editor_folder_empty_title")}</span>
                <span class="empty-subtitle">{t("collections_editor_folder_empty_subtitle")}</span>
              </div>
            {/if}
          </div>
        </div>
        <div class="editor-bottom-bar">
          <button
            type="button"
            class="primary-button"
            disabled={editing.title.trim().length === 0}
            onclick={() => void saveEditingCollection()}
          >
            {collections.some((collection) => collection.id === editing?.id)
              ? t("collections_editor_save_changes")
              : t("collections_editor_create_collection")}
          </button>
        </div>
      </div>

      {#if editingFolder}
        <div class="editor-page" data-editor-page="folder" style:display={editorPage === "folder" ? null : "none"}>
          <div class="editor-scroll">
            <div class="editor-inner">
              <div class="surface-card editor-pad">
                <p class="editor-help">{t("collections_editor_folder_editor_help")}</p>
              </div>
              <div class="section-head">
                <h3 class="section-label bare">{t("collections_editor_section_basics")}</h3>
              </div>
              <div class="surface-card editor-pad">
                <NuvioInputField bind:value={editingFolder.title} placeholder={t("collections_editor_placeholder_folder")} />
              </div>
              <div class="section-head">
                <h3 class="section-label bare">{t("collections_editor_section_appearance")}</h3>
              </div>
              <div class="surface-card editor-pad">
                <div class="chip-row">
                  <span class="field-title">{t("collections_editor_cover")}</span>
                  <div class="chips">
                    <button
                      type="button"
                      class="chip-btn"
                      class:active={editingFolder.coverEmoji == null && editingFolder.coverImageUrl == null}
                      onclick={() => {
                        if (!editingFolder) return;
                        editingFolder = { ...editingFolder, coverEmoji: null, coverImageUrl: null };
                        folderEmojiDraft = "";
                        folderCoverDraft = "";
                      }}
                    >
                      {t("collections_editor_cover_none")}
                    </button>
                    <button
                      type="button"
                      class="chip-btn"
                      class:active={editingFolder.coverEmoji != null}
                      onclick={() => {
                        if (editingFolder && editingFolder.coverEmoji == null) {
                          editingFolder = { ...editingFolder, coverEmoji: "📁", coverImageUrl: null };
                          folderEmojiDraft = "📁";
                          folderCoverDraft = "";
                        }
                      }}
                    >
                      {t("collections_editor_cover_emoji")}
                    </button>
                    <button
                      type="button"
                      class="chip-btn"
                      class:active={editingFolder.coverImageUrl != null}
                      onclick={() => {
                        if (editingFolder && editingFolder.coverImageUrl == null) {
                          editingFolder = { ...editingFolder, coverEmoji: null, coverImageUrl: "" };
                          folderEmojiDraft = "";
                          folderCoverDraft = "";
                        }
                      }}
                    >
                      {t("collections_editor_cover_image_url")}
                    </button>
                  </div>
                </div>
                {#if editingFolder.coverEmoji != null}
                  <div class="emoji-field">
                    <NuvioInputField bind:value={folderEmojiDraft} placeholder={t("collections_editor_cover_emoji")} />
                  </div>
                {/if}
                {#if editingFolder.coverImageUrl != null}
                  <NuvioInputField bind:value={folderCoverDraft} placeholder={t("collections_editor_cover_image_url")} />
                {/if}
                <NuvioInputField bind:value={folderFocusGifDraft} placeholder={t("collections_editor_placeholder_gif")} />
              </div>
              <div class="surface-card editor-pad">
                <div class="chip-row">
                  <span class="field-title">{t("collections_editor_tile_shape")}</span>
                  <div class="chips">
                    {#each TILE_SHAPES as shape (shape.value)}
                      <button
                        type="button"
                        class="chip-btn"
                        class:active={editingFolder.tileShape === shape.value}
                        aria-pressed={editingFolder.tileShape === shape.value}
                        onclick={() => {
                          if (editingFolder) editingFolder = { ...editingFolder, tileShape: shape.value };
                        }}
                      >
                        {#if editingFolder.tileShape === shape.value}<Icon name="check" size={18} />{/if}
                        {shape.labelKey ? t(shape.labelKey) : shape.label ?? ""}
                      </button>
                    {/each}
                  </div>
                </div>
                <SettingsSwitchRow
                  title={t("collections_editor_show_gif_when_configured")}
                  description={t("collections_editor_show_gif_when_configured_desc")}
                  checked={editingFolder.mobileFocusGifEnabled}
                  padded={false}
                  onchange={(checked) => {
                    // `updateFolderMobileFocusGifEnabled`: this device only (RCOL-05).
                    if (editingFolder) editingFolder = { ...editingFolder, mobileFocusGifEnabled: checked };
                  }}
                />
                <SettingsSwitchRow
                  title={t("collections_editor_hide_title")}
                  description={t("collections_editor_hide_title_desc")}
                  checked={editingFolder.hideTitle}
                  padded={false}
                  onchange={(checked) => {
                    if (editingFolder) editingFolder = { ...editingFolder, hideTitle: checked };
                  }}
                />
              </div>
              <div class="section-head">
                <h3 class="section-label bare">{t("collections_editor_section_catalog_sources")}</h3>
                <!-- `FlowRow(spacedBy(4.dp))` of the TMDB, Trakt and catalog `TextButton`s. -->
                <div class="source-actions">
                  <button type="button" class="text-button" data-editor-action="add-tmdb" onclick={openTmdbPicker}>
                    <Icon name="roundedAdd" size={18} />
                    <span>{t("source_tmdb")}</span>
                  </button>
                  <button type="button" class="text-button" data-editor-action="add-trakt" onclick={() => openTraktPicker(null)}>
                    <Icon name="roundedAdd" size={18} />
                    <span>{t("collections_editor_add_trakt_source")}</span>
                  </button>
                  <button type="button" class="text-button" data-editor-action="add-catalog" onclick={openCatalogPicker}>
                    <Icon name="roundedAdd" size={18} />
                    <span>{t("collections_editor_add_catalog")}</span>
                  </button>
                </div>
              </div>
              {#if editingFolder.sources.length === 0}
                <div class="surface-card editor-pad">
                  <span class="source-empty-title">{t("collections_editor_catalog_sources_empty_title")}</span>
                  <span class="source-empty-subtitle">{t("collections_editor_catalog_sources_empty_subtitle")}</span>
                </div>
              {:else}
                <div class="source-cards">
                  {#each editingFolder.sources as source, index (String(source.provider) + ":" + catalogRouteKey(source) + ":" + String(index))}
                    {#if isTmdb(source)}
                      <!-- `FolderTmdbSourceCard`. -->
                      <div class="surface-card source-card" data-source-card="tmdb">
                        <div class="source-head">
                          <div class="folder-meta">
                            <span class="source-title">{source.title?.trim() ? source.title : t("source_tmdb")}</span>
                            <span class="source-provider">{t("source_tmdb")}</span>
                          </div>
                          <button
                            type="button"
                            class="icon-button error"
                            aria-label={t("action_remove")}
                            title={t("action_remove")}
                            onclick={() => removeFolderSourceAt(index)}
                          >
                            <Icon name="roundedClose" size={20} />
                          </button>
                        </div>
                        <span class="source-meta">{tmdbSourceSubtitle(t, source)}</span>
                      </div>
                    {:else if isTrakt(source)}
                      <!-- `FolderTraktSourceCard`. -->
                      <div class="surface-card source-card" data-source-card="trakt">
                        <div class="source-head">
                          <div class="folder-meta">
                            <span class="source-title">{source.title?.trim() ? source.title : t("source_trakt")}</span>
                            <span class="source-provider">{t("source_trakt")}</span>
                          </div>
                          <button
                            type="button"
                            class="icon-button accent"
                            aria-label={t("action_edit")}
                            title={t("action_edit")}
                            onclick={() => openTraktPicker(index)}
                          >
                            <Icon name="roundedEdit" size={20} />
                          </button>
                          <button
                            type="button"
                            class="icon-button error"
                            aria-label={t("action_remove")}
                            title={t("action_remove")}
                            onclick={() => removeFolderSourceAt(index)}
                          >
                            <Icon name="roundedClose" size={20} />
                          </button>
                        </div>
                        <span class="source-meta">
                          {traktSourceSubtitle(t, source, normalizeTraktListSort, normalizeTraktSortHow)}
                        </span>
                      </div>
                    {:else if addonCatalogSource(source)}
                      {@const cat = catalogForFolderSource(source)}
                      <div class="surface-card source-card">
                        <div class="source-head">
                          <div class="folder-meta">
                            <span class="source-title">{cat?.catalogName ?? source.catalogId}</span>
                            <span class="source-addon">{cat?.addonName ?? source.addonId ?? ""}</span>
                          </div>
                          <button
                            type="button"
                            class="icon-button error"
                            aria-label={t("action_remove")}
                            title={t("action_remove")}
                            onclick={() => removeFolderSourceAt(index)}
                          >
                            <Icon name="roundedClose" size={20} />
                          </button>
                        </div>
                        <span class="source-meta">{typeLabel(source.type ?? "")} · {source.catalogId}</span>
                        {#if cat && cat.genres.length > 0}
                          <button type="button" class="genre-row" onclick={() => (genrePickerSourceIndex = index)}>
                            <span class="genre-text">
                              <span class="genre-label">{t("collections_editor_genre_filter")}</span>
                              <span class="genre-value">{selectedGenreLabel(cat, source)}</span>
                            </span>
                            <span class="text-button">{t("collections_editor_choose_genre")}</span>
                          </button>
                        {/if}
                      </div>
                    {/if}
                  {/each}
                </div>
              {/if}
            </div>
          </div>
          <div class="editor-bottom-bar">
            <button
              type="button"
              class="primary-button"
              disabled={editingFolder.title.trim().length === 0}
              onclick={saveEditingFolder}
            >
              {t("collections_editor_save")}
            </button>
          </div>
        </div>

        {#if editorPage === "catalogs"}
          <div class="editor-page" data-editor-page="catalogs">
            <div class="editor-scroll">
              <div class="editor-inner">
                <div class="surface-card picker-help-card">
                  <div class="picker-help-copy">
                    <span class="picker-help-text">{t("collections_editor_select_catalogs_description")}</span>
                    <span class="picker-help-count">{t("collections_editor_selected_count", selectedCatalogCount)}</span>
                  </div>
                </div>
                {#each groupedCatalogs as [addonName, catalogs] (addonName)}
                  {@const selectedCount = selectedCatalogsInGroup(catalogs)}
                  <div class="surface-card picker-panel">
                    <div class="picker-panel-head">
                      <span class="picker-panel-title">{addonName}</span>
                      <span class="picker-panel-subtitle">
                        {selectedCount > 0
                          ? t("collections_editor_catalog_selected_count", selectedCount)
                          : t("collections_editor_catalog_count", catalogs.length)}
                      </span>
                    </div>
                    <div class="picker-options">
                      {#each catalogs as cat, idx (cat.addonId + ":" + cat.type + ":" + cat.catalogId)}
                        {@const selected = isCatalogSelected(cat)}
                        <button
                          type="button"
                          class="picker-option"
                          class:selected
                          onclick={() => toggleFolderCatalog(cat)}
                        >
                          <span class="picker-option-copy">
                            <span class="picker-option-title">{cat.catalogName}</span>
                            <span class="picker-option-subtitle">{typeLabel(cat.type)}</span>
                          </span>
                          {#if selected}
                            <span class="picker-option-check" aria-label={t("cd_selected")}>
                              <Icon name="check" size={20} />
                            </span>
                          {/if}
                        </button>
                        {#if idx < catalogs.length - 1}<div class="picker-divider"></div>{/if}
                      {/each}
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          </div>
        {/if}

        {#if editorPage === "tmdb"}
          <!-- `TmdbSourcePickerScreen`. -->
          <div class="editor-page" data-editor-page="tmdb">
            <div class="editor-scroll">
              <div class="editor-inner">
                <div class="chips">
                  {#each TMDB_BUILDER_MODES as mode (mode)}
                    <button
                      type="button"
                      class="chip-btn"
                      class:active={tmdbPicker.mode === mode}
                      aria-pressed={tmdbPicker.mode === mode}
                      onclick={() => (tmdbPicker = withTmdbBuilderMode(tmdbPicker, mode))}
                    >
                      {#if tmdbPicker.mode === mode}<Icon name="roundedCheck" size={18} />{/if}
                      {tmdbModeLabel(mode)}
                    </button>
                  {/each}
                </div>
                <div class="surface-card editor-pad">
                  <p class="picker-mode-help">{tmdbModeHelp(tmdbPicker.mode)}</p>
                </div>
                {#if tmdbPicker.mode !== "PRESETS"}
                  <div class="surface-card editor-pad">
                    {#if tmdbControls.requiresId}
                      {@render labeledField(
                        tmdbTexts.label,
                        tmdbPicker.input,
                        (value) => (tmdbPicker = { ...tmdbPicker, input: value, searchError: null }),
                        tmdbTexts.placeholder,
                        tmdbTexts.helper,
                        "tmdb-input",
                      )}
                    {/if}
                    {@render labeledField(
                      t("collections_editor_tmdb_display_title"),
                      tmdbPicker.titleInput,
                      (value) => (tmdbPicker = { ...tmdbPicker, titleInput: value }),
                      tmdbTexts.title,
                      t("collections_editor_tmdb_title_helper"),
                      "tmdb-title",
                    )}
                    {#if tmdbPicker.searchError !== null}
                      <span class="picker-error">{tmdbPicker.searchError}</span>
                    {/if}
                  </div>
                {/if}
                {#if tmdbPicker.mode === "PRODUCTION" && tmdbPicker.companyResults.length > 0}
                  {@render sectionLabel(t("collections_editor_tmdb_search_results"))}
                  {#each tmdbPicker.companyResults as result, index (index)}
                    {@render optionRow(
                      result.name ?? t("collections_editor_tmdb_company_fallback", result.id),
                      [t("collections_editor_tmdb_subtitle_production"), ...(result.originCountry != null ? [result.originCountry] : [])].join(" • "),
                      () => addTmdbCompany(result),
                    )}
                  {/each}
                {/if}
                {#if tmdbPicker.mode === "COLLECTION" && tmdbPicker.collectionResults.length > 0}
                  {@render sectionLabel(t("collections_editor_tmdb_search_results"))}
                  {#each tmdbPicker.collectionResults as result, index (index)}
                    {@render optionRow(
                      result.name ?? t("collections_editor_tmdb_collection_fallback", result.id),
                      t("collections_editor_tmdb_collection"),
                      () => addTmdbCollection(result),
                    )}
                  {/each}
                {/if}
                {#if tmdbControls.media}
                  {#snippet tmdbTypeChips()}
                    {@render mediaChips(tmdbPicker.mediaType, tmdbPicker.mediaBoth, setTmdbMedia)}
                  {/snippet}
                  {@render pickerPanel(t("collections_editor_tmdb_type"), null, tmdbTypeChips)}
                {/if}
                {#if tmdbControls.sort}
                  {#snippet tmdbSortRow()}
                    <div class="chips">
                      {#each tmdbSortChips(tmdbPicker) as sort (sort)}
                        <button
                          type="button"
                          class="chip-btn"
                          class:active={tmdbPicker.sortBy === sort}
                          onclick={() => (tmdbPicker = { ...tmdbPicker, sortBy: sort })}
                        >
                          {tmdbSortLabel(t, sort)}
                        </button>
                      {/each}
                    </div>
                  {/snippet}
                  {@render pickerPanel(t("collections_editor_tmdb_sort"), null, tmdbSortRow)}
                {/if}
                {#if tmdbControls.filters}
                  {#snippet tmdbFilterFields()}
                    <div class="filter-fields">
                      {#each tmdbFilterRows as row, index (index)}
                        {#if row.kind === "quick"}
                          {@render quickChips(row.label, row.chips, (value) => updateTmdbFilters({ [row.key]: value }))}
                        {:else if row.kind === "text"}
                          {@render labeledField(
                            row.label,
                            String(tmdbPicker.filters[row.key] ?? ""),
                            (value) => textFilter(row.key, value),
                            row.placeholder,
                            row.helper,
                            row.key,
                          )}
                        {:else}
                          {@render numberField(row.label, row.key, row.kind, row.placeholder, row.helper)}
                        {/if}
                      {/each}
                    </div>
                  {/snippet}
                  {@render pickerPanel(
                    t("collections_editor_tmdb_filters"),
                    t("collections_editor_tmdb_filters_helper"),
                    tmdbFilterFields,
                  )}
                {/if}
                {#if tmdbPicker.mode === "PRESETS"}
                  {@render sectionLabel(t("collections_editor_tmdb_presets"))}
                  {#each tmdbPresets as preset, index (index)}
                    {@render optionRow(preset.title ?? "", tmdbSourceSubtitle(t, preset), () => void addTmdbSource(preset))}
                  {/each}
                {/if}
              </div>
            </div>
            {#if tmdbPicker.mode !== "PRESETS"}
              <div class="editor-bottom-bar">
                <!-- `PickerActionBar`: Search for companies and collections, then Add Source. -->
                <div class="picker-action-bar">
                  {#if tmdbPicker.mode === "PRODUCTION" || tmdbPicker.mode === "COLLECTION"}
                    <button type="button" class="text-button" data-picker-action="search" onclick={() => void searchTmdb()}>
                      <Icon name="search" size={18} />
                      <span>{t("collections_editor_tmdb_search")}</span>
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="primary-button"
                    data-picker-action="add"
                    disabled={tmdbControls.requiresId && tmdbPicker.input.trim().length === 0}
                    onclick={() => void addTmdbSourceFromInput()}
                  >
                    {t("collections_editor_add_source")}
                  </button>
                </div>
              </div>
            {/if}
          </div>
        {/if}

        {#if editorPage === "trakt"}
          <!-- `TraktSourcePickerScreen`. -->
          <div class="editor-page" data-editor-page="trakt">
            <div class="editor-scroll">
              <div class="editor-inner">
                <div class="surface-card editor-pad">
                  {@render labeledField(
                    t("collections_editor_trakt_list"),
                    traktPicker.input,
                    (value) => (traktPicker = { ...traktPicker, input: value, searchError: null }),
                    t("collections_editor_trakt_input_placeholder"),
                    t("collections_editor_trakt_input_helper"),
                    "trakt-input",
                  )}
                  {@render labeledField(
                    t("collections_editor_tmdb_display_title"),
                    traktPicker.titleInput,
                    (value) => (traktPicker = { ...traktPicker, titleInput: value }),
                    t("collections_editor_trakt_title_placeholder"),
                    t("collections_editor_tmdb_title_helper"),
                    "trakt-title",
                  )}
                  {#if traktPicker.searchError !== null}
                    <span class="picker-error">{traktPicker.searchError}</span>
                  {/if}
                </div>
                {#snippet traktTypeChips()}
                  {@render mediaChips(traktPicker.mediaType, traktPicker.mediaBoth, setTraktMedia)}
                {/snippet}
                {@render pickerPanel(t("collections_editor_tmdb_type"), null, traktTypeChips)}
                {#snippet traktSortRows()}
                  <div class="chips">
                    {#each traktSortOptions(t) as [value, label] (value)}
                      <button
                        type="button"
                        class="chip-btn"
                        class:active={traktPicker.sortBy === value}
                        onclick={() => (traktPicker = { ...traktPicker, sortBy: normalizeTraktListSort(value) })}
                      >
                        {label}
                      </button>
                    {/each}
                  </div>
                  <div class="picker-direction">
                    <span class="picker-direction-label">{t("collections_editor_trakt_direction")}</span>
                    <div class="chips">
                      <button
                        type="button"
                        class="chip-btn"
                        class:active={traktPicker.sortHow === "asc"}
                        onclick={() => (traktPicker = { ...traktPicker, sortHow: "asc" })}
                      >
                        {t("collections_editor_trakt_ascending")}
                      </button>
                      <button
                        type="button"
                        class="chip-btn"
                        class:active={traktPicker.sortHow === "desc"}
                        onclick={() => (traktPicker = { ...traktPicker, sortHow: "desc" })}
                      >
                        {t("collections_editor_trakt_descending")}
                      </button>
                    </div>
                  </div>
                {/snippet}
                {@render pickerPanel(t("collections_editor_tmdb_sort"), null, traktSortRows)}
                {@render traktResultSection(t("collections_editor_trakt_search_results"), traktPicker.searchResults)}
                {@render traktResultSection(t("collections_editor_trakt_trending"), traktPicker.trendingResults)}
                {@render traktResultSection(t("collections_editor_trakt_popular"), traktPicker.popularResults)}
              </div>
            </div>
            <div class="editor-bottom-bar">
              <div class="picker-action-bar">
                <button type="button" class="text-button" data-picker-action="search" onclick={() => void searchTraktLists()}>
                  <Icon name="search" size={18} />
                  <span>{t("collections_editor_tmdb_search")}</span>
                </button>
                <button
                  type="button"
                  class="primary-button"
                  data-picker-action="add"
                  disabled={traktPicker.input.trim().length === 0}
                  onclick={() => void addTraktSourceFromInput()}
                >
                  {traktPicker.editingIndex !== null ? t("collections_editor_save") : t("collections_editor_add_source")}
                </button>
              </div>
            </div>
          </div>
        {/if}
      {/if}
    </div>

    {#if genrePickerSourceIndex !== null && genrePickerCatalog}
      <NuvioModalBottomSheet
        label={genrePickerCatalog.catalogName}
        onDismissRequest={() => (genrePickerSourceIndex = null)}
      >
        <div class="genre-sheet">
          <div class="genre-sheet-head">
            <h3 class="genre-sheet-title">{t("collections_editor_genre_filter")}</h3>
            <span class="genre-sheet-subtitle">{genrePickerCatalog.catalogName}</span>
          </div>
          {#if !genrePickerCatalog.genreRequired}
            <button
              type="button"
              class="genre-option"
              class:selected={editingFolder?.sources[genrePickerSourceIndex]?.genre == null}
              onclick={() => chooseGenre(null)}
            >
              <span class="genre-option-title">{t("collections_editor_all_genres")}</span>
              {#if editingFolder?.sources[genrePickerSourceIndex]?.genre == null}
                <Icon name="check" size={20} />
              {/if}
            </button>
          {/if}
          {#each genrePickerCatalog.genres as genre (genre)}
            <button
              type="button"
              class="genre-option"
              class:selected={editingFolder?.sources[genrePickerSourceIndex]?.genre === genre}
              onclick={() => chooseGenre(genre)}
            >
              <span class="genre-option-title">{genre}</span>
              {#if editingFolder?.sources[genrePickerSourceIndex]?.genre === genre}
                <Icon name="check" size={20} />
              {/if}
            </button>
          {/each}
        </div>
      </NuvioModalBottomSheet>
    {/if}
  </div>
{/if}

<style>
  .management-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .surface-card {
    box-sizing: border-box;
    border: 0.5px solid var(--nuvio-border-subtle);
    border-radius: 24px;
    background: var(--nuvio-surface);
    padding: 16px 20px;
  }

  /* `CollectionManagementScreen`: the summary and each collection are a `NuvioSurfaceCard`
     (`surface`, 24 dp corners, `cardPadding` 18 dp, no outline) (LXV-33). */
  .management-body > .surface-card,
  .collection-card {
    border: 0;
    padding: 18px;
  }

  .summary-text {
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  /* `NuvioPrimaryButton`: 52 dp, `shapes.button` 16 dp, titleMedium 16 / 20 SemiBold (LXV-33). */
  .primary-button {
    width: 100%;
    height: 52px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent, #0d0d0d);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .primary-button:disabled {
    opacity: 0.38;
    cursor: default;
  }

  .collection-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .collection-card.dragging {
    z-index: 10;
    box-shadow: 0 4px 12px rgb(0 0 0 / 35%);
  }

  .collection-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .collection-name {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .collection-meta {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .collection-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 10px;
  }

  .action-spacer {
    flex: 1;
  }

  .icon-button {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  .icon-button.muted {
    color: var(--nuvio-text-muted);
  }

  .icon-button.accent {
    color: var(--nuvio-accent);
  }

  .icon-button.error {
    color: var(--nuvio-error, #ff6b6b);
  }

  :root:not([data-nav-active="true"]) .icon-button:hover {
    background: rgb(245 247 248 / 8%);
  }

  .drag-handle {
    cursor: grab;
    touch-action: none;
  }

  .empty-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    margin-top: 24px;
    padding: 20px;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    margin-bottom: 12px;
    color: var(--nuvio-text-muted);
    opacity: 0.5;
  }

  .empty-title {
    margin-bottom: 8px;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .empty-subtitle {
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .chip-row {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .chips {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .chip-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 34px;
    padding: 0 14px;
    border-radius: 999px;
    border: 1px solid rgb(255 255 255 / 16%);
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(13px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .chip-btn.active {
    background: var(--nuvio-accent);
    border-color: var(--nuvio-accent);
    color: var(--nuvio-on-accent, #0d0d0d);
    font-weight: 600;
  }

  .folders-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .folder-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    text-align: left;
  }

  .folder-sub {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
  }

  .collection-editor-route {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    flex-direction: column;
    height: 100vh;
    box-sizing: border-box;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
  }

  .editor-header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex: none;
    width: 100%;
    box-sizing: border-box;
    padding: 10px 16px 4px;
  }

  .editor-leading {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .editor-back {
    display: grid;
    place-items: center;
    flex: none;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .editor-back:hover {
    background: rgb(245 247 248 / 8%);
  }

  .editor-leading h1 {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .editor-actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .editor-pages {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .editor-page {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .editor-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .editor-bottom-bar {
    flex: none;
    padding: 12px 16px;
    background: color-mix(in srgb, var(--nuvio-bg) 96%, transparent);
    box-shadow: 0 -2px 10px rgb(0 0 0 / 30%);
  }

  .field-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .switch-card {
    padding: 16px 20px;
  }

  .text-button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 36px;
    padding: 0 8px;
    border: 0;
    border-radius: 18px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .text-button:hover {
    background: rgb(245 247 248 / 8%);
  }

  .folder-cards {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .folder-card-head {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .folder-cover-emoji {
    display: grid;
    place-items: center;
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--nuvio-accent) 12%, transparent);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
  }

  .folder-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .folder-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 8px;
  }

  .folder-card.dragging {
    z-index: 10;
    box-shadow: 0 4px 12px rgb(0 0 0 / 35%);
  }

  .empty-folders-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 8px;
  }

  .editor-inner {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 8px 16px 24px;
  }

  .editor-pad {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
  }

  .editor-help {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .emoji-field {
    width: 100px;
  }

  .source-cards {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .source-card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 20px;
  }

  .source-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .source-head .folder-meta {
    flex: 1;
    min-width: 0;
  }

  .source-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .source-addon {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .source-meta {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .source-empty-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .source-empty-subtitle {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .genre-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .genre-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .genre-label {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .genre-value {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .picker-help-card {
    padding: 16px 20px;
  }

  .picker-help-copy {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .picker-help-text {
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .picker-help-count {
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .picker-panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 20px;
  }

  .picker-panel-head {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .picker-panel-title {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .picker-panel-subtitle {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .picker-options {
    display: flex;
    flex-direction: column;
  }

  .picker-option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    box-sizing: border-box;
    padding: 12px 14px;
    border: 0;
    border-radius: 12px;
    background: color-mix(in srgb, var(--nuvio-surface-variant, rgb(255 255 255 / 6%)) 40%, transparent);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .picker-option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 14%, transparent);
  }

  :root:not([data-nav-active="true"]) .picker-option:hover {
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }

  .picker-option-copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .picker-option-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .picker-option-subtitle {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .picker-option-check {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--nuvio-accent);
  }

  .picker-divider {
    height: 1px;
    background: color-mix(in srgb, var(--nuvio-outline-variant, rgb(202 196 208)) 35%, transparent);
  }

  .genre-sheet {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 0;
  }

  .genre-sheet-head {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .genre-sheet-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .genre-sheet-subtitle {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .genre-option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    box-sizing: border-box;
    padding: 14px;
    border: 1px solid color-mix(in srgb, var(--nuvio-outline-variant, rgb(202 196 208)) 30%, transparent);
    border-radius: 10px;
    background: color-mix(in srgb, var(--nuvio-surface-variant, rgb(255 255 255 / 6%)) 30%, transparent);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .genre-option.selected {
    border-color: color-mix(in srgb, var(--nuvio-accent) 50%, transparent);
    background: color-mix(in srgb, var(--nuvio-accent) 12%, transparent);
  }

  :root:not([data-nav-active="true"]) .genre-option:hover {
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }

  .genre-option-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .genre-option :global(svg) {
    color: var(--nuvio-accent);
  }


  /* Catalog Sources actions: `FlowRow(spacedBy(4.dp))` of TMDB, Trakt and catalog `TextButton`s. */
  .source-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
  }

  /* `FolderTmdbSourceCard` / `FolderTraktSourceCard`: the provider line, bodyMedium. */
  .source-provider {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* TMDB mode help: bodyMedium onSurfaceVariant in a `NuvioSurfaceCard`. */
  .picker-mode-help {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .picker-error {
    color: var(--nuvio-error, #ff6b6b);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `TmdbLabeledField`: label, field and helper 6 dp apart. */
  .labeled-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .labeled-field-label {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .labeled-field-helper {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* `NuvioInputField`: an `OutlinedTextField` (56 dp, `shapes.compactCard` 12 dp) on
     `surfaceCard`, bordered 1 dp `borderDefault` or 2 dp `borderFocus` when focused, bodyLarge. */
  .input-field {
    box-sizing: border-box;
    width: 100%;
    height: 56px;
    padding: 0 16px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    box-shadow: inset 0 0 0 1px var(--nuvio-border);
    color: var(--nuvio-text);
    caret-color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .input-field::placeholder {
    color: var(--nuvio-text-muted);
  }

  .input-field:focus {
    box-shadow: inset 0 0 0 2px var(--nuvio-focus-ring);
  }

  /* The Filters panel: fields and quick chips 10 dp apart. */
  .filter-fields {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  /* `TmdbQuickChips`: bodyMedium Medium onSurfaceVariant label, chips 8 dp below. */
  .quick-chips,
  .picker-direction {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .quick-chips-label,
  .picker-direction-label {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* `PickerSectionLabel`: `padding(top = 4.dp, bottom = 2.dp)`. */
  .picker-section-label {
    padding: 4px 0 2px;
  }

  /* `PickerOptionRow` subtitle: one line, ellipsized. */
  .picker-option-subtitle.single-line {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* `PickerActionBar`: a row 10 dp apart; the primary button takes the remaining width. */
  .picker-action-bar {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .picker-action-bar .primary-button {
    flex: 1;
    width: auto;
  }
</style>
