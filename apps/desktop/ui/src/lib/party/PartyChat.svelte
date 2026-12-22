<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import Icon from "../Icon.svelte";
  import { t } from "../i18n.svelte";
  import PartyAvatar from "./PartyAvatar.svelte";
  import {
    formatLocalTime,
    partyChatRetry,
    partyChatSend,
    partyChatSetDraft,
    partyChatSetOpen,
    partyStore,
    type PartyChatMessageView,
  } from "../party.svelte";

  let listEl = $state<HTMLDivElement | null>(null);
  let inputEl = $state<HTMLTextAreaElement | null>(null);
  let text = $state("");
  let newBelow = $state(false);
  let knownKeys = $state<string[]>([]);
  let atBottom = true;
  let initialized = false;

  const chat = $derived(partyStore.state?.chat ?? { ready: false, unread: 0, draft: "", messages: [] });
  const messages = $derived(chat.messages);

  function distanceFromBottom() {
    const element = listEl;
    if (!element) return 0;
    return element.scrollHeight - element.scrollTop - element.clientHeight;
  }

  async function scrollToBottom(smooth = false) {
    await tick();
    const element = listEl;
    if (!element) return;
    element.scrollTo({ top: element.scrollHeight, behavior: smooth ? "smooth" : "auto" });
    newBelow = false;
    atBottom = true;
  }

  function onScroll() {
    atBottom = distanceFromBottom() <= 24;
    if (atBottom) newBelow = false;
  }

  $effect(() => {
    const current = messages;
    const keys = current.map((message) => message.key);
    if (!initialized) {
      initialized = true;
      knownKeys = keys;
      void scrollToBottom(false);
      return;
    }
    const newestKey = keys.at(-1) ?? "";
    const previousNewest = knownKeys.at(-1) ?? "";
    const added = keys.filter((key) => !knownKeys.includes(key));
    knownKeys = keys;
    if (!added.length || !newestKey || newestKey === previousNewest) return;
    const last = current.at(-1);
    if (last?.mine || atBottom) {
      void scrollToBottom(true);
    } else {
      newBelow = true;
    }
  });

  $effect(() => {
    const draft = chat.draft;
    if (!initialized && draft) text = draft;
  });

  onMount(() => {
    void partyChatSetOpen(true).catch(() => undefined);
    if (chat.draft) text = chat.draft;
  });

  onDestroy(() => {
    void partyChatSetOpen(false).catch(() => undefined);
  });

  function resizeInput() {
    const element = inputEl;
    if (!element) return;
    element.style.height = "auto";
    // The CSS `max-height` (four sp lines plus padding) caps it.
    element.style.height = `${element.scrollHeight}px`;
  }

  function onInput() {
    if (text.length > 500) text = text.slice(0, 500);
    resizeInput();
    void partyChatSetDraft(text).catch(() => undefined);
  }

  function send() {
    const body = text.trim();
    if (!body) return;
    void partyChatSend(body).catch(() => undefined);
    text = "";
    void partyChatSetDraft("").catch(() => undefined);
    void tick().then(resizeInput);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    send();
  }

  function retry(message: PartyChatMessageView) {
    void partyChatRetry(message.key).catch(() => undefined);
  }
</script>

