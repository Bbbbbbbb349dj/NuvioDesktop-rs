<script lang="ts">
  import { t } from "../i18n.svelte";

  import DialogButton from "../dialog/DialogButton.svelte";
  import DialogButtons from "../dialog/DialogButtons.svelte";
  import DialogSurface from "../dialog/DialogSurface.svelte";

  // `P2pConsentDialog` (`P2pConsentDialog.kt`): bodyMedium textSecondary, scrolling past 360 dp.
  let { onEnableP2p, onDismiss }: { onEnableP2p: () => void; onDismiss: () => void } = $props();

</script>

<DialogSurface title={t("p2p_consent_title")} onDismissRequest={onDismiss}>
  <p class="body">{t("p2p_consent_body")}</p>
  <DialogButtons>
    <DialogButton text={t("p2p_consent_cancel")} onclick={onDismiss} />
    <DialogButton text={t("p2p_consent_enable")} style="primary" onclick={onEnableP2p} />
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
