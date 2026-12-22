<script lang="ts">
  import { localizeMessage, t } from "../../lib/i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import NuvioLoadingIndicator from "../../lib/NuvioLoadingIndicator.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    debridDeviceAuthClose,
    debridDeviceAuthOpen,
    debridDisconnect,
    debridSetApiKey,
    debridSettingsGet,
    debridSettingsUpdate,
    EVENT_DEBRID_CHANGED,
    openExternalUrl,
    type DebridDeviceAuthUiState,
    type DebridFullState,
    type DebridProviderStatus,
    type DebridSettingsChange,
    type DebridSettingsView,
    type DebridStreamPreferences,
    type DebridStreamSortCriterion,
  } from "../../lib/api";

  // Port of `debridSettingsContent` (`DebridSettingsPage.kt`), including `DebridApiKeyDialog`.

  const CLOUD_SERVICES_FAQ_URL = "https://nuvio.tv/faq#common-cloud-library-and-connected-accounts";
  /** `DEBRID_PREPARE_INSTANT_PLAYBACK_DEFAULT_LIMIT`. */
  const PREPARE_DEFAULT_LIMIT = 2;
  /** `DebridStreamFormatterDefaults`. */
  const NAME_TEMPLATE =
    '{stream.resolution::exists["{stream.resolution} "||""]}{service.shortName::exists["{service.shortName}"||"Cloud"]}{stream.type::=usenet::or::stream.type::=server[""||" Instant"]}';
  const DESCRIPTION_TEMPLATE = "";

  type Choice = { value: string; label: string; labelKey?: string };
  type ChoiceInput = [string, string] | [string, string, true];
  const choices = (pairs: ChoiceInput[]): Choice[] =>
    pairs.map(([value, text, isKey]) =>
      isKey ? { value, label: "", labelKey: text } : { value, label: text },
    );
  const choiceLabel = (choice: Choice): string =>
    choice.labelKey ? t(choice.labelKey) : choice.label;

  // `defaultOrder` of each enum (`entries` for languages), with `label`.
  const RESOLUTIONS = choices([
    ["P2160", "2160p"], ["P1440", "1440p"], ["P1080", "1080p"], ["P720", "720p"],
    ["P576", "576p"], ["P480", "480p"], ["P360", "360p"], ["UNKNOWN", "generic_unknown", true],
  ]);
  const QUALITIES = choices([
    ["BLURAY_REMUX", "BluRay REMUX"], ["BLURAY", "BluRay"], ["WEB_DL", "WEB-DL"], ["WEBRIP", "WEBRip"],
    ["HDRIP", "HDRip"], ["HD_RIP", "HC HD-Rip"], ["DVDRIP", "DVDRip"], ["HDTV", "HDTV"], ["CAM", "CAM"],
    ["TS", "TS"], ["TC", "TC"], ["SCR", "SCR"], ["UNKNOWN", "generic_unknown", true],
  ]);
  const VISUAL_TAGS = choices([
    ["HDR_DV", "HDR+DV"], ["DV_ONLY", "DV Only"], ["HDR_ONLY", "HDR Only"], ["HDR10_PLUS", "HDR10+"],
    ["HDR10", "HDR10"], ["DV", "DV"], ["HDR", "HDR"], ["HLG", "HLG"], ["TEN_BIT", "10bit"],
    ["IMAX", "IMAX"], ["SDR", "SDR"], ["THREE_D", "3D"], ["AI", "AI"], ["H_OU", "H-OU"],
    ["H_SBS", "H-SBS"], ["UNKNOWN", "generic_unknown", true],
  ]);
  const AUDIO_TAGS = choices([
    ["ATMOS", "Atmos"], ["DD_PLUS", "DD+"], ["DD", "DD"], ["DTS_X", "DTS:X"], ["DTS_HD_MA", "DTS-HD MA"],
    ["DTS_HD", "DTS-HD"], ["DTS_ES", "DTS-ES"], ["DTS", "DTS"], ["TRUEHD", "TrueHD"], ["OPUS", "OPUS"],
    ["FLAC", "FLAC"], ["AAC", "AAC"], ["UNKNOWN", "generic_unknown", true],
  ]);
  const AUDIO_CHANNELS = choices([
    ["CH_7_1", "7.1"], ["CH_6_1", "6.1"], ["CH_5_1", "5.1"], ["CH_2_0", "2.0"], ["UNKNOWN", "generic_unknown", true],
  ]);
  const ENCODES = choices([
    ["AV1", "AV1"], ["HEVC", "HEVC"], ["AVC", "AVC"], ["XVID", "XviD"], ["DIVX", "DivX"], ["UNKNOWN", "generic_unknown", true],
  ]);
  const LANGUAGES = choices([
    ["EN", "lang_english", true], ["HI", "lang_hindi", true], ["IT", "lang_italian", true],
    ["ES", "lang_spanish", true], ["FR", "lang_french", true],
    ["DE", "lang_german", true], ["PT", "Portuguese"], ["PL", "lang_polish", true],
    ["CS", "lang_czech", true], ["LA", "Latino"],
    ["JA", "lang_japanese", true], ["KO", "lang_korean", true], ["ZH", "lang_chinese", true],
    ["MULTI", "Multi"], ["UNKNOWN", "generic_unknown", true],
  ]);

  type ListKey = {
    [K in keyof DebridStreamPreferences]: DebridStreamPreferences[K] extends string[] ? K : never;
  }[keyof DebridStreamPreferences];

  /** `DebridRuleRow` plus the dialog it opens (`DebridStreamPicker`). */
  type Rule = {
    key: ListKey;
    titleKey: string;
    descriptionKey: string;
    /** Multi choice values; null for the release group text list. */
    values: Choice[] | null;
    /** Preferred lists fall back to the default order when cleared. */
    preferred: boolean;
  };

  const rule = (
    key: ListKey,
    titleKey: string,
    descriptionKey: string,
    values: Choice[] | null,
    preferred = false,
  ): Rule => ({ key, titleKey, descriptionKey, values, preferred });

  // `debridRuleRows`.
  const RULES: Rule[] = [
    rule("preferredResolutions", "settings_debrid_rule_preferred_resolutions", "settings_debrid_rule_preferred_resolutions_desc", RESOLUTIONS, true),
    rule("requiredResolutions", "settings_debrid_rule_required_resolutions", "settings_debrid_rule_required_resolutions_desc", RESOLUTIONS),
    rule("excludedResolutions", "settings_debrid_rule_excluded_resolutions", "settings_debrid_rule_excluded_resolutions_desc", RESOLUTIONS),
    rule("preferredQualities", "settings_debrid_rule_preferred_qualities", "settings_debrid_rule_preferred_qualities_desc", QUALITIES, true),
    rule("requiredQualities", "settings_debrid_rule_required_qualities", "settings_debrid_rule_required_qualities_desc", QUALITIES),
    rule("excludedQualities", "settings_debrid_rule_excluded_qualities", "settings_debrid_rule_excluded_qualities_desc", QUALITIES),
    rule("preferredVisualTags", "settings_debrid_rule_preferred_visual_tags", "settings_debrid_rule_preferred_visual_tags_desc", VISUAL_TAGS, true),
    rule("requiredVisualTags", "settings_debrid_rule_required_visual_tags", "settings_debrid_rule_required_visual_tags_desc", VISUAL_TAGS),
    rule("excludedVisualTags", "settings_debrid_rule_excluded_visual_tags", "settings_debrid_rule_excluded_visual_tags_desc", VISUAL_TAGS),
    rule("preferredAudioTags", "settings_debrid_rule_preferred_audio_tags", "settings_debrid_rule_preferred_audio_tags_desc", AUDIO_TAGS, true),
    rule("requiredAudioTags", "settings_debrid_rule_required_audio_tags", "settings_debrid_rule_required_audio_tags_desc", AUDIO_TAGS),
    rule("excludedAudioTags", "settings_debrid_rule_excluded_audio_tags", "settings_debrid_rule_excluded_audio_tags_desc", AUDIO_TAGS),
    rule("preferredAudioChannels", "settings_debrid_rule_preferred_channels", "settings_debrid_rule_preferred_channels_desc", AUDIO_CHANNELS, true),
    rule("requiredAudioChannels", "settings_debrid_rule_required_channels", "settings_debrid_rule_required_channels_desc", AUDIO_CHANNELS),
    rule("excludedAudioChannels", "settings_debrid_rule_excluded_channels", "settings_debrid_rule_excluded_channels_desc", AUDIO_CHANNELS),
    rule("preferredEncodes", "settings_debrid_rule_preferred_encodes", "settings_debrid_rule_preferred_encodes_desc", ENCODES, true),
    rule("requiredEncodes", "settings_debrid_rule_required_encodes", "settings_debrid_rule_required_encodes_desc", ENCODES),
    rule("excludedEncodes", "settings_debrid_rule_excluded_encodes", "settings_debrid_rule_excluded_encodes_desc", ENCODES),
    rule("preferredLanguages", "settings_debrid_rule_preferred_languages", "settings_debrid_rule_preferred_languages_desc", LANGUAGES),
    rule("requiredLanguages", "settings_debrid_rule_required_languages", "settings_debrid_rule_required_languages_desc", LANGUAGES),
    rule("excludedLanguages", "settings_debrid_rule_excluded_languages", "settings_debrid_rule_excluded_languages_desc", LANGUAGES),
    rule("requiredReleaseGroups", "settings_debrid_rule_required_release_groups", "settings_debrid_rule_required_release_groups_desc", null),
    rule("excludedReleaseGroups", "settings_debrid_rule_excluded_release_groups", "settings_debrid_rule_excluded_release_groups_desc", null),
  ];

  // `DebridSortProfile` (a screen-only view of `sortCriteria`).
  type SortProfile = "ORIGINAL" | "BEST_QUALITY" | "LARGEST" | "SMALLEST" | "AUDIO" | "LANGUAGE";
  const SORT_PROFILES: { value: SortProfile; labelKey: string }[] = [
    { value: "ORIGINAL", labelKey: "settings_debrid_sort_original" },
    { value: "BEST_QUALITY", labelKey: "settings_debrid_sort_best_quality" },
    { value: "LARGEST", labelKey: "settings_debrid_sort_largest" },
    { value: "SMALLEST", labelKey: "settings_debrid_sort_smallest" },
    { value: "AUDIO", labelKey: "settings_debrid_sort_best_audio" },
    { value: "LANGUAGE", labelKey: "settings_debrid_sort_language" },
  ];

  const desc = (key: DebridStreamSortCriterion["key"]): DebridStreamSortCriterion => ({ key, direction: "DESC" });
  /** `DebridStreamSortCriterion.defaultOrder`. */
  const BEST_QUALITY_ORDER = [
    desc("RESOLUTION"), desc("QUALITY"), desc("VISUAL_TAG"), desc("AUDIO_TAG"), desc("AUDIO_CHANNEL"),
    desc("ENCODE"), desc("SIZE"),
  ];

  const signature = (criteria: DebridStreamSortCriterion[]) =>
    criteria.map((criterion) => `${criterion.key}:${criterion.direction}`).join(",");

  /** `sortProfileFor`. */
  function sortProfileFor(criteria: DebridStreamSortCriterion[]): SortProfile {
    const sig = signature(criteria);
    if (criteria.length === 0) return "ORIGINAL";
    if (sig === signature(BEST_QUALITY_ORDER) || sig === "RESOLUTION:DESC,QUALITY:DESC,SIZE:DESC") {
      return "BEST_QUALITY";
    }
    if (sig === "SIZE:DESC") return "LARGEST";
    if (sig === "SIZE:ASC") return "SMALLEST";
    if (signature(criteria.slice(0, 2)) === "AUDIO_TAG:DESC,AUDIO_CHANNEL:DESC") return "AUDIO";
    if (signature(criteria.slice(0, 1)) === "LANGUAGE:DESC") return "LANGUAGE";
    return "BEST_QUALITY";
  }

  /** `sortCriteriaForProfile`. */
  function sortCriteriaForProfile(profile: SortProfile): DebridStreamSortCriterion[] {
    switch (profile) {
      case "ORIGINAL":
        return [];
      case "BEST_QUALITY":
        return BEST_QUALITY_ORDER;
      case "LARGEST":
        return [{ key: "SIZE", direction: "DESC" }];
      case "SMALLEST":
        return [{ key: "SIZE", direction: "ASC" }];
      case "AUDIO":
        return [desc("AUDIO_TAG"), desc("AUDIO_CHANNEL"), desc("RESOLUTION"), desc("QUALITY"), desc("SIZE")];
      case "LANGUAGE":
        return [desc("LANGUAGE"), desc("RESOLUTION"), desc("QUALITY"), desc("SIZE")];
    }
  }

  const SIZE_RANGES: [number, number][] = [[0, 0], [0, 5], [0, 10], [5, 20], [10, 50], [20, 100]];

  type Picker =
    | { kind: "maxResults" }
    | { kind: "maxPerResolution" }
    | { kind: "maxPerQuality" }
    | { kind: "sort" }
    | { kind: "sizeRange" }
    | { kind: "rule"; rule: Rule };

  let settings = $state<DebridSettingsView | null>(null);
  let deviceAuth = $state<DebridDeviceAuthUiState | null>(null);
  let showResolverDialog = $state(false);
  let showPrepareCountDialog = $state(false);
  let activePicker = $state<Picker | null>(null);
  let multiDraft = $state<string[]>([]);
  let textDraft = $state("");
  let activeTemplateField = $state<"name" | "description" | null>(null);
  let templateDraft = $state("");
  let activeDeviceProviderId = $state<string | null>(null);
  let activeApiKeyProviderId = $state<string | null>(null);
  let apiKeyDraft = $state("");
  let apiKeyValidating = $state(false);
  let apiKeyMessage = $state<string | null>(null);
  /** "Code copied." until the next sign-in update. */
  let copiedMessage = $state<string | null>(null);
  let unlisten: UnlistenFn | null = null;

  const resolverProviders = $derived(
    settings ? settings.providers.filter((provider) => settings!.resolverProviderIds.includes(provider.id)) : [],
  );
  const activeResolverProvider = $derived(
    settings?.providers.find((provider) => provider.id === settings?.activeResolverProviderId) ?? null,
  );
  const activeDeviceProvider = $derived(
    settings?.providers.find((provider) => provider.id === activeDeviceProviderId) ?? null,
  );
  const activeApiKeyProvider = $derived(
    settings?.providers.find((provider) => provider.id === activeApiKeyProviderId) ?? null,
  );

  onCloudChange(["settings"], () => void load());

  onMount(() => {
    void load();
    void listen<DebridFullState>(EVENT_DEBRID_CHANGED, (event) => applyState(event.payload)).then((fn) => {
      unlisten = fn;
    });
  });

  onDestroy(() => {
    unlisten?.();
    unlisten = null;
    if (activeDeviceProviderId) void debridDeviceAuthClose();
  });

  function applyState(next: DebridFullState) {
    settings = next.settings;
    applyDeviceAuth(next.deviceAuth);
  }

  function applyDeviceAuth(next: DebridDeviceAuthUiState | null) {
    if (next && next.providerId !== activeDeviceProviderId) return;
    copiedMessage = null;
    deviceAuth = next;
    // `Authorized`: the key is saved and the dialog closes.
    if (next?.connected) dismissDeviceDialog();
  }

  async function load() {
    try {
      applyState(await debridSettingsGet());
    } catch (failure) {
      console.warn("debrid settings failed", failure);
    }
  }

  async function change(update: DebridSettingsChange) {
    try {
      settings = await debridSettingsUpdate(update);
    } catch (failure) {
      console.warn("debrid setting update failed", failure);
    }
  }

  function setPreferences(next: DebridStreamPreferences) {
    void change({ kind: "streamPreferences", value: next });
  }

  // ---- Device sign-in (`DebridDeviceAuthDialog`) ----

  function openDeviceDialog(provider: DebridProviderStatus) {
    activeDeviceProviderId = provider.id;
    deviceAuth = null;
    copiedMessage = null;
    if (!provider.connected) void startDeviceAuth(provider.id, false);
  }

  async function startDeviceAuth(providerId: string, restart: boolean) {
    try {
      const state = await debridDeviceAuthOpen(providerId, restart);
      if (activeDeviceProviderId === providerId) applyDeviceAuth(state);
    } catch (failure) {
      console.warn("debrid sign-in failed", failure);
    }
  }

  function dismissDeviceDialog() {
    if (!activeDeviceProviderId) return;
    activeDeviceProviderId = null;
    deviceAuth = null;
    copiedMessage = null;
    void debridDeviceAuthClose();
  }

  function openApiKeyDialog(provider: DebridProviderStatus) {
    activeApiKeyProviderId = provider.id;
    apiKeyDraft = "";
    apiKeyMessage = null;
    apiKeyValidating = false;
  }

  function closeApiKeyDialog() {
    if (apiKeyValidating) return;
    activeApiKeyProviderId = null;
    apiKeyMessage = null;
  }

  async function saveApiKey(providerId: string, value: string) {
    if (apiKeyValidating) return;
    apiKeyValidating = true;
    apiKeyMessage = null;
    try {
      settings = await debridSetApiKey(providerId, value);
      apiKeyValidating = false;
      activeApiKeyProviderId = null;
    } catch {
      apiKeyValidating = false;
      apiKeyMessage = t("settings_debrid_key_invalid");
    }
  }

  async function disconnect(providerId: string) {
    try {
      settings = await debridDisconnect(providerId);
    } catch (failure) {
      console.warn("debrid disconnect failed", failure);
    }
    dismissDeviceDialog();
  }

  async function copyUserCode(code: string) {
    try {
      await navigator.clipboard.writeText(code);
      copiedMessage = t("settings_debrid_device_auth_code_copied");
    } catch {
      // The clipboard can be unavailable; the code stays on screen.
    }
  }

  async function openVerificationUrl(url: string) {
    try {
      await openExternalUrl(url);
    } catch {
      if (deviceAuth) deviceAuth = { ...deviceAuth, statusMessage: t("settings_debrid_device_auth_failed"), statusIsError: true };
    }
  }

  // ---- Result management ----

  function openPicker(picker: Picker) {
    if (!settings) return;
    if (picker.kind === "rule") {
      const current = settings.streamPreferences[picker.rule.key];
      multiDraft = [...current];
      textDraft = current.join("\n");
    }
    activePicker = picker;
  }

  function toggleDraft(value: string) {
    multiDraft = multiDraft.includes(value)
      ? multiDraft.filter((item) => item !== value)
      : [...multiDraft, value];
  }

  function saveRule(target: Rule) {
    if (!settings) return;
    let value: string[];
    if (target.values) {
      value = target.preferred && multiDraft.length === 0 ? target.values.map((choice) => choice.value) : multiDraft;
    } else {
      value = [
        ...new Set(
          textDraft
            .split(/[\n,]/)
            .map((item) => item.trim())
            .filter((item) => item.length > 0),
        ),
      ];
    }
    setPreferences({ ...settings.streamPreferences, [target.key]: value });
    activePicker = null;
  }

  // ---- Formatting ----

  function openTemplateDialog(field: "name" | "description") {
    if (!settings) return;
    activeTemplateField = field;
    templateDraft = field === "name" ? settings.streamNameTemplate : settings.streamDescriptionTemplate;
  }

  function saveTemplate() {
    if (activeTemplateField === "name") {
      void change({ kind: "streamNameTemplate", value: templateDraft });
    } else if (activeTemplateField === "description") {
      void change({ kind: "streamDescriptionTemplate", value: templateDraft });
    }
    activeTemplateField = null;
  }

  // ---- Labels ----

  /** `prepareCountLabel`. */
  function prepareCountLabel(limit: number): string {
    return limit === 1
      ? t("settings_debrid_prepare_count_one")
      : t("settings_debrid_prepare_count_many", limit);
  }

  /** `streamMaxResultsLabel`. */
  function streamMaxResultsLabel(value: number): string {
    return value <= 0
      ? t("settings_debrid_results_all")
      : t("settings_debrid_results_count", value);
  }

  function sortProfileLabel(profile: SortProfile): string {
    const found = SORT_PROFILES.find((option) => option.value === profile);
    return t(found?.labelKey ?? "settings_debrid_sort_original");
  }

  /** `selectionCountLabel`. */
  function selectionCountLabel(values: string[]): string {
    return values.length === 0
      ? t("settings_debrid_selection_any")
      : t("settings_debrid_selection_count", values.length);
  }

  /** `sizeRangeLabel`. */
  function sizeRangeLabel(minGb: number, maxGb: number): string {
    if (minGb <= 0 && maxGb <= 0) return t("settings_debrid_selection_any");
    if (minGb <= 0) return t("settings_debrid_size_up_to", maxGb);
    if (maxGb <= 0) return t("settings_debrid_size_min", minGb);
    return t("settings_debrid_size_range_value", minGb, maxGb);
  }

  /** `templatePreview`. */
  function templatePreview(value: string, defaultValue: string): string {
    const trimmed = value.trim();
    if (!trimmed) return t("settings_debrid_template_original_format");
    if (trimmed === defaultValue.trim()) return t("settings_debrid_template_default_format");
    const firstLine = value
      .split("\n")
      .map((line) => line.trim())
      .find((line) => line.length > 0);
    if (!firstLine) return t("settings_debrid_template_default_format");
    return firstLine.length <= 28 ? firstLine : `${firstLine.slice(0, 28)}...`;
  }

  /** `providerCredentialStatus`. */
  function providerCredentialStatus(provider: DebridProviderStatus): string {
    if (provider.authMethod === "deviceCode") {
      return provider.connected ? t("settings_debrid_connected") : t("settings_debrid_not_set");
    }
    return provider.maskedKey ?? t("settings_debrid_not_set");
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_debrid_section_title")}</h3>
    <div class="group">
      <p class="info-row">{t("settings_debrid_experimental_notice")}</p>
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_debrid_cloud_library")}
        description={t("settings_debrid_cloud_library_description")}
        checked={settings.canUseCloudLibrary}
        enabled={settings.hasCloudLibraryProvider}
        onchange={(checked) => void change({ kind: "cloudLibraryEnabled", value: checked })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_debrid_enable")}
        description={t("settings_debrid_enable_description")}
        checked={settings.canResolvePlayableLinks}
        enabled={settings.hasResolverProvider}
        onchange={(checked) => void change({ kind: "enabled", value: checked })}
      />
      {#if settings.canResolvePlayableLinks && resolverProviders.length > 1 && activeResolverProvider}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_debrid_resolve_with")}
          description={t("settings_debrid_resolve_with_description")}
          value={activeResolverProvider.displayName}
          onclick={() => (showResolverDialog = true)}
        />
      {/if}
      {#if !settings.hasResolverProvider}
        <div class="divider"></div>
        <p class="info-row">{t("settings_debrid_add_key_first")}</p>
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("settings_debrid_section_providers")}</h3>
    <div class="group">
      {#each settings.providers as provider, index (provider.id)}
        {#if index > 0}<div class="divider"></div>{/if}
        <SettingsRow
          title={provider.displayName}
          description={provider.authMethod === "deviceCode"
            ? t("settings_debrid_provider_device_description", provider.displayName)
            : t("settings_debrid_provider_description", provider.displayName)}
          value={providerCredentialStatus(provider)}
          onclick={() => {
            if (provider.authMethod === "deviceCode") openDeviceDialog(provider);
            else openApiKeyDialog(provider);
          }}
        />
      {/each}
    </div>
  </section>

  {#if settings.canResolvePlayableLinks}
    <section class="settings-section">
      <h3 class="section-label">{t("settings_debrid_section_instant_playback")}</h3>
      <div class="group">
        <SettingsSwitchRow
          title={t("settings_debrid_prepare_instant_playback")}
          description={t("settings_debrid_prepare_instant_playback_description")}
          checked={settings.instantPlaybackPreparationLimit > 0}
          enabled={settings.canResolvePlayableLinks}
          onchange={(checked) =>
            void change({ kind: "instantPlaybackPreparationLimit", value: checked ? PREPARE_DEFAULT_LIMIT : 0 })}
        />
        {#if settings.instantPlaybackPreparationLimit > 0}
          <div class="divider"></div>
          <SettingsRow
            title={t("settings_debrid_prepare_stream_count")}
            description={prepareCountLabel(settings.instantPlaybackPreparationLimit)}
            onclick={() => (showPrepareCountDialog = true)}
          />
        {/if}
      </div>
    </section>

    <section class="settings-section">
      <h3 class="section-label">{t("settings_debrid_section_result_management")}</h3>
      <div class="group">
        <SettingsRow
          title={t("settings_debrid_max_results")}
          description={t("settings_debrid_max_results_desc")}
          value={streamMaxResultsLabel(settings.streamPreferences.maxResults)}
          onclick={() => openPicker({ kind: "maxResults" })}
        />
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_debrid_sort_results")}
          description={t("settings_debrid_sort_results_desc")}
          value={sortProfileLabel(sortProfileFor(settings.streamPreferences.sortCriteria))}
          onclick={() => openPicker({ kind: "sort" })}
        />
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_debrid_per_resolution_limit")}
          description={t("settings_debrid_per_resolution_limit_desc")}
          value={streamMaxResultsLabel(settings.streamPreferences.maxPerResolution)}
          onclick={() => openPicker({ kind: "maxPerResolution" })}
        />
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_debrid_per_quality_limit")}
          description={t("settings_debrid_per_quality_limit_desc")}
          value={streamMaxResultsLabel(settings.streamPreferences.maxPerQuality)}
          onclick={() => openPicker({ kind: "maxPerQuality" })}
        />
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_debrid_size_range")}
          description={t("settings_debrid_size_range_desc")}
          value={sizeRangeLabel(settings.streamPreferences.sizeMinGb, settings.streamPreferences.sizeMaxGb)}
          onclick={() => openPicker({ kind: "sizeRange" })}
        />
        {#each RULES as row (row.key)}
          <div class="divider"></div>
          <SettingsRow
            title={t(row.titleKey)}
            description={t(row.descriptionKey)}
            value={selectionCountLabel(settings.streamPreferences[row.key])}
            onclick={() => openPicker({ kind: "rule", rule: row })}
          />
        {/each}
      </div>
    </section>
  {/if}

  <!-- `debridFormattingItem`: built-in Usenet and media server results can use the templates too,
       so they show without a debrid service. -->
  <section class="settings-section">
    <h3 class="section-label">{t("settings_debrid_section_formatting")}</h3>
    <div class="group">
      <SettingsRow
        title={t("settings_debrid_name_template")}
        description={t("settings_debrid_name_template_description")}
        value={templatePreview(settings.streamNameTemplate, NAME_TEMPLATE)}
        onclick={() => openTemplateDialog("name")}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_debrid_description_template")}
        description={t("settings_debrid_description_template_description")}
        value={templatePreview(settings.streamDescriptionTemplate, DESCRIPTION_TEMPLATE)}
        onclick={() => openTemplateDialog("description")}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_debrid_formatter_detailed_title")}
        description={t("settings_debrid_formatter_detailed_subtitle")}
        value={t("settings_debrid_formatter_detailed_action")}
        onclick={() => void change({ kind: "detailedStreamTemplates" })}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_debrid_format_server_results")}
        description={t("settings_debrid_format_server_results_description")}
        checked={settings.formatServerResults}
        onchange={(checked) => void change({ kind: "formatServerResults", value: checked })}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_debrid_formatter_reset_title")}
        description={t("settings_debrid_formatter_reset_subtitle")}
        value={t("action_reset")}
        onclick={() => void change({ kind: "resetStreamTemplates" })}
      />
    </div>
  </section>

  <!-- `DebridLearnMoreFooter`. -->
  <div class="learn-more">
    <button type="button" class="learn-more-button" onclick={() => void openExternalUrl(CLOUD_SERVICES_FAQ_URL)}>
      {t("settings_debrid_learn_more")}
    </button>
  </div>

  {#if showResolverDialog && activeResolverProvider && resolverProviders.length > 1}
    <DialogSurface title={t("settings_debrid_resolve_with")} onDismissRequest={() => (showResolverDialog = false)}>
      <div class="options">
        {#each resolverProviders as provider (provider.id)}
          <DialogOption
            text={provider.displayName}
            selected={provider.id === activeResolverProvider.id}
            onclick={() => {
              void change({ kind: "preferredResolverProviderId", value: provider.id });
              showResolverDialog = false;
            }}
          />
        {/each}
      </div>
    </DialogSurface>
  {/if}

  {#if showPrepareCountDialog}
    <DialogSurface title={t("settings_debrid_prepare_stream_count")} onDismissRequest={() => (showPrepareCountDialog = false)}>
      <div class="options">
        {#each [1, 2, 3, 5] as limit (limit)}
          <DialogOption
            text={prepareCountLabel(limit)}
            selected={limit === settings.instantPlaybackPreparationLimit}
            onclick={() => {
              void change({ kind: "instantPlaybackPreparationLimit", value: limit });
              showPrepareCountDialog = false;
            }}
          />
        {/each}
      </div>
      <p class="dialog-note">
        {t("settings_debrid_prepare_stream_count_warning")}
      </p>
    </DialogSurface>
  {/if}

  {#if activePicker}
    {@const prefs = settings.streamPreferences}
    {@const picker = activePicker}
    {#if picker.kind === "maxResults" || picker.kind === "maxPerResolution" || picker.kind === "maxPerQuality"}
      {@const field = picker.kind === "maxResults" ? "maxResults" : picker.kind}
      <!-- `DebridIntChoiceDialog`; every count dialog is titled "Max results" upstream. -->
      <DialogSurface title={t("settings_debrid_max_results")} onDismissRequest={() => (activePicker = null)}>
        <div class="options scroll">
          {#each picker.kind === "maxResults" ? [0, 5, 10, 20, 50] : [0, 1, 2, 3, 5] as option (option)}
            <DialogOption
              text={streamMaxResultsLabel(option)}
              selected={prefs[field] === option}
              onclick={() => {
                setPreferences({ ...prefs, [field]: option });
                activePicker = null;
              }}
            />
          {/each}
        </div>
      </DialogSurface>
    {:else if picker.kind === "sort"}
      <DialogSurface title={t("settings_debrid_sort_results")} onDismissRequest={() => (activePicker = null)}>
        <div class="options scroll">
          {#each SORT_PROFILES as option (option.value)}
            <DialogOption
              text={t(option.labelKey)}
              selected={sortProfileFor(prefs.sortCriteria) === option.value}
              onclick={() => {
                setPreferences({ ...prefs, sortCriteria: sortCriteriaForProfile(option.value) });
                activePicker = null;
              }}
            />
          {/each}
        </div>
      </DialogSurface>
    {:else if picker.kind === "sizeRange"}
      <DialogSurface title={t("settings_debrid_size_range")} onDismissRequest={() => (activePicker = null)}>
        <div class="options scroll">
          {#each SIZE_RANGES as [min, max] (`${min}-${max}`)}
            <DialogOption
              text={sizeRangeLabel(min, max)}
              selected={prefs.sizeMinGb === min && prefs.sizeMaxGb === max}
              onclick={() => {
                setPreferences({ ...prefs, sizeMinGb: min, sizeMaxGb: max });
                activePicker = null;
              }}
            />
          {/each}
        </div>
      </DialogSurface>
    {:else if picker.rule.values}
      <!-- `DebridMultiChoiceDialog`. -->
      <DialogSurface title={t(picker.rule.titleKey)} onDismissRequest={() => (activePicker = null)}>
        <div class="options scroll">
          {#each picker.rule.values as option (option.value)}
            <DialogOption
              text={choiceLabel(option)}
              selected={multiDraft.includes(option.value)}
              role="checkbox"
              onclick={() => toggleDraft(option.value)}
            />
          {/each}
        </div>
        <DialogButtons>
          <DialogButton text={t("action_clear")} onclick={() => (multiDraft = [])} />
          <DialogButton text={t("action_save")} style="primary" onclick={() => saveRule(picker.rule)} />
        </DialogButtons>
      </DialogSurface>
    {:else}
      <!-- `DebridTextListDialog`. -->
      <DialogSurface title={t(picker.rule.titleKey)} onDismissRequest={() => (activePicker = null)}>
        <p class="dialog-copy">{t("settings_debrid_release_groups_hint")}</p>
        <textarea class="outlined-area list" bind:value={textDraft} rows="4" spellcheck="false"></textarea>
        <DialogButtons>
          <DialogButton text={t("action_clear")} onclick={() => (textDraft = "")} />
          <DialogButton text={t("action_save")} style="primary" onclick={() => saveRule(picker.rule)} />
        </DialogButtons>
      </DialogSurface>
    {/if}
  {/if}

  {#if activeTemplateField}
    {@const isName = activeTemplateField === "name"}
    <!-- `DebridTemplateDialog`. -->
    <DialogSurface
      title={isName
        ? t("settings_debrid_name_template")
        : t("settings_debrid_description_template")}
      onDismissRequest={() => (activeTemplateField = null)}
    >
      <p class="dialog-copy">
        {isName
          ? t("settings_debrid_name_template_description")
          : t("settings_debrid_description_template_description")}
      </p>
      <textarea class="outlined-area template" bind:value={templateDraft} rows="5" spellcheck="false"></textarea>
      <DialogButtons>
        <DialogButton
          text={t("action_reset")}
          onclick={() => (templateDraft = isName ? NAME_TEMPLATE : DESCRIPTION_TEMPLATE)}
        />
        <DialogButton text={t("action_cancel")} onclick={() => (activeTemplateField = null)} />
        <DialogButton text={t("action_save")} style="primary" onclick={saveTemplate} />
      </DialogButtons>
    </DialogSurface>
  {/if}

  {#if activeDeviceProvider}
    {@const provider = activeDeviceProvider}
    {@const auth = deviceAuth}
    {@const hasSession = Boolean(auth?.userCode)}
    {@const isStarting = !provider.connected && (auth === null || auth.isStarting)}
    {@const statusMessage = copiedMessage ?? (auth?.statusMessage ? localizeMessage(auth.statusMessage) : null)}
    <!-- `DebridDeviceAuthDialog`. -->
    <DialogSurface
      title={provider.connected
        ? t("settings_debrid_disconnect_provider", provider.displayName)
        : t("settings_debrid_connect_provider", provider.displayName)}
      onDismissRequest={dismissDeviceDialog}
    >
      {#if provider.connected}
        <p class="dialog-copy">{t("settings_debrid_device_auth_connected", provider.displayName)}</p>
      {:else if isStarting}
        <div class="status-row starting">
          <NuvioLoadingIndicator size={18} />
          <span class="dialog-copy">{t("settings_debrid_device_auth_starting")}</span>
        </div>
      {:else}
        {#if auth && hasSession}
          <p class="dialog-copy">{t("settings_debrid_device_auth_instructions")}</p>
          <button type="button" class="code-card" onclick={() => auth.userCode && void copyUserCode(auth.userCode)}>
            <span class="code-text">{auth.userCode}</span>
            <span class="code-url">{auth.friendlyVerificationUrl}</span>
          </button>
        {/if}
        {#if statusMessage}
          <div class="status-row">
            {#if auth?.isPolling}<NuvioLoadingIndicator size={16} />{/if}
            <span class="status-text" class:error={copiedMessage === null && auth?.statusIsError}>{statusMessage}</span>
          </div>
        {/if}
      {/if}
      <DialogButtons>
        <DialogButton text={t("action_cancel")} onclick={dismissDeviceDialog} />
        {#if provider.connected}
          <DialogButton text={t("settings_debrid_disconnect")} style="destructive" onclick={() => void disconnect(provider.id)} />
        {/if}
        {#if !provider.connected && !isStarting && !hasSession}
          <DialogButton text={t("action_retry")} onclick={() => void startDeviceAuth(provider.id, true)} />
        {/if}
        {#if !provider.connected && auth && hasSession && auth.verificationUrl}
          {@const url = auth.verificationUrl}
          <DialogButton
            text={t("settings_debrid_device_auth_open")}
            style="primary"
            enabled={!isStarting}
            onclick={() => void openVerificationUrl(url)}
          />
        {/if}
      </DialogButtons>
    </DialogSurface>
  {/if}

  {#if activeApiKeyProvider}
    {@const provider = activeApiKeyProvider}
    <DialogSurface
      title={t("settings_debrid_dialog_title", provider.displayName)}
      onDismissRequest={closeApiKeyDialog}
    >
      <p class="dialog-copy">{t("settings_debrid_dialog_subtitle", provider.displayName)}</p>
      <input
        class="outlined-area"
        type="password"
        autocomplete="off"
        placeholder={t("settings_debrid_dialog_placeholder", provider.displayName)}
        bind:value={apiKeyDraft}
        disabled={apiKeyValidating}
        oninput={() => (apiKeyMessage = null)}
      />
      {#if apiKeyMessage}<p class="api-key-error">{apiKeyMessage}</p>{/if}
      <DialogButtons>
        <DialogButton text={t("action_cancel")} onclick={closeApiKeyDialog} />
        <DialogButton
          text={t("action_clear")}
          enabled={!apiKeyValidating}
          onclick={() => void saveApiKey(provider.id, "")}
        />
        <DialogButton
          text={apiKeyValidating ? t("action_saving") : t("action_save")}
          style="primary"
          enabled={apiKeyDraft.trim().length > 0 && !apiKeyValidating}
          onclick={() => void saveApiKey(provider.id, apiKeyDraft)}
        />
      </DialogButtons>
    </DialogSurface>
  {/if}
{/if}

<style>
  /* `DebridInfoRow`: bodySmall in onSurfaceVariant, 20 × 14 dp. */
  .info-row {
    margin: 0;
    padding: 14px 20px;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* `DebridLearnMoreFooter`: a centred `TextButton`, 4 dp above and 10 dp below. */
  .learn-more {
    display: flex;
    justify-content: center;
    padding: 4px 0 10px;
  }

  .learn-more-button {
    min-height: 40px;
    padding: 10px 12px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .learn-more-button:hover {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  /* `LazyColumn(heightIn(max = 420.dp))`. */
  .options.scroll {
    max-height: 420px;
    overflow-y: auto;
  }

  /* bodyMedium in onSurfaceVariant. */
  .dialog-copy {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .api-key-error {
    margin: 0;
    color: var(--nuvio-danger);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* bodySmall in onSurfaceVariant. */
  .dialog-note {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* `OutlinedTextField`: outlineVariant at 42 %, primary at 75 % when focused, surface container. */
  .outlined-area {
    width: 100%;
    box-sizing: border-box;
    padding: 16px;
    border: 1px solid rgb(73 69 79 / 42%);
    border-radius: 4px;
    background: var(--nuvio-surface);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    resize: vertical;
  }

  .outlined-area:focus {
    outline: none;
    border: 2px solid color-mix(in srgb, var(--nuvio-accent) 75%, transparent);
    padding: 15px;
  }

  .outlined-area.list {
    min-height: 120px;
  }

  .outlined-area.template {
    min-height: 140px;
    max-height: 280px;
  }

  .status-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .status-row.starting {
    gap: 12px;
  }

  .status-text {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .status-text.error {
    color: var(--nuvio-danger);
  }

  /* The code `Surface`: 12 dp corners, surfaceVariant at 55 %, 14 dp padding, 8 dp gap. */
  .code-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    width: 100%;
    padding: 14px;
    border: 0;
    border-radius: 12px;
    background: rgb(255 255 255 / 8%);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  /* headlineSmall SemiBold in onSurface. */
  .code-text {
    color: var(--nuvio-text);
    font-size: calc(24px * var(--nuvio-font-scale));
    line-height: calc(32px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* bodyMedium in primary. */
  .code-url {
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    word-break: break-all;
  }
</style>
