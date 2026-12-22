<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";

  // `SheetActions` (`UsenetSourceSheets.kt`): Save, then reordering and deleting for an existing
  // source. Deleting is confirmed here, in place of these actions, rather than in a dialog.
  let {
    existing,
    onSave,
    confirmingDelete,
    onDelete,
    onCancelDelete,
    onConfirmDelete,
    onMove,
  }: {
    existing: boolean;
    onSave: () => void;
    confirmingDelete: boolean;
    onDelete: () => void;
    onCancelDelete: () => void;
    onConfirmDelete: () => void;
    onMove: (direction: number) => void;
  } = $props();

  let question = $state<HTMLElement | null>(null);

  // `DeleteQuestionInView`: the question and its buttons scroll into view when they appear.
  $effect(() => {
    if (confirmingDelete && question) question.scrollIntoView({ behavior: "smooth", block: "end" });
  });
</script>

<button type="button" class="save" onclick={onSave}>{t("usenet_save")}</button>
{#if existing && confirmingDelete}
  <div class="confirm" bind:this={question}>
    <p class="question">{t("usenet_delete_confirm")}</p>
    <div class="confirm-row">
      <button type="button" class="outlined" onclick={onCancelDelete}>{t("usenet_cancel")}</button>
      <button type="button" class="danger" onclick={onConfirmDelete}>{t("usenet_delete")}</button>
    </div>
  </div>
{:else if existing}
  <div class="actions">
    <div class="move">
      <button type="button" class="text" onclick={() => onMove(-1)}>{t("usenet_move_up")}</button>
      <button type="button" class="text" onclick={() => onMove(1)}>{t("usenet_move_down")}</button>
    </div>
    <button type="button" class="text delete" onclick={onDelete}>{t("usenet_source_delete")}</button>
  </div>
{/if}

<style>
  /* `Button`: 56 dp, `shapes.button` (16 dp), accent with onAccent, 4 dp below the fields' gap. */
  .save {
    height: 56px;
    margin-top: 4px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .confirm {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .question {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .confirm-row {
    display: flex;
    gap: 12px;
  }

  .confirm-row button {
    flex: 1;
    height: 40px;
    border-radius: 16px;
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .outlined {
    border: 1px solid var(--nuvio-border-strong);
    background: transparent;
    color: var(--nuvio-accent);
  }

  .danger {
    border: 0;
    background: var(--nuvio-danger);
    color: #fff;
  }

  .actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .move {
    display: flex;
  }

  /* `TextButton`: 40 dp, 12 dp side padding, labelLarge in the primary colour. */
  .text {
    height: 40px;
    padding: 0 12px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .text.delete {
    color: var(--nuvio-danger);
  }

  :root:not([data-nav-active="true"]) .text:hover,
  :root:not([data-nav-active="true"]) .outlined:hover {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }
</style>
