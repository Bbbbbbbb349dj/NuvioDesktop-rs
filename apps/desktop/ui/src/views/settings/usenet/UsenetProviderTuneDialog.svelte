<script lang="ts">
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onDestroy, onMount } from "svelte";

  import { t } from "../../../lib/i18n.svelte";

  import DialogButton from "../../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../../../lib/dialog/DialogSurface.svelte";
  import { updateUsenetSources } from "../../../lib/usenet/usenet.svelte";
  import {
    EVENT_USENET_TUNE_PROGRESS,
    formatDecimal,
    usenetTuneProvider,
    usenetTuneStop,
    type TuneOutcome,
    type TuneProgress,
    type TuneProgressEvent,
    type TuneReading,
    type TuneResult,
    type UsenetProvider,
  } from "../../../lib/usenet/usenetApi";
  import { providerTestMessage } from "../../../lib/usenet/usenetText";

  // `ProviderTuneDialog` (`UsenetProviderTuneDialog.kt`): NuvioTV's Tune connections for one saved
  // provider, before, during and after a run. A run uses up to about 4 GB of test data on a fast
  // line, which the dialog says before it starts. Nothing is saved until Apply, which stores the
  // measured port and connection allowance and hands them to `onApplied`. The run itself is the
  // backend's: it reads the provider's stored credentials, so the webview only names the provider.
  let {
    provider,
    onApplied,
    onDismiss,
  }: {
    provider: UsenetProvider;
    onApplied: (provider: UsenetProvider) => void;
    onDismiss: () => void;
  } = $props();

  /** Run ids, so a stopped run's late progress and result are ignored (the cancelled job's are). */
  let nextRun = Date.now();
  let activeRun = 0;
  let running = $state(false);
  let stopped = $state(false);
  let progress = $state<TuneProgress | null>(null);
  let outcome = $state<TuneOutcome | null>(null);
  const success = $derived(outcome?.type === "success" ? outcome.result : null);
  const canApply = $derived(success != null && changes(success, provider));
  const notStarted = $derived(!running && !stopped && outcome == null);
  const readings = $derived(success?.readings ?? progress?.readings ?? []);
  let unlisten: UnlistenFn | null = null;
  let closed = false;

  onMount(() => {
    void listen<TuneProgressEvent>(EVENT_USENET_TUNE_PROGRESS, (event) => {
      if (event.payload.run === activeRun && running) progress = event.payload.progress;
    }).then((stop) => {
      if (closed) stop();
      else unlisten = stop;
    });
  });

  // Leaving the screen cancels the dialog's coroutine upstream: the run stops and signs out.
  onDestroy(() => {
    closed = true;
    unlisten?.();
    if (running) stop();
  });

  function start() {
    if (activeRun !== 0) void usenetTuneStop(activeRun);
    const run = ++nextRun;
    activeRun = run;
    running = true;
    stopped = false;
    progress = null;
    outcome = null;
    usenetTuneProvider(provider.id, run).then(
      (result) => {
        // `null`: stopped, and a stopped run's result is dropped.
        if (activeRun !== run || result == null) return;
        running = false;
        outcome = result;
      },
      () => {
        if (activeRun !== run) return;
        running = false;
        outcome = { type: "failed", reason: "CONNECT", connect: null };
      },
    );
  }

  function stop() {
    if (activeRun !== 0) void usenetTuneStop(activeRun);
    activeRun = 0;
    stopped = stopped || running;
    running = false;
  }

  async function apply() {
    const result = success;
    if (!result) return;
    const tuned: UsenetProvider = {
      ...$state.snapshot(provider),
      port: result.port,
      tls: result.tls,
      connections: result.connections,
    };
    const error = await updateUsenetSources((config) => ({
      ...config,
      providers: config.providers.map((saved) => (saved.id === provider.id ? tuned : saved)),
    }));
    if (error == null) onApplied(tuned);
    onDismiss();
  }

  function changes(result: TuneResult, saved: UsenetProvider): boolean {
    return result.port !== saved.port || result.tls !== saved.tls || result.connections !== saved.connections;
  }

  /** The Mbps a summary or reading shows: whole, "0" when not a number. */
  function mbps(value: number): string {
    return Number.isFinite(value) ? String(Math.round(value)) : "0";
  }

  /** `dataSize`: a byte count as MB or GB, the way the dialog states the data a run used. */
  function dataSize(bytes: number): string {
    const mb = bytes / 1_000_000;
    return mb >= 1000 ? `${formatDecimal(mb / 1000, 2)} GB` : `${formatDecimal(mb, 0)} MB`;
  }

  function progressText(current: TuneProgress | null): string {
    switch (current?.phase) {
      case undefined:
        return t("usenet_provider_tune_preparing");
      case "LIMIT":
        return t("usenet_provider_tune_limit_running", current.connections);
      case "PORT":
        return t("usenet_provider_tune_port_running", current.port, current.connections);
      case "CONNECTIONS":
        return t("usenet_provider_tune_connections_running", current.connections);
    }
  }

  function readingText(reading: TuneReading): string {
    return t("usenet_provider_tune_reading", reading.port, reading.connections, mbps(reading.mbps));
  }

  function failureText(failed: Extract<TuneOutcome, { type: "failed" }>): string {
    switch (failed.reason) {
      case "CONNECT":
        return providerTestMessage(failed.connect ?? "UNREACHABLE", false);
      case "TEST_DATA":
        return t("usenet_provider_tune_test_data");
      case "MISSING_ARTICLES":
        return t("usenet_provider_tune_missing");
      case "TOO_SLOW":
        return t("usenet_provider_tune_too_slow");
    }
  }

  /** The average speed of the fewest connections near the best, on the chosen port. */
  function fastestMbps(result: TuneResult): number {
    const same = result.readings.filter(
      (reading) =>
        reading.port === result.port && reading.tls === result.tls && reading.connections === result.fastestConnections,
    );
    return same.reduce((sum, reading) => sum + reading.mbps, 0) / same.length;
  }

  const title = $derived(t("usenet_provider_tune_title", /^\s*$/.test(provider.name) ? provider.host : provider.name));
