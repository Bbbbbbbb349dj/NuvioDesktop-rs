<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";

  import NuvioLoadingIndicator from "../../../lib/NuvioLoadingIndicator.svelte";
  import NuvioModalBottomSheet from "../../../lib/NuvioModalBottomSheet.svelte";
  import SettingsOutlinedTextField from "../../../lib/settings/SettingsOutlinedTextField.svelte";
  import { updateUsenetSources } from "../../../lib/usenet/usenet.svelte";
  import {
    DEFAULT_API_PATH,
    INDEXER_RESULT_CHOICES,
    moveWithinPriority,
    newUsenetIndexer,
    replaceOrAdd,
    usenetTestIndexer,
    type UsenetIndexer,
  } from "../../../lib/usenet/usenetApi";
  import UsenetChip from "./UsenetChip.svelte";
  import UsenetPriorityChips from "./UsenetPriorityChips.svelte";
  import UsenetSheetActions from "./UsenetSheetActions.svelte";
  import UsenetSwitchLine from "./UsenetSwitchLine.svelte";

  // `UsenetIndexerSheet` (`UsenetSourceSheets.kt`): edits a Newznab indexer of the active profile.
  let { existing, onDismiss }: { existing: UsenetIndexer | null; onDismiss: () => void } = $props();

  // svelte-ignore state_referenced_locally
  const initial = existing ?? newUsenetIndexer();
  let name = $state(initial.name);
  let url = $state(initial.apiUrl);
  // New indexers start with the usual API path.
  // svelte-ignore state_referenced_locally
  let apiPath = $state(initial.apiPath || (existing == null ? DEFAULT_API_PATH : ""));
  let apiKey = $state(initial.apiKey);
  let priority = $state(initial.priority);
  let fetchLimit = $state<number | null>(initial.fetchResultsLimit);
  let enabled = $state(initial.enabled);
  let invalid = $state(false);
  let testing = $state(false);
  let testPassed = $state<boolean | null>(null);
  let confirmDelete = $state(false);

  /** The default, the fixed choices, then unlimited (0). */
  const FETCH_CHOICES: (number | null)[] = [null, ...INDEXER_RESULT_CHOICES, 0];

  $effect(() => {
    void name;
    invalid = false;
  });
  $effect(() => {
    void url;
    void apiPath;
    void apiKey;
    invalid = false;
    testPassed = null;
  });

  function entered(): UsenetIndexer {
    return {
      ...initial,
      name: name.trim(),
      apiUrl: url.trim(),
      apiPath: apiPath.trim(),
      apiKey: apiKey.trim(),
      priority,
      fetchResultsLimit: fetchLimit,
      enabled,
    };
  }

  async function save() {
    const indexer = entered();
    const error = await updateUsenetSources((config) => ({ ...config, indexers: replaceOrAdd(config.indexers, indexer) }));
    if (error == null) onDismiss();
    else invalid = true;
  }

  async function test() {
    testing = true;
    testPassed = null;
    try {
      testPassed = await usenetTestIndexer(entered());
    } catch {
      testPassed = false;
    } finally {
      testing = false;
    }
  }

  function fetchLabel(choice: number | null): string {
    if (choice == null) return t("usenet_fetch_default");
    if (choice === 0) return t("usenet_fetch_unlimited");
    return String(choice);
  }
</script>

<NuvioModalBottomSheet
  label={t(existing == null ? "usenet_add_indexer" : "usenet_edit_indexer")}
  onDismissRequest={onDismiss}
>
  <div class="sheet">
    <h3 class="title">{t(existing == null ? "usenet_add_indexer" : "usenet_edit_indexer")}</h3>
    <p class="hint">{t("usenet_indexer_hint")}</p>
    <SettingsOutlinedTextField bind:value={name} label={t("usenet_source_name")} />
    <SettingsOutlinedTextField bind:value={url} label={t("usenet_indexer_url")} />
    <SettingsOutlinedTextField bind:value={apiPath} label={t("usenet_indexer_api_path")} />
    <SettingsOutlinedTextField bind:value={apiKey} label={t("usenet_indexer_key")} secret />
    <UsenetPriorityChips
      selected={priority}
      hint={t("usenet_indexer_priority_hint")}
      onSelect={(value) => (priority = value)}
    />
    <span class="label">{t("usenet_fetch_limit")}</span>
    <span class="description">{t("usenet_fetch_limit_description")}</span>
    <div class="chips">
      {#each FETCH_CHOICES as choice (choice ?? "default")}
        <UsenetChip label={fetchLabel(choice)} selected={fetchLimit === choice} onclick={() => (fetchLimit = choice)} />
      {/each}
    </div>
    <UsenetSwitchLine title={t("usenet_source_enabled")} checked={enabled} onchange={(value) => (enabled = value)} />

    <button type="button" class="outlined" disabled={testing} onclick={() => void test()}>
      {#if testing}
        <span class="busy">
          <NuvioLoadingIndicator size={20} />
          {t("usenet_test_running")}
        </span>
      {:else}
        {t("usenet_test_indexer")}
      {/if}
    </button>
    {#if testPassed != null}
      <p class="note" class:success={testPassed} class:danger={!testPassed}>
        {t(testPassed ? "usenet_test_success" : "usenet_test_failed")}
      </p>
    {/if}
    {#if invalid}
      <p class="note danger">{t("usenet_indexer_invalid")}</p>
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
          indexers: config.indexers.filter((indexer) => indexer.id !== initial.id),
        }));
        onDismiss();
      }}
      onMove={(direction) =>
        void updateUsenetSources((config) => ({
          ...config,
          indexers: moveWithinPriority(config.indexers, initial.id, direction),
        }))}
    />
  </div>
</NuvioModalBottomSheet>

<style>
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

  .title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 400;
  }

  /* bodyMedium textSecondary. */
  .hint {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .label {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
  }

  .description {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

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
</style>
