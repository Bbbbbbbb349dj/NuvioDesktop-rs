<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../lib/Icon.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import SettingsSwitchVisual from "../../lib/settings/SettingsSwitchVisual.svelte";
  import PluginSettingsDialog from "./PluginSettingsDialog.svelte";
  import {
    addPluginRepository,
    ensurePluginsStarted,
    getPluginSettingsLayout,
    pluginsStore,
    refreshPluginRepository,
    removePluginRepository,
    setPluginsEnabled,
    setPluginsGroupStreams,
    testPluginScraper,
    togglePluginScraper,
    type PluginRuntimeResult,
    type PluginScraper,
  } from "../../lib/plugins.svelte";

  let repositoryUrl = $state("");
  let adding = $state(false);
  let message = $state<string | null>(null);
  let testingScraperId = $state<string | null>(null);
  let testResults = $state<Record<string, PluginRuntimeResult[]>>({});
  let configuringScraper = $state<{ id: string; name: string } | null>(null);
  let configuringLayout = $state<string | null>(null);

  const ui = $derived(pluginsStore.state);
  const compareCodeUnits = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  const repositories = $derived(
    [...ui.repositories].sort((a, b) =>
      compareCodeUnits(a.name.toLowerCase(), b.name.toLowerCase()),
    ),
  );
  const repositoryNameByUrl = $derived(
    new Map(ui.repositories.map((repository) => [repository.manifestUrl, repository.name])),
  );
  const scrapers = $derived(
    [...ui.scrapers].sort((a, b) => {
      const repoA = (repositoryNameByUrl.get(a.repositoryUrl) ?? a.repositoryUrl).toLowerCase();
      const repoB = (repositoryNameByUrl.get(b.repositoryUrl) ?? b.repositoryUrl).toLowerCase();
      return (
        compareCodeUnits(repoA, repoB) ||
        compareCodeUnits(a.name.toLowerCase(), b.name.toLowerCase())
      );
    }),
  );

  function translateOrRaw(value: string) {
    return t(value as never);
  }

  async function installRepository() {
    const requested = repositoryUrl.trim();
    if (!requested) {
      message = t("plugins_error_enter_repo_url");
      return;
    }
    if (adding) return;
    adding = true;
    message = null;
    try {
      const result = await addPluginRepository(requested);
      if ("success" in result) {
        repositoryUrl = "";
        message = t("plugins_message_installed", result.success.name);
      } else {
        message = translateOrRaw(result.error);
      }
    } catch (failure) {
      message = String(failure);
    } finally {
      adding = false;
    }
  }

  async function testScraper(scraperId: string) {
    testingScraperId = scraperId;
    try {
      const results = await testPluginScraper(scraperId);
      testResults = { ...testResults, [scraperId]: results };
    } catch (error) {
      // `PluginsSettingsScreen.kt:446-454`: failed tests become one error result row.
      const errorMessage =
        error instanceof Error && error.message
          ? error.message
          : typeof error === "string" && error.trim()
            ? error
            : t("plugins_test_failed");
      testResults = {
        ...testResults,
        [scraperId]: [
          {
            title: t("plugins_test_error_title"),
            name: errorMessage,
            url: "about:error",
            quality: null,
            size: null,
            language: null,
            provider: null,
            kind: null,
            seeders: null,
            peers: null,
            infoHash: null,
            headers: null,
            subtitles: null,
            clearKeys: null,
          },
        ],
      };
    } finally {
      testingScraperId = null;
    }
  }

  async function configureScraper(scraper: PluginScraper) {
    try {
      const layout = await getPluginSettingsLayout(scraper.id);
      if (layout !== null) {
        configuringScraper = { id: scraper.id, name: scraper.name };
        configuringLayout = layout;
      }
    } catch {
      // No settings layout for this provider.
    }
  }

  onMount(() => {
    void ensurePluginsStarted();
  });
</script>

