<script lang="ts" module>
  /** `EntityBrowseRoute`. */
  export interface EntityBrowseRoute {
    entityKind: "company" | "network";
    entityId: number;
    entityName: string;
    sourceType: string;
  }
</script>

<script lang="ts">
  import { t } from "../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import {
    imageUrl,
    tmdbEntityBrowse,
    tmdbSettingsGet,
    type MetaPreview,
    type TmdbEntityBrowseData,
    type TmdbEntityHeader,
    type TmdbEntityRail,
    type TmdbSettings,
  } from "../lib/api";
  import DetailPosterRailSection from "../lib/details/DetailPosterRailSection.svelte";
  import { customPosterMeta, customPosterMetas } from "../lib/customPosterSettings.svelte";
  import HomeSkeletonRow from "../lib/home/HomeSkeletonRow.svelte";
  import NuvioDesktopVerticalScrollbar from "../lib/NuvioDesktopVerticalScrollbar.svelte";
  import type { PosterCardStyle } from "../lib/theme";

  // `TmdbEntityBrowseScreen`: a production company's or network's TMDB rails, with the identity
  // sidebar from 900 dp or the hero above the rails below it.
  let {
    route,
    posterStyle = null,
    onBack,
    onOpenMeta,
  }: {
    route: EntityBrowseRoute;
    posterStyle?: PosterCardStyle | null;
    onBack: () => void;
    onOpenMeta: (item: MetaPreview) => void;
  } = $props();

  const WIDE_LAYOUT_MIN_WIDTH = 900;
  // `colorScheme.outline`.
  const OUTLINE = "37 42 42";

  type UiState =
    | { kind: "loading" }
    | { kind: "error"; message: string }
    | { kind: "success"; data: TmdbEntityBrowseData };
  let uiState = $state<UiState>({ kind: "loading" });
  let tmdbSettings = $state<TmdbSettings | null>(null);
  let width = $state(window.innerWidth);
  let sidebarScroller = $state<HTMLElement | null>(null);
  let contentScroller = $state<HTMLElement | null>(null);

  const wide = $derived(width >= WIDE_LAYOUT_MIN_WIDTH);
  // `desktopPageHorizontalPaddingForWidth`.
  const pagePadding = $derived(width >= 1440 ? 32 : width >= 1024 ? 28 : width >= 768 ? 24 : 16);

  async function load() {
    uiState = { kind: "loading" };
    const message = t("details_browse_load_failed", route.entityName);
    try {
      const data = await tmdbEntityBrowse(route.entityKind, route.entityId, route.entityName, route.sourceType);
      uiState = data ? { kind: "success", data } : { kind: "error", message };
    } catch {
      uiState = { kind: "error", message };
    }
  }

  onMount(() => {
    void load();
    void tmdbSettingsGet()
      .then((settings) => (tmdbSettings = settings))
      .catch(() => undefined);
  });

  // The first poster of the source type's rails (else of the first rail), behind the page at 10 %.
  const backgroundUrl = $derived.by(() => {
    if (uiState.kind !== "success") return null;
    const rails = uiState.data.rails;
    const preferred = route.sourceType.trim().toLowerCase() === "movie" ? "movie" : "tv";
    const first =
      rails.find((rail) => rail.mediaType === preferred)?.items[0] ?? rails[0]?.items[0] ?? null;
    return first ? customPosterMeta(first, "details").poster : null;
  });

  // `entityRailTitle`: "Movies • Popular".
  function railTitle(rail: TmdbEntityRail): string {
    const media = rail.mediaType === "movie" ? t("media_movies") : t("media_series");
    const label = rail.railType === "popular" ? t("details_browse_rail_popular") : rail.railType === "top_rated" ? t("details_browse_rail_top_rated") : t("details_browse_rail_recent");
    return t("details_browse_rail_title", media, label);
  }

  const kindLabel = (header: TmdbEntityHeader) => (header.kind === "network" ? t("details_browse_kind_network") : t("details_browse_kind_company"));

  // `String.initials()`: the first letters of the first two words.
  function initials(name: string): string {
    const parts = name.trim().split(" ").filter((part) => part.trim());
    const letters = parts
      .slice(0, 2)
      .map((part) => part[0]?.toUpperCase() ?? "")
      .join("");
    return letters.trim() || name[0]?.toUpperCase() || "?";
  }

  const nonBlank = (value: string | null): value is string => value !== null && value.trim() !== "";
</script>

