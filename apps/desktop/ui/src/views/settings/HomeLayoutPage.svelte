<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onCloudChange } from "../../lib/cloud.svelte";
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import Icon from "../../lib/Icon.svelte";
  import { startPointerReorder } from "../../lib/pointerReorder";
  import HomeEmptyStateCard from "../../lib/home/HomeEmptyStateCard.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import NuvioChip from "../../lib/NuvioChip.svelte";
  import { loadTheme, setPosterStyle, type PosterCardStyle, type ThemeTokens } from "../../lib/theme";
  import { BACKGROUND_MODES } from "../../lib/details/metaScreenSettings";
  import {
    addonList,
    collectionsList,
    EVENT_COLLECTIONS_CHANGED,
    homeCatalogSettings,
    setHomeCatalogSettings,
    type CollectionItem,
    type HomeCatalogPreference,
    type HomeCatalogSettings,
    type ManagedAddon,
  } from "../../lib/api";
  import {
    HERO_SOURCE_SELECTION_LIMIT,
    buildCollectionDefinitions,
    buildHomeCatalogDefinitions,
    dragCollectionOverAddonBlock,
    homeCatalogState,
    normalizeHomeCatalogSettings,
    settingsFromCatalogItems,
    type HomeCatalogItem,
  } from "../../lib/homeCatalog";

  // Settings → Layout → Home Layout (`HomescreenSettingsPage.kt`). Rendered inside
  // `SettingsView`'s `.settings-root`, which carries the shared settings styles.

  let { catalogsOnly = false, onTheme = undefined }: { catalogsOnly?: boolean; onTheme?: (tokens: ThemeTokens) => void } = $props();
  let themeTokens = $state<ThemeTokens | null>(null);

  let addons = $state<ManagedAddon[]>([]);
  let collections = $state<CollectionItem[]>([]);
  let homeSettings = $state<HomeCatalogSettings | null>(null);
  let homeError = $state("");
  let expandedHomeKey = $state<string | null>(null);
  let heroSourcesExpanded = $state(false);
  let homeDragFrom = $state<number | null>(null);
  let homeDragOver = $state<number | null>(null);
  let pinToast = $state("");
  let pinToastTimeout: ReturnType<typeof setTimeout> | undefined;
  let unlistenCollections: UnlistenFn | null = null;

  const catalogDefinitions = $derived(buildHomeCatalogDefinitions(addons));
  const collectionDefinitions = $derived(buildCollectionDefinitions(collections));
  const catalogState = $derived(
    homeSettings
      ? homeCatalogState(homeSettings, catalogDefinitions, collectionDefinitions)
      : null,
  );
  const homeCatalogItems = $derived.by<HomeCatalogItem[]>(() => catalogState?.items ?? []);
  const catalogOnlyItems = $derived(homeCatalogItems.filter((item) => !item.isCollection));
  const enabledHomeCount = $derived(homeCatalogItems.filter((item) => item.enabled).length);
  const heroSourceCount = $derived(
    homeCatalogItems.filter((item) => item.heroSourceEnabled).length,
  );
  const catalogCount = $derived(catalogOnlyItems.length);
  const collectionCount = $derived(homeCatalogItems.length - catalogCount);
  const listSectionTitle = $derived(
    collectionCount > 0 && catalogCount > 0
      ? t("settings_homescreen_section_catalogs_collections")
      : collectionCount > 0
        ? t("settings_homescreen_section_collections")
        : t("settings_homescreen_section_catalogs"),
  );
  let homeListEl = $state<HTMLDivElement | null>(null);

  function startHomeDrag(event: PointerEvent, index: number) {
    startPointerReorder({
      event,
      listEl: homeListEl,
      itemSelector: ".home-row",
      startIndex: index,
      onStart: () => {
        homeDragFrom = index;
      },
      onOverChange: (target) => {
        homeDragOver = target;
      },
      onCommit: (from, to) => {
        moveHomeItem(from, to);
      },
      onEnd: () => {
        homeDragFrom = null;
        homeDragOver = null;
      },
    });
  }

  function showPinToast() {
    pinToast = t("settings_homescreen_pin_to_move_toast");
    clearTimeout(pinToastTimeout);
    pinToastTimeout = setTimeout(() => (pinToast = ""), 2500);
  }

  function sameSettings(left: HomeCatalogSettings, right: HomeCatalogSettings): boolean {
    return JSON.stringify(left) === JSON.stringify(right);
  }

  async function saveNormalized(next: HomeCatalogSettings) {
    const previous = homeSettings;
    homeError = "";
    homeSettings = next;
    try {
      homeSettings = await setHomeCatalogSettings(next);
    } catch (failure) {
      homeSettings = previous;
      homeError = String(failure);
    }
  }

  async function loadAll() {
    try {
      const [addonsList, collectionsNow, settings] = await Promise.all([
        addonList(),
        collectionsList(),
        homeCatalogSettings(),
      ]);
      addons = addonsList;
      collections = collectionsNow;
      const normalized = normalizeHomeCatalogSettings(
        settings,
        buildHomeCatalogDefinitions(addonsList),
        buildCollectionDefinitions(collectionsNow),
      );
      homeSettings = normalized;
      if (!sameSettings(normalized, settings)) {
        homeSettings = await setHomeCatalogSettings(normalized);
      }
    } catch (failure) {
      homeError = String(failure);
      console.warn("home settings load failed", failure);
    }
  }

  async function onCollectionsChanged(nextCollections: CollectionItem[]) {
    collections = nextCollections;
    if (!homeSettings) return;
    const next = normalizeHomeCatalogSettings(
      homeSettings,
      catalogDefinitions,
      collectionDefinitions,
    );
    if (!sameSettings(next, homeSettings)) await saveNormalized(next);
  }

  onCloudChange(["addons", "home"], () => {
    void loadAll();
  });

  onMount(() => {
    void loadTheme().then((loaded) => (themeTokens = loaded)).catch(() => undefined);
    void loadAll();
    void listen<CollectionItem[]>(EVENT_COLLECTIONS_CHANGED, (event) => {
      void onCollectionsChanged(event.payload);
    }).then((stop) => {
      if (unlistenCollections) stop();
      else unlistenCollections = stop;
    });
  });

  onDestroy(() => {
    unlistenCollections?.();
    unlistenCollections = null;
    clearTimeout(pinToastTimeout);
  });

  async function persistSettings(nextRaw: HomeCatalogSettings) {
    await saveNormalized(
      normalizeHomeCatalogSettings(nextRaw, catalogDefinitions, collectionDefinitions),
    );
  }

  function updatePreference(
    key: string,
    updater: (preference: HomeCatalogPreference) => HomeCatalogPreference,
    patch: Partial<HomeCatalogSettings> = {},
  ) {
    if (!homeSettings) return;
    const base = normalizeHomeCatalogSettings(
      homeSettings,
      catalogDefinitions,
      collectionDefinitions,
    );
    const nextRaw: HomeCatalogSettings = {
      ...base,
      ...patch,
      items: base.items.map((preference) =>
        preference.key === key ? updater(preference) : preference,
      ),
    };
    void persistSettings(nextRaw);
  }

  function persistCatalogItems(items: HomeCatalogItem[]) {
    if (!homeSettings) return;
    const base = normalizeHomeCatalogSettings(
      homeSettings,
      catalogDefinitions,
      collectionDefinitions,
    );
    void persistSettings(settingsFromCatalogItems(base, items));
  }

  function toggleHomeFlag(
    flag: "heroEnabled" | "showCatalogType" | "hideUnreleasedContent" | "followAddonsOrder",
    value: boolean,
  ) {
    if (!homeSettings) return;
    const nextRaw: HomeCatalogSettings = { ...homeSettings, [flag]: value };
    void persistSettings(nextRaw);
  }

  function toggleHomeItem(key: string) {
    const item = homeCatalogItems.find((candidate) => candidate.key === key);
    if (!item) return;
    updatePreference(key, (preference) => ({
      ...preference,
      enabled: !item.enabled,
    }));
  }

  function toggleHomeHeroSource(key: string) {
    const item = homeCatalogItems.find((candidate) => candidate.key === key);
    if (!item || item.isCollection) return;
    if (!item.heroSourceEnabled && heroSourceCount >= HERO_SOURCE_SELECTION_LIMIT) return;
    updatePreference(key, (preference) => ({
      ...preference,
      heroSourceEnabled: !preference.heroSourceEnabled,
    }));
  }

  function setHomeTitle(key: string, title: string) {
    if (!homeSettings) return;
    const base = normalizeHomeCatalogSettings(
      homeSettings,
      catalogDefinitions,
      collectionDefinitions,
    );
    homeSettings = {
      ...base,
      items: base.items.map((preference) =>
        preference.key === key ? { ...preference, customTitle: title } : preference,
      ),
    };
  }

  function persistHomeSettings() {
    if (!homeSettings) return;
    void persistSettings(homeSettings);
  }

  function moveHomeItem(from: number, to: number) {
    if (!homeSettings) return;
    const state = homeCatalogState(homeSettings, catalogDefinitions, collectionDefinitions);
    const items = state.items;
    if (from === to || from < 0 || to < 0) return;
    if (from >= items.length || to >= items.length) return;
    const fromItem = items[from];
    const toItem = items[to];
    if (state.pinnedKeys.has(fromItem.key) || state.pinnedKeys.has(toItem.key)) return;
    if (state.normalized.followAddonsOrder) {
      if (!fromItem.isCollection) return;
      const reorderedKeys = dragCollectionOverAddonBlock(
        state.effectiveKeys,
        fromItem.key,
        toItem.key,
        state.collectionKeys,
        state.pinnedKeys,
        state.ownerOf,
      );
      if (!reorderedKeys) return;
      const byKey = new Map(items.map((item) => [item.key, item]));
      const reordered = reorderedKeys
        .map((key) => byKey.get(key))
        .filter((item): item is HomeCatalogItem => item !== undefined);
      persistCatalogItems(reordered);
      return;
    }
    const reordered = [...items];
    const [moved] = reordered.splice(from, 1);
    reordered.splice(to, 0, moved);
    persistCatalogItems(reordered);
  }

  function resetHomeLayout() {
    if (!homeSettings) return;
    const nextRaw: HomeCatalogSettings = {
      ...homeSettings,
      heroEnabled: true,
      showCatalogType: true,
      hideUnreleasedContent: false,
      followAddonsOrder: false,
      items: [],
    };
    void persistSettings(nextRaw);
  }
