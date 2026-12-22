<script lang="ts">
  import { localeTag, t } from "../../../lib/i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import {
    EVENT_USENET_STARTUP_REPORT,
    NOT_MEASURED,
    formatCount,
    formatMebibytes,
    formatMs,
    usenetStartupReport,
    type UsenetStartupReport,
  } from "../../../lib/usenet/usenetApi";

  // Port of `usenetDiagnosticsContent` (`UsenetDiagnosticsPage.kt`): the last Usenet startup's
  // timings, as NuvioTV's diagnostics cards show them: a summary, the engine's stages, the NZB's
  // stages, and the caches. Nothing in it names a release or provider.
  let report = $state<UsenetStartupReport | null>(null);
  let loaded = $state(false);
  let unlisten: UnlistenFn | null = null;

  onMount(() => {
    void refresh();
    void listen(EVENT_USENET_STARTUP_REPORT, () => void refresh()).then((fn) => {
      unlisten = fn;
    });
  });

  onDestroy(() => {
    unlisten?.();
    unlisten = null;
  });

  async function refresh() {
    try {
      report = await usenetStartupReport();
    } catch {
      report = null;
    }
    loaded = true;
  }

  /** `UsenetPlatform.dateTime`: `DateFormat.getDateTimeInstance(SHORT, MEDIUM)`. */
  function dateTime(epochMs: number): string {
    return new Date(epochMs).toLocaleString(localeTag(), { dateStyle: "short", timeStyle: "medium" });
  }

  function onOff(value: boolean): string {
    return value ? t("usenet_diag_on") : t("usenet_diag_off");
  }

  function prefetchLabel(value: UsenetStartupReport["prefetch"]): string {
    switch (value) {
      case "SKIPPED_FEW_CONNECTIONS":
        return t("usenet_diag_limited_connections");
      case "HEAD_AND_TAIL_READY":
        return t("usenet_diag_head_tail_ready");
      case "PARTIAL":
        return t("usenet_diag_prefetch_partial");
      case "OFF":
        return t("usenet_diag_off");
      case "NOT_APPLICABLE":
        return t("usenet_diag_not_applicable");
    }
  }

  function lookupLabel(value: UsenetStartupReport["nzbLookup"]): string {
    switch (value) {
      case "HIT":
        return t("usenet_diag_nzb_hit");
      case "DISABLED":
        return t("usenet_diag_off");
      case "MISS":
        return t("usenet_diag_nzb_miss");
      case "EXPIRED":
        return t("usenet_diag_nzb_expired");
      case "INVALID":
        return t("usenet_diag_nzb_invalid");
      case "DISK_ERROR":
        return t("usenet_diag_nzb_disk_error");
      default:
        return NOT_MEASURED;
    }
  }

  function writeLabel(value: UsenetStartupReport["nzbWrite"]): string {
    switch (value) {
      case "SAVED":
        return t("usenet_diag_nzb_saved");
      case "OVERSIZED":
        return t("usenet_diag_nzb_oversized");
      case "CANCELLED":
        return t("usenet_diag_nzb_cancelled");
      case "INVALID":
        return t("usenet_diag_nzb_not_saved");
      case "DISK_ERROR":
        return t("usenet_diag_nzb_disk_error");
      case "BUSY":
        return t("usenet_diag_nzb_busy");
      default:
        return NOT_MEASURED;
    }
  }

  type Row = { label: string; value: string; accent?: boolean };

  const summary = $derived<Row[]>(
    report
      ? [
          { label: t("usenet_diag_when"), value: report.recordedAtMs != null ? dateTime(report.recordedAtMs) : NOT_MEASURED },
          { label: t("usenet_fast_mkv"), value: onOff(report.fastMkvStartup) },
          { label: t("usenet_fast_nzb"), value: onOff(report.fastNzbFetch) },
          { label: t("usenet_diag_total"), value: formatMs(report.totalMs), accent: true },
          { label: t("usenet_diag_boot"), value: formatMs(report.engineBootMs) },
          { label: t("usenet_diag_reused"), value: onOff(report.engineReused) },
          { label: t("usenet_diag_session"), value: formatMs(report.sessionMs) },
          { label: t("usenet_diag_handoff"), value: formatMs(report.handoffMs) },
          { label: t("usenet_diag_player"), value: formatMs(report.playerMs) },
          { label: t("usenet_diag_decoder"), value: formatMs(report.decoderSetupMs) },
        ]
      : [],
  );

  const engineRows = $derived<Row[]>(
    report
      ? [
          { label: t("usenet_diag_prefetch"), value: prefetchLabel(report.prefetch) },
          { label: t("usenet_diag_nzb"), value: formatMs(report.nzbLoadMs) },
          { label: t("usenet_diag_selection"), value: formatMs(report.selectionMs) },
          { label: t("usenet_diag_archive"), value: formatMs(report.archiveDiscoveryMs) },
          { label: t("usenet_diag_range_wait"), value: formatMs(report.longestRequestWaitMs) },
          { label: t("usenet_diag_head_ready"), value: formatMs(report.headReadyMs) },
          { label: t("usenet_diag_tail_ready"), value: formatMs(report.tailReadyMs) },
          { label: t("usenet_diag_first_bytes"), value: formatMs(report.firstMediaBytesMs) },
        ]
      : [],
  );

  const nzbRows = $derived<Row[]>(
    report
      ? [
          { label: t("usenet_diag_provider_setup"), value: formatMs(report.providerSetupMs) },
          { label: t("usenet_diag_provider_first"), value: formatMs(report.firstNntpMetadataMs) },
          { label: t("usenet_diag_lookup_time"), value: formatMs(report.nzbCacheLookupMs) },
          { label: t("usenet_diag_headers_time"), value: formatMs(report.nzbHeadersMs) },
          { label: t("usenet_diag_body_time"), value: formatMs(report.nzbBodyReadMs) },
          { label: t("usenet_diag_parse_time"), value: formatMs(report.nzbParseMs) },
          { label: t("usenet_diag_index_time"), value: formatMs(report.nzbIndexMs) },
          { label: t("usenet_diag_io_time"), value: formatMs(report.nzbCacheIoMs) },
          { label: t("usenet_diag_bind_time"), value: formatMs(report.nzbCacheBindMs) },
        ]
      : [],
  );

  const cacheRows = $derived<Row[]>(
    report
      ? [
          { label: t("usenet_diag_nzb_cache"), value: lookupLabel(report.nzbLookup) },
          { label: t("usenet_diag_nzb_write"), value: writeLabel(report.nzbWrite) },
          { label: t("usenet_diag_nzb_size"), value: formatMebibytes(report.nzbBytes) },
          { label: t("usenet_diag_hits"), value: formatCount(report.articleCacheHits) },
          { label: t("usenet_diag_joins"), value: formatCount(report.sharedDownloads) },
          { label: t("usenet_diag_downloads"), value: formatCount(report.articleDownloads) },
          { label: t("usenet_diag_cancelled"), value: formatCount(report.cancelledDownloads) },
          { label: t("usenet_diag_memory"), value: formatMebibytes(report.articleBufferBytes) },
        ]
      : [],
  );
