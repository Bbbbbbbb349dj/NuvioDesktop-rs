<script lang="ts">
  import { localeTag, t, tPlural } from "../../../lib/i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import DialogButton from "../../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../../../lib/dialog/DialogSurface.svelte";
  import LanguageSelectionDialog from "../../../lib/settings/LanguageSelectionDialog.svelte";
  import SettingsRow from "../../../lib/settings/SettingsRow.svelte";
  import { ensureUsenetLoaded, usenet } from "../../../lib/usenet/usenet.svelte";
  import {
    EVENT_USENET_STATS,
    STATS_CONTENTS,
    STATS_PERIODS,
    formatDecimal,
    usenetResetStats,
    usenetSetStatsContent,
    usenetSetStatsPeriod,
    usenetStats,
    type UsenetIndexerStats,
    type UsenetProviderStats,
    type UsenetStatsBar,
    type UsenetStatsContent,
    type UsenetStatsPeriod,
    type UsenetStatsSnapshot,
  } from "../../../lib/usenet/usenetApi";

  // Port of `usenetStatsContent` (`UsenetStatsPage.kt`): source statistics, as NuvioTV shows them:
  // the two filters, bars that compare the sources, a card per indexer and per provider, and a
  // reset. Counts stay on this device and name no release.
  const EMPTY: UsenetStatsSnapshot = {
    period: "LAST_30_DAYS",
    content: "ALL",
    indexers: {},
    providers: {},
    playedBars: [],
    grabBars: [],
    servedBars: [],
  };

  let snapshot = $state<UsenetStatsSnapshot>(EMPTY);
  let choice = $state<"period" | "content" | null>(null);
  let confirmReset = $state(false);
  let unlisten: UnlistenFn | null = null;
  let request = 0;

  const indexers = $derived(usenet.state?.sources.indexers ?? []);
  const providers = $derived(usenet.state?.sources.providers ?? []);

  onMount(() => {
    void ensureUsenetLoaded();
    void listen(EVENT_USENET_STATS, () => void refresh()).then((fn) => {
      unlisten = fn;
    });
  });

  onDestroy(() => {
    unlisten?.();
    unlisten = null;
  });

  // `LaunchedEffect(revision, indexers, providers)`: read again when the sources change.
  $effect(() => {
    void indexers;
    void providers;
    void refresh();
  });

  async function refresh() {
    const id = ++request;
    try {
      const next = await usenetStats();
      if (id === request) snapshot = next;
    } catch {
      // The last counts stay on screen.
    }
  }

  /** `UsenetPlatform.dateTime`. */
  function dateTime(epochMs: number): string {
    return new Date(epochMs).toLocaleString(localeTag(), { dateStyle: "short", timeStyle: "medium" });
  }

  function periodLabel(period: UsenetStatsPeriod): string {
    switch (period) {
      case "LAST_7_DAYS":
        return t("usenet_stats_period_7");
      case "LAST_30_DAYS":
        return t("usenet_stats_period_30");
      case "ALL_TIME":
        return t("usenet_stats_period_all");
    }
  }

  function contentLabel(content: UsenetStatsContent): string {
    switch (content) {
      case "ALL":
        return t("usenet_stats_content_all");
      case "MOVIES":
        return t("usenet_stats_content_movies");
      case "SHOWS":
        return t("usenet_stats_content_shows");
    }
  }

  type Row = { label: string; value: string };

  function indexerRows(stats: UsenetIndexerStats | undefined, period: UsenetStatsPeriod): Row[] | null {
    const counts = stats?.counts;
    if (!stats || !counts) return null;
    const today = stats.today;
    const searchParts = [
      counts.failedSearches > 0 ? t("usenet_stats_failed", counts.failedSearches) : null,
      counts.pausedSearches > 0 ? t("usenet_stats_paused", counts.pausedSearches) : null,
    ].filter((part): part is string => part !== null);
    const rows: Row[] = [
      {
        label: t("usenet_stats_searches"),
        value: searchParts.length === 0 ? `${counts.searches}` : `${counts.searches} (${searchParts.join(", ")})`,
      },
    ];
    const yieldValue = stats.searchYield;
    if (yieldValue) {
      rows.push({
        label: t("usenet_stats_with_results"),
        value: tPlural(
          "usenet_stats_releases_average",
          yieldValue.averageReleases,
          `${yieldValue.percent}%`,
          yieldValue.averageReleases,
        ),
      });
    }
    rows.push({
      label: t("usenet_stats_requests"),
      value:
        today && today.requests > 0 ? t("usenet_stats_with_today", counts.requests, today.requests) : `${counts.requests}`,
    });
    if (stats.averageResponseMs != null) {
      rows.push({ label: t("usenet_stats_response"), value: t("usenet_stats_ms", stats.averageResponseMs) });
    }
    rows.push({ label: t("usenet_stats_limited"), value: `${counts.limitedRequests}` });
    rows.push({ label: t("usenet_stats_failed_requests"), value: `${counts.failedRequests}` });
    rows.push({
      label: t("usenet_stats_grabs"),
      value: today && today.grabs > 0 ? t("usenet_stats_with_today", counts.grabs, today.grabs) : `${counts.grabs}`,
    });
    rows.push({ label: t("usenet_stats_outcomes"), value: `${counts.played} / ${counts.unavailable}` });
    if (period === "ALL_TIME" && stats.since != null) {
      rows.push({ label: t("usenet_stats_since"), value: dateTime(stats.since) });
    }
    return rows;
  }

  function providerRows(stats: UsenetProviderStats | undefined, period: UsenetStatsPeriod): Row[] | null {
    const counts = stats?.counts;
    if (!stats || !counts) return null;
    const rows: Row[] = [{ label: t("usenet_stats_articles"), value: `${counts.articles}` }];
    if (stats.completion != null) {
      rows.push({
        label: t("usenet_stats_completion"),
        value: t("usenet_stats_completion_value", `${formatDecimal(stats.completion, 1)}%`, counts.missing),
      });
    }
    rows.push({ label: t("usenet_stats_errors"), value: `${counts.errors}` });
    rows.push({
      label: t("usenet_stats_downloaded"),
      value: t("usenet_stats_gib", formatDecimal(counts.bytes / (1024 * 1024 * 1024), 2)),
    });
    if (stats.averageFirstByteMs != null) {
      rows.push({ label: t("usenet_stats_first_byte"), value: t("usenet_stats_ms", stats.averageFirstByteMs) });
    }
    rows.push({
      label: t("usenet_stats_sessions"),
      value:
        counts.failedOpens > 0
          ? t("usenet_stats_sessions_failed", counts.sessions, counts.failedOpens)
          : `${counts.sessions}`,
    });
    if (period === "ALL_TIME" && stats.since != null) {
      rows.push({ label: t("usenet_stats_since"), value: dateTime(stats.since) });
    }
    return rows;
  }

  const charts = $derived(
    (
      [
        ["usenet_stats_played_chart", snapshot.playedBars],
        ["usenet_stats_grabs", snapshot.grabBars],
        ["usenet_stats_articles", snapshot.servedBars],
      ] as [string, UsenetStatsBar[]][]
    ).filter(([, bars]) => bars.length > 0),
  );
