<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import LanguageSelectionDialog from "../../lib/settings/LanguageSelectionDialog.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { AVAILABLE_LANGUAGE_OPTIONS } from "../../lib/languageOptions";
  import {
    audioSettingsGet,
    audioSettingsSet,
    playerSettingsGet,
    type AudioSettings,
  } from "../../lib/api";

  // Settings → Playback → Audio (`PlaybackAudioSettings.kt`, the desktop rows): preferred and
  // secondary audio language, "Remember audio delay per device" and the Downmix section. Upstream
  // desktop only stores and syncs the last ones (no per-output delay, no FFmpeg downmix), as here.
  let audio = $state<AudioSettings | null>(null);
  let externalPlayer = $state(false);
  let dialog = $state<"preferred" | "secondary" | "channels" | null>(null);

  // `AudioOutputChannels.entries`.
  const AUDIO_OUTPUT_CHANNELS = ["2.0", "2.1", "3.0", "3.1", "4.0", "4.1", "5.0", "5.1", "7.0", "7.1"];
  // `downmixAvailable`: not with an external player, only with "Prefer app decoders".
  const downmixAvailable = $derived(!externalPlayer && audio?.decoderPriority === 2);
  // `effectiveDownmixEnabled`.
  const downmixOn = $derived(!!audio?.downmixEnabled && audio?.decoderPriority === 2);

  const ORIGINAL_HINT_KEY = "settings_playback_option_original_hint";

  onMount(() => {
    void (async () => {
      try {
        const [audioSettings, player] = await Promise.all([audioSettingsGet(), playerSettingsGet()]);
        audio = audioSettings;
        externalPlayer = player.externalPlayerEnabled;
      } catch (failure) {
        console.warn("audio settings failed", failure);
      }
    })();
  });

  async function updateAudio(change: Partial<AudioSettings>) {
    if (!audio) return;
    try {
      audio = await audioSettingsSet({ ...audio, ...change });
    } catch (failure) {
      console.warn("audio settings update failed", failure);
    }
  }

  // `languageLabelForCode`.
  function languageLabel(code: string | null): string {
    if (!code || code === "none") return t("settings_playback_option_none");
    if (code === "default") return t("settings_playback_option_default");
    if (code === "device") return t("settings_playback_option_device_language");
    if (code === "original") return t("settings_playback_option_original");
    return AVAILABLE_LANGUAGE_OPTIONS.find((option) => option.code === code)?.label ?? t("generic_unknown");
  }

  const languageOptions = AVAILABLE_LANGUAGE_OPTIONS.map((option) => ({
    value: option.code,
    label: option.label,
  }));
</script>

{#if audio}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_page_audio")}</h3>
    <div class="group">
      <SettingsRow
        title={t("settings_playback_preferred_audio_language")}
        description={languageLabel(audio.preferredLanguage)}
        enabled={!externalPlayer}
        onclick={() => (dialog = "preferred")}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_playback_secondary_audio_language")}
        description={languageLabel(audio.secondaryLanguage)}
        enabled={!externalPlayer}
        onclick={() => (dialog = "secondary")}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_playback_remember_audio_delay")}
        description={t("settings_playback_remember_audio_delay_description")}
        checked={audio.rememberAudioDelayPerDevice}
        enabled={!externalPlayer}
        onchange={(checked) => void updateAudio({ rememberAudioDelayPerDevice: checked })}
      />
    </div>
  </section>
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_downmix_section")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_playback_downmix")}
        description={t("settings_playback_downmix_description")}
        checked={downmixOn}
        enabled={downmixAvailable}
        onchange={(checked) => void updateAudio({ downmixEnabled: checked })}
      />
      {#if downmixOn}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_downmix_channels")}
          description={audio.audioOutputChannels}
          enabled={downmixAvailable}
          onclick={() => (dialog = "channels")}
        />
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("settings_playback_downmix_maintain_volume")}
          description={t("settings_playback_downmix_maintain_volume_description")}
          checked={audio.maintainOriginalAudioOnDownmix}
          enabled={downmixAvailable}
          onchange={(checked) => void updateAudio({ maintainOriginalAudioOnDownmix: checked })}
        />
      {/if}
    </div>
  </section>
{/if}

{#if audio && dialog === "channels"}
  <!-- `SettingsChoiceDialog` over `AudioOutputChannels.entries`, labelled by setting value. -->
  <DialogSurface title={t("settings_playback_downmix_channels")} onDismissRequest={() => (dialog = null)}>
    <div class="options" role="radiogroup" aria-label={t("settings_playback_downmix_channels")}>
      {#each AUDIO_OUTPUT_CHANNELS as option (option)}
        <DialogOption
          text={option}
          selected={audio.audioOutputChannels === option}
          onclick={() => {
            dialog = null;
            void updateAudio({ audioOutputChannels: option });
          }}
        />
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_done")} onclick={() => (dialog = null)} />
    </DialogButtons>
  </DialogSurface>
{:else if audio && dialog === "preferred"}
  <LanguageSelectionDialog
    title={t("settings_playback_preferred_audio_language")}
    options={[
      { value: "default", label: t("settings_playback_option_default") },
      { value: "device", label: t("settings_playback_option_device_language") },
      { value: "original", label: t("settings_playback_option_original"), description: t(ORIGINAL_HINT_KEY) },
      ...languageOptions,
    ]}
    selectedValue={audio.preferredLanguage}
    onSelect={(value) => {
      dialog = null;
      void updateAudio({ preferredLanguage: value ?? "device" });
    }}
    onDismiss={() => (dialog = null)}
  />
{:else if audio && dialog === "secondary"}
  <LanguageSelectionDialog
    title={t("settings_playback_secondary_audio_language")}
    options={[
      { value: null, label: t("settings_playback_option_none") },
      { value: "original", label: t("settings_playback_option_original"), description: t(ORIGINAL_HINT_KEY) },
      ...languageOptions,
    ]}
    selectedValue={audio.secondaryLanguage}
    onSelect={(value) => {
      dialog = null;
      void updateAudio({ secondaryLanguage: value });
    }}
    onDismiss={() => (dialog = null)}
  />
{/if}

<style>
  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    overflow-y: auto;
  }
</style>
