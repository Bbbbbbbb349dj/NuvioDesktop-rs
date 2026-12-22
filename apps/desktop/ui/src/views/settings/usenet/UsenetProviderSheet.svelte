<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";

  import NuvioLoadingIndicator from "../../../lib/NuvioLoadingIndicator.svelte";
  import NuvioModalBottomSheet from "../../../lib/NuvioModalBottomSheet.svelte";
  import SettingsOutlinedTextField from "../../../lib/settings/SettingsOutlinedTextField.svelte";
  import { updateUsenetSources, usenet } from "../../../lib/usenet/usenet.svelte";
  import {
    moveWithinPriority,
    newUsenetProvider,
    replaceOrAdd,
    usenetTestProvider,
    type UsenetProvider,
    type UsenetProviderTestResult,
  } from "../../../lib/usenet/usenetApi";
  import { providerTestMessage } from "../../../lib/usenet/usenetText";
  import UsenetPriorityChips from "./UsenetPriorityChips.svelte";
  import UsenetProviderTuneDialog from "./UsenetProviderTuneDialog.svelte";
  import UsenetSheetActions from "./UsenetSheetActions.svelte";
  import UsenetSwitchLine from "./UsenetSwitchLine.svelte";

  // `UsenetProviderSheet` (`UsenetSourceSheets.kt`): edits a provider of the active profile. The
  // connection test and the tuner need raw NNTP sockets, which the desktop has
  // (`providerToolsSupported`).
  let {
    existing,
    allowPrivateNetwork,
    onDismiss,
  }: {
    existing: UsenetProvider | null;
    allowPrivateNetwork: boolean;
    onDismiss: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  const initial = existing ?? newUsenetProvider();
  let name = $state(initial.name);
  let host = $state(initial.host);
  let port = $state(String(initial.port));
  let tls = $state(initial.tls);
  let username = $state(initial.username);
  let password = $state(initial.password);
  let connections = $state(String(initial.connections));
  let priority = $state(initial.priority);
  let enabled = $state(initial.enabled);
  let invalid = $state(false);
  let testing = $state(false);
  let testResult = $state<{ result: UsenetProviderTestResult; anonymous: boolean } | null>(null);
  let confirmDelete = $state(false);
  let tuning = $state(false);
  // Tuning measures the saved provider (`UsenetRepository.sources()`), not the fields being edited.
  const tuned = $derived(tuning ? (usenet.state?.sources.providers.find((saved) => saved.id === initial.id) ?? null) : null);
  $effect(() => {
    if (tuning && tuned == null) tuning = false;
  });

  // Port and connections take digits only (`it.filter(Char::isDigit)`).
  $effect(() => {
    const digits = port.replace(/\D/g, "");
    if (digits !== port) port = digits;
  });
  $effect(() => {
    const digits = connections.replace(/\D/g, "");
    if (digits !== connections) connections = digits;
  });
  // Editing clears the invalid flag; fields the test reads clear its result.
  $effect(() => {
    void name;
    void connections;
    invalid = false;
  });
  $effect(() => {
    void host;
    void port;
    void username;
    void password;
    invalid = false;
    testResult = null;
  });

  /** Kotlin's `toIntOrNull` on the trimmed text. */
  function parseNumber(text: string): number | null {
    const value = text.trim();
    if (!/^[+-]?\d+$/.test(value)) return null;
    const number = Number(value);
    return number >= -2147483648 && number <= 2147483647 ? number : null;
  }

  function entered(): UsenetProvider | null {
    const portValue = parseNumber(port);
    const connectionValue = parseNumber(connections);
    if (portValue == null || connectionValue == null) return null;
    return {
      ...initial,
      name: name.trim(),
      host: host.trim(),
      port: portValue,
      tls,
      username: username.trim(),
      password,
      connections: connectionValue,
      priority,
      enabled,
    };
  }

  async function save() {
    const provider = entered();
    const error = provider
      ? await updateUsenetSources((config) => ({ ...config, providers: replaceOrAdd(config.providers, provider) }))
      : "invalid";
    if (error == null) onDismiss();
    else invalid = true;
  }

  function setTls(value: boolean) {
    tls = value;
    // The usual ports follow TLS until the user picks another.
    if (value && port === "119") port = "563";
    else if (!value && port === "563") port = "119";
    testResult = null;
  }

  async function test() {
    const provider = entered();
    if (!provider) {
      invalid = true;
      return;
    }
    testing = true;
    testResult = null;
    try {
      const result = await usenetTestProvider(provider, allowPrivateNetwork);
      if (result === "INVALID") invalid = true;
      else testResult = { result, anonymous: provider.username === "" && provider.password === "" };
    } catch {
      testResult = { result: "UNREACHABLE", anonymous: false };
    } finally {
      testing = false;
    }
  }
</script>

<NuvioModalBottomSheet
  label={t(existing == null ? "usenet_add_provider" : "usenet_edit_provider")}
  onDismissRequest={onDismiss}
>
  <div class="sheet">
    <h3 class="title">{t(existing == null ? "usenet_add_provider" : "usenet_edit_provider")}</h3>
    <SettingsOutlinedTextField bind:value={name} label={t("usenet_source_name")} />
    <SettingsOutlinedTextField bind:value={host} label={t("usenet_provider_host")} />
    <div class="pair">
      <SettingsOutlinedTextField bind:value={port} label={t("usenet_provider_port")} />
      <SettingsOutlinedTextField bind:value={connections} label={t("usenet_provider_connections")} />
    </div>
    <UsenetSwitchLine title={t("usenet_provider_tls")} checked={tls} onchange={setTls} />
    <SettingsOutlinedTextField bind:value={username} label={t("usenet_provider_username")} />
    <SettingsOutlinedTextField bind:value={password} label={t("usenet_provider_password")} secret />
    <UsenetPriorityChips
      selected={priority}
      hint={t("usenet_provider_priority_hint")}
      onSelect={(value) => (priority = value)}
    />
    <UsenetSwitchLine title={t("usenet_source_enabled")} checked={enabled} onchange={(value) => (enabled = value)} />

    <button type="button" class="outlined" disabled={testing} onclick={() => void test()}>
      {#if testing}
        <span class="busy">
          <NuvioLoadingIndicator size={20} />
          {t("usenet_provider_test_running")}
        </span>
      {:else}
        {t("usenet_provider_test")}
      {/if}
    </button>
    {#if testResult}
      <p class="note" class:success={testResult.result === "SUCCESS"} class:danger={testResult.result !== "SUCCESS"}>
        {providerTestMessage(testResult.result, testResult.anonymous)}
      </p>
    {/if}
    {#if invalid}
      <p class="note danger">{t("usenet_provider_invalid")}</p>
    {/if}
    <!-- Tuning measures the saved provider, so it is offered once the provider exists. -->
    {#if existing != null}
      <button type="button" class="outlined" disabled={testing} onclick={() => (tuning = true)}>
        {t("usenet_provider_tune")}
      </button>
      <p class="note muted">{t("usenet_provider_tune_description")}</p>
      <p class="note danger">{t("usenet_provider_tune_data_warning")}</p>
    {/if}
    <UsenetSheetActions
      existing={existing != null}
      onSave={() => void save()}
      confirmingDelete={confirmDelete}
      onDelete={() => (confirmDelete = true)}
      onCancelDelete={() => (confirmDelete = false)}
      onConfirmDelete={() => {
        confirmDelete = false;
        void updateUsenetSources((config) => ({
          ...config,
          providers: config.providers.filter((provider) => provider.id !== initial.id),
        }));
        onDismiss();
      }}
      onMove={(direction) =>
        void updateUsenetSources((config) => ({
          ...config,
          providers: moveWithinPriority(config.providers, initial.id, direction),
        }))}
    />
  </div>
</NuvioModalBottomSheet>

{#if tuned}
  <UsenetProviderTuneDialog
    provider={tuned}
    onApplied={(applied) => {
      // The sheet shows what was applied, so its Save keeps it.
      port = String(applied.port);
      tls = applied.tls;
      connections = String(applied.connections);
    }}
    onDismiss={() => (tuning = false)}
  />
{/if}

<style>
  /* `sheetPadding` (20) at the sides and bottom; items `Space.s12` apart; the column scrolls. */
  .sheet {
    display: flex;
    flex-direction: column;
    gap: 12px;
    /* `verticalScroll(scroll)` (`UsenetSourceSheets.kt:188, 377`): in a window too short for
       the form the column scrolls inside the sheet instead of cutting off Save (TST-25). */
    min-height: 0;
    padding: 0 20px 20px;
    overflow-y: auto;
  }

  /* A Compose `Column` never squeezes its children: a scrolling column keeps each row whole. */
  .sheet > * {
    flex-shrink: 0;
  }

  /* titleLarge in textPrimary. */
  .title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 400;
  }

  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  /* `OutlinedButton`: 40 dp, `shapes.button`, a 1 dp outline, the primary colour. */
  .outlined {
    height: 40px;
    border: 1px solid var(--nuvio-border-strong);
    border-radius: 16px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .outlined:disabled {
    color: color-mix(in srgb, var(--nuvio-text) 38%, transparent);
    cursor: default;
  }

  :root:not([data-nav-active="true"]) .outlined:not(:disabled):hover {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }

  .busy {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  /* bodySmall notes: accent for success, danger for failures, textMuted otherwise. */
  .note {
    margin: 0;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .note.success {
    color: var(--nuvio-accent);
  }

  .note.danger {
    color: var(--nuvio-danger);
  }

  .note.muted {
    color: var(--nuvio-text-muted);
  }
</style>
