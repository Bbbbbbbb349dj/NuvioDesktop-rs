<script lang="ts">
  import { t } from "../i18n.svelte";

  import DialogButton from "./DialogButton.svelte";
  import DialogButtons from "./DialogButtons.svelte";
  import DialogSurface from "./DialogSurface.svelte";

  // `NuvioStatusModal` (`Components.kt`): a `DialogSurface` with title and message. While busy it
  // cannot be dismissed and only shows the confirm button, loading. Dismissing calls `onDismiss`,
  // or `onConfirm` when there is none. `detail` is a port-only extra line under the message (the
  // sign-out and account deletion downloads warning, see the ledger).
  let {
    title,
    message,
    detail,
    isBusy = false,
    destructive = false,
    confirmText,
    dismissText,
    onConfirm,
    onDismiss,
  }: {
    title: string;
    message: string;
    detail?: string;
    isBusy?: boolean;
    destructive?: boolean;
    confirmText?: string;
    dismissText?: string;
    onConfirm: () => void;
    onDismiss?: () => void;
  } = $props();

  function onDismissRequest() {
    if (isBusy) return;
    if (onDismiss) onDismiss();
    else onConfirm();
  }
</script>

<DialogSurface {title} {message} {onDismissRequest}>
  {#if detail}
    <p class="status-detail">{detail}</p>
  {/if}
  <DialogButtons>
    {#if !isBusy && dismissText !== undefined && onDismiss}
      <DialogButton text={dismissText} onclick={onDismiss} />
    {/if}
    <DialogButton
      text={confirmText ?? t("action_ok")}
      onclick={onConfirm}
      style={destructive ? "destructive" : "primary"}
      loading={isBusy}
    />
  </DialogButtons>
</DialogSurface>

<style>
  /* Same as the message: bodyMedium in textSecondary. */
  .status-detail {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }
</style>
