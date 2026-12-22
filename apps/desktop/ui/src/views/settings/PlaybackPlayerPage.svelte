<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    externalPlayerSelectCustom,
    externalPlayersList,
    playerSettingsGet,
    playerSettingsSet,
    type ExternalPlayerApp,
    type PlayerSettings,
  } from "../../lib/api";

  // Settings → Playback → Player (`PlaybackPlayerSettings.kt` @ 9419c682c): Player Preference
  // dialog, Desktop External Player App row/dialog with custom executable picker, and the
  // Forward Subtitles switch when the selected player accepts playback options. Android
  // playback engine section is not applicable on desktop.
  let playerSettings = $state<PlayerSettings | null>(null);
  let availableExternalPlayers = $state<ExternalPlayerApp[]>([]);
  let playerDialogOpen = $state(false);
  let externalAppDialogOpen = $state(false);
  let invalidPlayer = $state(false);

  const selectedExternalPlayer = $derived(
    availableExternalPlayers.find((player) => player.id === playerSettings?.externalPlayerId) ?? null,
  );
  const canUseExternal = $derived(availableExternalPlayers.length > 0);

  onCloudChange(["settings"], () => void loadPlayerSettings());

  onMount(() => {
    void loadPlayerSettings();
  });

  async function loadPlayerSettings() {
    try {
      const stored = await playerSettingsGet();
      availableExternalPlayers = await externalPlayersList(false);
      // `PlayerSettingsRepository.kt:396-403`: a stored player that is not installed any more turns
      // the preference off and falls back to the first installed player, in memory only (the
      // stored choice comes back once that player is installed again).
      const selected = availableExternalPlayers.find((player) => player.id === stored.externalPlayerId);
      playerSettings = selected
        ? stored
        : {
            ...stored,
            externalPlayerEnabled: false,
            externalPlayerId: availableExternalPlayers[0]?.id ?? null,
          };
    } catch (failure) {
      console.warn("player settings failed", failure);
    }
  }

  async function refreshExternalPlayers() {
    try {
      availableExternalPlayers = await externalPlayersList(true);
    } catch (failure) {
      console.warn("external players failed", failure);
    }
  }

  async function openExternalAppDialog() {
    await refreshExternalPlayers();
    invalidPlayer = false;
    externalAppDialogOpen = true;
  }

  async function choosePlayerPreference(external: boolean) {
    if (!playerSettings) return;
    if (external && (!APP_FEATURE_POLICY.externalPlayerSupported || !canUseExternal)) {
      playerDialogOpen = false;
      return;
    }
    try {
      let nextId = playerSettings.externalPlayerId;
      if (external) {
        const selected = availableExternalPlayers.find((player) => player.id === nextId);
        nextId = selected?.id ?? availableExternalPlayers[0]?.id ?? null;
      }
      const selected = availableExternalPlayers.find((player) => player.id === nextId);
      playerSettings = await playerSettingsSet({
        ...playerSettings,
        externalPlayerEnabled: external,
        externalPlayerId: nextId,
        externalPlayerForwardSubtitles:
          selected?.supportsPlaybackOptions === true && playerSettings.externalPlayerForwardSubtitles,
      });
      playerDialogOpen = false;
    } catch (failure) {
      console.warn("player preference failed", failure);
    }
  }

  async function selectExternalPlayer(playerId: string) {
    if (!playerSettings) return;
    const selected = availableExternalPlayers.find((player) => player.id === playerId);
    try {
      playerSettings = await playerSettingsSet({
        ...playerSettings,
        externalPlayerId: playerId,
        externalPlayerForwardSubtitles:
          selected?.supportsPlaybackOptions === true && playerSettings.externalPlayerForwardSubtitles,
      });
      externalAppDialogOpen = false;
    } catch (failure) {
      console.warn("external player selection failed", failure);
    }
  }

  async function chooseCustomPlayer() {
    if (!playerSettings) return;
    invalidPlayer = false;
    try {
      const chosen = await externalPlayerSelectCustom();
      if (!chosen) return;
      availableExternalPlayers = await externalPlayersList(true);
      await selectExternalPlayer(chosen.id);
    } catch {
      invalidPlayer = true;
    }
  }

  async function setForwardSubtitles(checked: boolean) {
    if (!playerSettings) return;
    try {
      playerSettings = await playerSettingsSet({
        ...playerSettings,
        externalPlayerForwardSubtitles: checked,
      });
    } catch (failure) {
      console.warn("external subtitle forwarding failed", failure);
    }
  }
