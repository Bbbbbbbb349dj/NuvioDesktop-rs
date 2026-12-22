<script lang="ts">
  import { t } from "../i18n.svelte";

  import Icon from "../Icon.svelte";
  import DialogButton from "../dialog/DialogButton.svelte";
  import DialogButtons from "../dialog/DialogButtons.svelte";
  import DialogSurface from "../dialog/DialogSurface.svelte";

  // `LanguageSelectionDialog` (`PlaybackSettingsDialogs.kt`): a `DialogSurface` with the options
  // in a list at most 420 dp tall, 8 dp apart, and a Done button. Picking an option selects it;
  // the caller closes the dialog.
  let {
    title,
    options,
    selectedValue,
    onSelect,
    onDismiss,
  }: {
    title: string;
    options: { value: string | null; label: string; description?: string }[];
    selectedValue: string | null;
    onSelect: (value: string | null) => void;
    onDismiss: () => void;
  } = $props();
</script>

<DialogSurface {title} onDismissRequest={onDismiss}>
  <div class="options" role="radiogroup" aria-label={title}>
    {#each options as option (option.value ?? "")}
      {@const selected = option.value === selectedValue}
      <button
        type="button"
        class="option"
        class:selected
        role="radio"
        aria-checked={selected}
        onclick={() => onSelect(option.value)}
      >
        <span class="option-copy">
          <span class="option-label">{option.label}</span>
          {#if option.description}<span class="option-desc">{option.description}</span>{/if}
        </span>
        {#if selected}<Icon name="roundedCheck" size={20} />{/if}
      </button>
    {/each}
  </div>
  <DialogButtons>
    <DialogButton text={t("action_done")} onclick={onDismiss} />
  </DialogButtons>
</DialogSurface>

<style>
  .options {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 420px;
    overflow-y: auto;
  }

  /* `DialogOption`: radius 12, 14 × 12 dp, textPrimary at 6 % (accent at 15 % when selected). */
  .option {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 0;
    border-radius: 12px;
    background: rgb(245 247 248 / 6%);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }

  .option-copy {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .option-desc {
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 400;
  }

  .option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
    font-weight: 600;
  }

  .option :global(svg) {
    color: var(--nuvio-accent);
  }

  .option:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }
</style>
