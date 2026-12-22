<script lang="ts">
  import { t } from "./i18n.svelte";

  import NuvioStatusModal from "./dialog/NuvioStatusModal.svelte";
  import {
    confirmPendingRemoval,
    dismissPendingRemoval,
    providerDisplayName,
    removalConfirmation,
  } from "./removalConfirmation.svelte";

  // `TrackingMembershipRemovalConfirmationHost`: a destructive `NuvioStatusModal` naming the
  // providers and what the removal clears there; "Remove anyway" retries with them confirmed.
  // The only provider that asks (Simkl) clears both the watched history and the rating.
  let busy = $state(false);

  const pending = $derived(removalConfirmation.pending);
  const providerNames = $derived(
    [...new Set((pending?.providers ?? []).map(providerDisplayName))].join(", "),
  );

  async function confirm() {
    if (busy) return;
    busy = true;
    try {
      await confirmPendingRemoval();
    } finally {
      busy = false;
    }
  }
</script>

{#if pending}
  <NuvioStatusModal
    title={t("tracking_remove_confirmation_title", providerNames)}
    message={t("tracking_remove_confirmation_message", pending.itemTitle, providerNames, t("tracking_removal_impact_history_and_rating"))}
    isBusy={busy}
    destructive
    confirmText={t("action_remove_anyway")}
    dismissText={t("action_cancel")}
    onConfirm={() => void confirm()}
    onDismiss={() => {
      if (!busy) dismissPendingRemoval();
    }}
  />
{/if}
