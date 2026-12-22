<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { resetPosterStyle, setPosterStyle, type PosterCardStyle, type ThemeTokens } from "../../lib/theme";
  import { CUSTOM_POSTER_SCREENS, type CustomPosterScreen } from "../../lib/customPoster";
  import Icon from "../../lib/Icon.svelte";
  import NuvioSlider from "../../lib/settings/NuvioSlider.svelte";
  import NuvioModalBottomSheet from "../../lib/NuvioModalBottomSheet.svelte";
  import {
    DEFAULT_CARD_DEPTH_EDGE_COVERAGE,
    DEFAULT_CARD_DEPTH_EDGE_STRENGTH,
    DEFAULT_CARD_DEPTH_SHEEN_STRENGTH,
    cardDepthStyle,
    ensureCardDepthLoaded,
    resetCardDepthToDefaults,
    setCardDepthEdgeCoverage,
    setCardDepthEdgeStrength,
    setCardDepthEnabled,
    setCardDepthSheenStrength,
    setCardDepthSurfaceEnabled,
    type CardDepthSurface,
  } from "../../lib/cardDepth.svelte";
  import {
    clearCustomPosterPattern,
    customPosterEnabledScreens,
    customPosterPattern,
    ensureCustomPosterLoaded,
    setCustomPosterPattern,
    setCustomPosterScreenEnabled,
  } from "../../lib/customPosterSettings.svelte";

  // Settings → Appearance → Poster Card Style (`PosterCustomizationSettingsPage.kt`). Rendered
  // inside `SettingsView`'s `.settings-root`, which carries the shared settings styles.
  let { tokens, onTheme }: { tokens: ThemeTokens; onTheme: (next: ThemeTokens) => void } = $props();

  // `PosterCardLivePreview`: `targetHeightDp = (widthDp * 3) / 2`.
  const previewHeight = $derived(Math.trunc((tokens.posterStyle.widthDp * 3) / 2));

  const posterWidths: { labelKey: string; value: number }[] = [
    { labelKey: "settings_poster_width_compact", value: 104 },
    { labelKey: "settings_poster_width_dense", value: 112 },
    { labelKey: "settings_poster_width_standard", value: 120 },
    { labelKey: "settings_poster_width_balanced", value: 126 },
    { labelKey: "settings_poster_width_comfort", value: 134 },
    { labelKey: "settings_poster_width_large", value: 140 },
  ];

  const posterRadii: { labelKey: string; value: number }[] = [
    { labelKey: "settings_poster_radius_sharp", value: 0 },
    { labelKey: "settings_poster_radius_subtle", value: 4 },
    { labelKey: "settings_poster_radius_classic", value: 8 },
    { labelKey: "settings_poster_radius_rounded", value: 12 },
    { labelKey: "settings_poster_radius_pill", value: 16 },
  ];

  const animatedArtworkModes: { labelKey: string; value: PosterCardStyle["animatedArtworkMode"] }[] = [
    { labelKey: "settings_poster_animated_artwork_always", value: "Always" },
    { labelKey: "settings_poster_animated_artwork_on_hover", value: "OnHover" },
    { labelKey: "settings_poster_animated_artwork_off", value: "Off" },
  ];

  async function updatePoster(patch: Partial<PosterCardStyle>) {
    if (!tokens) return;
    try {
      onTheme(await setPosterStyle({ ...tokens.posterStyle, ...patch }));
    } catch (failure) {
      console.warn("poster style failed", failure);
    }
  }

  async function resetPoster() {
    try {
      onTheme(await resetPosterStyle());
    } catch (failure) {
      console.warn("poster reset failed", failure);
    }
  }

  function posterOptionLabel(options: { labelKey: string; value: number }[], value: number): string {
    const found = options.find((option) => option.value === value);
    return found ? t(found.labelKey) : t("settings_poster_custom");
  }

  function animatedArtworkLabel(mode: PosterCardStyle["animatedArtworkMode"]): string {
    const found = animatedArtworkModes.find((option) => option.value === mode);
    return found ? t(found.labelKey) : t("settings_poster_custom");
  }

  // `CustomPosterUrlRepository`: profile-scoped pattern and enabled screens.
  let editingPattern = $state("");
  let lastSavedPattern = $state<string | null>(null);
  $effect(() => {
    const current = customPosterPattern();
    if (lastSavedPattern !== current) {
      lastSavedPattern = current;
      editingPattern = current;
    }
  });
  void ensureCustomPosterLoaded();

  async function saveCustomPoster() {
    try {
      await setCustomPosterPattern(editingPattern);
    } catch (failure) {
      console.warn("custom poster save failed", failure);
    }
  }

  async function clearCustomPoster() {
    editingPattern = "";
    try {
      await clearCustomPosterPattern();
    } catch (failure) {
      console.warn("custom poster clear failed", failure);
    }
  }

  async function toggleCustomPosterScreen(screen: CustomPosterScreen, enabled: boolean) {
    try {
      await setCustomPosterScreenEnabled(screen, enabled);
    } catch (failure) {
      console.warn("custom poster screen update failed", failure);
    }
  }

  // `CardDepthStyleRepository` and `CardDepthStyleControls`.
  void ensureCardDepthLoaded();
  const depthEdgeOptions = [
    { labelKey: "settings_card_depth_edge_subtle", value: 28 },
    { labelKey: "settings_card_depth_edge_balanced", value: 42 },
    { labelKey: "settings_card_depth_edge_bold", value: 56 },
  ];
  const depthSheenOptions = [
    { labelKey: "settings_card_depth_sheen_off", value: 0 },
    { labelKey: "settings_card_depth_sheen_soft", value: 10 },
    { labelKey: "settings_card_depth_sheen_bright", value: 16 },
  ];
  const depthCoverageOptions = [
    { labelKey: "settings_card_depth_coverage_top", value: 0 },
    { labelKey: "settings_card_depth_coverage_half", value: 50 },
    { labelKey: "settings_card_depth_coverage_full", value: 100 },
  ];
  const depthSurfaces: { labelKey: string; surface: CardDepthSurface }[] = [
    { labelKey: "settings_card_depth_surface_posters", surface: "posters" },
    { labelKey: "settings_card_depth_surface_continue_watching", surface: "continue_watching" },
    { labelKey: "settings_card_depth_surface_episodes", surface: "episode_cards" },
    { labelKey: "settings_card_depth_surface_cast", surface: "cast" },
    { labelKey: "settings_card_depth_surface_trailers", surface: "trailers" },
  ];
  let fineTuneOpen = $state(false);
  let draftEdge = $state(0);
  let draftSheen = $state(0);
  let draftCoverage = $state(0);
  let padElement = $state<HTMLElement | null>(null);
  let padDragging = false;

  async function updateDepth(label: string, promise: Promise<void>) {
    try {
      await promise;
    } catch (failure) {
      console.warn(`${label} failed`, failure);
    }
  }

  function openFineTune() {
    const current = cardDepthStyle();
    draftEdge = current.edgeStrength;
    draftSheen = current.sheenStrength;
    draftCoverage = current.edgeCoverage;
    fineTuneOpen = true;
  }

  function closeFineTune() {
    void updateDepth("card depth fine tune", setCardDepthEdgeStrength(draftEdge));
    void updateDepth("card depth fine tune", setCardDepthSheenStrength(draftSheen));
    void updateDepth("card depth fine tune", setCardDepthEdgeCoverage(draftCoverage));
    fineTuneOpen = false;
  }

  function percentLabel(value: number): string {
    const tenths = Math.round(Math.max(0, Math.min(100, value)) * 10);
    return `${Math.floor(tenths / 10)}.${tenths % 10}%`;
  }

  function padValues(event: PointerEvent): [number, number] {
    const element = padElement;
    if (!element) return [0, 0];
    const rect = element.getBoundingClientRect();
    const x = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
    const y = 1 - Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height));
    return [x * 70, y * 25];
  }

  function onPadDown(event: PointerEvent) {
    padDragging = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    const [edge, sheen] = padValues(event);
    draftEdge = edge;
    draftSheen = sheen;
  }

  function onPadMove(event: PointerEvent) {
    if (!padDragging) return;
    const [edge, sheen] = padValues(event);
    draftEdge = edge;
    draftSheen = sheen;
  }

  function onPadUp(event: PointerEvent) {
    if (!padDragging) return;
    padDragging = false;
    (event.currentTarget as HTMLElement).releasePointerCapture?.(event.pointerId);
    void updateDepth("card depth edge", setCardDepthEdgeStrength(Math.round(draftEdge)));
    void updateDepth("card depth sheen", setCardDepthSheenStrength(Math.round(draftSheen)));
  }
