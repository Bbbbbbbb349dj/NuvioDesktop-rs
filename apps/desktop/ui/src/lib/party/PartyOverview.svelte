<script lang="ts">
  import Icon from "../Icon.svelte";
  import { t } from "../i18n.svelte";
  import DialogButton from "../dialog/DialogButton.svelte";
  import DialogButtons from "../dialog/DialogButtons.svelte";
  import DialogSurface from "../dialog/DialogSurface.svelte";
  import PartyAvatar from "./PartyAvatar.svelte";
  import {
    copyPartyInvite,
    formatPlaybackTime,
    partyMediaKey,
    removePartyMember,
    type PartyMemberView,
    type PartyPartyView,
    type PartyPresenceView,
  } from "../party.svelte";

  let { party }: { party: PartyPartyView } = $props();
  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  let memberToRemove = $state<PartyMemberView | null>(null);

  const mediaKey = $derived(partyMediaKey(party.media));
  const codeChars = $derived(party.code.replace(/[^A-Za-z0-9]/g, "").slice(0, 6).split(""));

  function presenceFor(member: PartyMemberView): PartyPresenceView | null {
    const presence = party.presence[member.id];
    if (presence) return presence;
    if (member.id === party.memberId) {
      return { memberId: member.id, status: "browsing", mediaKey: null, behindMs: null };
    }
    return null;
  }

  function presenceState(member: PartyMemberView): "watching" | "busy" | "away" | "offline" {
    const presence = presenceFor(member);
    if (!presence) return "offline";
    if (presence.mediaKey !== mediaKey) return "away";
    if (presence.status === "ready") return "watching";
    if (presence.status === "loading" || presence.status === "buffering") return "busy";
    return "away";
  }

  function statusLabel(member: PartyMemberView): string {
    const presence = presenceFor(member);
    if (!presence) return t("party_status_offline");
    if (presence.mediaKey !== mediaKey) {
      return presence.status === "browsing"
        ? t("party_status_choosing")
        : t("party_status_elsewhere");
    }
    switch (presence.status) {
      case "ready":
      case "behind":
        return t("party_status_ready");
      case "buffering":
        return t("party_status_buffering");
      case "loading":
        return t("party_status_loading");
      default:
        return t("party_status_choosing");
    }
  }

  function behindLabel(member: PartyMemberView): string {
    const presence = presenceFor(member);
    if (!presence || presence.status !== "behind" || presence.mediaKey !== mediaKey) {
      return statusLabel(member);
    }
    return t("party_behind", formatPlaybackTime(presence.behindMs ?? 0));
  }

  function onCopyInvite() {
    void copyPartyInvite(party.code);
    copied = true;
    clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => (copied = false), 1800);
  }

  function confirmRemove() {
    const member = memberToRemove;
    memberToRemove = null;
    if (member) void removePartyMember(member.id).catch(() => undefined);
  }
</script>

<div class="overview">
  <section class="code-section">
    <div class="code-header">
      {#if party.connected}
        <span class="code-label">{t("party_code_label")}</span>
      {:else}
        <span class="reconnecting"><span class="pulse-dot"></span>{t("party_reconnecting")}</span>
      {/if}
      <button
        type="button"
        class="icon-button"
        class:copied
        aria-label={t("party_copy_invite")}
        title={t("party_copy_invite")}
        onclick={onCopyInvite}
      >
        <Icon name={copied ? "check" : "contentCopy"} size={22} />
      </button>
    </div>
    <div class="code-slots" aria-label={party.code}>
      {#each codeChars as character, index (index)}
        <span class="slot"><span class="char">{character}</span><span class="line"></span></span>
      {/each}
    </div>
  </section>

  <section class="members">
    <div class="members-header">
      <span class="seats">{t("party_seats", party.members.length, party.maxMembers)}</span>
      <span class="seat-dots">
        {#each Array(Math.max(0, party.maxMembers)) as _, index (index)}
          <span class="seat-dot" class:filled={index < party.members.length}></span>
        {/each}
      </span>
    </div>
    {#each party.members as member (member.id)}
      <div class="member-row">
        <PartyAvatar
          name={member.displayName}
          image={member.avatarUrl}
          color={member.avatarColor}
          size={44}
          presence={presenceState(member)}
        />
        <div class="member-copy">
          <div class="member-name-row">
            <span class="member-name">
              {member.id === party.memberId ? `${member.displayName} (${t("party_you")})` : member.displayName}
            </span>
            {#if member.id === party.hostMemberId}
              <span class="host-tag">{t("party_host")}</span>
            {/if}
          </div>
          <span class="member-status">{behindLabel(member)}</span>
        </div>
        {#if party.isHost && member.id !== party.memberId}
          <button
            type="button"
            class="icon-button muted"
            aria-label={t("action_remove")}
            title={t("action_remove")}
            onclick={() => (memberToRemove = member)}
          >
            <Icon name="roundedClose" size={20} />
          </button>
        {/if}
      </div>
    {/each}
    {#if party.members.length < party.maxMembers}
      <button type="button" class="open-seat" onclick={onCopyInvite}>
        <span class="open-seat-avatar"><Icon name="roundedAdd" size={20} /></span>
        <span>{t("party_open_seat")}</span>
      </button>
    {/if}
  </section>
</div>

{#if memberToRemove}
  <DialogSurface
    title={t("party_remove_title", memberToRemove.displayName)}
    message={t("party_remove_message")}
    onDismissRequest={() => (memberToRemove = null)}
  >
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (memberToRemove = null)} />
      <DialogButton text={t("action_remove")} style="destructive" onclick={confirmRemove} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  .overview {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  .code-section {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .code-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .code-label {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .reconnecting {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .pulse-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--nuvio-accent);
    animation: party-dot 1400ms ease-in-out infinite alternate;
  }

  @keyframes party-dot {
    from {
      opacity: 1;
    }
    to {
      opacity: 0.25;
    }
  }

  .icon-button {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .icon-button:hover {
    background: var(--nuvio-overlay-hover);
  }

  .icon-button.copied {
    color: var(--nuvio-accent);
  }

  .icon-button.muted {
    color: var(--nuvio-text-muted);
  }

  .icon-button:focus-visible,
  .open-seat:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .code-slots {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 8px;
  }

  .slot {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 12px 0 8px;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
  }

  .char {
    color: var(--nuvio-text);
    font-size: calc(24px * var(--nuvio-font-scale));
    font-weight: 700;
    line-height: 1;
  }

  .line {
    width: 18px;
    height: 2px;
    border-radius: 2px;
    background: var(--nuvio-accent);
    opacity: 0.55;
  }

  .members {
    display: flex;
    flex-direction: column;
  }

  .members-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 6px;
  }

  .seats {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .seat-dots {
    display: inline-flex;
    gap: 5px;
  }

  .seat-dot {
    width: 14px;
    height: 4px;
    border-radius: 999px;
    background: var(--nuvio-border);
  }

  .seat-dot.filled {
    background: var(--nuvio-accent);
  }

  .member-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 8px 0;
  }

  .member-copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .member-name-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .member-name {
    overflow: hidden;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .host-tag {
    color: var(--nuvio-accent);
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .member-status {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
  }

  .open-seat {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    padding: 8px 0;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text-secondary);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .open-seat:hover {
    background: var(--nuvio-overlay-hover);
  }

  .open-seat-avatar {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex: none;
    border: 1.5px dashed var(--nuvio-text-muted);
    border-radius: 50%;
    color: var(--nuvio-text-secondary);
  }
</style>
