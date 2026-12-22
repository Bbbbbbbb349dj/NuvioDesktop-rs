<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import DialogSurface from "../../lib/dialog/DialogSurface.svelte";
  import Icon from "../../lib/Icon.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import {
    getPluginScraperSettings,
    savePluginScraperSettings,
  } from "../../lib/plugins.svelte";

  interface LayoutOption {
    value: string;
    label: string;
  }

  interface LayoutField {
    type?: string;
    key?: string;
    label?: string;
    description?: string | null;
    isPassword?: boolean;
    placeholder?: string;
    defaultValue?: string | boolean;
    options?: LayoutOption[];
  }

  let {
    scraperId,
    scraperName,
    layoutJson,
    onDismiss,
  }: {
    scraperId: string;
    scraperName: string;
    layoutJson: string;
    onDismiss: () => void;
  } = $props();

  let settings = $state<Record<string, unknown>>({});
  let expandedKey = $state<string | null>(null);

  const layout = $derived.by((): LayoutField[] => {
    try {
      const parsed = JSON.parse(layoutJson);
      return Array.isArray(parsed)
        ? parsed.filter((field): field is LayoutField => Boolean(field) && typeof field === "object")
        : [];
    } catch {
      return [];
    }
  });

  onMount(() => {
    void (async () => {
      try {
        const raw = await getPluginScraperSettings(scraperId);
        if (!raw) return;
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
          settings = parsed as Record<string, unknown>;
        }
      } catch {
        settings = {};
      }
    })();
  });

  function fieldKey(field: LayoutField) {
    return field.key ?? "";
  }

  function textValue(field: LayoutField) {
    const value = settings[fieldKey(field)];
    return typeof value === "string" ? value : "";
  }

  function selectValue(field: LayoutField) {
    const value = settings[fieldKey(field)];
    if (typeof value === "string") return value;
    return typeof field.defaultValue === "string" ? field.defaultValue : "";
  }

  function toggleValue(field: LayoutField) {
    const value = settings[fieldKey(field)];
    if (typeof value === "boolean") return value;
    return typeof field.defaultValue === "boolean" ? field.defaultValue : false;
  }

  function setField(field: LayoutField, value: unknown) {
    const key = fieldKey(field);
    if (!key) return;
    settings = { ...settings, [key]: value };
  }

  function selectedOptionLabel(field: LayoutField) {
    const current = selectValue(field);
    const option = (field.options ?? []).find((entry) => entry.value === current);
    return option?.label || current || "Select option";
  }

  async function save() {
    try {
      await savePluginScraperSettings(scraperId, JSON.stringify(settings));
    } finally {
      onDismiss();
    }
  }
</script>

<DialogSurface
  title={`${scraperName} ${t("compose_settings_page_root")}`}
  onDismissRequest={onDismiss}
>
  <div class="settings-dialog">
    <div class="settings-fields">
      {#each layout as field, index (index)}
        {@const type = field.type ?? "info"}
        {@const label = field.label ?? ""}
        {#if type === "header"}
          <div class="field-header">{label}</div>
        {:else if type === "info"}
          <p class="field-info">{label}</p>
        {:else if type === "text"}
          <label class="field-group">
            <span class="field-label">{label}</span>
            <input
              class="field-input"
              type="text"
              value={textValue(field)}
              placeholder={field.placeholder ?? ""}
              oninput={(event) => setField(field, event.currentTarget.value)}
            />
            {#if field.description}
              <span class="field-description">{field.description}</span>
            {/if}
          </label>
        {:else if type === "select"}
          <div class="field-group">
            <span class="field-label">{label}</span>
            <div class="select-control">
              <button
                type="button"
                class="select-button"
                aria-expanded={expandedKey === `${index}`}
                onclick={() => (expandedKey = expandedKey === `${index}` ? null : `${index}`)}
              >
                <span>{selectedOptionLabel(field)}</span>
                <Icon name="arrowDownward" size={20} />
              </button>
              {#if expandedKey === `${index}`}
                <div class="select-menu" role="listbox">
                  {#each field.options ?? [] as option (option.value)}
                    <button
                      type="button"
                      class="select-option"
                      role="option"
                      aria-selected={option.value === selectValue(field)}
                      onclick={() => {
                        setField(field, option.value);
                        expandedKey = null;
                      }}
                    >
                      {option.label}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
            {#if field.description}
              <span class="field-description">{field.description}</span>
            {/if}
          </div>
        {:else if type === "toggle"}
          <SettingsSwitchRow
            padded={false}
            title={label}
            description={field.description ?? null}
            checked={toggleValue(field)}
            onchange={(checked) => setField(field, checked)}
          />
        {/if}
      {/each}
    </div>
    <div class="dialog-buttons">
      <button type="button" class="button" onclick={onDismiss}>{t("action_cancel")}</button>
      <button type="button" class="button primary" onclick={() => void save()}>
        {t("action_save")}
      </button>
    </div>
  </div>
</DialogSurface>

<style>
  .settings-dialog {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .settings-fields {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-height: min(60vh, 520px);
    overflow-y: auto;
    padding-right: 2px;
  }
  .field-header {
    margin-top: 8px;
    color: var(--nuvio-accent);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }
  .field-info {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
  .field-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .field-label {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }
  .field-input {
    box-sizing: border-box;
    width: 100%;
    min-height: 48px;
    padding: 12px 14px;
    border: 1px solid var(--nuvio-border);
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    outline: none;
  }
  .field-input:focus {
    border-color: var(--nuvio-focus-ring);
  }
  .field-description {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
  .select-control {
    position: relative;
  }
  .select-button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    min-height: 48px;
    padding: 12px 14px;
    border: 1px solid var(--nuvio-border);
    border-radius: 14px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    cursor: pointer;
  }
  .select-menu {
    position: absolute;
    z-index: 2;
    top: calc(100% + 4px);
    left: 0;
    width: min(80%, 340px);
    max-height: 240px;
    overflow-y: auto;
    padding: 6px;
    border-radius: 14px;
    background: var(--nuvio-surface-card);
    box-shadow: 0 8px 24px rgb(0 0 0 / 35%);
  }
  .select-option {
    display: block;
    width: 100%;
    padding: 10px 12px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }
  .select-option[aria-selected="true"],
  :root:not([data-nav-active="true"]) .select-option:hover {
    background: var(--nuvio-overlay-hover);
  }
  .dialog-buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .button {
    min-height: 40px;
    padding: 0 18px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }
  .button.primary {
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }
</style>
