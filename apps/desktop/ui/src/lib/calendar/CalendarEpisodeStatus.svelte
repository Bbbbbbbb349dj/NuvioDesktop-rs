<script lang="ts">
  import { t } from "../i18n.svelte";
  import { computeAirDateBadgeText } from "../release";
  import type { CalendarEntryView } from "./CalendarModels";

  // `EpisodeStatus` (`CalendarEpisodeRow.kt`): Premiere / New Season / air-date / Upcoming / Aired
  // badge, with the Continue Watching badge colours and 6 dp radius.
  let {
    entry,
    todayIso,
    showAired = true,
    class: className = "",
  }: {
    entry: CalendarEntryView;
    todayIso: string;
    showAired?: boolean;
    class?: string;
  } = $props();

  const PREMIERE_COLOR = "#7c3aed";
  const NEW_SEASON_COLOR = "#b45309";

  const badge = $derived.by(() => {
    const episode = entry.episode.episode;
    const season = entry.episode.season;
    const hasAired = entry.releasedAt <= Date.now();
    if (episode === 1 && season === 1) {
      return { text: t("calendar_premiere"), background: PREMIERE_COLOR, color: "#ffffff" };
    }
    if (episode === 1) {
      const text = hasAired
        ? t("cw_new_season")
        : computeAirDateBadgeText(entry.episode.released, todayIso) ?? t("calendar_upcoming");
      return { text, background: NEW_SEASON_COLOR, color: "#ffffff" };
    }
    if (!hasAired) {
      return {
        text: computeAirDateBadgeText(entry.episode.released, todayIso) ?? t("calendar_upcoming"),
        background: "var(--nuvio-surface-card)",
        color: "var(--nuvio-text)",
      };
    }
    if (showAired) {
      return { text: t("calendar_aired"), background: "transparent", color: "var(--nuvio-text-muted)" };
    }
    return null;
  });
</script>

{#if badge}
  <span
    class={className}
    class:transparent={badge.background === "transparent"}
    style:background={badge.background}
    style:color={badge.color}
  >{badge.text}</span>
{/if}

<style>
  span {
    display: inline-block;
    padding: 2px 6px;
    border-radius: 6px;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  span.transparent {
    padding-inline: 0;
  }
</style>
