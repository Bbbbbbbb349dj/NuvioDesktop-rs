<script lang="ts">
  import { ensureUsenetLoaded, usenet } from "../../lib/usenet/usenet.svelte";
  import { BUILT_IN_USENET_GROUP_NAME } from "../../lib/usenet/usenetApi";
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import LanguageSelectionDialog from "../../lib/settings/LanguageSelectionDialog.svelte";
  import NuvioSlider from "../../lib/settings/NuvioSlider.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    STREAM_AUTO_PLAY_TIMEOUT_VALUES,
    addonList,
    playerSettingsGet,
    streamAutoPlayRegexValid,
    streamAutoPlaySettingsGet,
    streamAutoPlaySettingsSet,
    type StreamAutoPlayMode,
    type StreamAutoPlaySettings,
    type StreamAutoPlaySource,
  } from "../../lib/api";
  import { ensurePluginsStarted, pluginsStore } from "../../lib/plugins.svelte";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";

  // Settings → Playback → Stream selection (`PlaybackStreamSettings.kt` and
  // `PlaybackStreamDialogs.kt`); plugin rows follow `AppFeaturePolicy.pluginsEnabled`.
  const pluginsEnabled = APP_FEATURE_POLICY.pluginsEnabled;
  const UNLIMITED = 2147483647;
  const CACHE_HOURS = [1, 2, 3, 6, 12, 24, 48, 72, 168];

  const MODES: { value: StreamAutoPlayMode; labelKey: string; descriptionKey: string }[] = [
    {
      value: "MANUAL",
      labelKey: "settings_playback_stream_selection_mode_manual",
      descriptionKey: "settings_playback_stream_selection_mode_manual_description",
    },
    {
      value: "FIRST_STREAM",
      labelKey: "settings_playback_stream_selection_mode_first_stream",
      descriptionKey: "settings_playback_stream_selection_mode_first_stream_description",
    },
    {
      value: "REGEX_MATCH",
      labelKey: "settings_playback_stream_selection_mode_regex",
      descriptionKey: "settings_playback_stream_selection_mode_regex_description",
    },
  ];

  const SOURCES: { value: StreamAutoPlaySource; labelKey: string; descriptionKey: string }[] = [
    {
      value: "ALL_SOURCES",
      labelKey: pluginsEnabled
        ? "settings_playback_source_scope_all_sources"
        : "settings_playback_source_scope_all_addons",
      descriptionKey: pluginsEnabled
        ? "settings_playback_source_scope_all_sources_description"
        : "settings_playback_source_scope_all_addons_description",
    },
    {
      value: "INSTALLED_ADDONS_ONLY",
      labelKey: "settings_playback_source_scope_installed_addons_only",
      descriptionKey: "settings_playback_source_scope_installed_addons_only_description",
    },
    ...(pluginsEnabled
      ? [
          {
            value: "ENABLED_PLUGINS_ONLY" as StreamAutoPlaySource,
            labelKey: "settings_playback_source_scope_enabled_plugins_only",
            descriptionKey: "settings_playback_source_scope_enabled_plugins_only_description",
          },
        ]
      : []),
  ];

  const PRESETS: [string, string][] = [
    ["settings_playback_regex_preset_any_1080p", "(2160p|4k|1080p)"],
    ["settings_playback_regex_preset_quality_4k_remux", "(2160p|4k|remux)"],
    ["settings_playback_regex_preset_quality_1080p_standard", "(1080p|full\\s*hd)"],
    ["settings_playback_regex_preset_quality_720p_smaller", "(720p|webrip|web-dl)"],
    ["settings_playback_regex_preset_web_sources", "(web[-\\s]?dl|webrip)"],
    ["settings_playback_regex_preset_bluray_quality", "(bluray|b[dr]rip|remux)"],
    ["settings_playback_regex_preset_hevc_x265", "(hevc|x265|h\\.265)"],
    ["settings_playback_regex_preset_avc_x264", "(x264|h\\.264|avc)"],
    ["settings_playback_regex_preset_hdr_dolby_vision", "(hdr|hdr10\\+?|dv|dolby\\s*vision)"],
    ["settings_playback_regex_preset_dolby_atmos_dts", "(atmos|truehd|dts[-\\s]?hd|dtsx?)"],
    ["settings_playback_regex_preset_english", "(\\beng\\b|english)"],
    ["settings_playback_regex_preset_no_cam_ts", "^(?!.*\\b(cam|hdcam|ts|telesync)\\b).*$"],
    ["settings_playback_regex_preset_no_remux_hdr", "(?is)^(?!.*\\b(hdr|hdr10|dv|dolby|vision|hevc|remux|2160p)\\b).+$"],
  ];

  let settings = $state<StreamAutoPlaySettings | null>(null);
  let externalPlayerEnabled = $state(false);
  let addonNames = $state<string[]>([]);
  let pluginNames = $state<string[]>([]);
  let timeoutIndex = $state(3);
  let maxSourcesSlider = $state(3);
  let startupTimeoutSlider = $state(15);

  let showCacheDialog = $state(false);
  let showModeDialog = $state(false);
  let showSourceDialog = $state(false);
  let showAddonDialog = $state(false);
  let showPluginDialog = $state(false);
  let showRegexDialog = $state(false);
  let addonSelection = $state<string[]>([]);
  let pluginSelection = $state<string[]>([]);
  let regexDraft = $state("");
  let regexError = $state<string | null>(null);

  function sync(next: StreamAutoPlaySettings) {
    settings = next;
    timeoutIndex = Math.max(0, STREAM_AUTO_PLAY_TIMEOUT_VALUES.indexOf(next.timeoutSeconds));
    maxSourcesSlider = next.fallbackMaxSources;
    startupTimeoutSlider = next.fallbackStartupTimeoutSeconds;
  }

  onMount(() => {
    void (async () => {
      try {
        sync(await streamAutoPlaySettingsGet());
      } catch (failure) {
        console.warn("stream auto-play settings failed", failure);
      }
      try {
        externalPlayerEnabled = (await playerSettingsGet()).externalPlayerEnabled;
      } catch {
        externalPlayerEnabled = false;
      }
      try {
        // Enabled addons that serve streams, by name (`enabledAddons()` + `stream` resource).
        const addons = await addonList();
        // Auto-play counts built-in Usenet among the addons, so it can be allowed like one
        // (`PlaybackStreamSettings.kt:298-313`).
        let usenetEnabled = false;
        if (APP_FEATURE_POLICY.usenetEnabled) {
          await ensureUsenetLoaded();
          usenetEnabled = Boolean(usenet.state?.supported && usenet.state.sources.enabled);
        }
        addonNames = [
          ...new Set([
            ...addons
              .filter((addon) => addon.enabled && addon.manifest)
              .map((addon) => addon.manifest!)
              .filter((manifest) => manifest.resources.some((resource) => resource.name === "stream"))
              .map((manifest) => manifest.name),
            ...(usenetEnabled ? [BUILT_IN_USENET_GROUP_NAME] : []),
          ]),
        ].sort();
      } catch (failure) {
        console.warn("addon list failed", failure);
      }
      try {
        await ensurePluginsStarted();
        pluginNames = [
          ...new Set(
            pluginsStore.state.scrapers
              .filter((scraper) => scraper.enabled)
              .map((scraper) => scraper.name),
          ),
        ].sort();
      } catch (failure) {
        console.warn("plugin list failed", failure);
      }
    })();
  });

  async function update(change: Partial<StreamAutoPlaySettings>) {
    if (!settings) return;
    try {
      sync(await streamAutoPlaySettingsSet({ ...settings, ...change }));
    } catch (failure) {
      console.warn("stream auto-play settings update failed", failure);
    }
  }

  function formatCacheDuration(hours: number): string {
    if (hours < 24) {
      return hours === 1
        ? t("settings_playback_duration_hour_one", hours)
        : t("settings_playback_duration_hours", hours);
    }
    if (hours % 24 === 0) {
      const days = hours / 24;
      return days === 1
        ? t("settings_playback_duration_day_one", days)
        : t("settings_playback_duration_days", days);
    }
    return t("settings_playback_duration_hours", hours);
  }

  function timeoutLabel(seconds: number): string {
    if (seconds === 0) return t("settings_playback_timeout_instant");
    if (seconds === UNLIMITED) return t("settings_playback_timeout_unlimited");
    return t("settings_playback_timeout_seconds", seconds);
  }

  function openAddonDialog() {
    if (!settings) return;
    addonSelection = settings.selectedAddons.filter((name) => addonNames.includes(name));
    showAddonDialog = true;
  }

  // The selection dialog saves on close.
  function closeAddonDialog() {
    showAddonDialog = false;
    void update({ selectedAddons: [...addonSelection] });
  }

  function toggleAddon(name: string) {
    addonSelection = addonSelection.includes(name)
      ? addonSelection.filter((item) => item !== name)
      : [...addonSelection, name];
  }

  function openPluginDialog() {
    if (!settings) return;
    pluginSelection = settings.selectedPlugins.filter((name) => pluginNames.includes(name));
    showPluginDialog = true;
  }

  function closePluginDialog() {
    showPluginDialog = false;
    void update({ selectedPlugins: [...pluginSelection] });
  }

  function togglePlugin(name: string) {
    pluginSelection = pluginSelection.includes(name)
      ? pluginSelection.filter((item) => item !== name)
      : [...pluginSelection, name];
  }

  function openRegexDialog() {
    regexDraft = settings?.regex ?? "";
    regexError = null;
    showRegexDialog = true;
  }

  async function saveRegex() {
    const value = regexDraft.trim();
    if (value && !(await streamAutoPlayRegexValid(value))) {
      regexError = t("settings_playback_invalid_regex_pattern");
      return;
    }
    showRegexDialog = false;
    void update({ regex: value });
  }

  const modeLabel = $derived.by(() => {
    const found = MODES.find((mode) => mode.value === settings?.mode);
    return found ? t(found.labelKey) : "";
  });
  const sourceLabel = $derived.by(() => {
    const found = SOURCES.find((source) => source.value === settings?.source);
    return found ? t(found.labelKey) : "";
  });
  const modeOptions = $derived(
    MODES.map((mode) => ({
      value: mode.value,
      label: t(mode.labelKey),
      description: t(mode.descriptionKey),
    })),
  );
  const sourceOptions = $derived(
    SOURCES.map((source) => ({
      value: source.value,
      label: t(source.labelKey),
      description: t(source.descriptionKey),
    })),
  );
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_section_stream_selection")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_playback_reuse_last_link")}
        description={t("settings_playback_reuse_last_link_description")}
        checked={settings.reuseLastLinkEnabled}
        onchange={(reuseLastLinkEnabled) => void update({ reuseLastLinkEnabled })}
      />
      {#if settings.reuseLastLinkEnabled}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_last_link_cache_duration")}
          description={formatCacheDuration(settings.reuseLastLinkCacheHours)}
          onclick={() => (showCacheDialog = true)}
        />
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_section_stream_auto_play")}</h3>
    <div class="group">
      <SettingsRow
        title={t("settings_playback_stream_selection_mode")}
        description={modeLabel}
        onclick={() => (showModeDialog = true)}
      />
      {#if settings.mode === "REGEX_MATCH"}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_regex_pattern")}
          description={settings.regex.trim() ? settings.regex : t("settings_playback_not_set")}
          onclick={openRegexDialog}
        />
      {/if}
      {#if settings.mode !== "MANUAL"}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("settings_playback_fallback_next_source")}
          description={t("settings_playback_fallback_next_source_description")}
          checked={settings.fallbackOnFailure}
          enabled={!externalPlayerEnabled}
          onchange={(fallbackOnFailure) => void update({ fallbackOnFailure })}
        />
        {#if settings.fallbackOnFailure}
          <div class="divider"></div>
          <div class="slider-row" class:disabled={externalPlayerEnabled}>
            <div class="slider-head">
              <span class="slider-title">{t("settings_playback_fallback_max_sources")}</span>
              <span class="value-box">{Math.round(maxSourcesSlider)}</span>
            </div>
            <NuvioSlider
              value={maxSourcesSlider}
              min={1}
              max={10}
              step={1}
              label={t("settings_playback_fallback_max_sources")}
              oninput={(next) => (maxSourcesSlider = Math.round(next))}
              onchange={() => void update({ fallbackMaxSources: Math.round(maxSourcesSlider) })}
            />
          </div>
          <div class="divider"></div>
          <div class="slider-row" class:disabled={externalPlayerEnabled}>
            <div class="slider-head">
              <span class="slider-title">{t("settings_playback_fallback_startup_timeout")}</span>
              <span class="value-box">{t("settings_playback_timeout_seconds", Math.round(startupTimeoutSlider))}</span>
            </div>
            <NuvioSlider
              value={startupTimeoutSlider}
              min={5}
              max={45}
              step={5}
              label={t("settings_playback_fallback_startup_timeout")}
              oninput={(next) => (startupTimeoutSlider = Math.round(next / 5) * 5)}
              onchange={() =>
                void update({ fallbackStartupTimeoutSeconds: Math.round(startupTimeoutSlider) })}
            />
          </div>
        {/if}
      {/if}
      <div class="divider"></div>
      <div class="slider-row">
        <div class="slider-head">
          <span class="slider-copy">
            <span class="slider-title">{t("settings_playback_stream_timeout")}</span>
            <span class="slider-desc">{t("settings_playback_stream_timeout_description")}</span>
          </span>
          <span class="value-box">
            {timeoutLabel(STREAM_AUTO_PLAY_TIMEOUT_VALUES[Math.round(timeoutIndex)] ?? 0)}
          </span>
        </div>
        <NuvioSlider
          value={timeoutIndex}
          min={0}
          max={STREAM_AUTO_PLAY_TIMEOUT_VALUES.length - 1}
          step={1}
          label={t("settings_playback_stream_timeout")}
          oninput={(next) => (timeoutIndex = Math.round(next))}
          onchange={() =>
            void update({
              timeoutSeconds:
                STREAM_AUTO_PLAY_TIMEOUT_VALUES[
                  Math.min(Math.max(Math.round(timeoutIndex), 0), STREAM_AUTO_PLAY_TIMEOUT_VALUES.length - 1)
                ],
            })}
        />
      </div>
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_playback_source_scope")}
        description={sourceLabel}
        onclick={() => (showSourceDialog = true)}
      />
      {#if settings.source !== "ENABLED_PLUGINS_ONLY"}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_allowed_addons")}
          description={settings.selectedAddons.length === 0
            ? t("settings_playback_all_addons")
            : t("settings_playback_selected_count", settings.selectedAddons.length)}
          onclick={openAddonDialog}
        />
      {/if}
      {#if pluginsEnabled && settings.source !== "INSTALLED_ADDONS_ONLY"}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_allowed_plugins")}
          description={settings.selectedPlugins.length === 0
            ? t("settings_playback_all_plugins")
            : t("settings_playback_selected_count", settings.selectedPlugins.length)}
          onclick={openPluginDialog}
        />
      {/if}
    </div>
  </section>
{/if}

{#if settings && showCacheDialog}
  <LanguageSelectionDialog
    title={t("settings_playback_last_link_cache_duration")}
    options={CACHE_HOURS.map((hours) => ({ value: `${hours}`, label: formatCacheDuration(hours) }))}
    selectedValue={`${settings.reuseLastLinkCacheHours}`}
    onSelect={(value) => {
      showCacheDialog = false;
      void update({ reuseLastLinkCacheHours: Number(value) });
    }}
    onDismiss={() => (showCacheDialog = false)}
  />
{/if}

{#if settings && showModeDialog}
  <LanguageSelectionDialog
    title={t("settings_playback_stream_selection_mode")}
    options={modeOptions}
    selectedValue={settings.mode}
    onSelect={(value) => {
      showModeDialog = false;
      const mode = MODES.find((item) => item.value === value)?.value;
      if (mode) void update({ mode });
    }}
    onDismiss={() => (showModeDialog = false)}
  />
{/if}

{#if settings && showSourceDialog}
  <LanguageSelectionDialog
    title={t("settings_playback_source_scope")}
    options={sourceOptions}
    selectedValue={settings.source}
    onSelect={(value) => {
      showSourceDialog = false;
      const source = SOURCES.find((item) => item.value === value)?.value;
      if (source) void update({ source });
    }}
    onDismiss={() => (showSourceDialog = false)}
  />
{/if}

{#if showAddonDialog}
  <DialogSurface title={t("settings_playback_allowed_addons")} onDismissRequest={closeAddonDialog}>
    <DialogOption
      text={t("settings_playback_all_addons")}
      selected={addonSelection.length === 0}
      onclick={() => (addonSelection = [])}
    />
    {#if addonNames.length === 0}
      <p class="dialog-note">{t("settings_playback_no_items_available")}</p>
    {:else}
      <div class="dialog-list">
        {#each addonNames as name (name)}
          <DialogOption
            text={name}
            role="checkbox"
            selected={addonSelection.includes(name)}
            onclick={() => toggleAddon(name)}
          />
        {/each}
      </div>
    {/if}
    <p class="dialog-note">{t("settings_playback_dialog_save_close")}</p>
  </DialogSurface>
{/if}

{#if settings && showPluginDialog}
  <DialogSurface title={t("settings_playback_allowed_plugins")} onDismissRequest={closePluginDialog}>
    <DialogOption
      text={t("settings_playback_all_plugins")}
      selected={pluginSelection.length === 0}
      onclick={() => (pluginSelection = [])}
    />
    {#if pluginNames.length === 0}
      <p class="dialog-note">{t("settings_playback_no_items_available")}</p>
    {:else}
      <div class="dialog-list">
        {#each pluginNames as name (name)}
          <DialogOption
            text={name}
            role="checkbox"
            selected={pluginSelection.includes(name)}
            onclick={() => togglePlugin(name)}
          />
        {/each}
      </div>
    {/if}
    <p class="dialog-note">{t("settings_playback_dialog_save_close")}</p>
  </DialogSurface>
{/if}

{#if showRegexDialog}
  <DialogSurface title={t("settings_playback_regex_pattern")} onDismissRequest={() => (showRegexDialog = false)}>
    <p class="dialog-note">
      {t("settings_playback_regex_matches_against")}
    </p>
    <span class="presets-title">{t("settings_playback_presets")}</span>
    <div class="presets">
      {#each PRESETS as [labelKey, pattern] (labelKey)}
        <button
          type="button"
          class="preset"
          onclick={() => {
            regexDraft = pattern;
            regexError = null;
          }}>{t(labelKey)}</button
        >
      {/each}
    </div>
    <input
      class="regex-field"
      class:error={regexError !== null}
      type="text"
      autocomplete="off"
      spellcheck="false"
      placeholder={t("settings_playback_regex_placeholder")}
      bind:value={regexDraft}
      oninput={() => (regexError = null)}
    />
    {#if regexError}<p class="regex-error">{regexError}</p>{/if}
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (showRegexDialog = false)} />
      <DialogButton
        text={t("action_clear")}
        onclick={() => {
          regexDraft = "";
          regexError = null;
        }}
      />
      <DialogButton text={t("action_save")} style="primary" onclick={() => void saveRegex()} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  /* The slider rows (`PlaybackStreamSettings.kt`, `PlaybackUpNextSettings.kt`, tablet): a column
     with 18 × 10 dp padding, the title row, then the Nuvio `Slider` (LXV-22). */
  .slider-row {
    display: flex;
    flex-direction: column;
    padding: 10px 18px;
  }

  .slider-row.disabled {
    opacity: 0.5;
    pointer-events: none;
  }

  .slider-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .slider-copy {
    display: flex;
    flex-direction: column;
  }

  .slider-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .slider-desc,
  .dialog-note {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    margin: 0;
  }

  .dialog-note {
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* `ValueBox`: bodyMedium SemiBold in primary, no box. */
  .value-box {
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
  }

  .dialog-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 340px;
    overflow-y: auto;
  }

  .presets-title {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .presets {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 4px;
  }

  .preset {
    flex: none;
    padding: 8px 14px;
    border: 0;
    border-radius: 20px;
    background: color-mix(in srgb, var(--nuvio-text) 10%, transparent);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  .regex-field {
    padding: 12px 14px;
    border: 1px solid color-mix(in srgb, var(--nuvio-text) 30%, transparent);
    border-radius: 12px;
    background: color-mix(in srgb, var(--nuvio-text) 5%, transparent);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
  }

  .regex-field.error {
    border-color: var(--nuvio-error, #e5484d);
  }

  .regex-error {
    margin: 0;
    color: var(--nuvio-error, #e5484d);
    font-size: calc(12px * var(--nuvio-font-scale));
  }
</style>