<div class="plugins-page">
  <h3 class="section-label bare">{t("plugins_section_overview")}</h3>
  <div class="surface-card">
    <div class="plugin-badges">
      <span class="info-badge">{t("plugins_badge_repos", repositories.length)}</span>
      <span class="info-badge">{t("plugins_badge_providers", scrapers.length)}</span>
      <span class="info-badge">
        {ui.pluginsEnabled ? t("plugins_badge_enabled") : t("plugins_badge_disabled")}
      </span>
    </div>
    <div class="overview-gap"></div>
    <SettingsSwitchRow
      padded={false}
      title={t("plugins_enable_globally_title")}
      description={t("plugins_enable_globally_desc")}
      checked={ui.pluginsEnabled}
      onchange={(checked) => void setPluginsEnabled(checked)}
    />
    <div class="overview-gap"></div>
    <div class="divider"></div>
    <div class="overview-gap"></div>
    <SettingsSwitchRow
      padded={false}
      title={t("plugins_group_by_repo_title")}
      description={t("plugins_group_by_repo_desc")}
      checked={ui.groupStreamsByRepository}
      onchange={(checked) => void setPluginsGroupStreams(checked)}
    />
  </div>

  <h3 class="section-label bare">{t("plugins_section_add_repo")}</h3>
  <form
    class="surface-card"
    onsubmit={(event) => {
      event.preventDefault();
      void installRepository();
    }}
  >
    <input
      class="input-field"
      type="url"
      placeholder={t("plugins_input_manifest_placeholder")}
      aria-label={t("plugins_input_manifest_placeholder")}
      bind:value={repositoryUrl}
      spellcheck="false"
      oninput={() => (message = null)}
    />
    <button type="submit" class="primary-button" disabled={!repositoryUrl.trim() || adding}>
      {adding ? t("plugins_button_installing") : t("plugins_button_install_repo")}
    </button>
    {#if message}
      <p class="form-message">{message}</p>
    {/if}
  </form>

  <h3 class="section-label bare">{t("plugins_section_installed_repos")}</h3>
  {#if repositories.length === 0}
    <div class="surface-card">
      <h4 class="empty-title">{t("plugins_empty_repos_title")}</h4>
      <p class="empty-subtitle">{t("plugins_empty_repos_subtitle")}</p>
    </div>
  {:else}
    {#each repositories as repository (repository.manifestUrl)}
      <div class="surface-card repo-card">
        <div class="repo-head">
          <div class="repo-copy">
            <div class="repo-name">{repository.name}</div>
            {#if repository.version}
              <div class="body-large muted">{t("plugins_repo_version", repository.version)}</div>
            {/if}
            <div class="body-medium muted repo-url">{repository.manifestUrl}</div>
          </div>
          <div class="repo-actions">
            <button
              type="button"
              class="icon-action refresh"
              aria-label={t("plugins_cd_refresh_repo")}
              disabled={repository.isRefreshing}
              onclick={() => void refreshPluginRepository(repository.manifestUrl)}
            >
              <Icon name="refresh" size={22} />
            </button>
            <button
              type="button"
              class="icon-action delete"
              aria-label={t("plugins_cd_delete_repo")}
              onclick={() => void removePluginRepository(repository.manifestUrl)}
            >
              <Icon name="deleteOutline" size={22} />
            </button>
          </div>
        </div>
        <div class="repo-badges">
          <span class="info-badge">{t("plugins_badge_providers", repository.scraperCount)}</span>
          {#if repository.isRefreshing}
            <span class="info-badge">{t("plugins_badge_refreshing")}</span>
          {/if}
        </div>
        {#if repository.errorMessage}
          <div class="repo-error">{translateOrRaw(repository.errorMessage)}</div>
        {/if}
      </div>
    {/each}
  {/if}

  <h3 class="section-label bare">{t("plugins_section_providers")}</h3>
  {#if scrapers.length === 0}
    <div class="surface-card">
      <p class="empty-subtitle flush">{t("plugins_empty_providers")}</p>
    </div>
  {:else}
    {#each scrapers as scraper (scraper.id)}
      <div class="surface-card provider-card">
        <div class="provider-head">
          <div class="provider-dot" class:enabled={scraper.enabled}></div>
          <div class="provider-copy">
            <div class="body-small muted">
              {repositoryNameByUrl.get(scraper.repositoryUrl) ?? t("plugins_repo_fallback_label")}
            </div>
            <div class="provider-name">{scraper.name}</div>
            <div class="body-medium muted">
              {scraper.description || t("plugins_provider_no_description")}
            </div>
          </div>
          <div class="provider-actions">
            {#if scraper.hasSettings}
              <button
                type="button"
                class="provider-settings"
                aria-label={`${scraper.name} settings`}
                onclick={() => void configureScraper(scraper)}
              >
                <Icon name="settings" size={22} />
              </button>
            {/if}
            <button
              type="button"
              class="provider-switch"
              role="switch"
              aria-checked={scraper.enabled}
              aria-label={scraper.name}
              disabled={!scraper.manifestEnabled}
              onclick={() => void togglePluginScraper(scraper.id, !scraper.enabled)}
            >
              <SettingsSwitchVisual
                checked={scraper.enabled}
                disabled={!scraper.manifestEnabled}
              />
            </button>
          </div>
        </div>
        <div class="plugin-badges provider-badges">
          <span class="info-badge">{scraper.supportedTypes.join(" | ")}</span>
          <span class="info-badge">{t("plugins_provider_version", scraper.version)}</span>
          {#if !scraper.manifestEnabled}
            <span class="info-badge">{t("plugins_provider_disabled_by_repo")}</span>
          {/if}
        </div>
        <button
          type="button"
          class="test-button"
          disabled={testingScraperId === scraper.id}
          onclick={() => void testScraper(scraper.id)}
        >
          {testingScraperId === scraper.id
            ? t("plugins_button_testing")
            : t("plugins_button_test_provider")}
        </button>
        {#if testResults[scraper.id]?.length}
          <div class="test-divider"></div>
          <div class="test-count">
            {t("plugins_test_results_count", testResults[scraper.id].length)}
          </div>
          <div class="test-results">
            {#each testResults[scraper.id].slice(0, 8) as result, index (`${result.url}:${index}`)}
              <div class="test-result-row">
                <span class="test-result-icon"><Icon name="bolt" size={24} /></span>
                <div class="test-result-copy">
                  <div class="test-result-title">{result.title}</div>
                  <div class="test-result-url">{result.url}</div>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/each}
  {/if}
</div>

{#if configuringScraper && configuringLayout !== null}
  <PluginSettingsDialog
    scraperId={configuringScraper.id}
    scraperName={configuringScraper.name}
    layoutJson={configuringLayout}
    onDismiss={() => {
      configuringScraper = null;
      configuringLayout = null;
    }}
  />
{/if}

<style>
  .plugins-page {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  /* `NuvioSurfaceCard`: surface, 24 dp card shape, 18 dp padding, flat. */
  .surface-card {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 18px;
    border-radius: 24px;
    background: var(--nuvio-surface);
  }
  .overview-gap {
    height: 12px;
    flex: none;
  }
  .divider {
    height: 1px;
    background: var(--nuvio-border);
  }
  .plugin-badges,
  .repo-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  /* `NuvioInfoBadge`: surfaceCard, chip shape, 10 x 6 dp, labelMedium textMuted. */
  .info-badge {
    display: inline-block;
    max-width: 100%;
    padding: 6px 10px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .input-field {
    width: 100%;
    box-sizing: border-box;
    min-height: 56px;
    padding: 16px;
    border: 1px solid var(--nuvio-border);
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }
  .input-field::placeholder {
    color: var(--nuvio-text-muted);
  }
  .input-field:focus {
    border-color: var(--nuvio-focus-ring);
  }
  .primary-button {
    width: 100%;
    height: 52px;
    margin-top: 16px;
    padding: 0 24px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }
  .primary-button:disabled {
    background: color-mix(in srgb, var(--nuvio-accent) 38%, transparent);
    color: color-mix(in srgb, var(--nuvio-on-accent) 38%, transparent);
    cursor: default;
  }
  .primary-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
  .form-message {
    margin: 12px 0 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
  .empty-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }
  .empty-subtitle {
    margin: 8px 0 0;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }
  .empty-subtitle.flush {
    margin: 0;
  }
  .repo-card {
    gap: 0;
  }
  .repo-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }
  .repo-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .repo-name {
    color: var(--nuvio-text);
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .body-large {
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }
  .body-medium {
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
  .body-small {
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
  .muted {
    color: var(--nuvio-text-muted);
  }
  .repo-copy .body-large {
    margin-top: 6px;
  }
  .repo-url {
    margin-top: 8px;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    word-break: break-all;
  }
  .repo-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }
  .icon-action {
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 20px;
    background: transparent;
    cursor: pointer;
  }
  .icon-action.refresh {
    color: var(--nuvio-accent);
  }
  .icon-action.delete {
    color: var(--nuvio-danger);
  }
  .icon-action:disabled {
    opacity: 0.38;
    cursor: default;
  }
  .repo-badges {
    margin-top: 14px;
  }
  .repo-error {
    margin-top: 10px;
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
  .provider-head {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }
  .provider-dot {
    width: 8px;
    height: 8px;
    margin-top: 6px;
    border-radius: 50%;
    background: var(--nuvio-text-muted);
    flex: none;
  }
  .provider-dot.enabled {
    background: #68b76a;
  }
  .provider-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .provider-name {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }
  .provider-switch {
    display: inline-flex;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
    flex: none;
  }
  .provider-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }
  .provider-settings {
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-accent);
    cursor: pointer;
  }
  .provider-switch:disabled {
    cursor: default;
  }
  .provider-badges {
    margin-top: 12px;
  }
  .test-button {
    align-self: flex-start;
    margin-top: 12px;
    height: 36px;
    padding: 0 16px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }
  .test-button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  /* `PluginsSettingsScreen.kt:460-500`: divider + 12 dp, count bodyLarge, 8 dp, plain rows. */
  .test-divider {
    height: 1px;
    margin-top: 12px;
    background: var(--nuvio-border);
  }
  .test-count {
    margin-top: 12px;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
  }
  .test-results {
    display: flex;
    flex-direction: column;
    margin-top: 8px;
  }
  .test-result-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-bottom: 6px;
  }
  .test-result-icon {
    flex: none;
    display: inline-flex;
    color: var(--nuvio-accent);
  }
  .test-result-copy {
    flex: 1;
    min-width: 0;
  }
  .test-result-title {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .test-result-url {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }
</style>
