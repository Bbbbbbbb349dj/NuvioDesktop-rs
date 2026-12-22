<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import {
    discordRpcSetEnabled,
    discordRpcState,
    legacyImport,
    watchProgressClearCache,
    type DiscordRpcState,
    type LegacyImportSummary,
    controllerInputGet,
    controllerInputSet,
  } from "../../lib/api";
  import { loadTheme, type ThemeTokens } from "../../lib/theme";
  import NuvioStatusModal from "../../lib/dialog/NuvioStatusModal.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { loadProfiles, profileStore, setRememberLastProfile } from "../../lib/profiles.svelte";
  import {
    controllerSound,
    ensureControllerSoundLoaded,
    setControllerSoundEnabled,
  } from "../../lib/controllerSounds.svelte";
  import { desktopTray, setCloseToTray } from "../../lib/desktopTray.svelte";

  // Settings → Advanced (`AdvancedSettingsPage.kt`): Window behavior, Startup, Discord, Controller, Cache, and
  // the port-only Import from Nuvio Compose addition. Windows OpenGL renderer (Compose/Skiko
  // only) and Sentry (no DESKTOP_DSN) are absent as in the documented desktop deviations.
  let { onTheme }: { onTheme: (next: ThemeTokens) => void } = $props();

  let importSummary = $state<LegacyImportSummary | null>(null);
  let importBusy = $state(false);
  let importError = $state("");
  // Port-only: "Import now" replaces the profile's addon list and settings, so it asks first.
  let confirmImport = $state(false);
  let discord = $state<DiscordRpcState | null>(null);
  let cacheCleared = $state(false);
  let controllerInputEnabled = $state(true);

  onMount(() => {
    void loadProfiles().catch(() => undefined);
    void loadDiscord();
    void ensureControllerSoundLoaded();
    void controllerInputGet().then((value) => (controllerInputEnabled = value)).catch(() => undefined);
  });

  async function loadDiscord() {
    try {
      discord = await discordRpcState();
    } catch (failure) {
      console.warn("discord state failed", failure);
    }
  }

  async function toggleDiscord(enabled: boolean) {
    try {
      discord = await discordRpcSetEnabled(enabled);
    } catch (failure) {
      console.warn("discord preference failed", failure);
    }
  }

  async function clearContinueWatchingCache() {
    if (cacheCleared) return;
    try {
      await watchProgressClearCache();
      cacheCleared = true;
    } catch (failure) {
      console.warn("clear cw cache failed", failure);
    }
  }

  async function scanLegacy(apply: boolean) {
    if (importBusy) return;
    importBusy = true;
    importError = "";
    try {
      importSummary = await legacyImport(apply);
      if (apply) onTheme(await loadTheme());
    } catch (failure) {
      importError = String(failure);
    } finally {
      importBusy = false;
    }
  }
</script>

{#if desktopTray.supported}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_advanced_section_window_behavior")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_advanced_close_to_tray")}
        description={t("settings_advanced_close_to_tray_description")}
        checked={desktopTray.closeToTray}
        onchange={(enabled) => void setCloseToTray(enabled)}
      />
    </div>
  </section>
{/if}

<section class="settings-section">
  <h3 class="section-label">{t("settings_advanced_section_startup")}</h3>
  <div class="group">
    <SettingsSwitchRow
      title={t("settings_advanced_remember_last_profile")}
      description={t("settings_advanced_remember_last_profile_description")}
      checked={profileStore.state?.rememberLastProfileEnabled ?? false}
      onchange={(enabled) => void setRememberLastProfile(enabled).catch(() => undefined)}
    />
  </div>
</section>

{#if discord?.supported}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_advanced_section_discord")}</h3>
    <div class="group discord-group">
      <SettingsSwitchRow
        title={t("settings_advanced_discord_rich_presence")}
        description={t("settings_advanced_discord_rich_presence_description")}
        checked={discord.enabled}
        onchange={(checked) => void toggleDiscord(checked)}
      />
    </div>
  </section>
{/if}

<section class="settings-section">
  <h3 class="section-label">{t("settings_advanced_section_controller")}</h3>
  <div class="group">
    <SettingsSwitchRow
      title={t("settings_advanced_controller_input")}
      description={t("settings_advanced_controller_input_description")}
      checked={controllerInputEnabled}
      onchange={(checked) => void controllerInputSet(checked).then((value) => (controllerInputEnabled = value)).catch(() => undefined)}
    />
    {#if controllerSound.supported}
      <SettingsSwitchRow
        title={t("settings_advanced_controller_sounds")}
        description={t("settings_advanced_controller_sounds_description")}
        checked={controllerSound.enabled}
        onchange={(checked) => void setControllerSoundEnabled(checked)}
      />
    {/if}
  </div>
</section>

<section class="settings-section">
  <h3 class="section-label">{t("settings_advanced_section_cache")}</h3>
  <div class="group">
    <SettingsRow
      title={t("settings_advanced_clear_cw_cache")}
      description={cacheCleared
        ? t("settings_advanced_clear_cw_cache_done")
        : t("settings_advanced_clear_cw_cache_subtitle")}
      onclick={() => void clearContinueWatchingCache()}
    />
  </div>
</section>

<section class="settings-section">
  <h3 class="section-label">IMPORT</h3>
  <div class="group">
    <div class="harness">
      <p class="hint">
        Copy addons, theme and library from Nuvio Compose. The source folder is read-only;
        Nuvio-rs never writes to it.
      </p>
      {#if importError}
        <p class="error-text">{importError}</p>
      {/if}
      {#if importSummary}
        {#if !importSummary.available}
          <p class="hint">
            No Nuvio Compose data found{importSummary.sourceDir
              ? ` at ${importSummary.sourceDir}`
              : ""}.
          </p>
        {:else}
          {#if importSummary.signedIn}
            <p class="hint">
              Sign out of your Nuvio account to import: imported data would replace what your
              account syncs.
            </p>
          {/if}
          <p class="hint">
            {importSummary.addons} addons · {importSummary.library} library items{#if importSummary.theme}
              · theme {importSummary.theme}{/if}{#if importSummary.amoled !== null}
              · AMOLED {importSummary.amoled ? "on" : "off"}{/if}{#if importSummary.navBarStyle}
              · nav bar {importSummary.navBarStyle}{/if}{#if importSummary.homeCatalog}
              · home catalog settings{/if}{#if importSummary.playerSettings}
              · player settings{/if}{#if importSummary.addonsFailed}
              · {importSummary.addonsFailed} addons could not be refreshed{/if}
          </p>
        {/if}
      {/if}
      <div class="import-actions">
        <button
          type="button"
          class="secondary"
          disabled={importBusy}
          onclick={() => scanLegacy(false)}
        >
          {importBusy ? "Scanning…" : "Scan Nuvio Compose"}
        </button>
        {#if importSummary?.available && !importSummary.signedIn}
          <button
            type="button"
            class="primary"
            disabled={importBusy || importSummary?.applied}
            onclick={() => (confirmImport = true)}
          >
            {importSummary?.applied ? "Imported" : "Import now"}
          </button>
        {/if}
      </div>
    </div>
  </div>
</section>

{#if confirmImport}
  <NuvioStatusModal
    title="Replace with Nuvio Compose data?"
    message="This replaces this profile's addon list, theme, Home catalogs and player settings with the ones from Nuvio Compose. Library items are added to yours."
    destructive
    confirmText={t("action_import")}
    dismissText={t("action_cancel")}
    onConfirm={() => {
      confirmImport = false;
      void scanLegacy(true);
    }}
    onDismiss={() => (confirmImport = false)}
  />
{/if}
