<script lang="ts">
  import { localeTag, t } from "../../../lib/i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { AVAILABLE_LANGUAGE_OPTIONS } from "../../../lib/languageOptions";
  import LanguageSelectionDialog from "../../../lib/settings/LanguageSelectionDialog.svelte";
  import SettingsRow from "../../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../../lib/settings/SettingsSwitchRow.svelte";
  import UsenetNoticeDialog from "../../../lib/usenet/UsenetNoticeDialog.svelte";
  import {
    ensureUsenetLoaded,
    updateUsenetEngine,
    updateUsenetSources,
    usenet,
  } from "../../../lib/usenet/usenet.svelte";
  import {
    AUTO_INDEXER_RESULTS,
    EVENT_USENET_INDEXER_STATUS,
    EVENT_USENET_STARTUP_REPORT,
    INDEXER_RESULT_CHOICES,
    PROFILE_LOW_MEMORY,
    PROFILE_THROUGHPUT,
    RANKING_LANGUAGES,
    UNLIMITED_RESULTS,
    USENET_PROFILES,
    formatMs,
    sentUserAgent,
    usenetIndexerStatuses,
    usenetStartupReport,
    type StreamRankingPreset,
    type UsenetConfiguration,
    type UsenetIndexer,
    type UsenetIndexerStatus,
    type UsenetProvider,
    type UsenetSort,
    type UsenetSourceConfiguration,
    type UsenetStartupReport,
  } from "../../../lib/usenet/usenetApi";
  import UsenetIndexerSheet from "./UsenetIndexerSheet.svelte";
  import UsenetProviderSheet from "./UsenetProviderSheet.svelte";
  import UsenetUserAgentDialog from "./UsenetUserAgentDialog.svelte";

  // Port of `usenetSettingsContent` (`UsenetSettingsPage.kt`): the switch, providers and indexers in
  // one group, as NuvioTV shows them; then search, playback and diagnostics.
  let {
    onSortingClick,
    onDiagnosticsClick,
    onStatsClick,
  }: {
    onSortingClick?: () => void;
    onDiagnosticsClick?: () => void;
    onStatsClick?: () => void;
  } = $props();

  const MIN_RESOLUTIONS = [0, 480, 720, 1080, 2160];
  const MAX_SIZES_GB = [0, 2, 5, 10, 20, 40, 80];
  const MAX_AGES_DAYS = [0, 30, 90, 365, 1000, 3000];
  const RESULT_LIMITS = [25, 50, 100, 200, 500, UNLIMITED_RESULTS];
  const FETCH_LIMITS = [AUTO_INDEXER_RESULTS, ...INDEXER_RESULT_CHOICES];
  const MAX_CONNECTIONS = [0, 10, 20, 30, 50, 100];
  const READ_AHEAD_SEGMENTS = [0, 2, 4, 8, 16, 24, 32, 48, 64, 96, 128, 256, 512];
  const RANKING_PRESETS: StreamRankingPreset[] = ["ORIGINAL", "BALANCED", "BEST_QUALITY", "SMALLER_FILES", "HD_SDR"];
  const SORTS: UsenetSort[] = ["QUALITY", "LARGEST", "SMALLEST", "NEWEST", "INDEXER"];
  const range = (from: number, to: number) => Array.from({ length: Math.max(0, to - from + 1) }, (_, i) => from + i);

  type Choice =
    | "ranking"
    | "language"
    | "sort"
    | "minResolution"
    | "maxSize"
    | "maxAge"
    | "results"
    | "fetch"
    | "profile"
    | "connections"
    | "readAhead"
    | "missingArticles"
    | "consecutiveMissing"
    | "searchAgent"
    | "downloadAgent"
    | "fallbackAttempts";

  type Editor = { kind: "provider"; existing: UsenetProvider | null } | { kind: "indexer"; existing: UsenetIndexer | null };

  let editor = $state<Editor | null>(null);
  let showNotice = $state(false);
  let choice = $state<Choice | null>(null);
  let statuses = $state<Record<string, UsenetIndexerStatus>>({});
  let startup = $state<UsenetStartupReport | null>(null);
  let unlisten: UnlistenFn | null = null;
  let unlistenStartup: UnlistenFn | null = null;

  const uiState = $derived(usenet.state);
  const sources = $derived(uiState?.sources ?? null);
  const engine = $derived(uiState?.engine ?? null);
  const loaded = $derived(uiState?.loaded ?? false);
  const preset = $derived<StreamRankingPreset>(
    sources && rankingPresets(sources).includes(sources.ranking.preset) ? sources.ranking.preset : "ORIGINAL",
  );

  onMount(() => {
    void ensureUsenetLoaded();
    void refreshStatuses();
    // Searches update the statuses while this page is open.
    void listen(EVENT_USENET_INDEXER_STATUS, () => void refreshStatuses()).then((fn) => {
      unlisten = fn;
    });
    void refreshStartup();
    void listen(EVENT_USENET_STARTUP_REPORT, () => void refreshStartup()).then((fn) => {
      unlistenStartup = fn;
    });
  });

  onDestroy(() => {
    unlisten?.();
    unlisten = null;
    unlistenStartup?.();
    unlistenStartup = null;
  });

  async function refreshStartup() {
    try {
      startup = await usenetStartupReport();
    } catch {
      startup = null;
    }
  }

  async function refreshStatuses() {
    try {
      statuses = await usenetIndexerStatuses();
    } catch {
      statuses = {};
    }
  }

  function updateSources(change: (config: UsenetSourceConfiguration) => UsenetSourceConfiguration) {
    void updateUsenetSources(change);
  }

  function updateEngine(change: (config: UsenetConfiguration) => UsenetConfiguration) {
    void updateUsenetEngine(change);
  }

  /** The presets to choose from: Nuvio's, and the custom profile once one was saved. */
  function rankingPresets(config: UsenetSourceConfiguration): StreamRankingPreset[] {
    return config.ranking.custom != null ? [...RANKING_PRESETS, "CUSTOM"] : RANKING_PRESETS;
  }

  function clockTime(epochMs: number): string {
    return new Date(epochMs).toLocaleTimeString(localeTag(), { timeStyle: "short" });
  }

  function providerDescription(provider: UsenetProvider): string {
    return [
      t("usenet_provider_summary", `${provider.host}:${provider.port}`, provider.connections),
      t("usenet_priority_value", provider.priority),
      provider.enabled ? null : t("usenet_source_disabled"),
    ]
      .filter((part): part is string => part != null)
      .join(" · ");
  }

  function indexerDescription(indexer: UsenetIndexer, status: UsenetIndexerStatus | undefined): string {
    const afterScheme = indexer.apiUrl.includes("://") ? indexer.apiUrl.slice(indexer.apiUrl.indexOf("://") + 3) : indexer.apiUrl;
    const host = afterScheme.split("/")[0].split("?")[0];
    return [
      host.trim() ? host : null,
      t("usenet_priority_value", indexer.priority),
      indexer.enabled ? null : t("usenet_source_disabled"),
      status ? indexerStatusText(status) : null,
    ]
      .filter((part): part is string => part != null)
      .join(" · ");
  }

  /** A pause, the last failure, or what the indexer reported left today; raw errors are never shown. */
  function indexerStatusText(status: UsenetIndexerStatus): string | null {
    if (status.pausedUntil > Date.now()) return t("usenet_indexer_paused", clockTime(status.pausedUntil));
    switch (status.problem) {
      case "AUTH":
        return t("usenet_indexer_problem_auth");
      case "UNREACHABLE":
        return t("usenet_indexer_problem_unreachable");
      case "RESPONSE":
        return t("usenet_indexer_problem_response");
    }
    const hits = status.apiHitsLeft;
    if (hits == null) return null;
    const at = clockTime(status.leftAt);
    return status.grabsLeft != null
      ? t("usenet_indexer_left", hits, status.grabsLeft, at)
      : t("usenet_indexer_hits_left", hits, at);
  }

  function rankingLabel(preset: StreamRankingPreset): string {
    switch (preset) {
      case "BALANCED":
        return t("usenet_ranking_balanced");
      case "BEST_QUALITY":
        return t("usenet_ranking_best");
      case "SMALLER_FILES":
        return t("usenet_ranking_smaller");
      case "HD_SDR":
        return t("usenet_ranking_hd_sdr");
      case "CUSTOM":
        return t("usenet_ranking_custom");
      default:
        return t("usenet_ranking_original");
    }
  }

  /** A preset's name; the custom profile reads as "Custom profile · its name". */
  function customRankingLabel(preset: StreamRankingPreset, config: UsenetSourceConfiguration): string {
    const name = config.ranking.custom?.name;
    return preset === "CUSTOM" && name && name.trim() ? `${rankingLabel(preset)} · ${name}` : rankingLabel(preset);
  }

  function rankingDescription(preset: StreamRankingPreset): string {
    switch (preset) {
      case "BALANCED":
        return t("usenet_ranking_balanced_desc");
      case "BEST_QUALITY":
        return t("usenet_ranking_best_desc");
      case "SMALLER_FILES":
        return t("usenet_ranking_smaller_desc");
      case "HD_SDR":
        return t("usenet_ranking_hd_sdr_desc");
      case "CUSTOM":
        return t("usenet_ranking_custom_desc");
      default:
        return t("usenet_ranking_original_desc");
    }
  }

  function languageLabel(code: string): string {
    if (code === "") return t("usenet_ranking_any_language");
    if (code === "multi") return t("usenet_ranking_multi_audio");
    if (code === "dual") return t("usenet_ranking_dual_audio");
    return AVAILABLE_LANGUAGE_OPTIONS.find((option) => option.code === code)?.label ?? code;
  }

  function sortLabel(sort: UsenetSort): string {
    switch (sort) {
      case "QUALITY":
        return t("usenet_sort_quality");
      case "LARGEST":
        return t("usenet_sort_largest");
      case "SMALLEST":
        return t("usenet_sort_smallest");
      case "NEWEST":
        return t("usenet_sort_newest");
      case "INDEXER":
        return t("usenet_sort_indexer");
    }
  }

  function resolutionLabel(value: number): string {
    if (value === 0) return t("usenet_no_limit");
    return value === 2160 ? "4K" : `${value}p`;
  }

  const sizeLabel = (value: number) => (value === 0 ? t("usenet_no_limit") : t("usenet_gb", value));
  const ageLabel = (value: number) => (value === 0 ? t("usenet_no_limit") : t("usenet_days", value));
  const resultsLabel = (value: number) => (value === UNLIMITED_RESULTS ? t("usenet_no_limit") : String(value));
  const fetchLabel = (value: number) => (value === AUTO_INDEXER_RESULTS ? t("usenet_automatic") : String(value));
  const connectionsLabel = (value: number) => (value === 0 ? t("usenet_automatic") : String(value));

  function profileLabel(profile: string): string {
    if (profile === PROFILE_LOW_MEMORY) return t("usenet_low_memory");
    if (profile === PROFILE_THROUGHPUT) return t("usenet_throughput");
    return t("usenet_balanced");
  }

  /** The User-Agent being sent; Nuvio's own is marked as the default. */
  function userAgentLabel(chosen: string, sent: string): string {
    return chosen.trim() ? sent : t("usenet_user_agent_default", sent);
  }

  const distinctSorted = (values: number[]) => [...new Set(values)].sort((a, b) => a - b);

  function onEnabledChange(value: boolean) {
    if (!sources) return;
    if (value && !sources.firstUseAccepted) showNotice = true;
    else updateSources((config) => ({ ...config, enabled: value }));
  }

  /** The options of a numeric `SettingsChoiceDialog`, as the strings the dialog keeps. */
  function numberOptions(values: number[], label: (value: number) => string, description?: (value: number) => string | null) {
    return values.map((value) => {
      const text = description?.(value);
      return { value: String(value), label: label(value), ...(text ? { description: text } : {}) };
    });
  }
