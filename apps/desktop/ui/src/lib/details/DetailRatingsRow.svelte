<script lang="ts" module>
  import type { MetaExternalRating } from "../api";

  // `DetailMetaInfo.kt` at `upstream/Dev` @ `7ecfd69ec`: `ratingVisuals` (logo, logo width,
  // value color, format) and `RottenTomatoesStatus` (`RottenTomatoesRating.kt`).

  type RatingVisuals = {
    source: string;
    displayNameKey: string;
    logo: string;
    logoWidth: number;
    valueColor: string;
    format: (value: number) => string;
  };

  /** `formatOneDecimal`. */
  function formatOneDecimal(value: number): string {
    const rounded = Math.round(value * 10);
    const whole = Math.trunc(rounded / 10);
    const decimal = Math.abs(rounded % 10);
    return `${whole}.${decimal}`;
  }

  const formatWhole = (value: number) => `${Math.round(value)}`;
  const formatPercent = (value: number) => `${Math.round(value)}%`;

  const RATING_VISUALS: RatingVisuals[] = [
    {
      source: "imdb",
      displayNameKey: "source_imdb",
      logo: "rating_imdb",
      logoWidth: 30,
      valueColor: "#F5C518",
      format: formatOneDecimal,
    },
    { source: "tmdb", displayNameKey: "source_tmdb", logo: "rating_tmdb_small", logoWidth: 16, valueColor: "#01B4E4", format: formatWhole },
    { source: "trakt", displayNameKey: "source_trakt", logo: "rating_trakt", logoWidth: 16, valueColor: "#ED1C24", format: formatWhole },
    {
      source: "letterboxd",
      displayNameKey: "source_letterboxd",
      logo: "rating_letterboxd",
      logoWidth: 16,
      valueColor: "#00E054",
      format: formatOneDecimal,
    },
    {
      source: "mal",
      displayNameKey: "source_mal",
      logo: "rating_mal",
      logoWidth: 16,
      valueColor: "#2E51A2",
      format: formatOneDecimal,
    },
    {
      source: "tomatoes",
      displayNameKey: "source_rotten_tomatoes",
      logo: "rating_rotten_tomatoes",
      logoWidth: 16,
      valueColor: "#FA320A",
      format: formatPercent,
    },
    {
      source: "audience",
      displayNameKey: "rating_audience_score",
      logo: "rating_audience_score",
      logoWidth: 16,
      valueColor: "#FA320A",
      format: formatPercent,
    },
    {
      source: "metacritic",
      displayNameKey: "source_metacritic",
      logo: "rating_metacritic",
      logoWidth: 16,
      valueColor: "#FFCC33",
      format: formatWhole,
    },
  ];
  const VISUALS_BY_SOURCE = new Map(RATING_VISUALS.map((visuals) => [visuals.source, visuals]));

  type RottenTomatoesStatus = "FRESH" | "ROTTEN" | "CERTIFIED_FRESH" | "HOT" | "STALE" | "VERIFIED_HOT";

  /** `MetaExternalRating.rottenTomatoesStatus`. */
  function rottenTomatoesStatus(rating: MetaExternalRating): RottenTomatoesStatus | null {
    if (rating.source === "tomatoes") {
      if (rating.isCertified && rating.value >= 70) return "CERTIFIED_FRESH";
      return rating.value >= 60 ? "FRESH" : "ROTTEN";
    }
    if (rating.source === "audience") {
      if (rating.isCertified && rating.value >= 80) return "VERIFIED_HOT";
      return rating.value >= 60 ? "HOT" : "STALE";
    }
    return null;
  }

  /** `RatingVisuals.logoFor`. */
  function logoFor(visuals: RatingVisuals, status: RottenTomatoesStatus | null): string {
    switch (status) {
      case "FRESH":
        return "rating_rotten_tomatoes";
      case "ROTTEN":
        return "rating_rotten_tomatoes_rotten";
      case "CERTIFIED_FRESH":
        return "rating_rotten_tomatoes_certified";
      case "HOT":
        return "rating_audience_score";
      case "STALE":
        return "rating_audience_stale";
      case "VERIFIED_HOT":
        return "rating_audience_verified_hot";
      default:
        return visuals.logo;
    }
  }
</script>

<script lang="ts">
  import { t } from "../i18n.svelte";

  import { desktopDragScroll } from "../desktopDragScroll";
  import { orderRatingsForDisplay } from "./ratingDisplay";

  // `DetailRatingsRow` / `RatingsRow`: the ratings in the user's provider order, 14 dp apart, each
  // a logo (16 dp high, 24 dp for certified/verified), 4 dp, and the value in titleSmall Bold.
  let {
    ratings,
    order = [],
    maxItems = Number.POSITIVE_INFINITY,
  }: { ratings: MetaExternalRating[]; order?: string[]; maxItems?: number } = $props();

  // Only these provider logos are bundled in this repository (IMPORT_ASSETS.tsv).
  const availableLogos = new Map([
    ["rating_imdb", "rating_imdb"],
    ["rating_tmdb_small", "rating_tmdb"],
    ["rating_trakt", "rating_trakt"],
    ["rating_letterboxd", "rating_letterboxd"],
    ["rating_metacritic", "rating_metacritic"],
  ]);

  const ordered = $derived(
    orderRatingsForDisplay(ratings, order, maxItems).flatMap((rating) => {
      const visuals = VISUALS_BY_SOURCE.get(rating.source);
      if (!visuals) return [];
      const status = rottenTomatoesStatus(rating);
      const logoFile = availableLogos.get(logoFor(visuals, status));
      const logoHeight = status === "CERTIFIED_FRESH" || status === "VERIFIED_HOT" ? 24 : 16;
      return [
        {
          visuals,
          text: visuals.format(rating.value),
          logo: logoFile ? `/images/${logoFile}.png` : null,
          logoHeight,
          logoWidth: Math.max(visuals.logoWidth, logoHeight),
        },
      ];
    }),
  );
</script>

{#if ordered.length > 0}
  <span class="ratings-row" use:desktopDragScroll>
    {#each ordered as entry (entry.visuals.source)}
      <span class="rating">
        {#if entry.logo}
          <img
          src={entry.logo}
          alt={t(entry.visuals.displayNameKey)}
          style:width={`${entry.logoWidth}px`}
          style:height={`${entry.logoHeight}px`}
          />
        {:else}
          <span class="provider-name">{t(entry.visuals.displayNameKey)}</span>
        {/if}
        <span class="value" style:color={entry.visuals.valueColor}>{entry.text}</span>
      </span>
    {/each}
  </span>
{/if}

<style>
  .ratings-row {
    display: flex;
    align-items: center;
    gap: 14px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .ratings-row::-webkit-scrollbar {
    display: none;
  }

  .rating {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }

  .rating img {
    object-fit: contain;
  }

  .provider-name {
    white-space: nowrap;
    font-size: calc(12px * var(--nuvio-font-scale));
  }

  /* titleSmall Bold, no letter spacing. */
  .value {
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: 0;
    white-space: nowrap;
  }
</style>