</script>

<section class="settings-section">
  <h3 class="section-label">{t("settings_playback_section_player")}</h3>
  <div class="group">
    <SettingsRow
      title={t("settings_playback_player_preference")}
      description={playerSettings?.externalPlayerEnabled
        ? t("settings_playback_player_preference_external")
        : t("settings_playback_player_preference_internal")}
      onclick={() => (playerDialogOpen = true)}
    />
    <SettingsRow
      title={t("settings_playback_external_player_app")}
      description={selectedExternalPlayer?.name
        ?? (availableExternalPlayers.length === 0
          ? t("settings_playback_external_player_custom")
          : t("settings_playback_not_set"))}
      onclick={() => void openExternalAppDialog()}
    />
    {#if selectedExternalPlayer?.supportsPlaybackOptions}
      <SettingsSwitchRow
        title={t("settings_playback_external_player_forward_subtitles")}
        description={t("settings_playback_external_player_forward_subtitles_description")}
        checked={playerSettings?.externalPlayerForwardSubtitles ?? false}
        onchange={(checked) => void setForwardSubtitles(checked)}
      />
    {/if}
  </div>
</section>

{#if playerDialogOpen && playerSettings}
  <DialogSurface
    title={t("settings_playback_player_preference")}
    onDismissRequest={() => (playerDialogOpen = false)}
  >
    <p class="dialog-copy">
      {!canUseExternal
        ? t("settings_playback_external_player_install")
        : t("settings_playback_external_player_description_desktop")}
    </p>
    <div class="options">
      <DialogOption
        text={t("settings_playback_player_preference_internal")}
        selected={!playerSettings.externalPlayerEnabled}
        onclick={() => void choosePlayerPreference(false)}
      />
      <DialogOption
        text={t("settings_playback_player_preference_external")}
        selected={playerSettings.externalPlayerEnabled}
        role="radio"
        onclick={() => {
          if (canUseExternal) void choosePlayerPreference(true);
        }}
      />
    </div>
    <DialogButtons>
      <DialogButton text={t("action_done")} onclick={() => (playerDialogOpen = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if externalAppDialogOpen}
  <DialogSurface
    title={t("settings_playback_external_player_app")}
    onDismissRequest={() => (externalAppDialogOpen = false)}
  >
    {#if availableExternalPlayers.length === 0}
      <p class="dialog-copy">{t("settings_playback_external_player_none_available")}</p>
    {:else}
      <div class="options scroll">
        {#each availableExternalPlayers as player (player.id)}
          <DialogOption
            text={player.name}
            description={player.supportsPlaybackOptions
              ? null
              : t("settings_playback_external_player_basic")}
            selected={player.id === playerSettings?.externalPlayerId}
            onclick={() => void selectExternalPlayer(player.id)}
          />
        {/each}
      </div>
    {/if}
    {#if invalidPlayer}
      <p class="error-copy">{t("settings_playback_external_player_invalid")}</p>
    {/if}
    <DialogButtons>
      <DialogButton
        text={t("settings_playback_external_player_custom")}
        onclick={() => void chooseCustomPlayer()}
      />
      <DialogButton text={t("action_done")} onclick={() => (externalAppDialogOpen = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  .dialog-copy {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .error-copy {
    margin: 0;
    color: var(--nuvio-error, #f2b8b5);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .options.scroll {
    max-height: 300px;
    overflow-y: auto;
  }
</style>