</script>

{#if uiState && sources && engine}
  <section class="settings-section">
    <h3 class="section-label">{t("usenet_sources_title")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("usenet_builtin_enabled")}
        description={uiState.error
          ? t("usenet_sources_save_error")
          : sources.enabled && !(sources.providers.some((p) => p.enabled) && sources.indexers.some((i) => i.enabled))
            ? t("usenet_sources_needed")
            : t("usenet_builtin_description")}
        checked={sources.enabled}
        enabled={loaded}
        onchange={onEnabledChange}
      />
      <div class="divider"></div>
      <h4 class="sources-label">{t("usenet_section_providers")}</h4>
      {#if sources.providers.length === 0}
        <p class="empty">{t("usenet_section_none")}</p>
        <div class="divider"></div>
      {/if}
      {#each sources.providers as provider (provider.id)}
        <SettingsRow
          title={provider.name}
          description={providerDescription(provider)}
          icon="roundedDns"
          enabled={loaded}
          onclick={() => (editor = { kind: "provider", existing: provider })}
        />
        <div class="divider"></div>
      {/each}
      <SettingsRow
        title={t("usenet_add_provider")}
        icon="roundedAdd"
        enabled={loaded}
        onclick={() => (editor = { kind: "provider", existing: null })}
      />
      <div class="divider"></div>
      <h4 class="sources-label">{t("usenet_section_indexers")}</h4>
      {#if sources.indexers.length === 0}
        <p class="empty">{t("usenet_section_none")}</p>
        <div class="divider"></div>
      {/if}
      {#each sources.indexers as indexer (indexer.id)}
        <SettingsRow
          title={indexer.name}
          description={indexerDescription(indexer, statuses[indexer.id])}
          icon="roundedTravelExplore"
          enabled={loaded}
          onclick={() => (editor = { kind: "indexer", existing: indexer })}
        />
        <div class="divider"></div>
      {/each}
      <SettingsRow
        title={t("usenet_add_indexer")}
        icon="roundedAdd"
        enabled={loaded}
        onclick={() => (editor = { kind: "indexer", existing: null })}
      />
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_section_search")}</h3>
    <div class="group">
      <SettingsRow
        title={t("usenet_ranking_title")}
        description={customRankingLabel(preset, sources)}
        onclick={() => (choice = "ranking")}
      />
      <div class="divider"></div>
      {#if preset === "ORIGINAL"}
        <SettingsRow title={t("usenet_sort_results")} description={sortLabel(sources.sort)} onclick={() => (choice = "sort")} />
        <div class="divider"></div>
      {:else if preset !== "CUSTOM"}
        <!-- A custom profile keeps its own language priorities. -->
        <SettingsRow
          title={t("usenet_ranking_language")}
          description={languageLabel(sources.ranking.preferredLanguage)}
          onclick={() => (choice = "language")}
        />
        <div class="divider"></div>
      {/if}
      {#if onSortingClick}
        <SettingsRow
          title={t("usenet_ranking_customize")}
          description={t("usenet_ranking_customize_desc")}
          onclick={onSortingClick}
        />
        <div class="divider"></div>
      {/if}
      <SettingsRow
        title={t("usenet_min_resolution")}
        description={resolutionLabel(sources.minResolution)}
        onclick={() => (choice = "minResolution")}
      />
      <div class="divider"></div>
      <SettingsRow title={t("usenet_max_size")} description={sizeLabel(sources.maxSizeGb)} onclick={() => (choice = "maxSize")} />
      <div class="divider"></div>
      <SettingsRow title={t("usenet_max_age")} description={ageLabel(sources.maxAgeDays)} onclick={() => (choice = "maxAge")} />
      <div class="divider"></div>
      <SettingsRow
        title={t("usenet_result_limit")}
        description={resultsLabel(sources.maxResults)}
        onclick={() => (choice = "results")}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("usenet_indexer_results")}
        description={fetchLabel(sources.indexerResultsLimit)}
        onclick={() => (choice = "fetch")}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_exclude_low_quality")}
        checked={sources.excludeLowQuality}
        onchange={(value) => updateSources((config) => ({ ...config, excludeLowQuality: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_exclude_full_disc")}
        description={t("usenet_exclude_full_disc_description")}
        checked={sources.excludeFullDisc}
        onchange={(value) => updateSources((config) => ({ ...config, excludeFullDisc: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_indexer_fallback")}
        description={t("usenet_indexer_fallback_description")}
        checked={sources.indexerFallback}
        onchange={(value) => updateSources((config) => ({ ...config, indexerFallback: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_hide_duplicates")}
        description={t("usenet_hide_duplicates_description")}
        checked={sources.hideDuplicates}
        onchange={(value) => updateSources((config) => ({ ...config, hideDuplicates: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_stream_formatter")}
        description={t("usenet_stream_formatter_description")}
        checked={sources.useStreamFormatter}
        onchange={(value) => updateSources((config) => ({ ...config, useStreamFormatter: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_show_release_names")}
        description={t("usenet_show_release_names_description")}
        checked={sources.showReleaseNames}
        onchange={(value) => updateSources((config) => ({ ...config, showReleaseNames: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_available_first")}
        description={t("usenet_available_first_description")}
        checked={sources.availableFirst}
        onchange={(value) => updateSources((config) => ({ ...config, availableFirst: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_progressive_results")}
        description={t("usenet_progressive_results_description")}
        checked={sources.progressiveResults}
        onchange={(value) => updateSources((config) => ({ ...config, progressiveResults: value }))}
      />
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_section_playback")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("usenet_fallback")}
        description={t("usenet_fallback_description")}
        checked={engine.fallbackEnabled}
        onchange={(value) => updateEngine((config) => ({ ...config, fallbackEnabled: value }))}
      />
      <div class="divider"></div>
      {#if engine.fallbackEnabled}
        <SettingsRow
          title={t("usenet_fallback_max_attempts")}
          description={String(engine.fallbackMaxAttempts)}
          onclick={() => (choice = "fallbackAttempts")}
        />
        <div class="divider"></div>
      {/if}
      <SettingsRow title={t("usenet_profile")} description={profileLabel(engine.profile)} onclick={() => (choice = "profile")} />
      <div class="divider"></div>
      <SettingsRow
        title={t("usenet_connections")}
        description={connectionsLabel(engine.maxConnections)}
        onclick={() => (choice = "connections")}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("usenet_read_ahead")}
        description={connectionsLabel(engine.readAhead)}
        onclick={() => (choice = "readAhead")}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_fast_mkv")}
        description={t("usenet_fast_mkv_description")}
        checked={engine.fastMkvStartup}
        onchange={(value) => updateEngine((config) => ({ ...config, fastMkvStartup: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_fast_nzb")}
        description={t("usenet_fast_nzb_description")}
        checked={engine.fastNzbFetch}
        onchange={(value) => updateEngine((config) => ({ ...config, fastNzbFetch: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_cache_nzb")}
        description={t("usenet_cache_nzb_description")}
        checked={engine.cacheNzb}
        onchange={(value) => updateEngine((config) => ({ ...config, cacheNzb: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_prefetch_results")}
        description={t("usenet_prefetch_results_description")}
        checked={engine.prefetchResults}
        onchange={(value) => updateEngine((config) => ({ ...config, prefetchResults: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_prewarm")}
        description={t("usenet_prewarm_description")}
        checked={engine.prewarmOnLaunch}
        onchange={(value) => updateEngine((config) => ({ ...config, prewarmOnLaunch: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_self_hosted")}
        description={t("usenet_self_hosted_description")}
        checked={engine.allowPrivateNetwork}
        onchange={(value) => updateEngine((config) => ({ ...config, allowPrivateNetwork: value }))}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("usenet_hole_filling")}
        description={t("usenet_hole_filling_description")}
        checked={engine.holeFilling}
        onchange={(value) => updateEngine((config) => ({ ...config, holeFilling: value }))}
      />
      <div class="divider"></div>
      {#if engine.holeFilling}
        <SettingsRow
          title={t("usenet_max_missing_articles")}
          description={String(engine.maxMissingArticles)}
          onclick={() => (choice = "missingArticles")}
        />
        <div class="divider"></div>
        <SettingsRow
          title={t("usenet_max_consecutive_missing")}
          description={String(engine.maxConsecutiveMissing)}
          onclick={() => (choice = "consecutiveMissing")}
        />
        <div class="divider"></div>
      {/if}
      <SettingsRow
        title={t("usenet_search_user_agent")}
        description={userAgentLabel(engine.searchUserAgent, sentUserAgent(engine.searchUserAgent, uiState.nuvioUserAgent))}
        onclick={() => (choice = "searchAgent")}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("usenet_download_user_agent")}
        description={userAgentLabel(engine.downloadUserAgent, sentUserAgent(engine.downloadUserAgent, uiState.nuvioUserAgent))}
        onclick={() => (choice = "downloadAgent")}
      />
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("usenet_section_diagnostics")}</h3>
    <div class="group">
      <SettingsRow
        title={t("usenet_last_startup")}
        description={startup?.recordedAtMs != null
          ? t("usenet_last_startup_summary", clockTime(startup.recordedAtMs), formatMs(startup.totalMs))
          : t("usenet_last_startup_none")}
        onclick={() => onDiagnosticsClick?.()}
      />
      <div class="divider"></div>
      <SettingsRow title={t("usenet_stats_title")} description={t("usenet_stats_row_desc")} onclick={() => onStatsClick?.()} />
    </div>
  </section>

  {#if editor?.kind === "provider"}
    <UsenetProviderSheet
      existing={editor.existing}
      allowPrivateNetwork={engine.allowPrivateNetwork}
      onDismiss={() => (editor = null)}
    />
  {:else if editor?.kind === "indexer"}
    <UsenetIndexerSheet existing={editor.existing} onDismiss={() => (editor = null)} />
  {/if}

  {#if showNotice}
    <UsenetNoticeDialog
      onTurnOn={() => {
        showNotice = false;
        updateSources((config) => ({ ...config, enabled: true, firstUseAccepted: true }));
      }}
      onDismiss={() => (showNotice = false)}
    />
  {/if}

  <!-- `UsenetChoiceDialog`: picking an option saves it and closes the dialog. -->
  {#if choice === "ranking"}
    <LanguageSelectionDialog
      title={t("usenet_ranking_title")}
      options={rankingPresets(sources).map((value) => ({
        value,
        label: customRankingLabel(value, sources),
        description: rankingDescription(value),
      }))}
      selectedValue={sources.ranking.preset}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, ranking: { ...config.ranking, preset: value as StreamRankingPreset } }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "language"}
    <LanguageSelectionDialog
      title={t("usenet_ranking_language")}
      options={["", ...RANKING_LANGUAGES].map((value) => ({
        value,
        label: languageLabel(value),
        ...(value === "" ? { description: t("usenet_ranking_language_hint") } : {}),
      }))}
      selectedValue={sources.ranking.preferredLanguage}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, ranking: { ...config.ranking, preferredLanguage: value ?? "" } }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "sort"}
    <LanguageSelectionDialog
      title={t("usenet_sort_results")}
      options={SORTS.map((value) => ({ value, label: sortLabel(value) }))}
      selectedValue={sources.sort}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, sort: value as UsenetSort }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "minResolution"}
    <LanguageSelectionDialog
      title={t("usenet_min_resolution")}
      options={numberOptions(MIN_RESOLUTIONS, resolutionLabel)}
      selectedValue={String(sources.minResolution)}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, minResolution: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "maxSize"}
    <LanguageSelectionDialog
      title={t("usenet_max_size")}
      options={numberOptions(MAX_SIZES_GB, sizeLabel)}
      selectedValue={String(sources.maxSizeGb)}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, maxSizeGb: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "maxAge"}
    <LanguageSelectionDialog
      title={t("usenet_max_age")}
      options={numberOptions(MAX_AGES_DAYS, ageLabel)}
      selectedValue={String(sources.maxAgeDays)}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, maxAgeDays: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "results"}
    <LanguageSelectionDialog
      title={t("usenet_result_limit")}
      options={numberOptions([...new Set([...RESULT_LIMITS, sources.maxResults])], resultsLabel, (value) =>
        value === sources.maxResults ? t("usenet_result_limit_description") : null,
      )}
      selectedValue={String(sources.maxResults)}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, maxResults: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "fetch"}
    <LanguageSelectionDialog
      title={t("usenet_indexer_results")}
      options={numberOptions(FETCH_LIMITS, fetchLabel, (value) =>
        value === sources.indexerResultsLimit ? t("usenet_indexer_results_description") : null,
      )}
      selectedValue={String(sources.indexerResultsLimit)}
      onSelect={(value) => {
        updateSources((config) => ({ ...config, indexerResultsLimit: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "profile"}
    <LanguageSelectionDialog
      title={t("usenet_profile")}
      options={USENET_PROFILES.map((value) => ({
        value,
        label: profileLabel(value),
        ...(value === engine.profile ? { description: t("usenet_profile_description") } : {}),
      }))}
      selectedValue={engine.profile}
      onSelect={(value) => {
        updateEngine((config) => ({ ...config, profile: value ?? "balanced" }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "connections"}
    <LanguageSelectionDialog
      title={t("usenet_connections")}
      options={numberOptions(distinctSorted([...MAX_CONNECTIONS, engine.maxConnections]), connectionsLabel, (value) =>
        value === 0 ? t("usenet_connections_description") : null,
      )}
      selectedValue={String(engine.maxConnections)}
      onSelect={(value) => {
        updateEngine((config) => ({ ...config, maxConnections: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "readAhead"}
    <LanguageSelectionDialog
      title={t("usenet_read_ahead")}
      options={numberOptions(distinctSorted([...READ_AHEAD_SEGMENTS, engine.readAhead]), connectionsLabel, (value) =>
        value === engine.readAhead ? t("usenet_read_ahead_description") : null,
      )}
      selectedValue={String(engine.readAhead)}
      onSelect={(value) => {
        updateEngine((config) => ({ ...config, readAhead: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "missingArticles"}
    <LanguageSelectionDialog
      title={t("usenet_max_missing_articles")}
      options={numberOptions(range(1, 50), String, (value) =>
        value === engine.maxMissingArticles ? t("usenet_max_missing_articles_description") : null,
      )}
      selectedValue={String(engine.maxMissingArticles)}
      onSelect={(value) => {
        const missing = Number(value);
        updateEngine((config) => ({
          ...config,
          maxMissingArticles: missing,
          maxConsecutiveMissing: Math.min(config.maxConsecutiveMissing, missing),
        }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "consecutiveMissing"}
    <LanguageSelectionDialog
      title={t("usenet_max_consecutive_missing")}
      options={numberOptions(range(1, Math.min(10, engine.maxMissingArticles)), String, (value) =>
        value === engine.maxConsecutiveMissing ? t("usenet_max_consecutive_missing_description") : null,
      )}
      selectedValue={String(engine.maxConsecutiveMissing)}
      onSelect={(value) => {
        updateEngine((config) => ({ ...config, maxConsecutiveMissing: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "fallbackAttempts"}
    <LanguageSelectionDialog
      title={t("usenet_fallback_max_attempts")}
      options={numberOptions(range(1, 50), String, (value) =>
        value === engine.fallbackMaxAttempts ? t("usenet_fallback_max_attempts_description") : null,
      )}
      selectedValue={String(engine.fallbackMaxAttempts)}
      onSelect={(value) => {
        updateEngine((config) => ({ ...config, fallbackMaxAttempts: Number(value) }));
        choice = null;
      }}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "searchAgent"}
    <UsenetUserAgentDialog
      title={t("usenet_search_user_agent")}
      agent={sentUserAgent(engine.searchUserAgent, uiState.nuvioUserAgent)}
      search
      onSave={(agent) => updateEngine((config) => ({ ...config, searchUserAgent: agent }))}
      onDismiss={() => (choice = null)}
    />
  {:else if choice === "downloadAgent"}
    <UsenetUserAgentDialog
      title={t("usenet_download_user_agent")}
      agent={sentUserAgent(engine.downloadUserAgent, uiState.nuvioUserAgent)}
      search={false}
      onSave={(agent) => updateEngine((config) => ({ ...config, downloadUserAgent: agent }))}
      onDismiss={() => (choice = null)}
    />
  {/if}
{/if}

<style>
  /* `SourcesLabel`: `NuvioSectionLabel` 20 dp in, 14 dp above and 2 dp below. */
  .sources-label {
    margin: 0;
    padding: 14px 20px 2px;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
  }

  /* `EmptyLine`: bodyMedium textMuted, 20 × 14 dp padding. */
  .empty {
    margin: 0;
    padding: 14px 20px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
</style>
