<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../lib/Icon.svelte";
  import DialogButton from "../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../lib/dialog/DialogButtons.svelte";
  import DialogOption from "../../lib/dialog/DialogOption.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSliderRow from "../../lib/settings/SettingsSliderRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import StyledSubtitleText from "../../lib/settings/StyledSubtitleText.svelte";
  import {
    BUILT_IN_SUBTITLE_FONTS,
    SUBTITLE_COLOR_OPTIONS,
    SUBTITLE_FONT_SIZE_RANGE,
    SUBTITLE_OUTLINE_WIDTH_RANGE,
    colorAlpha,
    cssColor,
    subtitleColorLabel,
    subtitleFontFamily,
    subtitleFontImport,
    subtitleFontLabel,
    subtitleFontRemove,
    subtitleFontsList,
    subtitleRenderingGet,
    subtitleStyleSet,
    subtitleUseLibassSet,
    withAlpha,
    type SubtitleFontEntry,
    type SubtitleRenderingSettings,
    type SubtitleStyleState,
  } from "../../lib/subtitleStyle";

  // "Subtitle rendering" of Settings → Playback → Subtitles (`PlaybackSubtitleSettings.kt:133-180`):
  // `SubtitleAppearanceSettings` on the shared subtitle style (`setSubtitleStyle`), then the
  // libass switch while the synced Android engine is not libmpv (the render mode and scale rows
  // are not shown on desktop). Disabled while the external player is on.
  let { externalPlayer }: { externalPlayer: boolean } = $props();

  let settings = $state<SubtitleRenderingSettings | null>(null);
  let fonts = $state<SubtitleFontEntry[]>([]);
  let showFonts = $state(false);
  let importFailed = $state(false);
  let colorTarget = $state<"text" | "background" | "outline" | null>(null);
  let fontFamilies = $state<Record<string, string>>({});
  // Slider drags send several saves; only the answer to the latest one is applied.
  let revision = 0;

  const enabled = $derived(!externalPlayer);
  const style = $derived(settings?.style ?? null);

  onMount(() => {
    void (async () => {
      try {
        [settings, fonts] = await Promise.all([subtitleRenderingGet(), subtitleFontsList()]);
      } catch (failure) {
        console.warn("subtitle rendering settings failed", failure);
      }
    })();
  });

  // "Aa" in each font of the picker.
  $effect(() => {
    if (!showFonts) return;
    for (const id of [...BUILT_IN_SUBTITLE_FONTS, ...fonts.map((font) => font.id)]) {
      if (fontFamilies[id]) continue;
      void subtitleFontFamily(id).then((family) => {
        fontFamilies = { ...fontFamilies, [id]: family };
      });
    }
  });

  async function update(next: SubtitleStyleState) {
    if (!settings) return;
    const current = ++revision;
    settings = { ...settings, style: next };
    try {
      const saved = await subtitleStyleSet(next);
      if (current === revision) settings = saved;
    } catch (failure) {
      console.warn("subtitle style update failed", failure);
    }
  }

  function updateAppearance(change: Partial<SubtitleStyleState["appearance"]>) {
    if (!style) return;
    void update({ ...style, appearance: { ...style.appearance, ...change } });
  }

  async function setUseLibass(enabledValue: boolean) {
    const current = ++revision;
    try {
      const saved = await subtitleUseLibassSet(enabledValue);
      if (current === revision) settings = saved;
    } catch (failure) {
      console.warn("libass setting update failed", failure);
    }
  }

  async function refreshFonts() {
    try {
      fonts = await subtitleFontsList();
    } catch (failure) {
      console.warn("subtitle fonts failed", failure);
    }
  }

  // `rememberSubtitleFontImporter`: a new font is selected; a failure shows the import error.
  async function importFont() {
    try {
      const id = await subtitleFontImport();
      importFailed = false;
      if (id) {
        await refreshFonts();
        updateAppearance({ fontId: id });
      }
    } catch (failure) {
      console.warn("subtitle font import failed", failure);
      importFailed = true;
    }
  }

  async function removeFont(font: SubtitleFontEntry) {
    try {
      await subtitleFontRemove(font.id);
    } catch (failure) {
      console.warn("subtitle font removal failed", failure);
    }
    await refreshFonts();
    if (style?.appearance.fontId === font.id) updateAppearance({ fontId: "default" });
  }

  // `resetAppearance()`: the subtitle flags stay with the rows above.
  function resetAppearance() {
    void update({
      textColor: "#FFFFFFFF",
      backgroundColor: "#00000000",
      outlineColor: "#FF000000",
      outlineEnabled: true,
      outlineWidth: 2,
      bold: false,
      fontSizeSp: 18,
      bottomOffset: 20,
      appearance: {
        fontId: "default",
        backgroundRadius: 0,
        shadowEnabled: false,
        shadowOpacity: 75,
        shadowSize: 2,
        customizeAss: false,
      },
    });
  }

  const colorTitle = $derived(
    colorTarget === "background"
      ? t("settings_playback_subtitle_background_color")
      : colorTarget === "outline"
        ? t("settings_playback_subtitle_outline_color")
        : t("settings_playback_subtitle_text_color"),
  );
  const colorCurrent = $derived(
    !style
      ? "#FFFFFFFF"
      : colorTarget === "background"
        ? style.backgroundColor
        : colorTarget === "outline"
          ? style.outlineColor
          : style.textColor,
  );

  function selectColor(option: string) {
    if (!style || !colorTarget) return;
    const selected = withAlpha(option, colorAlpha(colorCurrent));
    if (colorTarget === "background") void update({ ...style, backgroundColor: selected });
    else if (colorTarget === "outline") void update({ ...style, outlineColor: selected });
    else void update({ ...style, textColor: selected });
    colorTarget = null;
  }

  const percent = (value: number) => `${value}%`;
  const plain = (value: number) => String(value);
