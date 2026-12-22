<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import Icon from "../../lib/Icon.svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import SettingsOutlinedTextField from "../../lib/settings/SettingsOutlinedTextField.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    introdbApiKeyVerify,
    playerSettingsGet,
    skipSegmentsSettingsGet,
    skipSegmentsSettingsSet,
    type AutoSkipSegmentType,
    type SkipSegmentsSettings,
  } from "../../lib/api";

  // Settings → Media → Playback → Skip segments (`PlaybackSkipSettings.kt`).
  let settings = $state<SkipSegmentsSettings | null>(null);
  let externalPlayer = $state(false);
  let showAutoSkipDialog = $state(false);
  // `AnimeSkipClientIdDialog` / `IntroDbApiKeyDialog`.
  let clientIdDraft = $state<string | null>(null);
  let apiKeyDraft = $state<string | null>(null);
  let apiKeyVerifying = $state(false);
  let apiKeyError = $state<string | null>(null);

  const SEGMENT_OPTIONS: {
    type: AutoSkipSegmentType;
    labelKey: string;
    descriptionKey: string;
  }[] = [
    {
      type: "intro",
      labelKey: "settings_playback_auto_skip_intro",
      descriptionKey: "settings_playback_auto_skip_intro_description",
    },
    {
      type: "recap",
      labelKey: "settings_playback_auto_skip_recap",
      descriptionKey: "settings_playback_auto_skip_recap_description",
    },
    {
      type: "outro",
      labelKey: "settings_playback_auto_skip_outro",
      descriptionKey: "settings_playback_auto_skip_outro_description",
    },
    {
      type: "movie-credits",
      labelKey: "settings_playback_auto_skip_movie_credits",
      descriptionKey: "settings_playback_auto_skip_movie_credits_description",
    },
  ];

  onMount(() => {
    void (async () => {
      try {
        const [loaded, player] = await Promise.all([skipSegmentsSettingsGet(), playerSettingsGet()]);
        settings = loaded;
        externalPlayer = player.externalPlayerEnabled;
      } catch (failure) {
        console.warn("skip segments settings failed", failure);
      }
    })();
  });

  async function update(change: Partial<SkipSegmentsSettings>) {
    if (!settings) return;
    try {
      settings = await skipSegmentsSettingsSet({ ...settings, ...change });
    } catch (failure) {
      console.warn("skip segments settings update failed", failure);
    }
  }

  function toggleType(type: AutoSkipSegmentType) {
    if (!settings) return;
    const exists = settings.autoSkipSegmentTypes.includes(type);
    const next = exists
      ? settings.autoSkipSegmentTypes.filter((item) => item !== type)
      : [...settings.autoSkipSegmentTypes, type];
    void update({ autoSkipSegmentTypes: next });
  }

  async function saveApiKey() {
    if (!settings || apiKeyDraft === null) return;
    const trimmed = apiKeyDraft.trim();
    if (trimmed === "") {
      await update({ introDbApiKey: trimmed });
      apiKeyDraft = null;
      return;
    }
    if (trimmed === settings.introDbApiKey) {
      apiKeyDraft = null;
      return;
    }
    apiKeyVerifying = true;
    apiKeyError = null;
    const valid = await introdbApiKeyVerify(trimmed).catch(() => false);
    apiKeyVerifying = false;
    if (valid) {
      await update({ introDbApiKey: trimmed });
      apiKeyDraft = null;
    } else {
      apiKeyError = t("settings_playback_introdb_invalid_api_key");
    }
  }

  function autoSkipSummary(types: AutoSkipSegmentType[]): string {
    if (types.length === 0) return t("settings_playback_auto_skip_none");
    return SEGMENT_OPTIONS.filter((opt) => types.includes(opt.type))
      .map((opt) => t(opt.labelKey))
      .join(", ");
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_section_skip_segments")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_playback_skip_intro_outro_recap")}
        description={t("settings_playback_skip_intro_outro_recap_description")}
        checked={settings.skipIntroEnabled}
        enabled={!externalPlayer}
        onchange={(skipIntroEnabled) => void update({ skipIntroEnabled })}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_playback_auto_skip_segments")}
        description={autoSkipSummary(settings.autoSkipSegmentTypes)}
        enabled={settings.skipIntroEnabled && !externalPlayer}
        onclick={() => (showAutoSkipDialog = true)}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_anime_skip")}
        description={t("settings_playback_anime_skip_description")}
        checked={settings.animeSkipEnabled}
        onchange={(animeSkipEnabled) => void update({ animeSkipEnabled })}
      />
      {#if settings.animeSkipEnabled}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_anime_skip_client_id")}
          description={settings.animeSkipClientId.trim() || t("settings_playback_not_set")}
          onclick={() => (clientIdDraft = settings?.animeSkipClientId ?? "")}
        />
      {/if}
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_intro_submit_enabled")}
        description={t("settings_playback_intro_submit_enabled_description")}
        checked={settings.introSubmitEnabled}
        onchange={(introSubmitEnabled) => void update({ introSubmitEnabled })}
      />
      {#if settings.introSubmitEnabled}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_introdb_api_key")}
          description={settings.introDbApiKey.trim() || t("settings_playback_not_set")}
          onclick={() => {
            apiKeyError = null;
            apiKeyDraft = settings?.introDbApiKey ?? "";
          }}
        />
      {/if}
    </div>
  </section>
{/if}

{#if clientIdDraft !== null}
  <DialogSurface title={t("settings_playback_anime_skip_client_id")} onDismissRequest={() => (clientIdDraft = null)}>
    <p class="dialog-hint">{t("settings_playback_anime_skip_client_id_description")}</p>
    <SettingsOutlinedTextField bind:value={clientIdDraft} label={t("settings_playback_anime_skip_client_id")} />
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (clientIdDraft = null)} />
      <DialogButton
        text={t("action_save")}
        style="primary"
        onclick={() => {
          const value = (clientIdDraft ?? "").trim();
          clientIdDraft = null;
          void update({ animeSkipClientId: value });
        }}
      />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if apiKeyDraft !== null}
  <DialogSurface
    title={t("settings_playback_introdb_api_key")}
    onDismissRequest={() => {
      if (!apiKeyVerifying) apiKeyDraft = null;
    }}
  >
    <p class="dialog-hint">{t("settings_playback_introdb_api_key_description")}</p>
    <SettingsOutlinedTextField bind:value={apiKeyDraft} label={t("settings_playback_introdb_api_key")} secret />
    {#if apiKeyError}
      <p class="dialog-error">{apiKeyError}</p>
    {/if}
    <DialogButtons>
      <DialogButton text={t("action_cancel")} enabled={!apiKeyVerifying} onclick={() => (apiKeyDraft = null)} />
      <DialogButton text={t("action_save")} style="primary" loading={apiKeyVerifying} onclick={() => void saveApiKey()} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if settings && showAutoSkipDialog}
  <DialogSurface title={t("settings_playback_auto_skip_segments")} onDismissRequest={() => (showAutoSkipDialog = false)}>
    <div class="options" role="group" aria-label={t("settings_playback_auto_skip_segments")}>
      {#each SEGMENT_OPTIONS as option (option.type)}
        {@const selected = settings.autoSkipSegmentTypes.includes(option.type)}
        <button
          type="button"
          class="option"
          class:selected
          role="checkbox"
          aria-checked={selected}
          onclick={() => toggleType(option.type)}
        >
          <span class="option-copy">
            <span class="option-label">{t(option.labelKey)}</span>
            <span class="option-desc">{t(option.descriptionKey)}</span>
          </span>
          {#if selected}<Icon name="roundedCheck" size={20} />{/if}
        </button>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_done")} onclick={() => (showAutoSkipDialog = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  .dialog-hint {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .dialog-error {
    margin: 0 0 0 4px;
    color: var(--nuvio-danger, #e5484d);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 0;
    border-radius: 12px;
    background: rgb(245 247 248 / 6%);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }

  .option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
    font-weight: 600;
  }

  .option-copy {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .option-desc {
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 400;
  }

  .option :global(svg) {
    color: var(--nuvio-accent);
  }
</style>