<div class="chat">
  <div class="viewport" bind:this={listEl} onscroll={onScroll}>
    {#if messages.length === 0}
      <div class="empty">
        <Icon name="chatBubbleOutline" size={32} />
        <div class="empty-title">{t("party_chat_empty_title")}</div>
        <div class="empty-message">{t("party_chat_empty_message")}</div>
      </div>
    {:else}
      <div class="list">
        {#each messages as message (message.key)}
          <div
            class="entry"
            class:mine={message.mine}
            class:starts={message.startsGroup}
            class:ends={message.endsGroup}
          >
            {#if message.showTime}
              <div class="time">{formatLocalTime(message.sentAt)}</div>
            {/if}
            {#if message.startsGroup && !message.mine}
              <div class="name">{message.name}</div>
            {/if}
            <div class="line">
              {#if !message.mine}
                {#if message.endsGroup}
                  <PartyAvatar
                    name={message.name}
                    image={message.avatarUrl}
                    color={message.avatarColor}
                    size={28}
                  />
                {:else}
                  <span class="avatar-space"></span>
                {/if}
              {/if}
              <div class="bubble" class:pending={message.status !== "sent"}>{message.body}</div>
            </div>
            {#if message.status === "failed"}
              <button type="button" class="failed" onclick={() => retry(message)}>
                {t("party_chat_not_sent")}
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
    {#if newBelow}
      <button
        type="button"
        class="new-messages"
        onclick={() => void scrollToBottom(true)}
      >
        <Icon name="arrowDownward" size={16} />
        <span>{t("party_chat_new_messages")}</span>
      </button>
    {/if}
  </div>
  <div class="composer">
    <textarea
      bind:this={inputEl}
      bind:value={text}
      rows="1"
      maxlength="500"
      placeholder={t("party_chat_placeholder")}
      aria-label={t("party_chat_placeholder")}
      oninput={onInput}
      onkeydown={onKeyDown}
    ></textarea>
    <button
      type="button"
      class="send"
      aria-label={t("party_chat_send")}
      title={t("party_chat_send")}
      disabled={!text.trim()}
      onclick={send}
    >
      <Icon name="arrowUpward" size={22} />
    </button>
  </div>
</div>

<style>
  .chat {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    width: 100%;
  }

  .viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 0;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 180px;
    height: 100%;
    padding: 0 24px;
    color: var(--nuvio-text-muted);
    text-align: center;
  }

  .empty-title {
    margin-top: 4px;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .empty-message {
    font-size: calc(12px * var(--nuvio-font-scale));
  }

  .list {
    display: flex;
    flex-direction: column;
    width: 100%;
  }

  .entry {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding-top: 2px;
  }

  .entry.mine {
    align-items: flex-end;
  }

  .entry.starts {
    padding-top: 12px;
  }

  .time {
    width: 100%;
    padding-bottom: 10px;
    color: var(--nuvio-text-muted);
    font-size: calc(11px * var(--nuvio-font-scale));
    text-align: center;
  }

  .name {
    max-width: 78%;
    padding: 0 0 4px 36px;
    overflow: hidden;
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .line {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    max-width: 88%;
  }

  .avatar-space {
    width: 28px;
    height: 28px;
    flex: none;
  }

  .bubble {
    max-width: min(78%, 420px);
    padding: 9px 14px;
    border-radius: 18px 6px 18px 18px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .entry.mine .bubble {
    border-radius: 18px 18px 6px 18px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  .entry.starts:not(.mine) .bubble {
    border-top-left-radius: 6px;
  }

  .entry.ends:not(.mine) .bubble {
    border-bottom-left-radius: 18px;
  }

  .entry.starts.mine .bubble {
    border-top-right-radius: 6px;
  }

  .entry.ends.mine .bubble {
    border-bottom-right-radius: 18px;
  }

  .bubble.pending {
    opacity: 0.55;
  }

  .failed {
    margin-top: 4px;
    padding: 2px 4px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--nuvio-danger);
    font: inherit;
    font-size: calc(11px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .failed:hover {
    background: var(--nuvio-overlay-hover);
  }

  .new-messages {
    position: sticky;
    bottom: 8px;
    left: 50%;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0 auto;
    padding: 7px 14px 7px 12px;
    border: 0;
    border-radius: 999px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
    transform: translateX(-50%);
  }

  .composer {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    padding: 8px 0 16px;
  }

  .composer textarea {
    flex: 1;
    min-height: 44px;
    /* `PartyChatContent.kt:393-400`: `maxLines = 4` bodyMedium (20 sp lines) + 11 dp padding. */
    max-height: calc(4 * 20px * var(--nuvio-font-scale) + 22px);
    padding: 11px 16px;
    border: 0;
    border-radius: 22px;
    outline: none;
    resize: none;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .composer textarea::placeholder {
    color: var(--nuvio-text-muted);
  }

  .send {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex: none;
    border: 0;
    border-radius: 50%;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    cursor: pointer;
  }

  .send:disabled {
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
    cursor: default;
  }

  .send:focus-visible,
  .failed:focus-visible,
  .new-messages:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