</script>

<DialogSurface {title} onDismissRequest={() => (running ? stop() : onDismiss())}>
  <div class="column">
    {#if notStarted}
      <p class="body">{t("usenet_provider_tune_intro")}</p>
      <p class="warning">{t("usenet_provider_tune_data_warning")}</p>
    {/if}
    {#if running}
      <p class="body">{progressText(progress)}</p>
    {/if}
    {#if success}
      <p class="body">
        {success.limit != null
          ? t("usenet_provider_tune_limit", success.limit)
          : t("usenet_provider_tune_no_limit", success.tried)}
      </p>
      {#if success.limit != null && provider.connections > success.limit}
        <p class="body">{t("usenet_provider_tune_over_limit", provider.connections)}</p>
      {/if}
      <p class="body">{t("usenet_provider_tune_fastest", success.fastestConnections, mbps(fastestMbps(success)))}</p>
      <p class="body">
        {changes(success, provider)
          ? t("usenet_provider_tune_recommended", success.port, success.connections, provider.port, provider.connections)
          : t("usenet_provider_tune_unchanged")}
      </p>
      <p class="small">{t("usenet_provider_tune_data", dataSize(success.downloadedBytes))}</p>
    {/if}
    {#if outcome?.type === "failed"}
      <p class="body">{failureText(outcome)}</p>
    {/if}
    {#if stopped && !running && outcome == null}
      <p class="body">{t("usenet_provider_tune_stopped")}</p>
    {/if}
    {#each readings as reading, index (index)}
      <p class="small">{readingText(reading)}</p>
    {/each}
  </div>
  <DialogButtons>
    {#if running}
      <DialogButton text={t("usenet_provider_tune_stop")} style="primary" onclick={stop} />
    {:else if canApply}
      <DialogButton text={t("usenet_cancel")} onclick={onDismiss} />
      <DialogButton text={t("usenet_provider_tune_apply")} style="primary" onclick={() => void apply()} />
    {:else if outcome != null || stopped}
      <DialogButton text={t("usenet_provider_tune_again")} onclick={start} />
      <DialogButton text={t("usenet_provider_tune_close")} style="primary" onclick={onDismiss} />
    {:else}
      <DialogButton text={t("usenet_cancel")} onclick={onDismiss} />
      <DialogButton text={t("usenet_provider_tune_start")} style="primary" onclick={start} />
    {/if}
  </DialogButtons>
</DialogSurface>

<style>
  /* `heightIn(max = 420.dp)`, scrolling, items 6 dp apart. */
  .column {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 420px;
    overflow-y: auto;
  }

  .column p {
    margin: 0;
  }

  /* bodyMedium in textPrimary. */
  .body {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* bodyMedium, Medium weight, in the danger colour. */
  .warning {
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* bodySmall in textMuted. */
  .small {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
</style>
