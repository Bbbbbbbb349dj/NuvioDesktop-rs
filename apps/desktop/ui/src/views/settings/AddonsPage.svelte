<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";

  import { onCloudChange } from "../../lib/cloud.svelte";
  import { onMount } from "svelte";
  import Icon from "../../lib/Icon.svelte";
  import { startPointerReorder } from "../../lib/pointerReorder";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import NuvioStatusModal from "../../lib/dialog/NuvioStatusModal.svelte";
  import {
    addonInspect,
    addonInstall,
    addonList,
    addonRefresh,
    addonRemove,
    addonReorder,
    addonSetEnabled,
    imageUrl,
    openExternalUrl,
    type ManagedAddon,
  } from "../../lib/api";
  import { addonErrorText, pendingTrackingConsent } from "../../lib/deepLinks.svelte";
  import { addonDisplayTitle } from "../../lib/addonDisplayTitle";
  import UsenetNoticeDialog from "../../lib/usenet/UsenetNoticeDialog.svelte";
  import { ensureUsenetLoaded, updateUsenetSources, usenet } from "../../lib/usenet/usenet.svelte";
  import { moveUsenetRow, usenetIndex } from "../../lib/usenet/usenetOrder";

  // Settings → Content & Discovery → Addons (`AddonsScreen.kt` / `AddonListRows.kt`):
  // `AddonsPageHeader` (Overview, Add Addon, Installed Addons labels and cards, 12 dp apart) and
  // one `InstalledAddonCard` per addon, `listGap` 12 dp apart, with built-in Usenet at its place
  // among them once it is set up (`buildAddonListRows`).

  let addons = $state<ManagedAddon[]>([]);
  // `formMessage` in `AddonsPageHeader`. Storage failures of list actions (toggle, reorder,
  // remove), which the Compose repository cannot have, are shown here too so they are not lost;
  // the primary-addons refusal stays silent, as upstream's no-op.
  let addonsError = $state("");
  let addonUrl = $state("");
  let installModal = $state<"checking" | { success: string } | { error: string } | null>(null);
  // `AddonRepository.pendingTrackingConsent` (shared with the deep-link install).
  const trackingCandidate = $derived(pendingTrackingConsent.manifest);
  let trackingAccepted = $state(false);
  let deleteCandidate = $state<ManagedAddon | null>(null);
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);

  const activeAddons = $derived(addons.filter((addon) => addon.enabled && addon.manifest).length);
  const usePersonalMediaCopy = APP_FEATURE_POLICY.personalMediaAddonCopyEnabled;
  const catalogCount = $derived(
    addons
      .filter((addon) => addon.enabled)
      .reduce((total, addon) => total + (addon.manifest?.catalogs.length ?? 0), 0),
  );

  // `AddonRepository.uiState`: cloud pulls, refresh starts and ends (`isRefreshing`,
  // `errorMessage`) and deep-linked installs.
  onCloudChange(["addons", "addonState"], () => void loadAddons());

  onMount(() => {
    void loadAddons();
    if (APP_FEATURE_POLICY.usenetEnabled) void ensureUsenetLoaded();
  });

  // `rememberAddonListRows`: built-in Usenet is listed once its sources have a provider and an
  // indexer (`UsenetSourceConfiguration.configured`).
  const usenetSources = $derived.by(() => {
    const state = usenet.state;
    if (!APP_FEATURE_POLICY.usenetEnabled || !state?.supported || !state.loaded) return null;
    const sources = state.sources;
    return sources.providers.length > 0 && sources.indexers.length > 0 ? sources : null;
  });
  type AddonRow = { kind: "addon"; addon: ManagedAddon } | { kind: "usenet" };
  const rows = $derived.by((): AddonRow[] => {
    const list: AddonRow[] = addons.map((addon) => ({ kind: "addon", addon }));
    if (usenetSources) {
      const index = usenetIndex(
        addons.map((addon) => addon.manifestUrl),
        usenetSources.addonsAbove,
      );
      list.splice(Math.min(index, list.length), 0, { kind: "usenet" });
    }
    return list;
  });
  let showUsenetNotice = $state(false);

  /** `BuiltInUsenetAddonRow`: the first switch-on in a profile asks first. */
  function setUsenetEnabled(enabled: boolean) {
    if (!usenetSources) return;
    if (enabled && !usenetSources.firstUseAccepted) showUsenetNotice = true;
    else void updateUsenetSources((config) => ({ ...config, enabled }));
  }

  /**
   * `moveAddonListRow`: a row moves one place at a time; two addons swapping places is the synced
   * addon order, built-in Usenet passing an addon is its place in the device-local sources.
   */
  async function reorderRows(from: number, to: number) {
    if (!usenetSources) {
      await reorderAddon(from, to);
      return;
    }
    if (from === to || from < 0 || to < 0 || from >= rows.length || to >= rows.length) return;
    const moving = rows[from];
    const url = moving.kind === "addon" ? moving.addon.manifestUrl : null;
    const direction = to > from ? 1 : -1;
    let urls = addons.map((addon) => addon.manifestUrl);
    let above = usenetSources.addonsAbove;
    let urlsChanged = false;
    let aboveChanged = false;
    for (let step = 0; step < Math.abs(to - from); step += 1) {
      const moved = moveUsenetRow(urls, usenetIndex(urls, above), url, direction);
      if (!moved) break;
      if (moved.addonUrls.join("\n") !== urls.join("\n")) {
        urls = moved.addonUrls;
        urlsChanged = true;
      } else {
        above = moved.addonsAbove;
        aboveChanged = true;
      }
    }
    const previousAddons = addons;
    if (urlsChanged) {
      const byUrl = new Map(addons.map((addon) => [addon.manifestUrl, addon]));
      addons = urls.map((manifestUrl) => byUrl.get(manifestUrl)).filter((a): a is ManagedAddon => a !== undefined);
    }
    if (aboveChanged) await updateUsenetSources((config) => ({ ...config, addonsAbove: above }));
    if (urlsChanged) {
      try {
        addons = await addonReorder(urls);
      } catch (failure) {
        addons = previousAddons;
        if (String(failure) !== "profile_primary_addons_required") addonsError = String(failure);
      }
    }
  }

  // `rememberSaveable(manifest.transportUrl)`: each consent request starts unchecked.
  $effect(() => {
    void trackingCandidate?.transportUrl;
    trackingAccepted = false;
  });

  async function loadAddons() {
    try {
      addons = await addonList();
    } catch (failure) {
      addonsError = String(failure);
    }
  }

  async function configureAddon(addon: ManagedAddon) {
    const base = addon.manifestUrl.split("?")[0].replace(/\/+$/, "");
    const url = base.endsWith("/manifest.json")
      ? `${base.slice(0, -"/manifest.json".length)}/configure`
      : `${base}/configure`;
    try {
      await openExternalUrl(url);
    } catch (failure) {
      addonsError = String(failure);
    }
  }

  async function install() {
    const url = addonUrl.trim();
    if (installModal === "checking") return;
    if (!url) {
      addonsError = t("addons_error_enter_url");
      return;
    }
    addonsError = "";
    installModal = "checking";
    try {
      const inspection = await addonInspect(url);
      if (inspection.tracking) {
        installModal = null;
        pendingTrackingConsent.manifest = inspection.manifest;
        return;
      }
      await completeInstall(url);
    } catch (failure) {
      installModal = { error: addonErrorText(failure) };
    }
  }

  async function completeInstall(url: string) {
    const installed = await addonInstall(url, true);
    addonUrl = "";
    await loadAddons();
    installModal = { success: installed.manifest?.name ?? t("generic_addon") };
  }

  async function acceptTrackingConsent() {
    const candidate = trackingCandidate;
    if (!candidate) return;
    pendingTrackingConsent.manifest = null;
    installModal = "checking";
    try {
      await completeInstall(candidate.transportUrl);
    } catch (failure) {
      installModal = { error: addonErrorText(failure) };
    }
  }

  async function runAddonAction(action: () => Promise<ManagedAddon[]>) {
    try {
      addons = await action();
    } catch (failure) {
      // `setAddonEnabled`/`moveAddon`/`removeAddon` return without a word for a profile that
      // uses the primary addons (`AddonRepository.kt:253,267,292`).
      if (String(failure) !== "profile_primary_addons_required") addonsError = String(failure);
    }
  }

  // `refreshAddon(forceRefresh = true)`: the card shows Refreshing, then the manifest or the error
  // (`addons-state` events reload the list); nothing goes to the form message.
  async function refreshAddon(addon: ManagedAddon) {
    try {
      await addonRefresh(addon.manifestUrl);
    } catch (failure) {
      console.warn("addon refresh failed", failure);
    }
    await loadAddons();
  }

  async function reorderAddon(from: number, to: number) {
    if (from === to || from < 0 || to < 0 || from >= addons.length || to >= addons.length) return;
    const previous = addons;
    const next = [...addons];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    addons = next;
    try {
      addons = await addonReorder(next.map((addon) => addon.manifestUrl));
    } catch (failure) {
      addons = previous;
      if (String(failure) !== "profile_primary_addons_required") addonsError = String(failure);
    }
  }

  /** `ManagedAddon.displayTitle`. */
  function addonTitle(addon: ManagedAddon): string {
    return addonDisplayTitle(addon, t("generic_addon"));
  }

  function addonStatus(addon: ManagedAddon): string {
    if (!addon.enabled) return t("addons_badge_disabled");
    if (addon.isRefreshing) return t("addons_badge_refreshing");
    if (addon.manifest) return t("addons_badge_active");
    return t("addons_badge_unavailable");
  }

  function manifestSummary(manifest: NonNullable<ManagedAddon["manifest"]>): string {
    const resources = manifest.resources.map((resource) => resource.name).join(", ");
    const types = manifest.types
      .map((type) => (type ? type[0].toUpperCase() + type.slice(1) : type))
      .join(" / ");
    let summary = `${types} • ${resources}`;
    if (manifest.idPrefixes.length > 0) summary += ` • ${t("addons_summary_id_rules", manifest.idPrefixes.length)}`;
    if (manifest.behaviorHints.p2p) summary += " • P2P";
    return summary;
  }

  function showConfigureAction(addon: ManagedAddon): boolean {
    const hints = addon.manifest?.behaviorHints;
    return hints?.configurable === true || hints?.configurationRequired === true;
  }

  let addonsListEl = $state<HTMLDivElement | null>(null);

  function startAddonDrag(event: PointerEvent, index: number) {
    startPointerReorder({
      event,
      listEl: addonsListEl,
      itemSelector: ".addon-card",
      startIndex: index,
      onStart: () => {
        dragFrom = index;
      },
      onOverChange: (target) => {
        dragOver = target;
      },
      onCommit: (from, to) => {
        void reorderRows(from, to);
      },
      onEnd: () => {
        dragFrom = null;
        dragOver = null;
      },
    });
  }

  // `NuvioReorderSession.isCompact`: while a row is dragged every card drops its divider, badges
  // and description.
  const compact = $derived(dragFrom !== null);