{#snippet sidebarLabel(text: string)}
  <span class="sidebar-label">{text}</span>
{/snippet}

{#snippet emptyRails(padStart: number)}
  <div class="empty" style:padding-left="{padStart}px">{t("catalog_empty_title")}</div>
{/snippet}

<div class="entity" bind:clientWidth={width} style:--outline={OUTLINE}>
  {#key uiState.kind}
    <div class="state" in:fade={{ duration: 300 }}>
      {#if uiState.kind === "loading"}
        <!-- `EntityBrowseSkeleton` -->
        <div class="skeleton-page">
          <div class="skeleton-hero">
            <span class="skeleton block" style:width="120px" style:height="14px" style:border-radius="4px"></span>
            <span class="skeleton block" style:width="200px" style:height="28px" style:border-radius="6px"
            ></span>
            <span class="skeleton block" style:width="140px" style:height="14px" style:border-radius="4px"
            ></span>
          </div>
          {#each [0, 1, 2] as index (index)}
            <div class="skeleton-row"><HomeSkeletonRow {posterStyle} padX={20} /></div>
          {/each}
        </div>
      {:else if uiState.kind === "error"}
        <!-- `EntityBrowseError` -->
        <div class="error">
          <span class="error-message">{uiState.message}</span>
          <button type="button" class="retry" onclick={() => void load()}>{t("action_retry")}</button>
        </div>
      {:else}
        {@const data = uiState.data}
        {@const header = data.header}
        <!-- `EntityBrowseContent` -->
        {#if backgroundUrl}
          <img class="backdrop" src={imageUrl(backgroundUrl, "detailBackdrop")} alt="" />
        {/if}
        <div class="scrim"></div>

        {#if wide}
          <!-- `WideEntityBrowseContent` -->
          {@const catalogueCount = data.rails.reduce((sum, rail) => sum + rail.items.length, 0)}
          {@const metaLine = [header.secondaryLabel, header.originCountry].filter(nonBlank).join(" · ")}
          <div class="wide">
            <aside class="sidebar-wrap">
              <!-- `EntityIdentitySidebar` -->
              <div class="sidebar" bind:this={sidebarScroller}>
                <span class="kind-label">{kindLabel(header)}</span>
                {#if nonBlank(header.logo)}
                  <span class="logo-card"><img src={imageUrl(header.logo, "logo")} alt={header.name} /></span>
                {:else}
                  <span class="monogram-ring">
                    <span class="monogram"><span class="initials">{initials(header.name)}</span></span>
                  </span>
                {/if}
                <div class="name-block">
                  <span class="wide-name">{header.name}</span>
                  {#if metaLine}
                    <span class="meta-line">{metaLine}</span>
                  {/if}
                </div>
                <div class="facts">
                  {#if nonBlank(header.originCountry)}
                    <div class="fact">
                      {@render sidebarLabel(t("entity_browse_country"))}
                      <span class="fact-value">{header.originCountry}</span>
                    </div>
                  {/if}
                  {#if nonBlank(header.secondaryLabel)}
                    <div class="fact">
                      {@render sidebarLabel(t("entity_browse_type"))}
                      <span class="fact-value">{header.secondaryLabel}</span>
                    </div>
                  {/if}
                  {#if catalogueCount > 0}
                    <div class="fact">
                      {@render sidebarLabel(t("entity_browse_catalogue"))}
                      <span class="fact-value">{t("entity_browse_title_count", catalogueCount)}</span>
                    </div>
                  {/if}
                </div>
                {#if nonBlank(header.description)}
                  <span class="rule"></span>
                  <div class="about">
                    {@render sidebarLabel(t("entity_browse_about"))}
                    <span class="about-text">{header.description}</span>
                  </div>
                {/if}
              </div>
              <NuvioDesktopVerticalScrollbar target={sidebarScroller} />
            </aside>
            <span class="vertical-rule"></span>
            {#if data.rails.length === 0}
              {@render emptyRails(40)}
            {:else}
              <div class="content-wrap">
                <div class="content" bind:this={contentScroller}>
                  {#each data.rails as rail (`${rail.mediaType}:${rail.railType}`)}
                    <DetailPosterRailSection
                      title={railTitle(rail)}
                      items={customPosterMetas(rail.items, "details")}
                      {posterStyle}
                      pagePadding={0}
                      headerPadding={0}
                      {tmdbSettings}
                      onOpen={onOpenMeta}
                    />
                  {/each}
                </div>
                <NuvioDesktopVerticalScrollbar target={contentScroller} />
              </div>
            {/if}
          </div>
        {:else if data.rails.length === 0}
          {@render emptyRails(0)}
        {:else}
          {@const metaLine = [header.originCountry, header.secondaryLabel].filter(nonBlank).join(" • ")}
          <div class="narrow">
            <!-- `EntityHeroSection` -->
            <div class="hero">
              <span class="hero-kind">{kindLabel(header)}</span>
              {#if nonBlank(header.logo)}
                <span class="hero-logo"><img src={imageUrl(header.logo, "logo")} alt={header.name} /></span>
              {/if}
              <span class="hero-name">{header.name}</span>
              {#if metaLine}
                <span class="hero-meta">{metaLine}</span>
              {/if}
              {#if nonBlank(header.description)}
                <span class="hero-description">{header.description}</span>
              {/if}
            </div>
            {#each data.rails as rail (`${rail.mediaType}:${rail.railType}`)}
              <div class="narrow-rail">
                <DetailPosterRailSection
                  title={railTitle(rail)}
                  items={customPosterMetas(rail.items, "details")}
                  {posterStyle}
                  pagePadding={0}
                  headerPadding={20}
                  {tmdbSettings}
                  onOpen={onOpenMeta}
                />
              </div>
            {/each}
            <div class="narrow-end"></div>
          </div>
        {/if}
      {/if}
    </div>
  {/key}

  <!-- `NuvioBackButton` (desktop): transparent, onSurface, 48 dp, page padding from the left, 32 dp from the top. -->
  <button type="button" class="back" aria-label={t("action_back")} style:--page-pad="{pagePadding}px" onclick={onBack}>
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M19 11H7.83l4.88-4.88c.39-.39.39-1.03 0-1.42a.996.996 0 0 0-1.41 0l-6.59 6.59a.996.996 0 0 0 0 1.41l6.59 6.59a.996.996 0 1 0 1.41-1.41L7.83 13H19c.55 0 1-.45 1-1s-.45-1-1-1z"
      />
    </svg>
  </button>
</div>

{#if !(wide && uiState.kind === "success")}
  <NuvioDesktopVerticalScrollbar />
{/if}

<style>
  .entity {
    position: relative;
    min-height: 100vh;
    overflow-x: hidden;
    background: var(--nuvio-bg);
  }

  .state {
    position: relative;
    min-height: 100vh;
  }

  /* The poster at 10 % under a background scrim: 70 % → 95 % (30 %) → opaque. */
  .backdrop {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.1;
    pointer-events: none;
  }

  .scrim {
    position: fixed;
    inset: 0;
    pointer-events: none;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--nuvio-bg) 70%, transparent) 0%,
      color-mix(in srgb, var(--nuvio-bg) 95%, transparent) 30%,
      var(--nuvio-bg) 100%
    );
  }

  .back {
    position: fixed;
    top: 32px;
    left: calc(var(--content-start, 0px) + var(--page-pad));
    z-index: 30;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .back svg {
    width: 24px;
    height: 24px;
    fill: currentColor;
  }

  .back:focus-visible,
  .retry:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  /* `catalog_empty_title`: centred bodyLarge, onSurfaceVariant. */
  .empty {
    position: relative;
    flex: 1;
    display: grid;
    place-items: center;
    min-height: 100vh;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  /* Wide: a row 34 dp from the top, 392 dp sidebar, 1 dp rule, the rails. */
  .wide {
    position: relative;
    display: flex;
    height: 100vh;
    padding-top: 34px;
    box-sizing: border-box;
  }

  .wide .empty {
    min-height: 0;
  }

  .sidebar-wrap {
    position: relative;
    flex: 0 0 392px;
    height: 100%;
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 22px;
    height: 100%;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 72px 36px 42px 40px;
    scrollbar-width: none;
  }

  /* The columns scroll: their children keep their size instead of shrinking to fit. */
  .sidebar > :global(*),
  .content > :global(*) {
    flex-shrink: 0;
  }

  /* Uppercase `labelSmall` ExtraBold, 1.6 sp tracking, primary, one line. */
  .kind-label {
    color: var(--nuvio-accent);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 800;
    letter-spacing: calc(1.6px * var(--nuvio-font-scale));
    text-transform: uppercase;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* 184 × 104 dp white card, 18 dp corners and padding, the logo fitted inside. */
  .logo-card {
    display: block;
    width: 184px;
    height: 104px;
    box-sizing: border-box;
    padding: 18px;
    border-radius: 18px;
    background: #ffffff;
  }

  .logo-card img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  /* 144 dp primary 14 % square (28 dp corners) around a 120 dp card (24 dp, 1 dp outline 40 %). */
  .monogram-ring {
    display: grid;
    place-items: center;
    width: 144px;
    height: 144px;
    border-radius: 28px;
    background: color-mix(in srgb, var(--nuvio-accent) 14%, transparent);
  }

  .monogram {
    display: grid;
    place-items: center;
    width: 120px;
    height: 120px;
    box-sizing: border-box;
    border: 1px solid rgb(var(--outline) / 40%);
    border-radius: 24px;
    background: var(--nuvio-surface-card);
    overflow: hidden;
  }

  /* `headlineMedium` ExtraBold. */
  .initials {
    color: var(--nuvio-text);
    font-size: calc(28px * var(--nuvio-font-scale));
    line-height: calc(36px * var(--nuvio-font-scale));
    font-weight: 800;
    white-space: nowrap;
  }

  .name-block {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  /* `headlineMedium` ExtraBold, -0.5 sp, 34 sp lines, three lines. */
  .wide-name {
    color: var(--nuvio-text);
    font-size: calc(28px * var(--nuvio-font-scale));
    line-height: calc(34px * var(--nuvio-font-scale));
    font-weight: 800;
    letter-spacing: calc(-0.5px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .meta-line {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .facts {
    display: flex;
    flex-direction: column;
    gap: 15px;
  }

  .fact {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  /* `EntitySidebarLabel`: uppercase `labelSmall` Bold, 1 sp tracking, onSurfaceVariant at 70 %. */
  .sidebar-label {
    color: color-mix(in srgb, var(--nuvio-text-muted) 70%, transparent);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(1px * var(--nuvio-font-scale));
    text-transform: uppercase;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fact-value {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .rule {
    flex: none;
    height: 1px;
    background: rgb(var(--outline) / 30%);
  }

  .about {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  /* bodyMedium at 22 sp lines, twelve lines. */
  .about-text {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 12;
    line-clamp: 12;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .vertical-rule {
    flex: 0 0 1px;
    background: rgb(var(--outline) / 30%);
  }

  .content-wrap {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }

  .content {
    display: flex;
    flex-direction: column;
    gap: 34px;
    height: 100%;
    overflow-x: hidden;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 0 0 40px 40px;
    scrollbar-width: none;
  }

  /* Narrow: 56 dp from the top, the hero (16 dp below), each rail followed by 8 dp, 32 dp at the end. */
  .narrow {
    position: relative;
    display: flex;
    flex-direction: column;
    padding-top: 56px;
  }

  .hero {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 0 20px 16px;
  }

  /* `labelLarge` Medium, 0.4 sp tracking, onSurfaceVariant. */
  .hero-kind {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  /* 60 dp white card (8 dp corners, 16 × 8 dp padding) around a 44 dp logo. */
  .hero-logo {
    display: grid;
    place-items: center;
    height: 60px;
    box-sizing: border-box;
    margin-top: 8px;
    padding: 8px 16px;
    border-radius: 8px;
    background: #ffffff;
  }

  .hero-logo img {
    display: block;
    height: 44px;
    object-fit: contain;
  }

  /* `headlineLarge` ExtraBold, -0.5 sp, two lines. */
  .hero-name {
    margin-top: 12px;
    color: var(--nuvio-text);
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    font-weight: 800;
    letter-spacing: calc(-0.5px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .hero-kind + .hero-name {
    margin-top: 8px;
  }

  .hero-meta {
    margin-top: 6px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .hero-description {
    margin-top: 10px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .narrow-rail {
    margin-bottom: 8px;
  }

  .narrow-end {
    height: 32px;
  }

  /* Skeleton: 56 dp from the top, three blocks, 28 dp, three skeleton rows 20 dp apart. */
  .skeleton-page {
    display: flex;
    flex-direction: column;
    padding-top: 56px;
    background: var(--nuvio-bg);
  }

  .skeleton-hero {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 0 20px;
    margin-bottom: 28px;
  }

  .skeleton-hero .block {
    display: block;
  }

  .skeleton-hero .block + .block {
    margin-top: 12px;
  }

  .skeleton-hero .block:last-child {
    margin-top: 10px;
  }

  .skeleton-row {
    padding-bottom: 20px;
  }

  /* `EntityBrowseError`: centred bodyLarge message, filled button 16 dp below (primaryContainer). */
  .error {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 100vh;
    text-align: center;
    background: var(--nuvio-bg);
  }

  .error-message {
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .retry {
    margin-top: 16px;
    min-height: 40px;
    padding: 10px 24px;
    border: 0;
    border-radius: 20px;
    background: var(--nuvio-focus-bg);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }
</style>