</script>

{#if settings && style}
  <section class="settings-section">
    <h3 class="section-label">{t("settings_playback_section_subtitle_rendering")}</h3>
    <div class="appearance">
      <div class="preview">
        <span class="preview-label">{t("subtitle_preview")}</span>
        <div class="preview-stage">
          <StyledSubtitleText text={t("subtitle_preview_text")} {style} scale={2} />
        </div>
      </div>
      <p class="hint">{t("subtitle_appearance_hint")}</p>
      <div class="group">
        <SettingsRow
          title={t("subtitle_font")}
          description={subtitleFontLabel(style.appearance.fontId, fonts)}
          {enabled}
          onclick={() => {
            importFailed = false;
            showFonts = true;
          }}
        />
        <div class="divider"></div>
        <SettingsSliderRow
          title={t("settings_playback_subtitle_size")}
          value={style.fontSizeSp}
          valueText={(value) => t("compose_player_font_size_value", value)}
          min={SUBTITLE_FONT_SIZE_RANGE[0]}
          max={SUBTITLE_FONT_SIZE_RANGE[1]}
          step={2}
          {enabled}
          onValueChange={(fontSizeSp) => void update({ ...style, fontSizeSp })}
        />
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("settings_playback_subtitle_bold")}
          checked={style.bold}
          {enabled}
          onchange={(bold) => void update({ ...style, bold })}
        />
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_playback_subtitle_text_color")}
          description={subtitleColorLabel(style.textColor)}
          {enabled}
          onclick={() => (colorTarget = "text")}
        />
        <SettingsSliderRow
          title={t("compose_player_text_opacity")}
          value={Math.round(colorAlpha(style.textColor) * 100)}
          valueText={percent}
          min={0}
          max={100}
          step={5}
          {enabled}
          onValueChange={(value) => void update({ ...style, textColor: withAlpha(style.textColor, value / 100) })}
        />
      </div>
      <div class="group">
        <SettingsRow
          title={t("settings_playback_subtitle_background_color")}
          description={subtitleColorLabel(withAlpha(style.backgroundColor, 1))}
          {enabled}
          onclick={() => (colorTarget = "background")}
        />
        <SettingsSliderRow
          title={t("subtitle_background_opacity")}
          value={Math.round(colorAlpha(style.backgroundColor) * 100)}
          valueText={percent}
          min={0}
          max={100}
          step={5}
          {enabled}
          onValueChange={(value) =>
            void update({ ...style, backgroundColor: withAlpha(style.backgroundColor, value / 100) })}
        />
        <SettingsSliderRow
          title={t("subtitle_background_roundness")}
          value={style.appearance.backgroundRadius}
          valueText={plain}
          min={0}
          max={24}
          step={2}
          enabled={enabled && colorAlpha(style.backgroundColor) > 0}
          onValueChange={(backgroundRadius) => updateAppearance({ backgroundRadius })}
        />
      </div>
      <div class="group">
        <SettingsSwitchRow
          title={t("settings_playback_subtitle_outline")}
          checked={style.outlineEnabled}
          {enabled}
          onchange={(outlineEnabled) => void update({ ...style, outlineEnabled })}
        />
        {#if style.outlineEnabled}
          <SettingsRow
            title={t("settings_playback_subtitle_outline_color")}
            description={subtitleColorLabel(style.outlineColor)}
            {enabled}
            onclick={() => (colorTarget = "outline")}
          />
          <SettingsSliderRow
            title={t("subtitle_outline_width")}
            value={style.outlineWidth}
            valueText={plain}
            min={SUBTITLE_OUTLINE_WIDTH_RANGE[0]}
            max={SUBTITLE_OUTLINE_WIDTH_RANGE[1]}
            step={1}
            {enabled}
            onValueChange={(outlineWidth) => void update({ ...style, outlineWidth })}
          />
        {/if}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("subtitle_shadow")}
          description={t("subtitle_shadow_description")}
          checked={style.appearance.shadowEnabled}
          {enabled}
          onchange={(shadowEnabled) => updateAppearance({ shadowEnabled })}
        />
        {#if style.appearance.shadowEnabled}
          <SettingsSliderRow
            title={t("subtitle_shadow_opacity")}
            value={style.appearance.shadowOpacity}
            valueText={percent}
            min={0}
            max={100}
            step={5}
            {enabled}
            onValueChange={(shadowOpacity) => updateAppearance({ shadowOpacity })}
          />
          <SettingsSliderRow
            title={t("subtitle_shadow_size")}
            value={style.appearance.shadowSize}
            valueText={plain}
            min={1}
            max={8}
            step={1}
            {enabled}
            onValueChange={(shadowSize) => updateAppearance({ shadowSize })}
          />
        {/if}
      </div>
      <div class="group">
        <SettingsSliderRow
          title={t("settings_playback_subtitle_vertical_offset")}
          value={style.bottomOffset}
          valueText={plain}
          min={0}
          max={200}
          step={5}
          {enabled}
          onValueChange={(bottomOffset) => void update({ ...style, bottomOffset })}
        />
      </div>
      <button type="button" class="text-button" disabled={!enabled} onclick={resetAppearance}>
        {t("subtitle_reset_appearance")}
      </button>
    </div>
    {#if settings.showLibass}
      <div class="group">
        <SettingsSwitchRow
          title={t("settings_playback_enable_libass")}
          description={t("settings_playback_enable_libass_description")}
          checked={settings.useLibass}
          {enabled}
          onchange={(value) => void setUseLibass(value)}
        />
      </div>
    {/if}
  </section>
{/if}

{#if showFonts && style}
  <DialogSurface title={t("subtitle_font")} onDismissRequest={() => (showFonts = false)}>
    <div class="dialog-scroll">
      {#each BUILT_IN_SUBTITLE_FONTS as id (id)}
        <DialogOption
          text={subtitleFontLabel(id, fonts)}
          selected={style.appearance.fontId === id}
          onclick={() => updateAppearance({ fontId: id })}
        >
          {#snippet leading()}
            <span class="font-sample" style:font-family={fontFamilies[id] ?? "sans-serif"}>Aa</span>
          {/snippet}
        </DialogOption>
      {/each}
      {#each fonts as font (font.id)}
        <div class="font-row">
          <DialogOption
            text={font.name}
            selected={style.appearance.fontId === font.id}
            onclick={() => updateAppearance({ fontId: font.id })}
          >
            {#snippet leading()}
              <span class="font-sample" style:font-family={fontFamilies[font.id] ?? "sans-serif"}>Aa</span>
            {/snippet}
          </DialogOption>
          <button
            type="button"
            class="icon-button"
            aria-label={t("subtitle_font_remove", font.name)}
            onclick={() => void removeFont(font)}
          >
            <Icon name="roundedDeleteOutline" size={24} />
          </button>
        </div>
      {/each}
      {#if !(BUILT_IN_SUBTITLE_FONTS as readonly string[]).includes(style.appearance.fontId) && !fonts.some((font) => font.id === style.appearance.fontId)}
        <p class="dialog-note">{t("subtitle_font_missing")}</p>
      {/if}
      <p class="dialog-note muted">{t("subtitle_font_import_hint")}</p>
      {#if importFailed}
        <p class="dialog-note error">{t("subtitle_font_import_error")}</p>
      {/if}
    </div>
    <DialogButtons>
      <DialogButton text={t("subtitle_font_import")} onclick={() => void importFont()} />
      <DialogButton text={t("action_done")} onclick={() => (showFonts = false)} />
    </DialogButtons>
  </DialogSurface>
{/if}

{#if colorTarget && style}
  <DialogSurface title={colorTitle} onDismissRequest={() => (colorTarget = null)}>
    <div class="dialog-scroll">
      {#each SUBTITLE_COLOR_OPTIONS as option, index (index)}
        <DialogOption
          text={subtitleColorLabel(option)}
          selected={withAlpha(colorCurrent, 1) === option}
          onclick={() => selectColor(option)}
        >
          {#snippet leading()}
            <span
              class="swatch"
              style:background-color={colorAlpha(option) === 0 ? "var(--nuvio-surface)" : cssColor(option)}
            ></span>
          {/snippet}
        </DialogOption>
      {/each}
    </div>
    <DialogButtons>
      <DialogButton text={t("action_done")} onclick={() => (colorTarget = null)} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  /* `SubtitleAppearanceSettings`: a 12 dp column. */
  .appearance {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* The preview card: a linear gradient, 16 dp radius and padding, 12 dp gap. */
  .preview {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border-radius: 16px;
    background: linear-gradient(to bottom right, #182a35, #53646b, #1c2934);
  }

  .preview-label {
    color: rgb(255 255 255 / 70%);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
  }

  .preview-stage {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 200px;
  }

  /* bodySmall in onSurfaceVariant. */
  .hint {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* `TextButton`: primary label, 40 dp tall, 12 dp side padding. */
  .text-button {
    align-self: flex-start;
    min-height: 40px;
    padding: 0 12px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .text-button:disabled {
    opacity: 0.38;
    cursor: default;
  }

  :root:not([data-nav-active="true"]) .text-button:hover:not(:disabled) {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }

  .text-button:focus-visible,
  .icon-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .dialog-scroll {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: min(60vh, 520px);
    overflow-y: auto;
  }

  .font-row {
    display: flex;
    align-items: center;
  }

  .font-row :global(.option) {
    flex: 1 1 auto;
  }

  .font-sample {
    flex: 0 0 auto;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
  }

  .icon-button {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 24px;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .icon-button:hover {
    background: var(--nuvio-overlay-hover);
  }

  .dialog-note {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .dialog-note.muted {
    color: var(--nuvio-text-secondary);
  }

  .dialog-note.error {
    color: var(--nuvio-danger);
  }

  /* 28 dp, 8 dp radius, a 1 dp outline at 45 %. */
  .swatch {
    flex: 0 0 auto;
    width: 28px;
    height: 28px;
    border: 1px solid color-mix(in srgb, var(--nuvio-text-muted) 45%, transparent);
    border-radius: 8px;
    box-sizing: border-box;
  }
</style>
