<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";

  import DialogButton from "../../../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../../../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../../../lib/dialog/DialogSurface.svelte";
  import SettingsOutlinedTextField from "../../../lib/settings/SettingsOutlinedTextField.svelte";
  import { isValidUserAgent } from "../../../lib/usenet/usenetApi";

  // `UsenetUserAgentDialog` (`UsenetSourceSheets.kt`): edits a User-Agent, opening with the one
  // being sent so Nuvio's own can be read. Blank, or Nuvio's own unchanged, keeps the automatic
  // one, which follows app updates.
  let {
    title,
    agent,
    search,
    onSave,
    onDismiss,
  }: {
    title: string;
    agent: string;
    search: boolean;
    onSave: (agent: string) => void;
    onDismiss: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let value = $state(agent);
  let invalid = $state(false);

  $effect(() => {
    void value;
    invalid = false;
  });

  function save(chosen: string) {
    onSave(chosen.trim());
    onDismiss();
  }
</script>

<DialogSurface
  {title}
  message={t(search ? "usenet_search_user_agent_description" : "usenet_download_user_agent_description")}
  onDismissRequest={onDismiss}
>
  <SettingsOutlinedTextField bind:value label={t("usenet_user_agent")} />
  {#if invalid}
    <p class="error">{t("usenet_user_agent_invalid")}</p>
  {/if}
  <DialogButtons>
    <DialogButton text={t("usenet_user_agent_reset")} onclick={() => save("")} />
    <DialogButton text={t("usenet_cancel")} onclick={onDismiss} />
    <DialogButton
      text={t("usenet_save")}
      style="primary"
      onclick={() => {
        if (isValidUserAgent(value.trim())) save(value);
        else invalid = true;
      }}
    />
  </DialogButtons>
</DialogSurface>

<style>
  /* bodySmall in the error colour. */
  .error {
    margin: 0;
    color: var(--nuvio-danger);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }
</style>