</script>

{#snippet statRows(rows: Row[] | null)}
  <div class="group">
    <div class="stats">
      {#if rows == null}
        <p class="note">{t("usenet_stats_no_data")}</p>
      {:else}
        {#each rows as row (row.label)}
          <div class="stat">
            <span class="label">{row.label}</span>
            <span class="value">{row.value}</span>
          </div>
        {/each}
      {/if}
    </div>
  </div>
{/snippet}

<section class="settings-section">
  <h3 class="section-label">{t("usenet_stats_filters")}</h3>
  <div class="group">
    <SettingsRow title={t("usenet_stats_period")} description={periodLabel(snapshot.period)} onclick={() => (choice = "period")} />
    <div class="divider"></div>
    <SettingsRow
      title={t("usenet_stats_content")}
      description={contentLabel(snapshot.content)}
      onclick={() => (choice = "content")}
    />
  </div>
</section>

{#if indexers.length === 0 && providers.length === 0}
  <section class="settings-section">
    <div class="group">
      <div class="stats">
        <p class="note">{t("usenet_stats_no_sources")}</p>
      </div>
    </div>
  </section>
{:else}
  {#each charts as [title, bars] (title)}
    <section class="settings-section">
      <h3 class="section-label">{t(title)}</h3>
      <div class="group">
        <div class="stats">
          {#each bars as bar (bar.id)}
            <div class="bar-row">
              <span class="bar-name">{bar.name}</span>
              <span class="bar-track">
                {#if bar.fraction > 0}
                  <span class="bar-fill" style:width="{bar.fraction * 100}%"></span>
                {/if}
              </span>
              <span class="bar-value">{bar.value}</span>
            </div>
          {/each}
        </div>
      </div>
    </section>
  {/each}

  {#each indexers as indexer (indexer.id)}
    <section class="settings-section">
      <h3 class="section-label">{indexer.name}</h3>
      {@render statRows(indexerRows(snapshot.indexers[indexer.id], snapshot.period))}
    </section>
  {/each}
  {#each providers as provider (provider.id)}
    <section class="settings-section">
      <h3 class="section-label">{provider.name.trim() ? provider.name : provider.host}</h3>
      {@render statRows(providerRows(snapshot.providers[provider.id], snapshot.period))}
    </section>
  {/each}

  <section class="settings-section">
    <div class="group">
      <SettingsRow
        title={t("usenet_stats_reset")}
        description={t("usenet_stats_reset_desc")}
        onclick={() => (confirmReset = true)}
      />
    </div>
  </section>
{/if}

{#if choice === "period"}
  <LanguageSelectionDialog
    title={t("usenet_stats_period")}
    options={STATS_PERIODS.map((value) => ({ value, label: periodLabel(value) }))}
    selectedValue={snapshot.period}
    onSelect={(value) => {
      void usenetSetStatsPeriod(value as UsenetStatsPeriod);
      choice = null;
    }}
    onDismiss={() => (choice = null)}
  />
{:else if choice === "content"}
  <LanguageSelectionDialog
    title={t("usenet_stats_content")}
    options={STATS_CONTENTS.map((value) => ({ value, label: contentLabel(value) }))}
    selectedValue={snapshot.content}
    onSelect={(value) => {
      void usenetSetStatsContent(value as UsenetStatsContent);
      choice = null;
    }}
    onDismiss={() => (choice = null)}
  />
{/if}

{#if confirmReset}
  <DialogSurface
    title={t("usenet_stats_reset")}
    message={t("usenet_stats_reset_confirm")}
    onDismissRequest={() => (confirmReset = false)}
  >
    <DialogButtons>
      <DialogButton text={t("usenet_cancel")} onclick={() => (confirmReset = false)} />
      <DialogButton
        text={t("usenet_stats_reset_action")}
        style="primary"
        onclick={() => {
          void usenetResetStats();
          confirmReset = false;
        }}
      />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  /* `StatsColumn`: 20 × 14 dp padding (tablet), `spacedBy(10)`. */
  .stats {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 20px;
  }

  /* `StatRow`: label bodyMedium textMuted, value bodyMedium Medium textPrimary, `spacedBy(16)`. */
  .stat {
    display: flex;
    align-items: center;
    gap: 16px;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .label {
    flex: 1;
    min-width: 0;
    color: var(--nuvio-text-muted);
  }

  .value {
    color: var(--nuvio-text);
    font-weight: 500;
    text-align: end;
  }

  /* `BarRow`: a 120 dp name, a 10 dp track and a 48 dp value, 10 dp apart; bodySmall. */
  .bar-row {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .bar-name {
    width: 120px;
    flex: none;
    overflow: hidden;
    color: var(--nuvio-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bar-track {
    position: relative;
    flex: 1;
    height: 10px;
    overflow: hidden;
    border-radius: 5px;
    background: color-mix(in srgb, var(--nuvio-text-muted) 25%, transparent);
  }

  .bar-fill {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--nuvio-accent);
  }

  .bar-value {
    width: 48px;
    flex: none;
    overflow: hidden;
    color: var(--nuvio-text);
    text-align: end;
    white-space: nowrap;
  }

  /* `Note`: bodySmall textMuted. */
  .note {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
</style>