</script>

<div class="addons-page" bind:this={addonsListEl}>
  <h3 class="section-label bare">{t("addons_section_overview")}</h3>
  <!-- `OverviewCard`: three `OverviewStat`s split by 1 × 64 dp `outline` separators. -->
  <div class="surface-card overview">
    <div class="overview-stat">
      <strong>{addons.length}</strong><span>{t("addons_overview_addons")}</span>
    </div>
    <div class="overview-sep"></div>
    <div class="overview-stat">
      <strong>{activeAddons}</strong><span>{t("addons_overview_active")}</span>
    </div>
    <div class="overview-sep"></div>
    <div class="overview-stat">
      <strong>{catalogCount}</strong><span>{t("addons_overview_catalogs")}</span>
    </div>
  </div>

  <h3 class="section-label bare">{t("addons_section_add_addon")}</h3>
  <!-- `AddAddonCard`: `NuvioInputField`, 18 dp, `NuvioPrimaryButton`, then the form message. -->
  <form
    class="surface-card"
    onsubmit={(event) => {
      event.preventDefault();
      void install();
    }}
  >
    <input
      class="input-field"
      type="text"
      placeholder={t(usePersonalMediaCopy ? "addons_appstore_input_placeholder" : "addons_input_placeholder")}
      bind:value={addonUrl}
      oninput={() => (addonsError = "")}
      spellcheck="false"
      aria-label={t(usePersonalMediaCopy ? "addons_appstore_input_placeholder" : "addons_input_placeholder")}
    />
    <button type="submit" class="primary-button" disabled={addonUrl.trim() === ""}>
      {t(usePersonalMediaCopy ? "addons_appstore_install_button" : "addons_install_button")}
    </button>
    {#if addonsError}
      <p class="form-message">{addonsError}</p>
    {/if}
  </form>

  <h3 class="section-label bare">{t("addons_section_installed")}</h3>
  {#if addons.length === 0}
    <!-- `EmptyStateCard`: titleLarge, 8 dp, bodyLarge. -->
    <div class="surface-card">
      <h4 class="empty-title">{t(usePersonalMediaCopy ? "addons_appstore_empty_title" : "addons_empty_title")}</h4>
      <p class="empty-subtitle">
        {t(usePersonalMediaCopy ? "addons_appstore_empty_subtitle" : "addons_empty_subtitle")}
      </p>
    </div>
  {/if}

  {#each rows as row, index (row.kind === "addon" ? row.addon.manifestUrl : "built-in-usenet")}
    {#if row.kind === "usenet"}
      <!-- `BuiltInUsenetAddonCard`: its place sets where its results are listed; it has nothing to
           remove. -->
      <div
        class="surface-card addon-card"
        role="article"
        aria-label={t("usenet_builtin_addon_title")}
        class:dragging={dragFrom === index}
        class:drag-over={dragOver === index && dragFrom !== index}
      >
        <div class="addon-head">
          <div class="addon-icon available">
            <Icon name="roundedDns" size={34} />
          </div>
          <div class="addon-title">
            <h4>{t("usenet_builtin_addon_title")}</h4>
            {#if !compact}
              <p>{t("usenet_builtin_addon_desc")}</p>
            {/if}
          </div>
          <button
            type="button"
            class="addon-switch"
            class:on={usenetSources?.enabled}
            role="switch"
            aria-checked={usenetSources?.enabled ?? false}
            aria-label={t("usenet_builtin_addon_title")}
            onclick={() => setUsenetEnabled(!usenetSources?.enabled)}
          >
            <span class="addon-switch-thumb"></span>
          </button>
        </div>
        <div class="addon-actions">
          <button
            type="button"
            class="icon-button muted drag-handle"
            aria-label={t("action_reorder")}
            data-drag-scroll-ignore
            onpointerdown={(event) => startAddonDrag(event, index)}
          >
            <Icon name="dragHandle" size={24} />
          </button>
        </div>
      </div>
    {:else}
    {@const addon = row.addon}
    <!-- `InstalledAddonCard`. -->
    <div
      class="surface-card addon-card"
      role="article"
      aria-label={addonTitle(addon)}
      class:dragging={dragFrom === index}
      class:drag-over={dragOver === index && dragFrom !== index}
    >
      <div class="addon-head">
        <!-- `AddonIconBadge`: 64 dp, 20 dp corners, `surfaceVariant`; the logo cropped to fill
             it, or a 34 dp Extension icon. -->
        <div class="addon-icon" class:available={addon.manifest !== null}>
          {#if addon.manifest?.logoUrl}
            <img src={imageUrl(addon.manifest.logoUrl, "addonIcon")} alt="" />
          {:else}
            <Icon name="roundedExtension" size={34} />
          {/if}
        </div>
        <div class="addon-title">
          <h4>{addonTitle(addon)}</h4>
          {#if addon.manifest?.version}
            <p>{t("addons_version_format", addon.manifest.version)}</p>
          {/if}
        </div>
        <button
          type="button"
          class="addon-switch"
          class:on={addon.enabled}
          role="switch"
          aria-checked={addon.enabled}
          aria-label={addonTitle(addon)}
          onclick={() => runAddonAction(() => addonSetEnabled(addon.manifestUrl, !addon.enabled))}
        >
          <span class="addon-switch-thumb"></span>
        </button>
      </div>
      <div class="addon-actions">
        <button
          type="button"
          class="icon-button muted drag-handle"
          aria-label={t("action_reorder")}
          data-drag-scroll-ignore
          onpointerdown={(event) => startAddonDrag(event, index)}
        >
          <Icon name="dragHandle" size={24} />
        </button>
        <button
          type="button"
          class="icon-button accent"
          aria-label={t("addons_refresh")}
          onclick={() => void refreshAddon(addon)}
        >
          <Icon name="refresh" size={24} />
        </button>
        {#if showConfigureAction(addon)}
          <button
            type="button"
            class="icon-button tertiary"
            aria-label={t("addons_configure")}
            onclick={() => void configureAddon(addon)}
          >
            <Icon name="settings" size={24} />
          </button>
        {/if}
        <button
          type="button"
          class="icon-button error"
          aria-label={t("addons_delete")}
          onclick={() => (deleteCandidate = addon)}
        >
          <Icon name="delete" size={24} />
        </button>
      </div>
      {#if !compact}
        <div class="addon-divider"></div>
        <div class="addon-badges">
          <span class="info-badge">{addonStatus(addon)}</span>
          {#if addon.manifest}
            <span class="info-badge">{t("addons_badge_resources", addon.manifest.resources.length)}</span>
            <span class="info-badge">{t("addons_badge_catalogs", addon.manifest.catalogs.length)}</span>
            {#if addon.manifest.behaviorHints.configurable}
              <span class="info-badge">{t("addons_badge_configurable")}</span>
            {/if}
          {/if}
        </div>
        {#if addon.isRefreshing}
          <p class="addon-body muted">{t("addons_loading_manifest_details")}</p>
        {:else if addon.errorMessage && !addon.manifest}
          <p class="addon-body error">{addon.errorMessage}</p>
        {:else if addon.manifest}
          {#if addon.manifest.description.trim()}
            <p class="addon-body muted">{addon.manifest.description}</p>
          {/if}
          <p class="addon-summary" class:after-description={addon.manifest.description.trim() !== ""}>
            {manifestSummary(addon.manifest)}
          </p>
          {#if addon.errorMessage}
            <p class="addon-stale-error">{addon.errorMessage}</p>
          {/if}
        {/if}
      {/if}
    </div>
    {/if}
  {/each}
</div>

{#if showUsenetNotice}
  <UsenetNoticeDialog
    onTurnOn={() => {
      showUsenetNotice = false;
      void updateUsenetSources((config) => ({ ...config, enabled: true, firstUseAccepted: true }));
    }}
    onDismiss={() => (showUsenetNotice = false)}
  />
{/if}

{#if trackingCandidate}
  <!-- `TrackingAddonConsentDialog`. -->
  <DialogSurface title={t("addons_tracking_consent_title")} onDismissRequest={() => (pendingTrackingConsent.manifest = null)}>
    <p class="consent-body">
      {t("addons_tracking_consent_body", trackingCandidate.name)}
    </p>
    <label class="consent-row">
      <input class="consent-checkbox" type="checkbox" bind:checked={trackingAccepted} />
      <span>{t("addons_tracking_consent_checkbox")}</span>
    </label>
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (pendingTrackingConsent.manifest = null)} />
      <DialogButton
        text={t("addons_install_button")}
        style="primary"
        enabled={trackingAccepted}
        onclick={() => void acceptTrackingConsent()}
      />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if installModal}
  {@const modal = installModal}
  <NuvioStatusModal
    title={modal === "checking"
      ? t("addons_modal_checking_title")
      : "success" in modal
        ? t("addons_modal_success_title")
        : t("addons_modal_failure_title")}
    message={modal === "checking"
      ? t("addons_modal_checking_message")
      : "success" in modal
        ? t("addons_modal_success_message", modal.success)
        : modal.error}
    isBusy={modal === "checking"}
    confirmText={modal === "checking"
      ? t("addon_installing")
      : "success" in modal
        ? t("action_done")
        : t("action_close")}
    onConfirm={() => {
      if (installModal !== "checking") installModal = null;
    }}
  />
{/if}

{#if deleteCandidate}
  {@const candidate = deleteCandidate}
  <NuvioStatusModal
    title={t("addons_delete_confirm_title")}
    message={t("action_delete_confirm_message")}
    destructive
    confirmText={t("action_yes")}
    dismissText={t("action_no")}
    onConfirm={() => {
      deleteCandidate = null;
      void runAddonAction(() => addonRemove(candidate.manifestUrl));
    }}
    onDismiss={() => (deleteCandidate = null)}
  />
{/if}

<style>
  .addons-page {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* `addonsPageContent`: the header column spaces its parts 12 dp apart, but each addon is its own
     item of the settings list, whose `itemSpacing` is 18 dp (LXV-31). */
  .addons-page > .addon-card {
    margin-top: 6px;
  }

  /* `NuvioSurfaceCard`: `colors.surface`, `shapes.card` 24 dp, `cardPadding` 18 dp, flat. */
  .surface-card {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 18px;
    border-radius: 24px;
    background: var(--nuvio-surface);
  }

  .overview {
    flex-direction: row;
    align-items: center;
  }

  .overview-stat {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    min-width: 0;
  }

  /* headlineLarge (26 / 30, SemiBold, -0.8) in onSurface. */
  .overview-stat strong {
    color: var(--nuvio-text);
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
  }

  /* bodyLarge (15 / 22) in onSurfaceVariant. */
  .overview-stat span {
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .overview-sep {
    flex: 0 0 auto;
    width: 1px;
    height: 64px;
    margin: 0 10px;
    background: var(--nuvio-border);
  }

  /* `NuvioInputField`: an `OutlinedTextField` (56 dp, `shapes.compactCard` 12 dp) on
     `surfaceCard`, bordered 1 dp `borderDefault` or 2 dp `borderFocus` when focused, bodyLarge. */
  .input-field {
    height: 56px;
    padding: 0 16px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    /* The 1 dp outline paints Compose's device pixel count on Linux (LXV-28). */
    box-shadow: inset 0 0 0 var(--nuvio-border-1dp, 1px) var(--nuvio-border);
    color: var(--nuvio-text);
    caret-color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .input-field::placeholder {
    color: var(--nuvio-text-muted);
  }

  .input-field:focus {
    box-shadow: inset 0 0 0 2px var(--nuvio-focus-ring);
  }

  /* `NuvioPrimaryButton`: full width, 52 dp, `shapes.button` 16 dp, accent / onAccent, titleMedium
     (16 / 20, SemiBold); disabled at `opacity.disabled` 0.38. */
  .primary-button {
    width: 100%;
    height: 52px;
    margin-top: 18px;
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

  /* bodyMedium (14 / 20) in `error`, 14 dp below. */
  .form-message {
    margin: 14px 0 0;
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* titleLarge (18 / 24, SemiBold) in onSurface. */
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

  .addon-card.dragging {
    box-shadow: 0 8px 16px rgb(0 0 0 / 30%);
  }

  .addon-card.drag-over {
    outline: 2px dashed var(--nuvio-accent);
    outline-offset: -2px;
  }

  .addon-head {
    display: flex;
    align-items: flex-start;
  }

  .addon-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 64px;
    height: 64px;
    overflow: hidden;
    border-radius: 20px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
  }

  .addon-icon.available {
    color: #71bde8;
  }

  .addon-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .addon-title {
    flex: 1;
    min-width: 0;
    margin: 0 12px 0 16px;
  }

  /* headlineLarge, at most two lines. */
  .addon-title h4 {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    color: var(--nuvio-text);
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .addon-title p {
    margin: 8px 0 0;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  /* Material 3 `Switch` with `checkedThumbColor` onPrimary, `checkedTrackColor` primary,
     `uncheckedThumbColor` onSurfaceVariant and `uncheckedTrackColor` outlineVariant; the
     unchecked 2 dp border keeps its default, `outline`. With an `onCheckedChange` it reserves the
     48 dp minimum interactive height, so the track sits 8 dp below the top of the header row
     (it sat 10 px high, WIN-07). */
  .addon-switch {
    position: relative;
    flex: 0 0 auto;
    width: 52px;
    height: 32px;
    margin-block: 8px;
    padding: 0;
    border: 0;
    border-radius: 16px;
    background: #49454f;
    box-shadow: inset 0 0 0 2px var(--nuvio-border);
    cursor: pointer;
    transition: background 150ms ease;
  }

  .addon-switch.on {
    background: var(--nuvio-accent);
    box-shadow: none;
  }

  .addon-switch-thumb {
    position: absolute;
    top: 8px;
    left: 8px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--nuvio-text-muted);
    transition:
      width 150ms ease,
      height 150ms ease,
      top 150ms ease,
      left 150ms ease,
      background 150ms ease;
  }

  .addon-switch.on .addon-switch-thumb {
    top: 4px;
    left: 24px;
    width: 24px;
    height: 24px;
    background: var(--nuvio-on-accent);
  }

  .addon-switch:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .addon-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 12px;
  }

  /* `NuvioIconActionButton` / `NuvioDragHandle`: a Material 3 `IconButton` (40 dp state layer in
     a 48 dp target), 24 dp icon in its tint; hover lays the tint over it at 8 %. */
  .icon-button {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 4px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    background-clip: content-box;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .icon-button:hover {
    background-color: color-mix(in srgb, currentColor 8%, transparent);
  }

  .icon-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -4px;
  }

  .icon-button.muted {
    color: var(--nuvio-text-muted);
  }

  .icon-button.accent {
    color: var(--nuvio-accent);
  }

  /* Material 3 dark `tertiary` (no override in `buildColorScheme`). */
  .icon-button.tertiary {
    color: #efb8c8;
  }

  .icon-button.error {
    color: var(--nuvio-danger);
  }

  .drag-handle {
    cursor: grab;
    touch-action: none;
  }

  .drag-handle:active {
    cursor: grabbing;
  }

  /* 12 dp, `HorizontalDivider` (1 dp `outline`), 18 dp. */
  .addon-divider {
    flex: 0 0 auto;
    height: 1px;
    margin: 12px 0 18px;
    background: var(--nuvio-border);
  }

  .addon-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  /* `NuvioInfoBadge`: `surfaceCard`, `shapes.chip`, 10 × 6 dp, labelMedium in textMuted. */
  .info-badge {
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

  /* bodyLarge, 16 dp below the badges. */
  .addon-body {
    margin: 16px 0 0;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }

  .addon-body.muted {
    color: var(--nuvio-text-muted);
  }

  .addon-body.error {
    color: var(--nuvio-danger);
  }

  /* bodyMedium in onSurfaceVariant: 16 dp below the badges, or 14 dp below the description. */
  .addon-summary {
    margin: 16px 0 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }

  .addon-summary.after-description {
    margin-top: 14px;
  }

  .addon-stale-error {
    margin: 14px 0 0;
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* bodyMedium in textSecondary, scrolling past 320 dp. */
  .consent-body {
    max-height: 320px;
    margin: 0;
    overflow-y: auto;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* A toggleable row: Material 3 `Checkbox(onCheckedChange = null)`, so no 48 dp minimum target:
     the 18 dp box with 2 dp border (onSurfaceVariant; accent with an onAccent check when checked)
     in its 2 dp padding, 8 dp, bodyMedium. */
  .consent-row {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  .consent-row span {
    flex: 1;
  }

  .consent-checkbox {
    display: grid;
    place-content: center;
    flex: 0 0 auto;
    width: 18px;
    height: 18px;
    margin: 3px;
    border: 2px solid var(--nuvio-text-muted);
    border-radius: 2px;
    appearance: none;
    background: transparent;
    cursor: pointer;
  }

  .consent-checkbox:checked {
    border-color: var(--nuvio-accent);
    background: var(--nuvio-accent);
  }

  .consent-checkbox:checked::after {
    content: "";
    width: 10px;
    height: 5px;
    margin-top: -3px;
    border-bottom: 2px solid var(--nuvio-on-accent);
    border-left: 2px solid var(--nuvio-on-accent);
    transform: rotate(-45deg);
  }

  .consent-checkbox:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
