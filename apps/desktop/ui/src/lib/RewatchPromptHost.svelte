<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { EVENT_REWATCH_QUESTION, rewatchQuestionAnswer, rewatchQuestionOpen, rewatchQuestionShown } from "./api";
  import DialogButton from "./dialog/DialogButton.svelte";
  import DialogButtons from "./dialog/DialogButtons.svelte";
  import DialogSurface from "./dialog/DialogSurface.svelte";
  import { t } from "./i18n.svelte";

  // `RewatchPromptHost`: "start a rewatch on Simkl?", asked before the playback of a title that was
  // finished a while ago. The player opens once it is answered or closed.
  let open = $state(false);

  function show(next: boolean) {
    if (next && !open) {
      void rewatchQuestionShown().catch((failure) => console.warn("rewatch question failed", failure));
    }
    open = next;
  }

  onMount(() => {
    let stopped = false;
    const unlisten = listen<boolean>(EVENT_REWATCH_QUESTION, ({ payload }) => show(payload));
    // One raised while the UI was loading.
    void rewatchQuestionOpen()
      .then((current) => {
        if (!stopped && current) show(true);
      })
      .catch(() => undefined);
    return () => {
      stopped = true;
      void unlisten.then((stop) => stop());
    };
  });

  function answer(value: "grant" | "decline" | "dismiss") {
    open = false;
    void rewatchQuestionAnswer(value).catch((failure) => console.warn("rewatch answer failed", failure));
  }
</script>

{#if open}
  <DialogSurface
    title={t("rewatch_prompt_title")}
    message={t("rewatch_prompt_subtitle")}
    onDismissRequest={() => answer("dismiss")}
  >
    <DialogButtons>
      <DialogButton text={t("rewatch_prompt_dismiss")} onclick={() => answer("decline")} />
      <DialogButton text={t("rewatch_prompt_confirm")} style="primary" onclick={() => answer("grant")} />
    </DialogButtons>
  </DialogSurface>
{/if}
