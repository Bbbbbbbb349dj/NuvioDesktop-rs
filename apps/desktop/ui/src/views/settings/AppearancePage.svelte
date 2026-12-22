<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../../lib/Icon.svelte";
  import NuvioModalBottomSheet from "../../lib/NuvioModalBottomSheet.svelte";
  import NuvioStatusModal from "../../lib/dialog/NuvioStatusModal.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import { setCustomTheme, setTheme, type ThemeTokens } from "../../lib/theme";
  import {
    appIconClearFailure,
    appIconPreviews,
    appIconSelect,
    appIconState,
    type AppIconState,
  } from "../../lib/api";
  import { ensureMembershipStarted, membership } from "../../lib/membership.svelte";
  import { applyAppIconState } from "../../lib/branding.svelte";
  import {
    APP_LANGUAGES,
    i18n,
    languageByCode,
    languageLabel,
    setAppLanguage,
    t,
  } from "../../lib/i18n.svelte";

  // Settings → Appearance (`AppearanceSettingsPage.kt`, `AppearanceThemePicker.kt`) with the custom
  // theme editor sheet (`CustomThemeEditor.kt`, non-member path: solid colour only). Rendered
  // inside `SettingsView`'s `.settings-root`, which carries the shared settings styles.
  let { tokens, onTheme }: { tokens: ThemeTokens | null; onTheme: (next: ThemeTokens) => void } = $props();

  let customOpen = $state(false);
  const allowGradient = $derived(membership.access.tier !== null);
  // `AppearanceThemePicker` (tablet): up to 4 columns of at least 92 dp, 16 dp apart, inside
  // 20 × 18 dp padding.
  let pickerWidth = $state(0);
  const themeColumns = $derived(
    Math.min(4, Math.max(1, Math.trunc((Math.max(0, pickerWidth - 40) + 16) / (92 + 16)))),
  );
  // `CustomThemeEditor`: `allowGradient` is members only; non-members edit the solid colour.
  let draftColor = $state(0xec70a9);
  let hexCode = $state("#EC70A9");
  let draftColors = $state<[number, number, number]>([0xec70a9, 0xec70a9, 0xec70a9]);
  let gradientEnabled = $state(false);
  let selectedIndex = $state(0);
  // `ThemeColorPicker` keeps its own HSV so hue survives zero saturation or brightness.
  let hsv = $state({ hue: 0, saturation: 0, brightness: 0 });
  let emittedColor = 0xec70a9;

  const validHex = $derived(parseHexColor(hexCode) !== null);
  const draftHex = $derived(formatHexColor(draftColor));
  const activeIndex = $derived(gradientEnabled ? selectedIndex : 1);
  const modeTitle = $derived(gradientEnabled ? t("custom_theme_title") : t("custom_theme_solid_title"));
  const modeSubtitle = $derived(
    gradientEnabled ? t("custom_theme_subtitle") : t("custom_theme_solid_subtitle"),
  );
  const previewAccent = $derived(
    gradientEnabled
      ? `linear-gradient(135deg, ${draftColors.map(formatHexColor).join(", ")})`
      : formatHexColor(draftColors[1]),
  );
  const APP_ICONS: {
    key: string;
    labelKey: string;
    entitlement: string | null;
  }[] = [
    { key: "original", labelKey: "settings_appearance_app_icon_original", entitlement: null },
    { key: "gold", labelKey: "settings_appearance_app_icon_gold", entitlement: "GOLD_THEME" },
    { key: "arctic_blue", labelKey: "settings_appearance_app_icon_arctic_blue", entitlement: null },
    { key: "emerald", labelKey: "settings_appearance_app_icon_emerald", entitlement: null },
    { key: "rose_gold", labelKey: "settings_appearance_app_icon_rose_gold", entitlement: null },
    { key: "copper", labelKey: "settings_appearance_app_icon_copper", entitlement: null },
    { key: "graphite", labelKey: "settings_appearance_app_icon_graphite", entitlement: null },
  ];
  function appIconLabel(icon: (typeof APP_ICONS)[number]): string {
    return t(icon.labelKey);
  }
  function appIconSrc(key: string): string {
    return appIconPreviewUrls[key] ?? (key === "copper"
      ? "/images/app_icons/app_icon_copper.png"
      : key === "arctic_blue"
        ? "/images/app_icons/app_icon_arctic_blue_transparent.png"
        : "/images/default-app-mark.png");
  }
  let appIcon = $state<AppIconState | null>(null);
  let appIconPreviewUrls = $state<Record<string, string>>({});
  let appIconSheetOpen = $state(false);
  let appIconConfirm = $state<string | null>(null);
  let appIconBusy = $state(false);
  let languageOpen = $state(false);
  let languageBusy = $state(false);
  const currentLanguage = $derived(languageByCode(i18n.language));
  const currentLanguageLabel = $derived(languageLabel(currentLanguage));
  const selectedAppIcon = $derived(
    APP_ICONS.find((icon) => icon.key === appIcon?.selected) ?? APP_ICONS[0],
  );
  function themeLabel(theme: { key: string; label: string }): string {
    const key = theme.key === "CUSTOM" ? "theme_custom" : `theme_${theme.key.toLowerCase()}`;
    const translated = t(key);
    return translated === key ? theme.label : translated;
  }
  const visibleAppIcons = $derived(
    APP_ICONS.filter(
      (icon) =>
        icon.key === appIcon?.selected ||
        icon.entitlement === null ||
        membership.access.entitlements.includes(icon.entitlement as never),
    ),
  );
  const COLOR_SWATCHES = [
    0xff6b6b, 0xffb37a, 0xffd45c, 0x22d37c, 0x4de3ff, 0x3185f5, 0xb75aff, 0xec70a9, 0xffffff,
  ];
  const hueTrack = `linear-gradient(90deg, ${Array.from({ length: 7 }, (_, index) =>
    formatHexColor(hsvToRgb(index * 60, 1, 1)),
  ).join(", ")})`;
  const saturationTrack = $derived(
    `linear-gradient(90deg, #FFFFFF, ${formatHexColor(hsvToRgb(hsv.hue, 1, 1))})`,
  );
  const brightnessTrack = $derived(
    `linear-gradient(90deg, #000000, ${formatHexColor(hsvToRgb(hsv.hue, hsv.saturation, 1))})`,
  );

  // ---- colours (`parseHexColor`, `formatHexColor`, `HsvColor`, `Color.hsv`) ----

  function parseHexColor(value: string): number | null {
    const hex = value.trim().replace(/^#/, "");
    if (!/^[0-9A-Fa-f]{6}$/.test(hex)) return null;
    return Number.parseInt(hex, 16);
  }

  function formatHexColor(color: number): string {
    return `#${color.toString(16).padStart(6, "0").toUpperCase()}`;
  }

  function parseCustomColors(encoded: string | null | undefined): [number, number, number] {
    const parts = (encoded ?? "").split(",").map((part) => parseHexColor(part));
    if (parts.length === 3 && parts.every((part): part is number => part !== null)) {
      return [parts[0], parts[1], parts[2]];
    }
    return [0xb75aff, 0xec70a9, 0xffb37a];
  }

  function hsvFromRgb(color: number) {
    const red = ((color >> 16) & 0xff) / 255;
    const green = ((color >> 8) & 0xff) / 255;
    const blue = (color & 0xff) / 255;
    const maximum = Math.max(red, green, blue);
    const delta = maximum - Math.min(red, green, blue);
    let hue: number;
    if (delta === 0) hue = 0;
    else if (maximum === red) hue = ((green - blue) / delta) % 6;
    else if (maximum === green) hue = (blue - red) / delta + 2;
    else hue = (red - green) / delta + 4;
    hue *= 60;
    return {
      hue: (hue + 360) % 360,
      saturation: maximum === 0 ? 0 : delta / maximum,
      brightness: maximum,
    };
  }

  // `Color.hsv(hue, saturation, value).toArgb() and 0xFFFFFF`.
  function hsvToRgb(hue: number, saturation: number, value: number): number {
    const channel = (n: number) => {
      const k = (n + hue / 60) % 6;
      const component = value - saturation * value * Math.max(0, Math.min(k, 4 - k, 1));
      return Math.trunc(component * 255 + 0.5);
    };
    return (channel(5) << 16) | (channel(3) << 8) | channel(1);
  }

  function setDraftColor(color: number) {
    draftColor = color;
    draftColors[activeIndex] = color;
    if (color !== emittedColor) {
      hsv = hsvFromRgb(color);
      emittedColor = color;
    }
  }

  function selectDraftColor(color: number) {
    draftColor = color;
    emittedColor = color;
    hsv = hsvFromRgb(color);
    hexCode = formatHexColor(color);
  }

  function updateHsv(next: { hue: number; saturation: number; brightness: number }) {
    hsv = next;
    emittedColor = hsvToRgb(next.hue, next.saturation, next.brightness);
    draftColor = emittedColor;
    draftColors[activeIndex] = emittedColor;
    hexCode = formatHexColor(emittedColor);
  }

  function chooseSwatch(swatch: number) {
    setDraftColor(swatch);
    hexCode = formatHexColor(swatch);
  }

  function onHexInput(value: string) {
    hexCode = value;
    const parsed = parseHexColor(value);
    if (parsed !== null) setDraftColor(parsed);
  }

  async function chooseTheme(key: string) {
    if (!tokens) return;
    if (key === "CUSTOM") {
      const initial = parseCustomColors(tokens.customThemeColors);
      draftColors = initial;
      gradientEnabled =
        allowGradient && !(initial[0] === initial[1] && initial[1] === initial[2]);
      selectedIndex = 0;
      selectDraftColor(gradientEnabled ? initial[0] : initial[1]);
      customOpen = true;
      return;
    }
    try {
      onTheme(await setTheme(key, tokens.amoled));
    } catch (failure) {
      console.warn("theme failed", failure);
    }
  }

  async function toggleAmoled(enabled: boolean) {
    if (!tokens) return;
    try {
      onTheme(await setTheme(tokens.theme, enabled));
    } catch (failure) {
      console.warn("amoled failed", failure);
    }
  }

  async function saveCustomTheme() {
    if (!validHex) return;
    const solid = formatHexColor(draftColors[1]);
    const encoded = gradientEnabled
      ? draftColors.map(formatHexColor).join(",")
      : `${solid},${solid},${solid}`;
    try {
      onTheme(await setCustomTheme(encoded));
      customOpen = false;
    } catch (failure) {
      console.warn("custom theme failed", failure);
    }
  }

  function setGradientMode(enabled: boolean) {
    if (!allowGradient) return;
    gradientEnabled = enabled;
    selectedIndex = 0;
    selectDraftColor(enabled ? draftColors[0] : draftColors[1]);
  }

  function selectColorSlot(index: number) {
    selectedIndex = index;
    selectDraftColor(draftColors[index]);
  }

  onMount(() => {
    void appIconPreviews().then((value) => (appIconPreviewUrls = value)).catch(() => undefined);
    ensureMembershipStarted();
    void refreshAppIcon();
  });

  async function refreshAppIcon() {
    try {
      appIcon = await appIconState();
      applyAppIconState(appIcon);
    } catch (failure) {
      console.warn("app icon state failed", failure);
    }
  }

  function requestAppIcon(key: string) {
    if (key === appIcon?.selected) return;
    if (appIcon?.requiresCloseConfirmation) {
      appIconConfirm = key;
    } else {
      void applyAppIcon(key);
    }
  }

  async function applyAppIcon(key: string) {
    if (appIconBusy) return;
    appIconBusy = true;
    try {
      appIcon = await appIconSelect(key);
      applyAppIconState(appIcon);
      appIconSheetOpen = false;
      appIconConfirm = null;
    } catch (failure) {
      console.warn("app icon selection failed", failure);
      appIcon = { ...(appIcon ?? { selected: "original", pending: null, changeFailed: false, supported: true, requiresCloseConfirmation: true }), changeFailed: true };
    } finally {
      appIconBusy = false;
    }
  }

  async function chooseLanguage(code: string) {
    if (languageBusy) return;
    languageBusy = true;
    try {
      await setAppLanguage(code);
      languageOpen = false;
    } finally {
      languageBusy = false;
    }
  }

</script>

  <section class="settings-section">
  <h3 class="section-label">{t("settings_appearance_section_theme")}</h3>
    <div class="group">
      <div class="theme-picker" bind:clientWidth={pickerWidth} style:--theme-columns={themeColumns}>
        {#each tokens?.themes ?? [] as theme (theme.key)}
          <button
            type="button"
            class="theme-chip"
            aria-pressed={tokens?.theme === theme.key}
            onclick={() => chooseTheme(theme.key)}
          >
            <span
              class="theme-ring"
              style={tokens?.theme === theme.key ? `border-color:${theme.focusRing}` : ""}
            >
              <span
                class="theme-swatch"
                style={`background:${theme.gradient.length > 1 ? `linear-gradient(135deg, ${theme.gradient.join(", ")})` : theme.gradient[0]}`}
              >
                {#if tokens?.theme === theme.key || theme.key === "CUSTOM"}
                  <span class="theme-swatch-icon" style={`color:${theme.onAccent}`}>
                    <Icon name={theme.key === "CUSTOM" && tokens?.theme !== theme.key ? "edit" : "check"} size={22} />
                  </span>
                {/if}
              </span>
            </span>
            <span class="theme-label" class:selected={tokens?.theme === theme.key}>
                {themeLabel(theme)}
            </span>
          </button>
        {/each}
      </div>
    </div>
  </section>
  <section class="settings-section">
    <h3 class="section-label">{t("settings_appearance_section_display")}</h3>
    <div class="group">
      <SettingsSwitchRow
        title={t("settings_appearance_amoled_black")}
        description={t("settings_appearance_amoled_description")}
        checked={tokens?.amoled ?? false}
        onchange={toggleAmoled}
      />
      {#if appIcon?.supported}
        <div class="divider"></div>
        <SettingsRow
          title={t("settings_appearance_app_icon")}
          description={appIconLabel(selectedAppIcon)}
          trailingSrc={appIconSrc(selectedAppIcon.key)}
          onclick={() => {
            void appIconClearFailure().then((state) => (appIcon = state)).catch(() => undefined);
            appIconSheetOpen = true;
          }}
        />
      {/if}
      <div class="divider"></div>
      <SettingsRow
        title={t("settings_appearance_app_language")}
        description={currentLanguageLabel}
        onclick={() => (languageOpen = true)}
      />
    </div>
  </section>

{#if customOpen}
  <NuvioModalBottomSheet label={modeTitle} onDismissRequest={() => (customOpen = false)}>
    <div class="editor">
      <h3 class="editor-title">{modeTitle}</h3>
      <div class="editor-scroll">
        {#if allowGradient}
          <div class="mode-row" role="radiogroup" aria-label="Theme mode">
            <button
              type="button"
              class="mode-chip"
              class:selected={gradientEnabled}
              role="radio"
              aria-checked={gradientEnabled}
              onclick={() => setGradientMode(true)}
            >
              {t("custom_theme_mode_gradient")}
            </button>
            <button
              type="button"
              class="mode-chip"
              class:selected={!gradientEnabled}
              role="radio"
              aria-checked={!gradientEnabled}
              onclick={() => setGradientMode(false)}
            >
              {t("custom_theme_mode_solid")}
            </button>
          </div>
        {/if}
        <p class="editor-subtitle">{modeSubtitle}</p>
        <!-- `CustomThemePreview`: the draft palette's background, `cardPadding`, 12 dp apart. -->
        <div
          class="preview"
          style:background={`color-mix(in oklab, ${draftHex} 2.5%, #0C0D0F)`}
        >
          <span class="preview-label">{t("custom_theme_preview")}</span>
          <div class="preview-accent" style:background={previewAccent}></div>
          <div
            class="preview-button"
            style:background={`color-mix(in oklab, ${draftHex} 6%, #20242A)`}
            style:border-color={draftHex}
            style:color={draftHex}
          >
            {t("custom_theme_preview_accent")}
          </div>
        </div>
        {#if gradientEnabled}
          <div class="color-slots" role="radiogroup" aria-label="Gradient colors">
            {#each draftColors as color, index (index)}
              <button
                type="button"
                class="color-slot"
                class:selected={selectedIndex === index}
                role="radio"
                aria-checked={selectedIndex === index}
                onclick={() => selectColorSlot(index)}
              >
                <span class="color-slot-fill" style:background={formatHexColor(color)}></span>
                <span class="color-slot-label">{t("custom_theme_color_number", index + 1)}</span>
                <span class="color-slot-hex">{formatHexColor(color)}</span>
              </button>
            {/each}
          </div>
        {/if}
        <!-- `ThemeColorPicker`: swatches, then the hue, saturation and brightness sliders. -->
        <div class="picker">
          <div class="swatches" role="radiogroup" aria-label="Colors">
            {#each COLOR_SWATCHES as swatch (swatch)}
              <button
                type="button"
                class="swatch"
                class:selected={draftColor === swatch}
                role="radio"
                aria-checked={draftColor === swatch}
                aria-label={formatHexColor(swatch)}
                onclick={() => chooseSwatch(swatch)}
              >
                <span class="swatch-ring">
                  <span class="swatch-fill" style:background={formatHexColor(swatch)}></span>
                </span>
              </button>
            {/each}
          </div>
          {#each [
            { title: t("custom_theme_hue"), max: 359, value: hsv.hue, label: `${Math.round(hsv.hue)}°`, track: hueTrack, key: "hue" },
            { title: t("custom_theme_saturation"), max: 1, value: hsv.saturation, label: `${Math.round(hsv.saturation * 100)}%`, track: saturationTrack, key: "saturation" },
            { title: t("custom_theme_brightness"), max: 1, value: hsv.brightness, label: `${Math.round(hsv.brightness * 100)}%`, track: brightnessTrack, key: "brightness" },
          ] as const as channel (channel.key)}
            <div class="channel">
              <div class="channel-head">
                <span>{channel.title}</span>
                <span class="channel-value">{channel.label}</span>
              </div>
              <input
                class="slider"
                type="range"
                min="0"
                max={channel.max}
                step="any"
                value={channel.value}
                style:--track={channel.track}
                aria-label={channel.title}
                oninput={(event) =>
                  updateHsv({ ...hsv, [channel.key]: Number(event.currentTarget.value) })}
              />
            </div>
          {/each}
        </div>
        <div class="hex">
          <span class="hex-title">{t("custom_theme_hex_title")}</span>
          <input
            class="hex-input"
            type="text"
            value={hexCode}
            placeholder="#B75AFF"
            aria-label={t("custom_theme_hex_title")}
            spellcheck="false"
            oninput={(event) => onHexInput(event.currentTarget.value)}
          />
          {#if !validHex}
            <p class="hex-error">{t("custom_theme_hex_error")}</p>
          {/if}
        </div>
      </div>
      <div class="editor-actions">
        <button type="button" class="text-button" onclick={() => (customOpen = false)}>{t("action_cancel")}</button>
        <button type="button" class="save-button" disabled={!validHex} onclick={saveCustomTheme}>
          {t("custom_theme_save")}
        </button>
      </div>
    </div>
  </NuvioModalBottomSheet>
{/if}

{#if appIconSheetOpen && appIcon}
  <NuvioModalBottomSheet label={t("settings_appearance_app_icon_sheet_title")} onDismissRequest={() => (appIconSheetOpen = false)}>
    <div class="icon-sheet">
      <h3 class="editor-title">{t("settings_appearance_app_icon_sheet_title")}</h3>
      {#if appIcon.changeFailed}
        <div class="icon-error">{t("settings_appearance_app_icon_change_failed")}</div>
      {/if}
      <div class="icon-grid">
        {#each visibleAppIcons as icon (icon.key)}
          <button
            type="button"
            class="icon-choice"
            class:selected={appIcon.selected === icon.key}
            aria-pressed={appIcon.selected === icon.key}
            disabled={appIcon.pending !== null || appIconBusy}
            onclick={() => requestAppIcon(icon.key)}
          >
            <span class="icon-thumb-wrap">
              <img
                class="icon-thumb"
                src={appIconSrc(icon.key)}
                alt=""
              />
              {#if appIcon.selected === icon.key || appIcon.pending === icon.key}
                <span class="icon-check">
                  {#if appIcon.pending === icon.key}
                    <span class="icon-spinner"></span>
                  {:else}
                    <Icon name="check" size={15} />
                  {/if}
                </span>
              {/if}
            </span>
            <span class="icon-label">{appIconLabel(icon)}</span>
          </button>
        {/each}
      </div>
    </div>
  </NuvioModalBottomSheet>
{/if}

{#if languageOpen}
  <NuvioModalBottomSheet
    label={t("settings_appearance_app_language_sheet_title")}
    onDismissRequest={() => {
      if (!languageBusy) languageOpen = false;
    }}
  >
    <div class="language-sheet">
      <h3 class="editor-title">{t("settings_appearance_app_language_sheet_title")}</h3>
      <div class="language-list">
        {#each APP_LANGUAGES as language (language.code)}
          <button
            type="button"
            class="language-row"
            class:selected={i18n.language === language.code}
            disabled={languageBusy}
            onclick={() => void chooseLanguage(language.code)}
          >
            <span class="language-name">{languageLabel(language)}</span>
            {#if i18n.language === language.code}
              <span class="language-check"><Icon name="check" size={20} /></span>
            {/if}
          </button>
        {/each}
      </div>
    </div>
  </NuvioModalBottomSheet>
{/if}

{#if appIconConfirm}
  <NuvioStatusModal
    title={t("settings_appearance_app_icon_android_confirmation_title")}
    message={t(
      "settings_appearance_app_icon_android_confirmation_message",
      appIconLabel(APP_ICONS.find((icon) => icon.key === appIconConfirm) ?? APP_ICONS[0]),
    )}
    confirmText={t("action_ok")}
    dismissText={t("action_cancel")}
    onConfirm={() => void applyAppIcon(appIconConfirm ?? "original")}
    onDismiss={() => (appIconConfirm = null)}
  />
{/if}

<style>
  /* The editor column: 94 % of the sheet's height (the window less the 10 dp frame and the
     18 dp handle), `sheetPadding` 20 dp at the sides, 12 dp apart. */
  .editor {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: calc((100vh - 38px) * 0.94);
    padding: 0 20px;
  }

  /* titleLarge in textPrimary. */
  .editor-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .editor-scroll {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    overflow-y: auto;
  }

  /* bodyMedium in textSecondary. */
  .editor-subtitle {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .preview {
    display: flex;
    flex: 0 0 auto;
    flex-direction: column;
    gap: 12px;
    padding: 18px;
    border-radius: 24px;
  }

  /* labelMedium in textSecondary. */
  .preview-label {
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
  }

  .preview-accent {
    height: 32px;
    border-radius: 999px;
  }

  /* `shapes.button` 16 dp, the palette's card colour, a 2 dp accent border, 12 dp padding;
     titleMedium in the accent. */
  .preview-button {
    display: grid;
    place-items: center;
    padding: 12px;
    border: 2px solid;
    border-radius: 16px;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .picker {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  /* 48 dp target; 6 dp in, a 2 dp ring (textPrimary when selected, else borderDefault), then 4 dp
     to the colour. */
  .swatch {
    width: 48px;
    height: 48px;
    padding: 6px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }

  .swatch-ring {
    display: block;
    width: 100%;
    height: 100%;
    padding: 2px;
    border: 2px solid var(--nuvio-border);
    border-radius: 50%;
  }

  .swatch.selected .swatch-ring {
    border-color: var(--nuvio-text);
  }

  .swatch-fill {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 50%;
  }

  .swatch:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
  }

  /* `ColorChannelSlider`: labelLarge title (textPrimary) and value (textSecondary). */
  .channel-head {
    display: flex;
    justify-content: space-between;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .channel-value {
    color: var(--nuvio-text-secondary);
  }

  /* The Nuvio `Slider` with a track brush: 48 dp tall, a 4 dp rounded track painted with the
     brush, a 20 dp textPrimary thumb. */
  .slider {
    display: block;
    width: 100%;
    height: 48px;
    margin: 0;
    appearance: none;
    background: transparent;
    cursor: pointer;
  }

  .slider::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: var(--track);
  }

  .slider::-webkit-slider-thumb {
    width: 20px;
    height: 20px;
    margin-top: -8px;
    border: 0;
    border-radius: 50%;
    appearance: none;
    background: var(--nuvio-text);
  }

  .slider:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
  }

  .hex {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  /* labelLarge in textPrimary. */
  .hex-title {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* `NuvioInputField`. */
  .hex-input {
    flex: 0 0 auto;
    height: 56px;
    padding: 0 16px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    box-shadow: inset 0 0 0 1px var(--nuvio-border);
    color: var(--nuvio-text);
    caret-color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .hex-input::placeholder {
    color: var(--nuvio-text-muted);
  }

  .hex-input:focus {
    box-shadow: inset 0 0 0 2px var(--nuvio-focus-ring);
  }

  /* Material `bodySmall` (default font, 12 / 16, 0.4 sp) in danger. */
  .hex-error {
    margin: 0;
    color: var(--nuvio-danger);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .editor-actions {
    display: flex;
    flex: 0 0 auto;
    gap: 12px;
    padding-bottom: 12px;
  }

  /* Material 3 `TextButton`, 52 dp tall: primary label (labelLarge), 12 dp side padding,
     full rounding, an 8 % hover layer. */
  .text-button {
    height: 52px;
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .text-button:hover {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }

  /* `NuvioPrimaryButton` with weight 1. */
  .save-button {
    flex: 1;
    height: 52px;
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

  .save-button:disabled {
    background: color-mix(in srgb, var(--nuvio-accent) 38%, transparent);
    color: color-mix(in srgb, var(--nuvio-on-accent) 38%, transparent);
    cursor: default;
  }

  .text-button:focus-visible,
  .save-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .mode-row {
    display: flex;
    gap: 8px;
  }

  .mode-chip {
    height: 32px;
    padding: 0 14px;
    border: 1px solid var(--nuvio-border);
    border-radius: 8px;
    background: transparent;
    color: var(--nuvio-text-secondary);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .mode-chip.selected {
    border-color: transparent;
    background: color-mix(in srgb, var(--nuvio-accent) 22%, transparent);
    color: var(--nuvio-text);
  }

  .color-slots {
    display: flex;
    gap: 8px;
  }

  .color-slot {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border: 1px solid var(--nuvio-border);
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    cursor: pointer;
  }

  .color-slot.selected {
    border: 2px solid var(--nuvio-text);
    padding: 7px;
  }

  .color-slot-fill {
    display: block;
    height: 32px;
    border-radius: 8px;
  }

  .color-slot-label,
  .color-slot-hex {
    text-align: center;
  }

  .color-slot-label {
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .color-slot-hex {
    color: var(--nuvio-text-secondary);
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .icon-sheet {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 0 20px 24px;
  }

  .icon-error {
    padding: 12px 14px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--nuvio-danger) 12%, transparent);
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .icon-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .icon-choice {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 9px;
    padding: 12px 10px;
    border: 1px solid var(--nuvio-border);
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-secondary);
    font: inherit;
    cursor: pointer;
  }

  .icon-choice.selected {
    border: 2px solid var(--nuvio-accent);
    padding: 11px 9px;
    color: var(--nuvio-text);
  }

  .icon-choice:disabled {
    cursor: default;
    opacity: 0.7;
  }

  .icon-thumb-wrap {
    position: relative;
    display: block;
    width: 78px;
    height: 78px;
  }

  .icon-thumb {
    display: block;
    width: 78px;
    height: 78px;
    border: 1px solid var(--nuvio-border);
    border-radius: 18px;
    object-fit: contain;
  }

  .icon-check {
    position: absolute;
    top: 5px;
    right: 5px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  .icon-spinner {
    width: 12px;
    height: 12px;
    border: 2px solid currentColor;
    border-top-color: transparent;
    border-radius: 50%;
    animation: icon-spin 700ms linear infinite;
  }

  .icon-label {
    display: -webkit-box;
    min-height: 40px;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    text-align: center;
  }

  .icon-choice.selected .icon-label {
    font-weight: 600;
  }

  @keyframes icon-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .language-sheet {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 0 20px 16px;
  }

  .language-list {
    display: flex;
    flex-direction: column;
    max-height: min(70vh, 640px);
    overflow-y: auto;
  }

  .language-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 48px;
    padding: 0 16px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: start;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .language-row:hover:not(:disabled) {
    background: var(--nuvio-overlay-hover);
  }

  .language-row.selected {
    color: var(--nuvio-accent);
    font-weight: 600;
  }

  .language-row:disabled {
    cursor: default;
    opacity: 0.7;
  }

  .language-check {
    display: flex;
    color: var(--nuvio-accent);
  }
</style>
