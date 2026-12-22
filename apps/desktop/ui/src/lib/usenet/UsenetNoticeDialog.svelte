<script lang="ts">
  import { t } from "../i18n.svelte";

  import DialogButton from "../dialog/DialogButton.svelte";
  import DialogButtons from "../dialog/DialogButtons.svelte";
  import DialogSurface from "../dialog/DialogSurface.svelte";

  // `UsenetNoticeDialog` (`UsenetNoticeDialog.kt`): shown before built-in Usenet is first switched
  // on in a profile — searches and downloads go directly from this device, with the user's own
  // accounts. bodyMedium textSecondary, scrolling past 360 dp.
  let { onTurnOn, onDismiss }: { onTurnOn: () => void; onDismiss: () => void } = $props();
</script>

<DialogSurface title={t("usenet_notice_title")} onDismissRequest={onDismiss}>
  <p class="body">{t("usenet_notice_body")}</p>
  <DialogButtons>
    <DialogButton text={t("usenet_cancel")} onclick={onDismiss} />
    <DialogButton text={t("usenet_notice_turn_on")} style="primary" onclick={onTurnOn} />
  </DialogButtons>
</DialogSurface>

<style>
  .body {
    margin: 0;
    max-height: 360px;
    overflow-y: auto;
    white-space: pre-line;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
</style>
