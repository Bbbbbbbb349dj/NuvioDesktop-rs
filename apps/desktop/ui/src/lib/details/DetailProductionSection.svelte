<script lang="ts">
  import { t } from "../i18n.svelte";

  import { imageUrl, type MetaCompany, type MetaDetails } from "../api";

  // `DetailProductionSection`: networks for series-like titles (production companies when there
  // are none), production companies for films (networks when there are none). Films prefer the
  // entries with a logo. At most six chips in a `FlowRow` 8 dp apart.
  let {
    meta,
    width,
    showHeader = true,
    onCompanyClick = null,
  }: {
    meta: MetaDetails;
    /** Section width (`BoxWithConstraints.maxWidth`). */
    width: number;
    /** `showHeader`: false inside a tab group. */
    showHeader?: boolean;
    /** `onCompanyClick(company, entityKind)`: chips with a TMDB id are clickable. */
    onCompanyClick?: ((company: MetaCompany, entityKind: "company" | "network") => void) | null;
  } = $props();

  const isSeriesLike = $derived(
    meta.type === "series" || meta.videos.some((video) => video.season !== null || video.episode !== null),
  );
  const sourceItems = $derived.by((): MetaCompany[] => {
    if (isSeriesLike) return meta.networks.length > 0 ? meta.networks : meta.productionCompanies;
    return meta.productionCompanies.length > 0 ? meta.productionCompanies : meta.networks;
  });
  // Network chips only when the series-like title has networks; anything else is a company.
  const entityKind = $derived(isSeriesLike && meta.networks.length > 0 ? "network" : "company");
  const displayItems = $derived.by(() => {
    if (isSeriesLike) return sourceItems.slice(0, 6);
    const logosOnly = sourceItems.filter((item) => item.logo?.trim());
    return (logosOnly.length > 0 ? logosOnly : sourceItems).slice(0, 6);
  });
  const chipHeight = $derived(width >= 1024 ? 44 : width >= 720 ? 40 : 36);
  const logoWidth = $derived(width >= 1024 ? 72 : width >= 720 ? 68 : 64);
  const logoHeight = $derived(width >= 1024 ? 26 : width >= 720 ? 24 : 22);
</script>

{#if displayItems.length > 0}
  <!-- `DetailSection`: column 14 dp apart, `DetailSectionTitle`. -->
  <div class="section">
    {#if showHeader}
      <h2 style:font-size="calc({width >= 720 ? 22 : 20}px * var(--nuvio-font-scale))">{isSeriesLike ? t("details_networks") : t("meta_section_production_title")}</h2>
    {/if}
    <div class="chips">
      {#each displayItems as item, index (`${item.name}#${index}`)}
        {#snippet chipContent()}
          {#if item.logo?.trim()}
            <img
              src={imageUrl(item.logo, "logo")}
              alt={item.name}
              loading="lazy"
              style:width="{logoWidth}px"
              style:height="{logoHeight}px"
            />
          {:else}
            <span class="name">{item.name}</span>
          {/if}
        {/snippet}
        {#if onCompanyClick && item.tmdbId !== null}
          <button
            type="button"
            class="chip clickable"
            style:height="{chipHeight}px"
            onclick={() => onCompanyClick?.(item, entityKind)}
          >
            {@render chipContent()}
          </button>
        {:else}
          <span class="chip" style:height="{chipHeight}px">{@render chipContent()}</span>
        {/if}
      {/each}
    </div>
  </div>
{/if}

<style>
  .section {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  /* `DetailSectionTitle`: titleLarge (22 sp from 720 dp, else 20 sp), SemiBold, onBackground. */
  h2 {
    margin: 0;
    color: var(--nuvio-text);
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  /* `ProductionChip`: 12 dp corners, #F5F5F5 at 90 %, 12 × 8 dp padding around the chip height. */
  .chip {
    display: grid;
    place-items: center;
    box-sizing: content-box;
    padding: 8px 12px;
    border-radius: 12px;
    background: rgb(245 245 245 / 90%);
  }

  .chip.clickable {
    border: 0;
    font: inherit;
    cursor: pointer;
  }

  /* `nuvioFocusBorder`. */
  .chip.clickable:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .chip img {
    display: block;
    object-fit: contain;
  }

  /* `labelMedium` at 12 sp, SemiBold, #333333. */
  .name {
    color: #333333;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
  }
</style>
