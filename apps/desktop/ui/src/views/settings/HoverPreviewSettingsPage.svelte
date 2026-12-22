<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";

  import MaterialSlider from "../../lib/settings/MaterialSlider.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { setPosterStyle, type PosterCardStyle, type ThemeTokens } from "../../lib/theme";

  // Settings → Appearance → Hover Preview (`HoverPreviewSettingsPage.kt`, `isTablet = true`):
  // the Behavior group (enable switch, open delay slider) and, as desktop plays trailers in the
  // app (`TrailerPlaybackMode.IN_APP`), the Trailer group.
  let { tokens, onTheme }: { tokens: ThemeTokens; onTheme: (next: ThemeTokens) => void } = $props();

  const MIN_DELAY = 500;
  const MAX_DELAY = 5_000;
  const DELAY_STEP = 500;
  const MIN_TRAILER_START = 0;
  const MAX_TRAILER_START = 5;
  const TRAILER_START_STEP = 1;

  const style = $derived(tokens.posterStyle);

  // `remember(delayMillis) { mutableFloatStateOf(...) }`: the dragged value until it is stored.
  let delayValue = $state(0);
  let trailerStartValue = $state(0);
  $effect.pre(() => {
    delayValue = style.hoverPreviewOpenDelayMillis;
  });
  $effect.pre(() => {
    trailerStartValue = style.hoverPreviewTrailerStartSeconds;
  });

  const delaySeconds = $derived(
    delayValue % 1_000 === 0
      ? String(delayValue / 1_000)
      : `${Math.trunc(delayValue / 1_000)}.${Math.trunc((delayValue % 1_000) / 100)}`,
  );

  async function update(patch: Partial<PosterCardStyle>) {
    try {
      onTheme(await setPosterStyle({ ...tokens.posterStyle, ...patch }));
    } catch (failure) {
      console.warn("hover preview settings failed", failure);
    }
  }
</script>

<section class="settings-section">
  <h3 class="section-label">{t("settings_hover_preview_section_behavior")}</h3>
  <div class="group">
    <SettingsSwitchRow
      title={t("settings_hover_preview_enabled")}
      description={t("settings_hover_preview_enabled_description")}
      checked={style.hoverPreviewEnabled}
      onchange={(checked) => update({ hoverPreviewEnabled: checked })}
    />
    <div class="divider"></div>
    <div class="slider-row" class:dimmed={!style.hoverPreviewEnabled}>
      <div class="slider-head">
        <span class="slider-title">{t("settings_hover_preview_delay")}</span>
        <span class="value-box">{delaySeconds} s</span>
      </div>
      <span class="slider-desc">{t("settings_hover_preview_delay_description")}</span>
      <MaterialSlider
        value={delayValue}
        min={MIN_DELAY}
        max={MAX_DELAY}
        step={DELAY_STEP}
        enabled={style.hoverPreviewEnabled}
        label={t("settings_hover_preview_delay")}
        oninput={(next) => (delayValue = next)}
        onchange={() => update({ hoverPreviewOpenDelayMillis: Math.round(delayValue) })}
      />
    </div>
  </div>
</section>

{#if APP_FEATURE_POLICY.trailerPlaybackMode === "IN_APP"}
<section class="settings-section">
  <h3 class="section-label">{t("settings_hover_preview_section_trailer")}</h3>
  <div class="group">
    <SettingsSwitchRow
      title={t("settings_hover_preview_trailer_enabled")}
      description={t("settings_hover_preview_trailer_enabled_description")}
      checked={style.hoverPreviewTrailerEnabled}
      enabled={style.hoverPreviewEnabled}
      onchange={(checked) => update({ hoverPreviewTrailerEnabled: checked })}
    />
    <div class="divider"></div>
    <SettingsSwitchRow
      title={t("settings_hover_preview_trailer_sound_enabled")}
      description={t("settings_hover_preview_trailer_sound_enabled_description")}
      checked={style.hoverPreviewTrailerSoundEnabled}
      enabled={style.hoverPreviewEnabled && style.hoverPreviewTrailerEnabled}
      onchange={(checked) => update({ hoverPreviewTrailerSoundEnabled: checked })}
    />
    <div class="divider"></div>
    <div class="slider-row" class:dimmed={!(style.hoverPreviewEnabled && style.hoverPreviewTrailerEnabled)}>
      <div class="slider-head">
        <span class="slider-title">{t("settings_hover_preview_trailer_start_time")}</span>
        <span class="value-box">{Math.round(trailerStartValue)} s</span>
      </div>
      <span class="slider-desc">{t("settings_hover_preview_trailer_start_time_description")}</span>
      <MaterialSlider
        value={trailerStartValue}
        min={MIN_TRAILER_START}
        max={MAX_TRAILER_START}
        step={TRAILER_START_STEP}
        enabled={style.hoverPreviewEnabled && style.hoverPreviewTrailerEnabled}
        label={t("settings_hover_preview_trailer_start_time")}
        oninput={(next) => (trailerStartValue = next)}
        onchange={() => update({ hoverPreviewTrailerStartSeconds: Math.round(trailerStartValue) })}
      />
    </div>
    <div class="divider"></div>
    <SettingsSwitchRow
      title={t("settings_home_hero_trailer_enabled")}
      description={t("settings_home_hero_trailer_enabled_description")}
      checked={style.homeHeroTrailerEnabled}
      onchange={(checked) => update({ homeHeroTrailerEnabled: checked })}
    />
  </div>
</section>
{/if}

<style>
  /* 20 dp × 14 dp padding, 8 dp apart, `alpha(0.55)` while disabled. */
  .slider-row {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 20px;
  }

  .slider-row.dimmed {
    opacity: 0.55;
  }

  .slider-head {
    display: flex;
    align-items: center;
  }

  /* `bodyLarge` (15 / 22) Medium, onSurface. */
  .slider-title {
    flex: 1;
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* `ValueBox`: bodyMedium SemiBold in primary. */
  .value-box {
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
  }

  /* `bodyMedium`, onSurfaceVariant. */
  .slider-desc {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
</style>
