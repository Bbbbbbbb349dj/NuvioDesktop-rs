<script lang="ts">
  import { localizeMessage, t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import Icon from "../../lib/Icon.svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    imageUrl,
    streamBadgeRulesDelete,
    streamBadgeRulesImport,
    streamBadgeRulesSetActive,
    streamBadgeSettingsGet,
    streamBadgeSettingsSet,
    type StreamBadgeFilter,
    type StreamBadgeImport,
    type StreamBadgePlacement,
    type StreamBadgePreferences,
    type StreamBadgeRules,
    type StreamBadgeSettings,
  } from "../../lib/api";

  // Settings → Look → Layout → Streams (`StreamsSettingsPage.kt` at `3bc13a527`). The port
  // always uses the tablet shell (`maxWidth >= 960 dp`), so the equivalent call is
  // `streamsSettingsContent(isTablet = true)`: DISPLAY shows only Addon logo (the Background row
  // and its dialog are `!isTablet` only, and `TabletStreamsLayout` never reads backgroundMode).
  const STREAM_BADGE_IMPORT_LIMIT = 3;

  let settings = $state<StreamBadgeSettings | null>(null);
  let badgeUrlsOpen = $state(false);
  let placementOpen = $state(false);
  let playerBadgesOpen = $state(false);


  const rules = $derived(normalizeRules(settings?.rules ?? { imports: [] }));
  const hasImport = $derived(rules.imports.length > 0);
  const placementLabel = $derived(
    settings?.badgePlacement === "TOP"
      ? t("settings_stream_badge_position_top")
      : t("settings_stream_badge_position_bottom"),
  );
  const selectedPlayerSource = $derived(
    rules.imports.find((entry) => entry.sourceUrl.toLowerCase() === (settings?.playerBadgeSource ?? "").toLowerCase())
      ?.sourceUrl ?? "",
  );
  const playerBadgesLabel = $derived(selectedPlayerSource || t("settings_stream_player_badges_same"));

  onCloudChange(["settings"], () => void load());

  onMount(() => {
    void load();
  });

  async function load() {
    try {
      settings = await streamBadgeSettingsGet();
    } catch (failure) {
      console.warn("stream badge settings failed", failure);
    }
  }

  function preferences(current: StreamBadgeSettings): StreamBadgePreferences {
    return {
      showFileSizeBadges: current.showFileSizeBadges,
      showAddonLogo: current.showAddonLogo,
      showInPlayer: current.showInPlayer,
      playerBadgeSource: current.playerBadgeSource,
      badgePlacement: current.badgePlacement,
      backgroundMode: current.backgroundMode,
    };
  }

  async function update(patch: Partial<StreamBadgePreferences>) {
    if (!settings) return;
    try {
      settings = await streamBadgeSettingsSet({ ...preferences(settings), ...patch });
    } catch (failure) {
      console.warn("stream badge settings save failed", failure);
    }
  }

  /** `StreamBadgeRules.normalized`. */
  function normalizeRules(value: StreamBadgeRules): StreamBadgeRules {
    const normalized: StreamBadgeImport[] = [];
    for (const entry of value.imports ?? []) {
      const sourceUrl = (entry.sourceUrl ?? "").trim();
      const filters = entry.filters ?? [];
      if (!sourceUrl || filters.length === 0) continue;
      const normalizedImport: StreamBadgeImport = { ...entry, sourceUrl };
      const index = normalized.findIndex((existing) => existing.sourceUrl.toLowerCase() === sourceUrl.toLowerCase());
      if (index >= 0) normalized[index] = normalizedImport;
      else if (normalized.length < STREAM_BADGE_IMPORT_LIMIT) normalized.push(normalizedImport);
    }
    if (normalized.length === 0) return { imports: [] };
    const active = Math.max(
      0,
      normalized.findIndex((entry) => entry.isActive),
    );
    return {
      imports: normalized.map((entry, index) => ({ ...entry, isActive: index === active })),
    };
  }

  function badgeColor(value: string): string | null {
    const hex = value.trim().replace(/^#/, "");
    if (!/^[0-9a-fA-F]+$/.test(hex)) return null;
    if (hex.length === 6) return `#${hex}`;
    if (hex.length === 8) return `#${hex.slice(2)}${hex.slice(0, 2)}`;
    return null;
  }

  function enabledFilterCount(entry: StreamBadgeImport): number {
    return entry.filters.filter((filter) => filter.isEnabled).length;
  }

  function badgeRulesPreview(): string {
    if (!hasImport) return t("settings_fusion_badges_empty");
    const active = rules.imports.find((entry) => entry.isActive);
    const activeBadges = active ? enabledFilterCount(active) : 0;
    return t("settings_fusion_badges_summary", rules.imports.length, STREAM_BADGE_IMPORT_LIMIT, activeBadges);
  }

  // Badge URL manager dialog state.
  let draftUrl = $state("");
  let errorMessage = $state<string | null>(null);
  let isImporting = $state(false);
  let previewImport = $state<StreamBadgeImport | null>(null);

  function openBadgeUrls() {
    draftUrl = "";
    errorMessage = null;
    isImporting = false;
    previewImport = null;
    badgeUrlsOpen = true;
  }

  async function importBadgeUrl() {
    if (!settings || isImporting) return;
    isImporting = true;
    errorMessage = null;
    try {
      const next = await streamBadgeRulesImport(draftUrl);
      settings = { ...settings, rules: next };
      draftUrl = "";
    } catch (failure) {
      errorMessage = localizeMessage(String(failure));
    } finally {
      isImporting = false;
    }
  }

  async function activateBadgeUrl(sourceUrl: string) {
    if (!settings || isImporting) return;
    try {
      const next = await streamBadgeRulesSetActive(sourceUrl);
      settings = { ...settings, rules: next };
    } catch (failure) {
      errorMessage = localizeMessage(String(failure));
    }
  }

  async function deleteBadgeUrl(sourceUrl: string) {
    if (!settings || isImporting) return;
    try {
      const next = await streamBadgeRulesDelete(sourceUrl);
      settings = { ...settings, rules: next };
      if (previewImport?.sourceUrl.toLowerCase() === sourceUrl.toLowerCase()) previewImport = null;
    } catch (failure) {
      errorMessage = localizeMessage(String(failure));
    }
  }

  type PreviewSection = { id: string; title: string; filters: StreamBadgeFilter[] };

  /** `badgePreviewSections`. */
  function previewSections(entry: StreamBadgeImport): PreviewSection[] {
    const filters = entry.filters.filter((filter) => filter.imageURL.trim() !== "");
    if (filters.length === 0) return [];
    const sections: PreviewSection[] = [];
    const usedGroupIds = new Set<string>();
    entry.groups.forEach((group, index) => {
      const groupFilters = filters.filter((filter) => filter.groupId === group.id);
      if (groupFilters.length > 0) {
        usedGroupIds.add(group.id);
        sections.push({
          id: group.id || `group-${index}`,
          title: group.name.trim() ? group.name : t("settings_fusion_badge_group_title", index + 1),
          filters: groupFilters,
        });
      }
    });
    const ungrouped = filters.filter((filter) => !usedGroupIds.has(filter.groupId));
    if (ungrouped.length > 0) {
      sections.push({ id: "other", title: t("settings_fusion_badge_other_group_title"), filters: ungrouped });
    }
    return sections;
  }

  const placementOptions: { value: StreamBadgePlacement; labelKey: string }[] = [
    { value: "TOP", labelKey: "settings_stream_badge_position_top" },
    { value: "BOTTOM", labelKey: "settings_stream_badge_position_bottom" },
  ];
</script>

{#if settings}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_stream_badges_section")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_stream_size_badges_title")}
        description={t("settings_stream_size_badges_description")}
        checked={settings.showFileSizeBadges}
        onchange={(checked) => void update({ showFileSizeBadges: checked })}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_stream_badge_position_title")}
        description={placementLabel}
        onclick={() => (placementOpen = true)}
      />
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_stream_badge_urls_title")}
        description={badgeRulesPreview()}
        onclick={openBadgeUrls}
      />
      <div class="divider"></div>
      <SettingsSwitchRow
        title={t("settings_stream_badges_in_player_title")}
        description={t("settings_stream_badges_in_player_description")}
        checked={settings.showInPlayer}
        enabled={hasImport}
        onchange={(checked) => void update({ showInPlayer: checked })}
      />
      {#if settings.showInPlayer && hasImport}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_stream_player_badges_title")}
          description={playerBadgesLabel}
          onclick={() => (playerBadgesOpen = true)}
        />
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <h3 class="section-label">{t("settings_stream_display_section")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_stream_addon_logo_title")}
        description={t("settings_stream_addon_logo_description")}
        checked={settings.showAddonLogo}
        onchange={(checked) => void update({ showAddonLogo: checked })}
      />
    </div>
  </section>

  {#if badgeUrlsOpen}
    <DialogSurface title={t("settings_stream_badge_urls_title")} onDismissRequest={() => (badgeUrlsOpen = false)}>
      <p class="dialog-copy">
        {t("settings_stream_badge_urls_description", STREAM_BADGE_IMPORT_LIMIT)}
      </p>
      <div class="url-field">
        <textarea
          aria-label={t("settings_fusion_badge_url_label")}
          placeholder={t("settings_fusion_badge_url_label")}
          rows="2"
          disabled={isImporting}
          bind:value={draftUrl}
          oninput={() => (errorMessage = null)}
        ></textarea>
      </div>
      <div class="import-row">
        <span class="imported-count">{t("settings_fusion_badge_urls_imported", rules.imports.length, STREAM_BADGE_IMPORT_LIMIT)}</span>
        <DialogButton
          text={t("action_import")}
          style="primary"
          enabled={draftUrl.trim() !== "" && !isImporting}
          loading={isImporting}
          onclick={() => void importBadgeUrl()}
        />
      </div>
      {#if errorMessage}
        <p class="error-text">{errorMessage}</p>
      {/if}

      {#if rules.imports.length === 0}
        <p class="muted-text">{t("settings_fusion_badges_empty")}</p>
      {:else}
        <div class="url-list">
          {#each rules.imports as entry (entry.sourceUrl)}
            <div class="url-card" class:active={entry.isActive}>
              <div class="url-card-top">
                {#if rules.imports.length > 1}
                  <button
                    type="button"
                    class="radio-row"
                    role="radio"
                    aria-checked={entry.isActive}
                    aria-label={entry.sourceUrl}
                    disabled={isImporting}
                    onclick={() => void activateBadgeUrl(entry.sourceUrl)}
                  >
                    <span class="radio" class:selected={entry.isActive}></span>
                  </button>
                {/if}
                <span class="url-text">{entry.sourceUrl}</span>
              </div>
              <div class="url-card-bottom">
                <span class="status-summary">
                  {t(
                    "settings_fusion_badge_url_status_summary",
                    entry.isActive
                      ? t("settings_fusion_badge_url_active")
                      : t("settings_fusion_badge_url_inactive"),
                    enabledFilterCount(entry),
                    entry.groups.length,
                  )}
                </span>
                <button
                  type="button"
                  class="text-button"
                  disabled={isImporting}
                  onclick={() => (previewImport = entry)}
                >
                  <Icon name="visibility" size={18} />
                  <span>{t("settings_fusion_badge_preview_action")}</span>
                </button>
                <button
                  type="button"
                  class="icon-button"
                  aria-label={t("action_delete")}
                  title={t("action_delete")}
                  disabled={isImporting}
                  onclick={() => void deleteBadgeUrl(entry.sourceUrl)}
                >
                  <Icon name="delete" size={20} />
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
      <DialogButtons>
        <DialogButton
          text={t("action_cancel")}
          enabled={!isImporting}
          onclick={() => (badgeUrlsOpen = false)}
        />
      </DialogButtons>
    </DialogSurface>
  {/if}

  {#if previewImport}
    {@const sections = previewSections(previewImport)}
    {@const badgeCount = sections.reduce((count, section) => count + section.filters.length, 0)}
    <DialogSurface title={t("settings_fusion_badge_preview_title")} onDismissRequest={() => (previewImport = null)}>
      <p class="dialog-copy dialog-copy-secondary">{previewImport.sourceUrl}</p>
      <p class="muted-text">{t("settings_fusion_badge_preview_count", badgeCount)}</p>
      {#if sections.length === 0}
        <p class="muted-text">{t("settings_fusion_badge_preview_empty")}</p>
      {:else}
        <div class="preview-list">
          {#each sections as section (section.id)}
            <div class="preview-section">
              <p class="preview-title">{section.title}</p>
              <div class="chip-flow">
                {#each section.filters as filter (filter.id || filter.name)}
                  {@const fill = filter.tagStyle.toLowerCase() === "filled" ? badgeColor(filter.tagColor) : null}
                  {@const outline = badgeColor(filter.borderColor)}
                  <span
                    class="badge-chip"
                    style:background={fill ?? "transparent"}
                    style:box-shadow={outline ? `inset 0 0 0 1px ${outline}` : "none"}
                  >
                    <img src={imageUrl(filter.imageURL, "streamBadge")} alt={filter.name} loading="lazy" />
                  </span>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      {/if}
      <DialogButtons>
        <DialogButton text={t("action_close")} onclick={() => (previewImport = null)} />
      </DialogButtons>
    </DialogSurface>
  {/if}

  {#if placementOpen}
    <DialogSurface title={t("settings_stream_badge_position_dialog_title")} onDismissRequest={() => (placementOpen = false)}>
      <p class="dialog-copy">{t("settings_stream_badge_position_dialog_description")}</p>
      {#each placementOptions as option (option.value)}
        <button
          type="button"
          class="radio-option"
          role="radio"
          aria-checked={settings.badgePlacement === option.value}
          onclick={() => {
            placementOpen = false;
            void update({ badgePlacement: option.value });
          }}
        >
          <span class="radio" class:selected={settings.badgePlacement === option.value}></span>
          <span>{t(option.labelKey)}</span>
        </button>
      {/each}
      <DialogButtons>
        <DialogButton text={t("action_cancel")} onclick={() => (placementOpen = false)} />
      </DialogButtons>
    </DialogSurface>
  {/if}



  {#if playerBadgesOpen}
    <DialogSurface
      title={t("settings_stream_player_badges_title")}
      message={t("settings_stream_player_badges_description")}
      onDismissRequest={() => (playerBadgesOpen = false)}
    >
      <div class="options">
        <DialogOption
          text={t("settings_stream_player_badges_same")}
          selected={selectedPlayerSource === ""}
          onclick={() => {
            playerBadgesOpen = false;
            void update({ playerBadgeSource: "" });
          }}
        />
        {#each rules.imports as entry (entry.sourceUrl)}
          <DialogOption
            text={entry.sourceUrl}
            selected={entry.sourceUrl === selectedPlayerSource}
            onclick={() => {
              playerBadgesOpen = false;
              void update({ playerBadgeSource: entry.sourceUrl });
            }}
          />
        {/each}
      </div>
      <DialogButtons>
        <DialogButton text={t("action_cancel")} onclick={() => (playerBadgesOpen = false)} />
      </DialogButtons>
    </DialogSurface>
  {/if}
{/if}

<style>
  .dialog-copy {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .dialog-copy-secondary {
    overflow: hidden;
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    word-break: break-all;
  }

  .muted-text {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .error-text {
    margin: 0;
    color: var(--nuvio-danger, #ff6b6b);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .url-field textarea {
    box-sizing: border-box;
    width: 100%;
    min-height: 64px;
    max-height: 112px;
    padding: 12px 14px;
    resize: vertical;
    border: 1px solid color-mix(in srgb, var(--nuvio-text) 28%, transparent);
    border-radius: 8px;
    background: var(--nuvio-surface);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .url-field textarea:focus {
    outline: none;
    border-color: var(--nuvio-accent);
  }

  .url-field textarea:disabled {
    opacity: 0.5;
  }

  .import-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .imported-count {
    flex: 1;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .url-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 300px;
    overflow-y: auto;
  }

  .url-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: 12px;
    background: var(--nuvio-surface-card, rgb(245 247 248 / 5%));
  }

  .url-card.active {
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
  }

  .url-card-top,
  .url-card-bottom {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .url-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    word-break: break-all;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .status-summary {
    flex: 1;
    min-width: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .radio-row {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border: 0;
    background: transparent;
    cursor: pointer;
  }

  .radio {
    display: inline-block;
    box-sizing: border-box;
    width: 18px;
    height: 18px;
    border: 2px solid var(--nuvio-text-secondary);
    border-radius: 50%;
  }

  .radio.selected {
    border-color: var(--nuvio-accent);
    background: radial-gradient(circle, var(--nuvio-accent) 0 45%, transparent 50%);
  }

  .radio-option {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 8px 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }

  .text-button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 8px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .text-button:hover,
  :root:not([data-nav-active="true"]) .icon-button:hover {
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }

  .icon-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 8px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .text-button:disabled,
  .icon-button:disabled,
  .radio-row:disabled {
    opacity: 0.38;
    cursor: default;
  }

  .preview-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-height: 460px;
    overflow-y: auto;
  }

  .preview-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .preview-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .chip-flow {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  /* `StreamBadgeChipSize.PREVIEW`: 24 dp tall, 18 dp image, 38–112 dp wide, 4 × 3 dp padding. */
  .badge-chip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    height: 24px;
    min-width: 38px;
    max-width: 112px;
    padding: 3px 4px;
    border-radius: 6px;
  }

  .badge-chip img {
    height: 18px;
    max-width: 104px;
    object-fit: contain;
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 420px;
    overflow-y: auto;
  }
</style>