</script>

{#snippet rows(list: Row[], note: string | null)}
  <div class="group">
    <div class="diagnostics">
      {#each list as row (row.label)}
        <div class="diagnostic">
          <span class="label">{row.label}</span>
          <span class="value" class:accent={row.accent}>{row.value}</span>
        </div>
      {/each}
      {#if note}
        <p class="note">{note}</p>
      {/if}
    </div>
  </div>
{/snippet}

{#if loaded}
  {#if report == null}
    <section class="settings-section">
      <h3 class="section-label">{t("usenet_last_startup")}</h3>
      <div class="group">
        <div class="diagnostics">
          <p class="note">{t("usenet_diag_empty")}</p>
        </div>
      </div>
    </section>
  {:else}
    <section class="settings-section">
      <h3 class="section-label">{t("usenet_last_startup")}</h3>
      {@render rows(summary, null)}
    </section>
    <section class="settings-section">
      <h3 class="section-label">{t("usenet_diag_engine")}</h3>
      {@render rows(engineRows, t("usenet_diag_overlap"))}
    </section>
    <section class="settings-section">
      <h3 class="section-label">{t("usenet_diag_nzb_stages")}</h3>
      {@render rows(nzbRows, t("usenet_diag_nzb_notes"))}
    </section>
    <section class="settings-section">
      <h3 class="section-label">{t("usenet_diag_cache")}</h3>
      {@render rows(cacheRows, null)}
    </section>
  {/if}
{/if}

<style>
  /* `DiagnosticsColumn`: 20 × 14 dp padding (tablet), `spacedBy(10)`. */
  .diagnostics {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 20px;
  }

  /* `DiagnosticRow`: label bodyMedium textMuted, value bodyMedium Medium textPrimary, `spacedBy(16)`. */
  .diagnostic {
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

  .value.accent {
    color: var(--nuvio-accent);
  }

  /* `Note`: bodySmall textMuted. */
  .note {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
</style>