</script>

  <section class="settings-section">
    <div class="section-head">
      <h3 class="section-label">{t("settings_poster_card_style")}</h3>
      <button type="button" class="action" onclick={resetPoster}>{t("action_reset")}</button>
    </div>
    <div class="group poster-controls">
      <p class="hint">{t("settings_poster_description")}</p>
      <span class="preview-title">{t("settings_poster_live_preview")}</span>
      <div class="poster-preview">
        <div class="poster-preview-frame">
          <div
            class="poster-preview-card"
            style={`width:${tokens.posterStyle.widthDp}px; height:${previewHeight}px; border-radius:${tokens.posterStyle.cornerRadiusDp}px`}
          ></div>
        </div>
        <div class="poster-preview-meta">
          <span>{t("settings_poster_preview_width", tokens.posterStyle.widthDp)}</span>
          <span>{t("settings_poster_preview_corner_radius", tokens.posterStyle.cornerRadiusDp)}</span>
          <span class="muted">{t("settings_poster_preview_height", previewHeight)}</span>
        </div>
      </div>
      <div class="preview-divider"></div>
      <div class="option-row">
        <span class="option-title"
          >{t(
            "settings_poster_option_with_value",
            t("settings_poster_card_width"),
            posterOptionLabel(posterWidths, tokens.posterStyle.widthDp),
          )}</span
        >
        <div class="chips">
          {#each posterWidths as option (option.value)}
            <button
              type="button"
              class="chip"
              class:selected={tokens.posterStyle.widthDp === option.value}
              onclick={() => updatePoster({ widthDp: option.value, heightDp: (option.value * 3) / 2 })}
            >
              {t(option.labelKey)}
            </button>
          {/each}
        </div>
      </div>
      <div class="option-row">
        <span class="option-title"
          >{t(
            "settings_poster_option_with_value",
            t("settings_poster_card_radius"),
            posterOptionLabel(posterRadii, tokens.posterStyle.cornerRadiusDp),
          )}</span
        >
        <div class="chips">
          {#each posterRadii as option (option.value)}
            <button
              type="button"
              class="chip"
              class:selected={tokens.posterStyle.cornerRadiusDp === option.value}
              onclick={() => updatePoster({ cornerRadiusDp: option.value })}
            >
              {t(option.labelKey)}
            </button>
          {/each}
        </div>
      </div>
      <SettingsSwitchRow
        title={t("settings_poster_landscape_mode")}
        padded={false}
        uncheckedTrack="#49454f"
        checked={tokens.posterStyle.catalogLandscapeModeEnabled}
        onchange={(checked) => updatePoster({ catalogLandscapeModeEnabled: checked })}
      />
      <SettingsSwitchRow
        title={t("settings_poster_hide_labels")}
        padded={false}
        uncheckedTrack="#49454f"
        checked={tokens.posterStyle.hideLabelsEnabled}
        onchange={(checked) => updatePoster({ hideLabelsEnabled: checked })}
      />
      <SettingsSwitchRow
        title={t("settings_poster_always_show_landscape_clearlogo")}
        padded={false}
        uncheckedTrack="#49454f"
        checked={tokens.posterStyle.alwaysShowLandscapeClearlogo}
        onchange={(checked) => updatePoster({ alwaysShowLandscapeClearlogo: checked })}
      />
      <SettingsSwitchRow
        title={t("settings_poster_show_library_badge")}
        padded={false}
        uncheckedTrack="#49454f"
        checked={tokens.posterStyle.showLibraryBadge ?? true}
        onchange={(checked) => updatePoster({ showLibraryBadge: checked })}
      />
      <div class="option-row">
        <span class="option-title"
          >{t(
            "settings_poster_option_with_value",
            t("settings_poster_animated_artwork"),
            animatedArtworkLabel(tokens.posterStyle.animatedArtworkMode),
          )}</span
        >
        <div class="chips">
          {#each animatedArtworkModes as option (option.value)}
            <button
              type="button"
              class="chip"
              class:selected={tokens.posterStyle.animatedArtworkMode === option.value}
              onclick={() => updatePoster({ animatedArtworkMode: option.value })}
            >
              {t(option.labelKey)}
            </button>
          {/each}
        </div>
      </div>
    </div>
  </section>

  <section class="settings-section">
    <div class="section-head">
      <h3 class="section-label">{t("settings_custom_poster_title")}</h3>
      {#if customPosterPattern().trim()}
        <button type="button" class="action" onclick={() => void clearCustomPoster()}>{t("settings_custom_poster_clear")}</button>
      {/if}
    </div>
    <div class="group custom-poster">
      <p class="hint">
        {t("settings_custom_poster_description")}
      </p>
      <textarea
        class="custom-poster-input"
        rows="2"
        spellcheck="false"
        autocomplete="off"
        placeholder={t("settings_custom_poster_placeholder")}
        bind:value={editingPattern}
      ></textarea>
      <div class="custom-poster-actions">
        <button
          type="button"
          class="custom-poster-save"
          disabled={editingPattern.trim() === customPosterPattern().trim()}
          onclick={() => void saveCustomPoster()}
        >
          {t("settings_custom_poster_save")}
        </button>
      </div>
      {#if customPosterPattern().trim()}
        <p class="custom-poster-status">✓ {t("settings_custom_poster_active")}</p>
        <p class="custom-poster-apply">{t("settings_custom_poster_apply_to")}</p>
        {#each CUSTOM_POSTER_SCREENS as screen (screen.key)}
          <SettingsSwitchRow
            title={screen.label}
            padded={false}
            uncheckedTrack="#49454f"
            checked={customPosterEnabledScreens().includes(screen.key)}
            onchange={(checked) => void toggleCustomPosterScreen(screen.key, checked)}
          />
        {/each}
      {/if}
    </div>
  </section>

  <section class="settings-section">
    <div class="section-head">
      <h3 class="section-label">{t("settings_card_depth_title")}</h3>
      <button
        type="button"
        class="action"
        onclick={() => void updateDepth("card depth reset", resetCardDepthToDefaults())}
      >
        {t("action_reset")}
      </button>
    </div>
    <div class="group card-depth-controls">
      <p class="hint">{t("settings_card_depth_description")}</p>
      <SettingsSwitchRow
        title={t("settings_card_depth_enabled")}
        padded={false}
        uncheckedTrack="#49454f"
        checked={cardDepthStyle().enabled}
        onchange={(checked) => void updateDepth("card depth", setCardDepthEnabled(checked))}
      />
      {#if cardDepthStyle().enabled}
        <div class="option-row">
          <span class="option-title"
            >{t(
              "settings_poster_option_with_value",
              t("settings_card_depth_edge"),
              posterOptionLabel(depthEdgeOptions, cardDepthStyle().edgeStrength),
            )}</span
          >
          <div class="chips">
            {#each depthEdgeOptions as option (option.value)}
              <button
                type="button"
                class="chip"
                class:selected={cardDepthStyle().edgeStrength === option.value}
                onclick={() =>
                  void updateDepth("card depth edge", setCardDepthEdgeStrength(option.value))}
              >
                {t(option.labelKey)}
              </button>
            {/each}
          </div>
        </div>
        <div class="option-row">
          <span class="option-title"
            >{t(
              "settings_poster_option_with_value",
              t("settings_card_depth_sheen"),
              posterOptionLabel(depthSheenOptions, cardDepthStyle().sheenStrength),
            )}</span
          >
          <div class="chips">
            {#each depthSheenOptions as option (option.value)}
              <button
                type="button"
                class="chip"
                class:selected={cardDepthStyle().sheenStrength === option.value}
                onclick={() =>
                  void updateDepth("card depth sheen", setCardDepthSheenStrength(option.value))}
              >
                {t(option.labelKey)}
              </button>
            {/each}
          </div>
        </div>
        <div class="option-row">
          <span class="option-title"
            >{t(
              "settings_poster_option_with_value",
              t("settings_card_depth_edge_coverage"),
              posterOptionLabel(depthCoverageOptions, cardDepthStyle().edgeCoverage),
            )}</span
          >
          <div class="chips">
            {#each depthCoverageOptions as option (option.value)}
              <button
                type="button"
                class="chip"
                class:selected={cardDepthStyle().edgeCoverage === option.value}
                onclick={() =>
                  void updateDepth("card depth coverage", setCardDepthEdgeCoverage(option.value))}
              >
                {t(option.labelKey)}
              </button>
            {/each}
          </div>
        </div>
        <button type="button" class="card-depth-fine-tune" onclick={openFineTune}>
          <span>{t("settings_card_depth_fine_tune")}</span>
          <span class="fine-tune-icon"><Icon name="tune" size={24} /></span>
        </button>
        <p class="custom-poster-apply">{t("settings_card_depth_apply_to")}</p>
        {#each depthSurfaces as row (row.surface)}
          <SettingsSwitchRow
            title={t(row.labelKey)}
            padded={false}
            uncheckedTrack="#49454f"
            checked={cardDepthStyle()[
              row.surface === "posters"
                ? "postersEnabled"
                : row.surface === "continue_watching"
                  ? "continueWatchingEnabled"
                  : row.surface === "episode_cards"
                    ? "episodeCardsEnabled"
                    : row.surface === "cast"
                      ? "castEnabled"
                      : "trailersEnabled"
            ]}
            onchange={(checked) =>
              void updateDepth(
                "card depth surface",
                setCardDepthSurfaceEnabled(row.surface, checked),
              )}
          />
        {/each}
      {/if}
    </div>
  </section>

{#if fineTuneOpen}
  <NuvioModalBottomSheet label={t("settings_card_depth_fine_tune_title")} onDismissRequest={closeFineTune}>
    <div class="depth-sheet">
      <div class="depth-sheet-head">
        <h3>{t("settings_card_depth_fine_tune_title")}</h3>
        <button
          type="button"
          class="action"
          onclick={() => {
            draftEdge = DEFAULT_CARD_DEPTH_EDGE_STRENGTH;
            draftSheen = DEFAULT_CARD_DEPTH_SHEEN_STRENGTH;
            draftCoverage = DEFAULT_CARD_DEPTH_EDGE_COVERAGE;
            void updateDepth("card depth fine tune", setCardDepthEdgeStrength(draftEdge));
            void updateDepth("card depth fine tune", setCardDepthSheenStrength(draftSheen));
            void updateDepth("card depth fine tune", setCardDepthEdgeCoverage(draftCoverage));
          }}
        >
          {t("action_reset")}
        </button>
      </div>
      <p class="depth-hint">
        {t("settings_card_depth_fine_tune_hint")}
      </p>
      <div
        class="depth-preview card-depth"
        style={`--depth-edge:${draftEdge / 100};--depth-sheen:${draftSheen / 100};--depth-coverage:${draftCoverage / 100}`}
      >
        <p class="depth-preview-meta">{t("settings_card_depth_preview_meta")}</p>
        <p class="depth-preview-title">{t("settings_card_depth_preview_title")}</p>
      </div>
      <div class="depth-labels">
        <span>{t("settings_card_depth_edge_value")}: {percentLabel(draftEdge)}</span>
        <span>{t("settings_card_depth_sheen_value")}: {percentLabel(draftSheen)}</span>
      </div>
      <div
        class="depth-pad"
        data-drag-scroll-ignore
        role="application"
        aria-label="Edge glow and sheen pad"
        bind:this={padElement}
        style={`--depth-edge:${draftEdge / 100};--depth-sheen:${draftSheen / 100};--depth-coverage:${draftCoverage / 100}`}
        onpointerdown={onPadDown}
        onpointermove={onPadMove}
        onpointerup={onPadUp}
        onpointercancel={onPadUp}
      >
        <span class="depth-pad-axis-x">{t("settings_card_depth_pad_edge_axis")}</span>
        <span class="depth-pad-axis-y">{t("settings_card_depth_pad_sheen_axis")}</span>
        <span
          class="depth-pad-thumb"
          style={`left:${Math.max(0, Math.min(1, draftEdge / 70)) * 100}%;top:${(1 - Math.max(0, Math.min(1, draftSheen / 25))) * 100}%`}
        ></span>
      </div>
      <div class="depth-coverage-label">{t("settings_card_depth_coverage_value")}: {percentLabel(draftCoverage)}</div>
      <NuvioSlider
        value={draftCoverage}
        min={0}
        max={100}
        step={1}
        label={t("settings_card_depth_edge_coverage")}
        oninput={(value) => (draftCoverage = value)}
        onchange={() =>
          void updateDepth("card depth coverage", setCardDepthEdgeCoverage(Math.round(draftCoverage)))}
      />
    </div>
  </NuvioModalBottomSheet>
{/if}

<style>
  .custom-poster {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px;
  }

  .custom-poster-input {
    box-sizing: border-box;
    width: 100%;
    min-height: 56px;
    resize: vertical;
    padding: 12px 16px;
    border: 1px solid rgb(73 69 79 / 42%);
    border-radius: 4px;
    background: var(--nuvio-surface);
    color: var(--nuvio-text);
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    outline: none;
  }

  .custom-poster-input:focus {
    border: 2px solid color-mix(in srgb, var(--nuvio-accent) 75%, transparent);
    padding: 11px 15px;
  }

  .custom-poster-input::placeholder {
    color: var(--nuvio-text-muted);
  }

  .custom-poster-actions {
    display: flex;
    gap: 8px;
  }

  .custom-poster-save {
    border: 0;
    border-radius: 999px;
    padding: 10px 20px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent, #111);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .custom-poster-save:disabled {
    opacity: 0.38;
    cursor: default;
  }

  .custom-poster-status {
    margin: 0;
    color: var(--nuvio-accent);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
  }

  .custom-poster-apply {
    margin: 8px 0 0;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .card-depth-controls {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px;
  }

  .card-depth-fine-tune {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    border: 0;
    border-radius: 10px;
    padding: 10px 0;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .fine-tune-icon {
    color: var(--nuvio-accent);
  }

  .depth-sheet {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 0 20px 32px;
  }

  .depth-sheet-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .depth-sheet-head h3 {
    margin: 0;
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .depth-hint {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .depth-preview {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 4px;
    aspect-ratio: 16 / 9;
    width: 100%;
    padding: 14px;
    overflow: hidden;
    border-radius: 14px;
    background: linear-gradient(135deg, #33415c, #232d42 55%, #141a28);
    box-sizing: border-box;
  }

  .depth-preview-meta {
    margin: 0;
    color: rgb(255 255 255 / 78%);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    position: relative;
    z-index: 1;
  }

  .depth-preview-title {
    margin: 0;
    color: #fff;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 800;
    position: relative;
    z-index: 1;
  }

  .depth-labels {
    display: flex;
    justify-content: space-between;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .depth-pad {
    position: relative;
    height: 200px;
    border-radius: 16px;
    border: 1px solid rgb(73 69 79 / 45%);
    background:
      linear-gradient(to right, rgb(255 255 255 / 12%) 1px, transparent 1px) 0 0 / 25% 100%,
      linear-gradient(to bottom, rgb(255 255 255 / 12%) 1px, transparent 1px) 0 0 / 100% 25%,
      color-mix(in srgb, var(--nuvio-surface) 80%, transparent);
    touch-action: none;
    cursor: crosshair;
  }

  .depth-pad-axis-x,
  .depth-pad-axis-y {
    position: absolute;
    color: var(--nuvio-text-muted);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    pointer-events: none;
  }

  .depth-pad-axis-x {
    right: 10px;
    bottom: 6px;
  }

  .depth-pad-axis-y {
    left: 10px;
    top: 6px;
  }

  .depth-pad-thumb {
    position: absolute;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--nuvio-accent);
    box-shadow: 0 0 0 8px color-mix(in srgb, var(--nuvio-accent) 25%, transparent), inset 0 0 0 4px #fff;
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .depth-coverage-label {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }
</style>
