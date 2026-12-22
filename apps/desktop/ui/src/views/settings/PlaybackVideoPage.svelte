<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import { desktopPlatform } from "../../lib/desktopPlatform";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { playerSettingsGet, playerSettingsSet, type PlayerSettings } from "../../lib/api";

  // Settings → Playback → Video (`PlaybackVideoSettings.kt` at `3bc13a527`, desktop branch:
  // `isDesktop` hides the Libmpv-only rows, `!isDesktop` hides DV7/tunneling, `isWindows` shows
  // the NVIDIA RTX Video section; the iOS section is not applicable).
  type DecoderPriority = PlayerSettings["decoderPriority"];

  const DECODER_OPTIONS: { value: DecoderPriority; labelKey: string }[] = [
    { value: "hardwareOnly", labelKey: "settings_playback_decoder_device_only" },
    { value: "auto", labelKey: "settings_playback_decoder_prefer_device" },
    { value: "software", labelKey: "settings_playback_decoder_prefer_app" },
  ];

  let settings = $state<PlayerSettings | null>(null);
  let decoderDialogOpen = $state(false);

  const decoderLabel = $derived(
    t(
      DECODER_OPTIONS.find((option) => option.value === settings?.decoderPriority)?.labelKey ??
        "settings_playback_decoder_prefer_device",
    ),
  );
  const decoderEnabled = $derived(!(settings?.externalPlayerEnabled ?? false));

  onCloudChange(["settings"], () => void load());

  onMount(() => {
    void load();
  });

  async function load() {
    try {
      settings = await playerSettingsGet();
    } catch (failure) {
      console.warn("player settings failed", failure);
    }
  }

  async function update(patch: Partial<PlayerSettings>) {
    if (!settings) return;
    try {
      settings = await playerSettingsSet({ ...settings, ...patch });
    } catch (failure) {
      console.warn("video settings failed", failure);
    }
  }
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_section_decoder")}</h3>
    <div class="group">
      <SettingsRow
        title={t("settings_playback_decoder_priority")}
        description={decoderLabel}
        enabled={decoderEnabled}
        onclick={() => (decoderDialogOpen = true)}
      />
    </div>
  </section>

  {#if desktopPlatform === "windows"}
    <section class="settings-section">
      <h3 class="section-label">{t("settings_playback_nvidia_rtx_video_section")}</h3>
      <div class="group">
        <SettingsSwitchRow
          title={t("settings_playback_nvidia_rtx_super_resolution")}
          description={t("settings_playback_nvidia_rtx_super_resolution_desc")}
          checked={settings.nvidiaRtxSuperResolutionEnabled}
          onchange={(checked) => void update({ nvidiaRtxSuperResolutionEnabled: checked })}
        />
        <SettingsSwitchRow
          title={t("settings_playback_nvidia_rtx_hdr")}
          description={t("settings_playback_nvidia_rtx_hdr_desc")}
          checked={settings.nvidiaRtxHdrEnabled}
          onchange={(checked) => void update({ nvidiaRtxHdrEnabled: checked })}
        />
      </div>
    </section>
  {/if}
{/if}

{#if decoderDialogOpen && settings}
  <DialogSurface title={t("settings_playback_decoder_priority")} onDismissRequest={() => (decoderDialogOpen = false)}>
    <div class="options" role="radiogroup" aria-label={t("settings_playback_decoder_priority")}>
      {#each DECODER_OPTIONS as option (option.value)}
        <DialogOption
          text={t(option.labelKey)}
          selected={settings.decoderPriority === option.value}
          onclick={() => {
            decoderDialogOpen = false;
            void update({ decoderPriority: option.value });
          }}
        />
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_done")} onclick={() => (decoderDialogOpen = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
