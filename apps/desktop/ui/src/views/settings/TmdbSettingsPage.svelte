<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import SettingsOutlinedTextField from "../../lib/settings/SettingsOutlinedTextField.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { tmdbSettingsGet, tmdbSettingsUpdate, type TmdbSettings } from "../../lib/api";

  // Settings → Integrations → TMDB Enrichment (`tmdbSettingsContent`). The module switches are
  // enabled only while enrichment is on; the language row always is.

  type ModuleKey =
    | "useTrailers"
    | "useArtwork"
    | "useBasicInfo"
    | "useDetails"
    | "useCredits"
    | "useProductions"
    | "useNetworks"
    | "useEpisodes"
    | "useSeasonPosters"
    | "useMoreLikeThis"
    | "useCollections";

  const MODULES: { key: ModuleKey; titleKey: string; descriptionKey: string }[] = [
    {
      key: "useTrailers",
      titleKey: "settings_tmdb_module_trailers",
      descriptionKey: "settings_tmdb_module_trailers_description",
    },
    {
      key: "useArtwork",
      titleKey: "settings_tmdb_module_artwork",
      descriptionKey: "settings_tmdb_module_artwork_description",
    },
    {
      key: "useBasicInfo",
      titleKey: "settings_tmdb_module_basic_info",
      descriptionKey: "settings_tmdb_module_basic_info_description",
    },
    {
      key: "useDetails",
      titleKey: "settings_tmdb_module_details",
      descriptionKey: "settings_tmdb_module_details_description",
    },
    {
      key: "useCredits",
      titleKey: "settings_tmdb_module_credits",
      descriptionKey: "settings_tmdb_module_credits_description",
    },
    {
      key: "useProductions",
      titleKey: "settings_tmdb_module_production_companies",
      descriptionKey: "settings_tmdb_module_production_companies_description",
    },
    {
      key: "useNetworks",
      titleKey: "settings_tmdb_module_networks",
      descriptionKey: "settings_tmdb_module_networks_description",
    },
    {
      key: "useEpisodes",
      titleKey: "settings_tmdb_module_episodes",
      descriptionKey: "settings_tmdb_module_episodes_description",
    },
    {
      key: "useSeasonPosters",
      titleKey: "settings_tmdb_module_season_posters",
      descriptionKey: "settings_tmdb_module_season_posters_description",
    },
    {
      key: "useMoreLikeThis",
      titleKey: "settings_tmdb_module_more_like_this",
      descriptionKey: "settings_tmdb_module_more_like_this_description",
    },
    {
      key: "useCollections",
      titleKey: "settings_tmdb_module_collections",
      descriptionKey: "settings_tmdb_module_collections_description",
    },
  ];

  let settings = $state<TmdbSettings | null>(null);
  // `rememberSaveable(value)`: each draft restarts from the stored value whenever it changes.
  let apiKeyDraft = $state("");
  let languageDraft = $state("");

  /** `normalizeLanguage`. */
  const normalizeLanguage = (value: string) => value.trim().replaceAll("_", "-");

  const apiKeyDirty = $derived(settings !== null && apiKeyDraft.trim() !== settings.apiKey);
  const languageDirty = $derived(
    settings !== null && normalizeLanguage(languageDraft) !== settings.language,
  );

  onCloudChange(["settings"], () => void load());
  onMount(() => void load());

  function apply(next: TmdbSettings) {
    const previous = settings;
    settings = next;
    if (previous?.apiKey !== next.apiKey) apiKeyDraft = next.apiKey;
    if (previous?.language !== next.language) languageDraft = next.language;
  }

  async function load() {
    try {
      apply(await tmdbSettingsGet());
    } catch (failure) {
      console.warn("tmdb settings failed", failure);
    }
  }

  async function update(patch: Partial<TmdbSettings>) {
    if (!settings) return;
    const previous = settings;
    settings = { ...settings, ...patch };
    try {
      apply(await tmdbSettingsUpdate(patch));
    } catch (failure) {
      settings = previous;
      console.warn("tmdb setting not stored", failure);
    }
  }

  function saveApiKey() {
    apiKeyDraft = apiKeyDraft.trim();
    void update({ apiKey: apiKeyDraft });
  }

  function saveLanguage() {
    languageDraft = normalizeLanguage(languageDraft);
    void update({ language: languageDraft });
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_tmdb_section_title")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_tmdb_enable_enrichment")}
        description={t("settings_tmdb_enable_enrichment_description")}
        checked={settings.enabled}
        onchange={(enabled) => void update({ enabled })}
      />
      <div class="divider"></div>
      <!-- `TmdbApiKeyRow`. -->
      <div class="input-row">
        <div class="input-text">
          <span class="input-title">{t("settings_tmdb_personal_api_key")}</span>
          <span class="input-desc">{t("settings_tmdb_api_key_override_description")}</span>
        </div>
        <SettingsOutlinedTextField bind:value={apiKeyDraft} label={t("settings_tmdb_api_key_label")} secret />
        <div>
          <button type="button" class="m3-button" disabled={!apiKeyDirty} onclick={saveApiKey}>{t("action_save")}</button>
        </div>
      </div>
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("settings_tmdb_section_localization")}</h3>
    <div class="group">
      <!-- `TmdbLanguageRow`. -->
      <div class="input-row">
        <div class="input-text">
          <span class="input-title">{t("settings_tmdb_preferred_language")}</span>
          <span class="input-desc">{t("settings_tmdb_preferred_language_description")}</span>
        </div>
        <SettingsOutlinedTextField bind:value={languageDraft} label={t("settings_tmdb_language_code_label")} />
        <div>
          <button type="button" class="m3-button" disabled={!languageDirty} onclick={saveLanguage}>
            {t("action_save")}
          </button>
        </div>
      </div>
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("settings_tmdb_section_modules")}</h3>
    <div class="group">
      {#each MODULES as module, index (module.key)}
        {#if index > 0}<div class="divider"></div>{/if}
        <SettingsSwitchRow
          title={t(module.titleKey)}
          description={t(module.descriptionKey)}
          checked={settings[module.key]}
          enabled={settings.enabled}
          onchange={(checked) => void update({ [module.key]: checked } as Partial<TmdbSettings>)}
        />
      {/each}
    </div>
  </section>
{/if}

<style>
  /* The input rows: 20 × 16 dp padding, 10 dp between the text, the field and the button. */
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