</script>

  {#if !catalogsOnly && themeTokens && (homeSettings?.heroEnabled ?? true)}
    <section class="settings-section">
      <h3 class="section-label">{t("settings_homescreen_section_hero")}</h3>
      <div class="group">
        <div class="home-bg-row">
          <span class="home-bg-copy">
            <strong>{t("settings_meta_background_mode")}</strong>
            <span>{t("settings_homescreen_background_mode_description")}</span>
            <span class="home-bg-footer">{BACKGROUND_MODES.find((m) => m.mode === themeTokens?.posterStyle.homeBackgroundMode)?.description ?? BACKGROUND_MODES[0].description}</span>
          </span>
          <div class="chips">
            {#each BACKGROUND_MODES as entry (entry.mode)}
              <NuvioChip
                label={entry.label}
                selected={themeTokens.posterStyle.homeBackgroundMode === entry.mode}
                onclick={() => {
                  if (!themeTokens) return;
                  const style: PosterCardStyle = { ...themeTokens.posterStyle, homeBackgroundMode: entry.mode };
                  void setPosterStyle(style).then((next) => {
                    themeTokens = next;
                    onTheme?.(next);
                  }).catch(() => undefined);
                }}
              />
            {/each}
          </div>
        </div>
      </div>
    </section>
  {/if}

  <!-- `HomescreenSummaryCard`: a settings group with the title, the counts and the hint. -->
  <div class="group layout-summary">
    <h3>{t("settings_homescreen_keep_home_focused")}</h3>
    <p>{t("settings_homescreen_summary", enabledHomeCount, homeCatalogItems.length, heroSourceCount)}</p>
    <span>{t("settings_homescreen_summary_hint")}</span>
  </div>
  {#if homeError}
    <p class="error-text">{homeError}</p>
  {/if}
  {#if !catalogsOnly}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_homescreen_section_hero")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_homescreen_show_hero")}
        description={t("settings_homescreen_show_hero_description")}
        checked={homeSettings?.heroEnabled ?? true}
        onchange={(value) => toggleHomeFlag("heroEnabled", value)}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("layout_catalog_type")}
        description={t("layout_catalog_type_sub")}
        checked={homeSettings?.showCatalogType ?? true}
        onchange={(value) => toggleHomeFlag("showCatalogType", value)}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("layout_hide_unreleased")}
        description={t("layout_hide_unreleased_sub")}
        checked={homeSettings?.hideUnreleasedContent ?? false}
        onchange={(value) => toggleHomeFlag("hideUnreleasedContent", value)}
      />
    </div>
  </section>
  {/if}
  {#if !catalogsOnly && (homeSettings?.heroEnabled ?? true) && catalogOnlyItems.length > 0}
    <!-- `HeroSourcesDropdown` -->
    <section class="settings-section">
      <h3 class="section-label">{t("settings_homescreen_section_hero_sources")}</h3>
      <div class="group">
        <button
          type="button"
          class="hero-sources-toggle"
          aria-expanded={heroSourcesExpanded}
          onclick={() => (heroSourcesExpanded = !heroSourcesExpanded)}
        >
          <span class="hero-sources-copy">
            <strong>{t("settings_homescreen_selected_count", heroSourceCount, 2)}</strong>
            <span>
              {catalogOnlyItems
                .filter((item) => item.heroSourceEnabled)
                .map((item) => item.displayTitle)
                .join(", ") || t("settings_homescreen_no_sources_selected")}
            </span>
          </span>
          <svg class="hero-sources-arrow" viewBox="0 0 24 24" aria-hidden="true">
            {#if heroSourcesExpanded}
              <path d="M8.12 14.71 12 10.83l3.88 3.88a.996.996 0 1 0 1.41-1.41L12.7 8.71a.996.996 0 0 0-1.41 0L6.7 13.3a.996.996 0 0 0 0 1.41c.39.38 1.03.39 1.42 0z" />
            {:else}
              <path d="M8.12 9.29 12 13.17l3.88-3.88a.996.996 0 1 1 1.41 1.41l-4.59 4.59a.996.996 0 0 1-1.41 0L6.7 10.7a.996.996 0 0 1 0-1.41c.39-.38 1.03-.39 1.42 0z" />
            {/if}
          </svg>
        </button>
        {#if heroSourcesExpanded}
          <div class="divider"></div>
          {#each catalogOnlyItems as item, index (item.key)}
            {#if index > 0}<div class="divider"></div>{/if}
            <SettingsSwitchRow
              title={item.displayTitle}
              description={!item.heroSourceEnabled && heroSourceCount >= 2
                ? t("settings_homescreen_limit_reached", item.addonName, 2)
                : item.addonName}
              checked={item.heroSourceEnabled}
              enabled={item.heroSourceEnabled || heroSourceCount < 2}
              onchange={() => toggleHomeHeroSource(item.key)}
            />
          {/each}
        {/if}
      </div>
    </section>
  {/if}
  {#if homeCatalogItems.length === 0}
    <HomeEmptyStateCard
      title={t("settings_homescreen_empty_title")}
      message={t("settings_homescreen_empty_message")}
    />
  {:else}
    <section class="settings-section">
      <div class="section-head">
        <h3 class="section-label">{listSectionTitle}</h3>
        <button type="button" class="action" onclick={resetHomeLayout}>{t("action_reset")}</button>
      </div>
      <div class="group">
        <SettingsSwitchRow
          title={t("settings_homescreen_follow_addons_order")}
          description={t("settings_homescreen_follow_addons_order_description")}
          checked={homeSettings?.followAddonsOrder ?? false}
          onchange={(value) => toggleHomeFlag("followAddonsOrder", value)}
        />
      </div>
    </section>
  {/if}
  {#if homeCatalogItems.length > 0}
    <!-- `settingsCardSegment`: the rows form one card, divided like a settings group. -->
    <div class="group" bind:this={homeListEl}>
    {#each homeCatalogItems as item, index (item.key)}
      {#if index > 0}<div class="divider"></div>{/if}
      <div
        class="home-row"
        role="article"
        aria-label={item.displayTitle}
        class:drag-over={homeDragOver === index && homeDragFrom !== index}
      >
        <div
          class="home-row-head"
          role="button"
          tabindex="0"
          aria-expanded={!item.isCollection && expandedHomeKey === item.key}
          onclick={() => {
            if (item.isCollection) return;
            expandedHomeKey = expandedHomeKey === item.key ? null : item.key;
          }}
          onkeydown={(event) => {
            if (!item.isCollection && (event.key === "Enter" || event.key === " ")) {
              event.preventDefault();
              expandedHomeKey = expandedHomeKey === item.key ? null : item.key;
            }
          }}
        >
          <div class="home-row-text">
            <h4>{item.displayTitle}</h4>
            <p>{item.isCollection ? t("settings_homescreen_collection_with_addon", item.addonName) : item.addonName}</p>
            <span>
              {item.enabled ? t("settings_homescreen_visible") : t("settings_homescreen_hidden")}{#if item.isCollection}{#if item.isPinnedToTop}
                  • {t("settings_homescreen_pinned_to_top")}{/if}{:else}
                • {item.heroSourceEnabled ? t("settings_homescreen_hero_source") : t("settings_homescreen_not_in_hero")}{/if}
            </span>
          </div>
          <div class="home-row-actions">
            <button
              type="button"
              class="inline-switch"
              class:on={item.enabled}
              role="switch"
              aria-checked={item.enabled}
              aria-label={`${item.enabled ? t("layout_ratings_hide") : t("layout_ratings_show")} ${item.defaultTitle}`}
              onclick={(event) => {
                event.stopPropagation();
                toggleHomeItem(item.key);
              }}
            >
              <span class="inline-thumb"></span>
            </button>
            {#if item.isPinnedToTop}
              <button
                type="button"
                class="drag locked"
                aria-label={t("settings_homescreen_pinned")}
                title={t("settings_homescreen_pin_to_move_toast")}
                onclick={(event) => {
                  event.stopPropagation();
                  showPinToast();
                }}
              >
                <Icon name="lock" size={24} />
              </button>
            {:else if item.isCollection || item.canReorder}
              <button
                type="button"
                class="drag"
                aria-label={t("settings_homescreen_reorder")}
                onclick={(event) => event.stopPropagation()}
                onpointerdown={(event) => startHomeDrag(event, index)}
              >
                <Icon name="dragHandle" size={24} />
              </button>
            {/if}
          </div>
        </div>
        {#if !item.isCollection && expandedHomeKey === item.key}
          <label class="home-title-field">
            <span class="home-title-label">{t("settings_homescreen_display_name")}</span>
            <input
              type="text"
              value={item.customTitle}
              placeholder={item.defaultTitle}
              oninput={(event) => setHomeTitle(item.key, event.currentTarget.value)}
              onchange={persistHomeSettings}
            />
          </label>
        {/if}
      </div>
    {/each}
    </div>
  {/if}

  {#if pinToast}
    <div class="pin-toast" role="status">{pinToast}</div>
  {/if}

  <style>
    .drag.locked {
      cursor: default;
      color: var(--nuvio-text-muted);
    }

    .pin-toast {
      position: fixed;
      left: 50%;
      bottom: 32px;
      z-index: 50;
      transform: translateX(-50%);
      padding: 10px 16px;
      border-radius: 8px;
      background: #322f35;
      color: #f5eff7;
      font-size: calc(14px * var(--nuvio-font-scale));
      line-height: calc(20px * var(--nuvio-font-scale));
      box-shadow: 0 2px 6px rgb(0 0 0 / 30%);
      pointer-events: none;
    }
  
  .home-bg-row {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
  }
  .home-bg-copy {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--nuvio-text-muted);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }
  .home-bg-copy strong {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
  .home-bg-row .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
