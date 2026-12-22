<script lang="ts">
  import { t } from "../i18n.svelte";

  import Icon from "../Icon.svelte";

  // The settings `OutlinedTextField` (`TmdbLanguageRow`) and `SettingsSecretTextField`: one
  // line, the label inside the field until it is focused or filled, then on the outline.
  // Colours: `primary` at 75 % (focused border and label), `outlineVariant` at 42 % (border),
  // `surface` container. The secret variant masks the value and adds the Visibility toggle.

  let {
    value = $bindable(),
    label,
    secret = false,
    enabled = true,
  }: {
    value: string;
    label: string;
    secret?: boolean;
    enabled?: boolean;
  } = $props();

  const id = `settings-field-${Math.random().toString(36).slice(2)}`;
  let visible = $state(false);
</script>

<div class="field" class:secret class:disabled={!enabled} class:filled={Boolean(value)}>
  <input
    {id}
    type={secret && !visible ? "password" : "text"}
    placeholder=" "
    autocomplete="off"
    spellcheck="false"
    disabled={!enabled}
    bind:value
  />
  <label for={id}>{label}</label>
  {#if secret}
    <button
      type="button"
      class="toggle"
      aria-label={visible ? t("settings_hide_secret") : t("settings_show_secret")}
      disabled={!enabled}
      onclick={() => (visible = !visible)}
    >
      <Icon name={visible ? "visibilityOff" : "visibility"} size={24} />
    </button>
  {/if}
</div>

<style>
  /* `OutlinedTextField`: 56 dp, `extraSmall` 4 dp corners, 16 dp text padding. */
  .field {
    position: relative;
    width: 100%;
  }

  input {
    box-sizing: border-box;
    width: 100%;
    height: 56px;
    margin: 0;
    padding: 0 16px;
    border: 1px solid rgb(73 69 79 / 42%);
    border-radius: 4px;
    background: var(--nuvio-surface);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .secret input {
    padding-right: 52px;
  }

  input:focus {
    border: 2px solid color-mix(in srgb, var(--nuvio-accent) 75%, transparent);
    padding-left: 15px;
  }

  .secret input:focus {
    padding-right: 51px;
  }

  /* Resting label: bodyLarge in onSurfaceVariant, centred in the field. */
  label {
    position: absolute;
    top: 17px;
    left: 16px;
    padding: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    pointer-events: none;
    transition:
      top 150ms ease,
      left 150ms ease,
      font-size 150ms ease,
      line-height 150ms ease;
  }

  /* Floating label: bodySmall (12 / 16, 0.4 sp) on the outline, over the container colour. */
  input:focus + label,
  input:not(:placeholder-shown) + label,
  .filled label {
    top: -8px;
    left: 12px;
    padding: 0 4px;
    background: var(--nuvio-surface);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  input:focus + label {
    color: color-mix(in srgb, var(--nuvio-accent) 75%, transparent);
  }

  /* Material 3 disabled field: text and label at 38 %, border at 12 %. */
  .disabled input {
    border-color: rgb(245 247 248 / 12%);
    color: rgb(245 247 248 / 38%);
  }

  .disabled label {
    color: rgb(245 247 248 / 38%);
  }

  /* Trailing `IconButton`: 48 dp target, 24 dp onSurfaceVariant icon, 4 dp from the end. */
  .toggle {
    position: absolute;
    top: 4px;
    right: 4px;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text-muted);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .toggle:hover:not(:disabled) {
    background: rgb(150 156 163 / 8%);
  }

  .toggle:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
  }

  .toggle:disabled {
    cursor: default;
    opacity: 0.38;
  }
</style>
