<script lang="ts">
  import { t } from "../i18n.svelte";

  import SignInStatusLine from "./SignInStatusLine.svelte";

  // `SignInCodeCard` (`ServerSignInParts.kt`): the code in a card that copies `copyText` when
  // clicked, then the waiting line (or "Code copied").
  let {
    shownCode,
    copyText,
    waiting,
    letterSpacing = 4,
  }: { shownCode: string; copyText: string; waiting: string; letterSpacing?: number } = $props();

  let copiedFor = $state<string | null>(null);
  const copied = $derived(copiedFor === copyText);

  function copy() {
    void navigator.clipboard?.writeText(copyText);
    copiedFor = copyText;
  }
</script>

<button type="button" class="card" onclick={copy}>
  <span class="code" style:letter-spacing={`calc(${letterSpacing}px * var(--nuvio-font-scale))`}>{shownCode}</span>
</button>
<div class="status">
  <SignInStatusLine text={copied ? t("servers_code_copied") : waiting} loading={!copied} />
</div>

<style>
  /* `shapes.card`, `surfaceCard`; headlineMedium SemiBold, 20 dp vertical padding. */
  .card {
    width: 100%;
    padding: 20px 0;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font: inherit;
    cursor: pointer;
  }

  .code {
    font-size: calc(28px * var(--nuvio-font-scale));
    line-height: calc(36px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .status {
    margin-top: 12px;
  }
</style>
