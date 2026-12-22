<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import SettingsOutlinedTextField from "../../lib/settings/SettingsOutlinedTextField.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    mdblistSettingsGet,
    mdblistSettingsUpdate,
    type MdbListSettings,
    type MdbListSettingsPatch,
  } from "../../lib/api";

  // Settings → Integrations → MDBList Ratings (`mdbListSettingsContent`). The hero and provider
  // switches are enabled only while ratings are on.

  type ProviderKey =
    | "useImdb"
    | "useTmdb"
    | "useTomatoes"
    | "useMetacritic"
    | "useTrakt"
    | "useLetterboxd"
    | "useAudience"
    | "useMal";

  const PROVIDERS: { id: string; key: ProviderKey; titleKey: string }[] = [
    { id: "imdb", key: "useImdb", titleKey: "source_imdb" },
    { id: "tmdb", key: "useTmdb", titleKey: "source_tmdb" },
    { id: "tomatoes", key: "useTomatoes", titleKey: "source_rotten_tomatoes" },
    { id: "metacritic", key: "useMetacritic", titleKey: "source_metacritic" },
    { id: "trakt", key: "useTrakt", titleKey: "source_trakt" },
    { id: "letterboxd", key: "useLetterboxd", titleKey: "source_letterboxd" },
    { id: "audience", key: "useAudience", titleKey: "source_audience_score" },
    { id: "mal", key: "useMal", titleKey: "source_mal" },
  ];

  let settings = $state<MdbListSettings | null>(null);
  // `rememberSaveable(value)`: the draft restarts from the stored value whenever it changes.
  let apiKeyDraft = $state("");

  const hasApiKey = $derived(settings !== null && settings.apiKey.trim() !== "");
  const hasCredentials = $derived(settings !== null && (hasApiKey || settings.accountScope !== null));
  const usingConnectedAccount = $derived(settings !== null && settings.accountScope !== null && !hasApiKey);
  const apiKeyDirty = $derived(settings !== null && apiKeyDraft.trim() !== settings.apiKey);

  onCloudChange(["settings"], () => void load());
  onMount(() => void load());

  function apply(next: MdbListSettings) {
    const previous = settings;
    settings = next;
    if (previous?.apiKey !== next.apiKey) apiKeyDraft = next.apiKey;
  }

  async function load() {
    try {
      apply(await mdblistSettingsGet());
    } catch (failure) {
      console.warn("mdblist settings failed", failure);
    }
  }

  async function update(patch: MdbListSettingsPatch, optimistic: Partial<MdbListSettings>) {
    if (!settings) return;
    const previous = settings;
    settings = { ...settings, ...optimistic };
    try {
      apply(await mdblistSettingsUpdate(patch));
    } catch (failure) {
      settings = previous;
      console.warn("mdblist setting not stored", failure);
    }
  }

  function saveApiKey() {
    apiKeyDraft = apiKeyDraft.trim();
    void update({ apiKey: apiKeyDraft }, { apiKey: apiKeyDraft });
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_mdb_section_title")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_mdb_enable_ratings")}
        description={t("settings_mdb_enable_ratings_description")}
        checked={settings.enabled}
        onchange={(enabled) => void update({ enabled }, { enabled })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_mdb_show_on_hero")}
        description={t("settings_mdb_show_on_hero_description")}
        checked={settings.showOnHero}
        enabled={settings.enabled}
        onchange={(showOnHero) => void update({ showOnHero }, { showOnHero })}
      />
      {#if !hasCredentials}
        <div class="divider"></div>
        <!-- `MdbListInfoRow`. -->
        <p class="info-row">{t("settings_mdb_ratings_credentials_required")}</p>
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("settings_mdb_section_api_key")}</h3>
    <div class="group">
      <!-- `MdbListApiKeyRow`. -->
      <div class="input-row">
        <div class="input-text">
          <span class="input-title">{t("settings_mdb_api_key_title")}</span>
          <span class="input-desc"
            >{t("settings_mdb_ratings_key_override_description")}</span
          >
        </div>
        {#if usingConnectedAccount}
          <span class="connected">{t("settings_mdb_ratings_connected_account")}</span>
        {/if}
        <SettingsOutlinedTextField bind:value={apiKeyDraft} label={t("settings_mdb_api_key_label")} secret />
        <div>
          <button type="button" class="m3-button" disabled={!apiKeyDirty} onclick={saveApiKey}>{t("action_save")}</button>
        </div>
      </div>
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("settings_mdb_section_rating_providers")}</h3>
    <div class="group">
      {#each PROVIDERS as provider, index (provider.id)}
        {#if index > 0}<div class="divider"></div>{/if}
        <SettingsSwitchRow
          title={t(provider.titleKey)}
          checked={settings[provider.key]}
          enabled={settings.enabled}
          onchange={(checked) =>
            void update({ provider: [provider.id, checked] }, { [provider.key]: checked } as Partial<MdbListSettings>)}
        />
      {/each}
    </div>
  </section>
{/if}

<style>
  /* The API key row: 20 × 16 dp padding, 10 dp between the text, the field and the button. */
  .input-row {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 20px;
  }

  .input-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* bodyLarge Medium in onSurface. */
  .input-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* bodyMedium in onSurfaceVariant. */
  .input-desc {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* bodyMedium in primary. */
  .connected {
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `MdbListInfoRow`: 20 × 14 dp padding, bodySmall in onSurfaceVariant. */
  .info-row {
    margin: 0;
    padding: 14px 20px;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* Material 3 `Button`: 40 dp, full radius, 24 dp padding, labelLarge (14 / 20 SemiBold);
     `primary` with `onPrimary`, disabled onSurface at 12 % with its text at 38 %. */
  .m3-button {
    height: 40px;
    padding: 0 24px;
    border: 0;
    border-radius: 20px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .m3-button:hover:not(:disabled) {
    background: color-mix(in srgb, var(--nuvio-on-accent) 8%, var(--nuvio-accent));
  }

  .m3-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .m3-button:disabled {
    background: rgb(245 247 248 / 12%);
    color: rgb(245 247 248 / 38%);
    cursor: default;
  }
</style>
